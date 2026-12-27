"""The pinned readers' metadata and windowed planes, in one common form."""

from contextlib import ExitStack
from functools import lru_cache
from itertools import chain
from pathlib import Path
import re
import xml.etree.ElementTree as ET

import numpy as np


def number(value):
    try:
        value = float(value)
        return value if np.isfinite(value) else None
    except (TypeError, ValueError):
        return None


def spacing(value, unit="µm"):
    scale = {"m": 1e6, "cm": 1e4, "mm": 1e3, "µm": 1, "um": 1,
             "μm": 1, "micron": 1, "microns": 1, "micrometer": 1, "nm": .001,
             "inch": 25400}.get(str(unit).lower())
    value = number(value)
    return value * scale if value is not None and scale is not None else None


# A microscope's pixel covers 10 µm at most; a printer's or a screen's dots
# (72 to 2,400 to the inch) would be pixels of 353 to 10.6 µm. ImageJ draws
# the line there too. imaging.rs has the same number.
PRINT_UM = 10


def tag_pixel(page, ij):
    """x and y in µm from a TIFF's resolution tags, and whose size it is.

    ImageJ keeps its calibration in the tags that other programs write a
    print resolution (dpi) in, and says its unit in the description. Without
    such a unit, or with a printed page's, only a microscope's size counts.
    """
    tag = {2: "inch", 3: "cm"}.get(page.tags.valueof("ResolutionUnit"))
    said = str(ij.get("unit") or "").strip()
    imagej = spacing(1, said) is not None and said.lower() not in ("inch", "cm")
    unit = said if imagej and tag != "cm" else tag or said
    pixel = [None, None]
    for axis, d in enumerate("XY"):
        resolution = page.tags.valueof(d+"Resolution")
        if resolution and resolution[0]:
            pixel[axis] = positive(spacing(resolution[1] / resolution[0], unit))
    if imagej:
        return pixel, "imagej"
    if any(um is None or um > PRINT_UM for um in pixel):
        return [None, None], None
    return pixel, "resolution"


def shades(page):
    """A colour table that only draws one channel in shades of a colour.

    The numbers in the file are the channel's own, as in a grey TIFF. Any
    other table may number the colours of a finished picture.
    """
    table = page.tags.valueof("ColorMap")
    if table is None or page.samplesperpixel != 1:
        return False
    table = np.asarray(table, dtype=np.int64).reshape(3, -1)
    return bool((np.diff(table, axis=1) >= 0).all() and (table[:, 0] == 0).all() and table[:, -1].any())


def attr(element, name):
    return element.get(name) if element is not None else None


def text_attrs(**values):
    return {key: str(value) for key, value in values.items() if value is not None and value != ""}


def quantity(value, unit):
    return " ".join(str(part) for part in (value, unit) if part is not None) if value is not None else None


def local_xml(xml):
    root = ET.fromstring(xml) if isinstance(xml, (str, bytes)) else xml
    if root is not None:
        for node in root.iter():
            node.tag = node.tag.rsplit("}", 1)[-1]
    return root


def positive(value):
    """A size or wavelength a file gives as 0 (or less) is unknown, never 0."""
    return value if value is not None and value > 0 else None


def channel(name=None, dye=None, excitation=None, emission=None, bit_depth=None, **settings):
    emission = positive(number(emission))
    excitation = positive(number(excitation))
    wave = emission or excitation
    colour = None
    if wave is not None:
        colour = ("#596bff" if wave < 490 else "#39df69" if wave < 565
                  else "#ffd459" if wave < 590 else "#ff5273" if wave < 640 else "#db67f5")
    return dict(name=name, dye=dye, excitation_nm=excitation, emission_nm=emission,
                colour=colour, bit_depth=bit_depth, settings=text_attrs(**settings))


SETTINGS = {
    "exposure": r"exposure(?:time)?",
    "laser_power": r"(?:laser)?(?:power|transmission|attenuation|intensity)(?:percent|ratio)?",
    "gain": r"(?:detector|pmt|analog|digital|camera)?gain(?:voltage)?|pmtvoltage|voltage",
    "offset": r"(?:detector|pmt|analog|digital|camera)?offset",
    "pinhole": r"pinhole(?:size|diameter|airyunit)?",
    "averaging": r"(?:line|frame)?averag(?:e|ing)(?:count|number|mode)?",
    "pixel_time": r"pixeltime|pixeldwelltime|dwelltime",
    "binning": r"(?:camera)?binning",
}


def native_settings(node):
    """Keep named acquisition values, including units carried by the document."""
    settings = {}
    if node is None:
        return settings
    for element in node.iter():
        props = {key.lower(): val for key, val in element.attrib.items()}
        key = props.get("identifier") or props.get("name") or element.tag
        unit = props.get("unit")
        values = [(key, props.get("variant") or props.get("value") or (element.text or "").strip())]
        values.extend(element.attrib.items())
        for key, value in values:
            if not value:
                continue
            key = re.sub(r"[^a-z0-9]", "", key.lower())
            for label, pattern in SETTINGS.items():
                if re.fullmatch(pattern, key):
                    settings.setdefault(label, quantity(value, unit))
    return settings


def wavelength(value, unit):
    length = spacing(value, unit or "nm")
    return length * 1000 if length is not None else None


def named_settings(root, *names):
    if root is None:
        return {}
    names = {str(name).lower() for name in names if name is not None}
    found = {}
    for node in root.iter():
        ids = (str(val).removeprefix("Leica/").lower() for key,val in node.attrib.items()
               if key.lower() in ("id", "name", "dyename", "channelid", "channel"))
        if names.intersection(ids):
            found.update(native_settings(node))
    return found


def axis_step(coords, axis, unit):
    values = coords.get(axis, ())
    return abs(spacing(values[1] - values[0], unit) or 0) or None if len(values) > 1 else None


def image(dims, shape, dtype, read, *, name=None, channels=(), pixel=(None, None, None),
          stage=(None, None), settings=None, display=False, thumbnail=False,
          pixel_from="microscope"):
    sizes = dict(zip(dims, shape, strict=True))
    pixel = tuple(positive(value) for value in pixel)
    width, height = int(sizes.get("X", 0)), int(sizes.get("Y", 0))
    if not width or not height:
        raise ValueError("This series is missing a two-dimensional image.")
    nc = int(sizes.get("C", 1) * sizes.get("S", 1))
    bits = np.dtype(dtype).itemsize * 8
    channels = list(channels)
    for index in range(nc):
        if len(channels) <= index:
            name_rgb = ("Red", "Green", "Blue")[index] if display and nc in (3, 4) and index < 3 else None
            channels.append(channel(name_rgb))
        ch = channels[index]
        ch["stored_bits"] = bits
        if np.dtype(dtype).kind == "u":
            ch["bit_depth"] = ch["bit_depth"] or bits
    return dict(name=name, width=width, height=height, slices=int(sizes.get("Z", 1)),
                time_points=int(sizes.get("T", 1)), stage_x_um=stage[0], stage_y_um=stage[1],
                pixel_x_um=pixel[0], pixel_y_um=pixel[1], z_step_um=pixel[2],
                pixel_from=pixel_from if pixel[0] or pixel[1] else None,
                channels=channels[:nc], serial_settings=settings or {},
                display_only=display, thumbnail=thumbnail, read=read)


def read_window(array, dims, sizes, c, z, y, x, fixed=None):
    fixed = fixed or {}
    values = dict(fixed, X=x, Y=y, C=c // sizes.get("S", 1), S=c % sizes.get("S", 1), Z=z)
    view = np.asarray(array[tuple(values.get(d, 0) for d in dims)])
    return view.T if dims.index("X") < dims.index("Y") else view


def ome_info(root, index):
    images = root.findall("Image") if root is not None else []
    if index >= len(images):
        return {}, [], {}, (None, None)
    entry = images[index]
    px = entry.find("Pixels")
    if px is None:
        return {}, [], {}, (None, None)
    instrument_id = attr(entry.find("InstrumentRef"), "ID")
    instrument = next((item for item in root.findall("Instrument") if item.get("ID") == instrument_id), None)
    objective = next((item for item in instrument.findall("Objective")
                      if item.get("ID") == attr(entry.find("ObjectiveSettings"), "ID")), None) if instrument is not None else None
    scope = instrument.find("Microscope") if instrument is not None else None
    describe = lambda node, names: " ".join(node.get(k, "") for k in names).strip() if node is not None else None
    settings = text_attrs(objective=describe(objective, ("Model", "NominalMagnification", "LensNA", "Immersion")),
                          microscope=describe(scope, ("Manufacturer", "Model")), date=entry.findtext("AcquisitionDate"))
    channels = []
    for c, ch in enumerate(px.findall("Channel")):
        plane = next((p for p in px.findall("Plane") if p.get("TheC") == str(c)), None)
        laser = ch.find("LightSourceSettings")
        detector = ch.find("DetectorSettings")
        channels.append(channel(ch.get("Name"), ch.get("Fluor"), wavelength(ch.get("ExcitationWavelength"), ch.get("ExcitationWavelengthUnit")),
                                wavelength(ch.get("EmissionWavelength"), ch.get("EmissionWavelengthUnit")), int(px.get("SignificantBits", "0")) or None,
                                exposure=quantity(attr(plane, "ExposureTime"), attr(plane, "ExposureTimeUnit") or "s"),
                                laser_power=quantity(attr(laser, "Attenuation"), "fraction"),
                                gain=attr(detector, "Gain"), offset=attr(detector, "Offset"),
                                binning=attr(detector, "Binning"),
                                pinhole=quantity(ch.get("PinholeSize"), ch.get("PinholeSizeUnit") or "µm")))
    plane = px.find("Plane")
    stage = tuple(spacing(attr(plane, "Position"+d), attr(plane, "Position"+d+"Unit") or "µm") for d in "XY")
    return px.attrib, channels, settings, stage


def tiff(path, stack):
    import tifffile
    import zarr

    file = stack.enter_context(tifffile.TiffFile(path))
    root = local_xml(file.ome_metadata) if file.ome_metadata else None
    for i, series in enumerate(file.series):
        level = series.levels[0]
        page = level.pages[0]
        dims = level.axes
        ij = file.imagej_metadata or {}
        # A plain multipage grayscale TIFF sequence is a stack, with no known step.
        if "Z" not in dims and "T" not in dims and dims in ("QYX", "IYX"):
            dims = "ZYX"
        sizes = dict(zip(dims, level.shape, strict=True))
        props, channels, settings, stage = ome_info(root, i)
        pixel = [spacing(props.get("PhysicalSize"+d), props.get("PhysicalSize"+d+"Unit", "µm")) for d in "XYZ"]
        settings.update(text_attrs(date=page.tags.valueof("DateTime")))
        pixel_from = "ome"
        if positive(pixel[0]) is None and positive(pixel[1]) is None:
            pixel[:2], pixel_from = tag_pixel(page, ij)
        if pixel[2] is None and ij.get("spacing") is not None:
            pixel[2] = spacing(ij["spacing"], ij.get("unit", "µm"))
        rgb = sizes.get("S", 1) in (3, 4)
        colours = int(page.photometric) == 3 and not shades(page)
        display = (rgb and page.bitspersample <= 8) or int(page.compression) in (6, 7, 33007, 34892) or colours
        # Use memory mapping for contiguous TIFFs. Compressed tiles or
        # strips stay with tifffile's windowed Zarr interface.
        opened = {}
        def level_read(c, z, y, x, level_index, series=series, i=i, opened=opened):
            level = series.levels[level_index]
            dims = level.axes
            sizes = dict(zip(dims, level.shape, strict=True))
            if level_index not in opened:
                try:
                    array = tifffile.memmap(path, series=i, level=level_index, mode='r')
                    stack.callback(array._mmap.close)
                except (ValueError, OSError, TypeError):
                    store = level.aszarr(level=0)
                    stack.callback(store.close)
                    array = zarr.open(store, mode="r")
                    if not isinstance(array, zarr.Array):
                        array = array["0"]
                opened[level_index] = array
            return read_window(opened[level_index], dims, sizes, c, z, y, x)
        read = lambda c, z, y, x, reader=level_read: reader(c, z, y, x, 0)
        entry = image(dims, level.shape, level.dtype, read, name=series.name, channels=channels,
                      pixel=pixel, stage=stage, settings=settings, display=display,
                      thumbnail=bool(page.is_reduced), pixel_from=pixel_from)
        entry['tiff_tiled'] = page.is_tiled
        entry['coarse_read'] = level_read
        dimensions = [dict(zip(item.axes, item.shape, strict=True)) for item in series.levels]
        entry['native_levels'] = {scale: index for index, dims in enumerate(dimensions[1:], 1)
                                  for scale in (2**k for k in range(1, 20))
                                  if dims.get('X') == (entry['width']+scale-1)//scale and
                                  dims.get('Y') == (entry['height']+scale-1)//scale and
                                  all(dims.get(axis,1) == dimensions[0].get(axis,1) for axis in 'CSZT')}
        if rgb and sizes["S"] == 4:
            entry["channels"] = entry["channels"][:3]
        if not channels and np.dtype(level.dtype).kind == "u":
            for ch in entry["channels"]:
                ch["bit_depth"] = int(page.bitspersample)
        entry["plain"] = not file.is_ome and not (file.is_imagej and len(sizes) > 2) and (
            display or page.bitspersample < 12 and len(entry["channels"]) == 1 and entry["slices"] == 1)
        if file.is_ome:
            entry["format"] = "ome-tiff"
        yield entry


def czi(path, stack):
    import czifile

    file = stack.enter_context(czifile.CziFile(path))
    root = file.xml_element
    for i, scene in file.scenes.items():
        sizes = scene.sizes
        starts = dict(zip(scene.dims, scene.start, strict=True))
        bx, by, _, _ = scene.bbox
        nc = sizes.get("C", 1)
        channels = []
        info = list(scene.channels.items())
        bits = None
        if root is not None:
            value = number(root.findtext(".//Information/Image/ComponentBitCount"))
            bits = int(value) if value else None
        channel_nodes = root.findall(".//Information/Image/Dimensions/Channels/Channel") if root is not None else []
        for c in range(nc):
            index = c + starts.get("C", 0)
            name, props = info[index] if index < len(info) else (None, {})
            emission = props.get("DetectionWavelength") or props.get("EmissionWavelength") or props.get("DyeMaxEmission")
            if isinstance(emission, (tuple, list)):
                emission = sum(emission) / len(emission)
            node = channel_nodes[index] if index < len(channel_nodes) else None
            extras = native_settings(node)
            extras.update(named_settings(root, name, attr(node, "Id")))
            if node is not None:
                for laser in node.findall(".//LightSourceSettings"):
                    value = laser.get("Attenuation") or laser.findtext("Attenuation")
                    if value is not None:
                        extras.setdefault("laser_power", quantity(value, "fraction"))
                for detector in node.findall(".//DetectorSettings"):
                    for label in ("Gain", "Offset", "Binning"):
                        value = detector.get(label) or detector.findtext(label)
                        if value is not None:
                            extras.setdefault(label.lower(), value)
            if props.get("ExposureTime") is not None:
                extras["exposure"] = quantity(props["ExposureTime"], "ns")
            channels.append(channel(name, props.get("DyeName") or props.get("Fluor"),
                                    props.get("ExcitationWavelength"), emission, bits, **extras))
        settings = text_attrs(objective=" ".join(str(v) for v in scene.objective.values()) or None,
                              date=scene.datetime)
        if root is not None:
            settings.update(text_attrs(microscope=root.findtext(".//Instrument/Microscopes/Microscope/Name")))
        def read(c, z, y, x, scene=scene, starts=starts, bx=bx, by=by, sizes=sizes):
            address = {"C": c // sizes.get("S", 1), "Z": z}
            selection = {d: starts[d] + address.get(d, 0) for d in starts if d not in "YXS"}
            view = scene(roi=(bx+x.start, by+y.start, x.stop-x.start, y.stop-y.start), **selection)
            return read_window(view.asarray(maxworkers=1), view.dims, view.sizes, c % sizes.get("S", 1),
                               0, slice(0, y.stop-y.start), slice(0, x.stop-x.start))
        pixel = tuple(spacing(scene.coord_scales.get(d), scene.coord_units.get(d, "m")) for d in "XYZ")
        stage = (None, None)
        if root is not None:
            scenes = root.findall(".//Information/Image/Dimensions/S/Scenes/Scene")
            node = next((n for n in scenes if n.get("Index") == str(i)), None)
            position = node.findtext("CenterPosition") if node is not None else None
            if position and len(parts := position.split(",")) >= 2:
                stage = (number(parts[0]), number(parts[1]))
        yield image(scene.dims, scene.shape, scene.dtype, read, name=getattr(scene, "name", None) or str(i+1),
                    channels=channels, pixel=pixel, stage=stage, settings=settings, display=sizes.get("S", 1) > 1)


def lif(path, stack):
    import liffile

    file = stack.enter_context(liffile.LifFile(path))
    for series in file.images:
        sizes = series.sizes
        dims = series.dims
        if not all(d in sizes for d in "XY"):
            continue
        for tile in range(sizes.get("M", 1)):
            channels = []
            names = series.coords.get("C", [])
            for c, props in enumerate(getattr(series, "_channels", ())):
                name = str(names[c]) if c < len(names) else None
                channels.append(channel(name, bit_depth=props.resolution))
            dimension = {d.label: d for d in getattr(series, "_dimensions", ())}
            pixel = tuple(axis_step(series.coords, d, dimension[d].unit) if d in dimension else None for d in "XYZ")
            stage = (None, None)
            if series.tilescan is not None and tile < len(series.tilescan):
                stage = tuple(spacing(series.tilescan[tile]["pos_"+d], "m") for d in "xy")
            settings = text_attrs(date=file.datetime)
            attachments = getattr(series, "xml_element", None)
            if attachments is not None:
                for ch in channels:
                    ch["settings"].update(named_settings(attachments, ch["name"]))
                common = native_settings(attachments)
                for ch in channels:
                    for k,v in common.items():
                        if len(channels) == 1 or k in {"pinhole", "averaging", "binning", "pixel_time"}:
                            ch["settings"].setdefault(k,v)
                for record in attachments.iter():
                    identifier = record.get("Identifier", "").lower()
                    if "objective" in identifier and record.get("Variant"):
                        settings.setdefault("objective", record.get("Variant"))
            def read(c, z, y, x, series=series, sizes=sizes, tile=tile):
                picks = dict(C=c // sizes.get("S", 1), Z=z, M=tile)
                frame = series.frame(out="memmap", **{d: v for d, v in picks.items() if d in sizes})
                return frame[y, x, c % sizes["S"]] if sizes.get("S", 1) > 1 else frame[y, x]
            name = series.name if sizes.get("M", 1) == 1 else f"{series.name} · tile {tile+1}"
            yield image(dims, series.shape, series.dtype, read, name=name, channels=channels, pixel=pixel,
                        stage=stage, settings=settings, display=sizes.get("S", 1) > 1,
                        thumbnail=bool(re.search(r"thumbnail|preview", series.name, re.I)))


def nikon(path, stack):
    import nd2

    file = stack.enter_context(nd2.ND2File(path))
    sizes = file.sizes
    dims = tuple(sizes)
    voxel = file.voxel_size()
    try:
        metadata = file.metadata.channels or []
    except AttributeError:
        metadata = []
    calibrated = metadata[0].volume.axesCalibrated if metadata else (True, True, True)
    pixel = tuple(number(v) if v and known else None for v,known in zip(voxel,calibrated,strict=True))
    channels = []
    settings = text_attrs(microscope=file.text_info.get("optics"), date=file.text_info.get("date"))
    raw_settings = {}
    if not file.is_legacy:
        raw_settings = file._rdr._cached_raw_metadata().get("sPicturePlanes", {}).get("sSampleSetting", {})
    for c, props in enumerate(metadata):
        raw, scope = props.channel, props.microscope
        obj = quantity(scope.objectiveMagnification, "×")
        settings.update(text_attrs(objective=" / ".join(str(x) for x in (scope.objectiveName, obj, scope.objectiveNumericalAperture) if x is not None)))
        acquisition = raw_settings.get(f"a{c}", {})
        if not acquisition and len(raw_settings) == 1:
            acquisition = next(iter(raw_settings.values()))
        extra = {}
        camera = acquisition.get("pCameraSetting") or {}
        for key, value in chain(acquisition.items(), camera.items()):
            if isinstance(value, (str, int, float)) and value != 0:
                normal = re.sub(r"[^a-z0-9]", "", key.lower())
                for label, pattern in SETTINGS.items():
                    if re.fullmatch(pattern, normal) or re.fullmatch(pattern, normal[1:]):
                        extra.setdefault(label, quantity(value, "ms" if label == "exposure" else None))
        extra.setdefault("pinhole",quantity(scope.pinholeDiameterUm, "µm"))
        channels.append(channel(raw.name, excitation=raw.excitationLambdaNm, emission=raw.emissionLambdaNm,
                                bit_depth=file.attributes.bitsPerComponentSignificant, **extra))
    if len(channels) == 1:
        text = "\n".join(str(value) for value in file.text_info.values())
        for name, pattern in SETTINGS.items():
            if match := re.search(rf"(?im)^\s*(?:{pattern})\s*[:=]\s*([^\r\n]+)", text):
                channels[0]["settings"].setdefault(name, match[1].strip())
    indices = {(idx.get("P",0), idx.get("Z",0)): n for n,idx in enumerate(file.loop_indices)
               if all(value == 0 or axis in ("P","Z") for axis,value in idx.items())} or {(0,0):0}
    frame_dims = tuple(d for d in dims if d in "CYXS")
    frame = lru_cache(maxsize=1)(file.read_frame)
    for p in range(sizes.get("P", 1)):
        stage = (None, None)
        title = f"Position {p+1}"
        for loop in file.experiment:
            if loop.type == "XYPosLoop" and p < len(loop.parameters.points):
                position = loop.parameters.points[p]
                title = position.name or title
                if position.stagePositionUm:
                    stage = (position.stagePositionUm.x, position.stagePositionUm.y)
        read = lambda c,z,y,x,p=p: read_window(frame(indices[p,z]), frame_dims, sizes, c,0,y,x)
        entry = image(dims, tuple(sizes.values()), file.dtype, read, name=title, channels=channels,
                      pixel=pixel, stage=stage, settings=settings, display=file.is_rgb)
        if not channels and np.dtype(file.dtype).kind == "u":
            for ch in entry["channels"]:
                ch["bit_depth"] = file.attributes.bitsPerComponentSignificant
        yield entry


def olympus(path, stack):
    import oirfile

    file = stack.enter_context(oirfile.OirFile(path))
    sizes = file.sizes
    channels = []
    bits = file.bitspersample
    for props in file.channels:
        ends = [v for v in (props.start_wavelength, props.end_wavelength) if v is not None]
        extras = {}
        for documents in file.xml_metadata.values():
            for xml in documents:
                root = local_xml(xml)
                extras.update(named_settings(root,props.id,props.name))
        channels.append(channel(props.name, emission=sum(ends)/len(ends) if ends else None,
                                bit_depth=bits if isinstance(bits, int) else None, **extras))
    pixel = tuple(spacing(file.coord_scales.get(d), file.coord_units.get(d, "µm")) for d in "XYZ")
    if file.is_linescan:
        raise ValueError("This OIR contains a line scan, not a two-dimensional field.")
    (t0,_), (l0,_), (z0,_) = file._axis_extents
    guids = file._get_ordered_channel_guids()
    width, height, dtype = sizes["X"], sizes["Y"], np.dtype(file.dtype)
    def read(c,z,y,x):
        # OIR planes can span several blocks or companion files. Read only
        # the rows and columns requested, from the pinned reader's block map.
        blocks = file._pixel_map.get((t0,l0,z0+z,guids[c]))
        if not blocks:
            raise ValueError("An OIR channel or slice is missing.")
        expected = width*height*dtype.itemsize
        if sum(length for _,_,length in blocks) != expected:
            raise ValueError("This OIR plane is compressed or incomplete.")
        out = np.empty((y.stop-y.start,x.stop-x.start), dtype=dtype)
        for n,row in enumerate(range(y.start,y.stop)):
            lo, hi = (row*width+x.start)*dtype.itemsize, (row*width+x.stop)*dtype.itemsize
            cursor, chunks = 0, []
            for index,offset,length in blocks:
                a, b = max(lo,cursor),min(hi,cursor+length)
                if a < b:
                    if index == 0:
                        chunks.append(file._read_at(offset+a-cursor,b-a))
                    else:
                        chunks.append(file._file_cache.read(file.companion_files[index-1],offset+a-cursor,b-a))
                cursor += length
                if cursor >= hi:
                    break
            out[n] = np.frombuffer(b"".join(chunks),dtype=dtype)
        return out
    yield image(file.dims, file.shape, file.dtype, read, channels=channels, pixel=pixel,
                settings=text_attrs(microscope=file.scanner, date=file.datetime), display=sizes.get("S", 1) > 1)


def picture(path, stack):
    from PIL import Image

    file = stack.enter_context(Image.open(path))
    array = np.asarray(file.convert("RGB") if file.mode not in ("L", "I;16") else file)
    dims = "YXS" if array.ndim == 3 else "YX"
    yield image(dims, array.shape, array.dtype,
                lambda c,z,y,x: array[y,x,c] if array.ndim == 3 else array[y,x], display=True)


def open_reader(path, stack, fallback=False):
    from importlib.metadata import version
    import os

    if fallback:
        if not os.environ.get('SANDHILL_BIOFORMATS_JAVA'):
            raise ValueError('Review Bio-Formats to read this image.')
        return 'Bio-Formats 8.5.0', bioformats(path, stack)

    ext = Path(path).suffix.lower()
    match = {
        ".tif": ("tifffile", tiff), ".tiff": ("tifffile", tiff),
        ".czi": ("czifile", czi), ".lif": ("liffile", lif), ".nd2": ("nd2", nikon),
        ".oir": ("oirfile", olympus), ".jpg": ("pillow", picture),
        ".jpeg": ("pillow", picture), ".png": ("pillow", picture),
    }.get(ext)
    if match is None:
        raise ValueError('This format needs the optional Bio-Formats reader.')
    name, reader = match
    return version(name), reader(path, stack)
