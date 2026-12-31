"""Private worker commands. The daemon validates paths and requests first."""

from collections import defaultdict
import json
import os
import shutil
import sys
import tempfile
import time

from scipy import ndimage


def focus_score(values):
    values = np.asarray(values, dtype=np.float64)
    size = min(values.shape)
    if size < 16 or not np.any(values != values.flat[0]):
        return None
    values = values - np.mean(values)
    tapered = values * np.outer(np.hanning(values.shape[0]), np.hanning(values.shape[1]))
    power = np.abs(np.fft.fft2(tapered))**2
    radii = np.hypot(np.fft.fftfreq(values.shape[0])[:, None],
                     np.fft.fftfreq(values.shape[1])[None, :])
    bins = np.floor(radii * size).astype(int)
    counts = np.bincount(bins.flat)
    radial = np.bincount(bins.flat, power.flat) / np.maximum(counts, 1)
    first, stop = 2, size // 2
    use = np.arange(first, stop)[radial[first:stop] > 0]
    if len(use) < 3:
        return None
    return float(np.polyfit(np.log(use / size), np.log(radial[use]), 1)[0])


def window(entry, c, z, y, x):
    values = entry["read"](c, z, y, x)
    if values.shape != (y.stop-y.start, x.stop-x.start):
        raise ValueError("The reader returned a plane with unexpected dimensions.")
    if values.dtype.kind not in "uif" or not np.isfinite(values).all():
        raise ValueError("The reader returned pixels that are not finite real numbers.")
    return values


def sample_plane(entry, c, z, budget=224):
    width, height = entry["width"], entry["height"]
    native = entry.get('native_levels', {})
    choose = [s for s in native if s*budget <= min(width, height)]
    if choose and budget != 224:
        scale = max(choose)
        h, w = (height+scale-1)//scale, (width+scale-1)//scale
        raw = entry['coarse_read'](c, z, slice(0,h), slice(0,w), native[scale])
        return raw[::max(1,(h+budget-1)//budget), ::max(1,(w+budget-1)//budget)].copy()
    if budget == 223 and max(width,height) > 4000:
        # A scout at opening reads a small set of patches across the image.
        # Exact quantitative measures later read every relevant window.
        ys = np.linspace(0, max(0,height-32), min(7,(height+31)//32), dtype=int)
        xs = np.linspace(0, max(0,width-32), min(7,(width+31)//32), dtype=int)
        return np.block([[window(entry,c,z,slice(y,min(y+32,height)),slice(x,min(x+32,width)))
                          for x in xs] for y in ys])
    sx = max(1, (width + budget - 1)//budget)
    sy = max(1, (height + budget - 1)//budget)
    out = np.empty(((height + sy-1)//sy, (width + sx-1)//sx))
    # Multiples of the stride keep this grid anchored at the first pixel.
    for row in range(0, height, 256*sy):
        for col in range(0, width, 256*sx):
            # Stay under 1024 input pixels per side even in a very wide field.
            for y in range(row, min(row+256*sy, height), max(sy, 1024//sy*sy)):
                for x in range(col, min(col+256*sx, width), max(sx, 1024//sx*sx)):
                    last_y = min(y+max(sy, 1024//sy*sy), row+256*sy, height)
                    last_x = min(x+max(sx, 1024//sx*sx), col+256*sx, width)
                    tile = window(entry, c, z, slice(y,last_y), slice(x,last_x))[::sy,::sx]
                    a, b = y//sy, x//sx
                    out[a:a+tile.shape[0],b:b+tile.shape[1]] = tile
    return out


def range_of(values):
    low, high = np.quantile(values, [.001, .999])
    return dict(low=float(low), high=float(high if high > low else low + 1))


def histogram(entry, c, projection):
    height, width = entry["height"], entry["width"]
    data = window(entry,c,0,slice(0,1),slice(0,1))
    exact = data.dtype.kind == "u" and data.dtype.itemsize <= 2
    levels = np.zeros(1 << (data.dtype.itemsize * 8), dtype=np.uint64) if exact else None
    staged = None
    if projection:
        folder = Path(projection).parent
        disk = shutil.disk_usage(folder)
        needed = height*width*data.dtype.itemsize
        if disk.free >= min(20_000_000_000, disk.total//10) + needed:
            handle, staged = tempfile.mkstemp(prefix=".projection-", dir=folder)
            os.close(handle)
    if not exact and not staged:
        return None
    try:
        output = np.lib.format.open_memmap(staged, mode="w+", dtype=data.dtype,
                                          shape=(height,width)) if staged else None
        for y in range(0,height,1024):
            for x in range(0,width,1024):
                yr, xr = slice(y,min(y+1024,height)), slice(x,min(x+1024,width))
                maximum = window(entry,c,0,yr,xr).copy()
                for z in range(1,entry["slices"]):
                    np.maximum(maximum,window(entry,c,z,yr,xr),out=maximum)
                if output is not None:
                    output[yr,xr] = maximum
                if levels is not None:
                    counts = np.bincount(maximum.ravel()).astype(np.uint64)
                    levels[:len(counts)] += counts
        if output is not None:
            output.flush()
            del output
            os.replace(staged,projection)
            staged = None
    except OSError:
        if staged is None:
            raise
        return histogram(entry,c,None)
    finally:
        if staged:
            os.unlink(staged)
    return [[int(value), int(levels[value])] for value in np.flatnonzero(levels)] if exact else None


def disk_space(folder, needed):
    disk = shutil.disk_usage(folder)
    reserve = min(20_000_000_000, disk.total//10)
    return dict(free_bytes=disk.free, reserve_bytes=reserve, required_bytes=needed,
                can_prepare=disk.free >= reserve+needed)


def pyramid_bytes(shape, itemsize, scales):
    return sum(((shape[0]+s-1)//s)*((shape[1]+s-1)//s)*itemsize+128 for s in scales)


def display_scales(entry):
    shape = entry['height'], entry['width']
    if max(shape) <= 4000 or (entry.get('tiff_tiled') and entry.get('native_levels')):
        return []
    first = 2 if entry.get('tiff_tiled') else 1
    return [2**i for i in range(first.bit_length()-1, (max(shape)-1).bit_length()+1)
            if 2**i == first or (max(shape)+2**i//2-1)//(2**i//2) > 256]


def display_request(params):
    plane = params['plane']
    with ExitStack() as stack:
        entry = get_entries([plane], stack)[0]
        scales = display_scales(entry)
        if not scales:
            return dict(needs_copy=False, requires_approval=False, estimate=None, actual=None,
                        tiled=bool(entry.get('tiff_tiled')), native_levels=sorted(entry.get('native_levels', {})),space=None)
        stem = Path(plane['display_stem'])
        done = stem.with_suffix('.json')
        actual = json.loads(done.read_text()) if done.is_file() and not done.is_symlink() else None
        needs_approval = not bool(entry.get('tiff_tiled'))
        pixel = window(entry, plane['channel'], 0, slice(0,1), slice(0,1))
        size = pyramid_bytes((entry['height'],entry['width']),pixel.itemsize,scales)
        estimate = dict(bytes=size, seconds=max(1., entry['height']*entry['width']*entry['slices']*pixel.itemsize/80e6),
                        scales=scales)
        if params.get('prepare'):
            if needs_approval and actual is None and not params.get('approved'):
                raise ValueError('Review the pyramid size and time before preparing this channel.')
            import fcntl
            lock = stem.with_suffix('.lock')
            fd = os.open(lock, os.O_CREAT|os.O_RDWR|os.O_NOFOLLOW, 0o600)
            try:
                fcntl.flock(fd, fcntl.LOCK_EX)
                actual = display_pyramid(entry, plane['channel'], stem)
            finally:
                os.close(fd)
        return dict(needs_copy=actual is None, requires_approval=needs_approval and actual is None,
                    estimate=estimate, actual=actual, tiled=not needs_approval, native_levels=[],
                    space=disk_space(stem.parent,size) if actual is None else None)


def display_pyramid(entry, c, stem):
    shape = entry['height'], entry['width']
    if max(shape) <= 4000 or not stem:
        return None
    path = Path(stem)
    metadata = path.with_suffix('.json')
    scales = display_scales(entry)
    if not scales:
        return None
    first = scales[0]
    def output(scale):
        return path.with_suffix('.npy') if scale == 1 else path.with_name(path.name + f'-s{scale}.npy')
    cached = [output(s) for s in scales]
    if metadata.is_file() and all(file.is_file() for file in cached):
        with metadata.open() as f:
            return json.load(f)
    source = window(entry,c,0,slice(0,1),slice(0,1))
    needed = pyramid_bytes(shape,source.itemsize,scales)
    if not disk_space(path.parent,needed)['can_prepare']:
        raise ValueError('There is not enough free space to prepare the display pyramid.')
    start = time.monotonic()
    with tempfile.TemporaryDirectory(prefix='.pyramid-', dir=path.parent) as scratch:
        staged = [Path(scratch)/file.name for file in cached]
        destination = np.lib.format.open_memmap(staged[0], mode='w+', dtype=source.dtype,
                             shape=tuple((n+first-1)//first for n in shape))
        for y, x in area_windows(shape, 1024):
            raw = window(entry, c, 0, y, x).copy()
            for z in range(1, entry['slices']):
                np.maximum(raw, window(entry, c, z, y, x), out=raw)
            destination[y.start//first:(y.stop+first-1)//first,
                        x.start//first:(x.stop+first-1)//first] = raw[::first, ::first]
        for scale, file in zip(scales[1:], staged[1:], strict=True):
            ratio = scale//first
            result = np.lib.format.open_memmap(file, mode='w+', dtype=source.dtype,
                               shape=tuple((n+scale-1)//scale for n in shape))
            for y, x in area_windows(result.shape):
                result[y,x] = destination[y.start*ratio:y.stop*ratio:ratio,x.start*ratio:x.stop*ratio:ratio]
            result.flush()
            del result
        destination.flush()
        del destination
        for source, target in zip(staged, cached, strict=True):
            os.replace(source, target)
        history = dict(bytes=sum(p.stat().st_size for p in cached), seconds=time.monotonic()-start, scales=scales)
        record = Path(scratch)/'pyramid.json'
        record.write_text(json.dumps(history))
        os.replace(record, metadata)
    return history


def summarise(entry, display_stem, index):
    highlights = []
    for c in range(len(entry["channels"])):
        stem = f"{display_stem}-{index}-{c}" if display_stem else None
        pyramid = None
        large = max(entry['width'], entry['height']) > 4000
        slices = [sample_plane(entry, c, z, budget=223 if large else 224) for z in range(entry["slices"])]
        focus = [focus_score(plane) for plane in slices]
        maximum = np.maximum.reduce(slices)
        # For unusually large non-integer ranges and for choosing one slice
        # later, keep a bounded regular sample in source coordinates.
        def grid(values):
            ys = np.linspace(0, values.shape[0]-1, min(48, values.shape[0]), dtype=int)
            xs = np.linspace(0, values.shape[1]-1, min(48, values.shape[1]), dtype=int)
            return values[np.ix_(ys,xs)].ravel().tolist()
        projection = stem + '.npy' if stem else None
        counts = histogram(entry,c,projection) if not large else None
        if counts:
            cumulative = np.cumsum([n for _,n in counts])
            low, high = (counts[np.searchsorted(cumulative,cumulative[-1]*q)][0] for q in [.001, .999])
            rng = dict(low=low, high=high if high > low else low+1)
        else:
            rng = range_of(maximum)
        highlights.append(dict(focus=focus, range=rng, histogram=counts,
                               values=grid(maximum) if counts is None else [],
                               slice_values=[grid(plane) for plane in slices], pyramid=pyramid))
    return highlights


def detect(path, display_stem=None):
    fallback = os.environ.get('SANDHILL_BIOFORMATS_JAVA')
    try:
        native = detect_with_reader(path, display_stem)
    except Exception:
        if not fallback:
            raise
        return detect_with_reader(path, display_stem, True)
    if fallback and not any('error' not in entry for entry in native):
        return detect_with_reader(path, display_stem, True)
    return native


def detect_with_reader(path, display_stem, fallback=False, dab=False):
    result = []
    with ExitStack() as stack:
        version, entries = ("DAB-1", dab_photo(path)) if dab else open_reader(path, stack, fallback)
        index = 0
        while True:
            try:
                entry = next(entries)
            except StopIteration:
                break
            except Exception as error:
                if not result:
                    raise
                result.append(dict(series=index, error=str(error)))
                break
            try:
                highlights = summarise(entry,display_stem,index) if not entry["thumbnail"] else []
                item = {k:v for k,v in entry.items() if k not in ("read", "coarse_read")}
                item.update(series=index, version=version, highlights=highlights)
                result.append(item)
            except Exception as error:
                result.append(dict(series=index, error=str(error)))
            index += 1

    return result


def get_entries(planes, stack):
    readers = {}
    result = []
    for plane in planes:
        path = plane["path"]
        fallback = plane.get("bioformats", False)
        key = path, fallback
        if key not in readers:
            _, entries = ("DAB-1", dab_photo(path)) if plane.get("dab") else open_reader(path, stack, fallback)
            readers[key] = (entries, [])
        reader, opened = readers[key]
        while len(opened) <= plane["series"]:
            opened.append(next(reader))
        result.append(opened[plane["series"]])
    return result


def plane_data(field, plane, entry, layer, y, x):
    c = plane["channel"]
    if plane.get("display_stem") and ((field["projection"] == "projection" and layer["kind"] == "finding")
            or field["slices"] == 1):
        if c not in entry.setdefault('projections', {}):
            try:
                path = plane["display_stem"] + '.npy'
                entry['projections'][c] = np.load(path, mmap_mode='r', allow_pickle=False) if not Path(path).is_symlink() else None
            except (OSError, ValueError):
                entry['projections'][c] = None
        prepared = entry['projections'][c]
        if prepared is not None:
            return np.asarray(prepared[y,x])
    if layer["kind"] == "slice":
        return window(entry, c, layer["z"], y, x)
    if field["projection"] == "sharpest":
        return window(entry, c, field["sharpest"], y, x)
    first = field["sum_first"] if layer["kind"] == "brightness" else 0
    count = field["sum_count"] if layer["kind"] == "brightness" else field["slices"]
    values = window(entry, c, first, y, x)
    if layer["kind"] == "brightness":
        values = values.astype(np.float64)
        for z in range(first+1, first+count):
            values += window(entry, c, z, y, x)
    else:
        values = values.copy()
        for z in range(first+1, first+count):
            np.maximum(values, window(entry, c, z, y, x), out=values)
    return values


def tile(params):
    field, plane = params["field"], params["plane"]
    scale, x, y = params["scale"], params["x"], params["y"]
    width, height = params["width"], params["height"]
    # Draw coarse levels using an anchored grid, never allocating a full
    # field. Full resolution preserves each exact value.
    out = np.empty((height, width), dtype="<f8")
    layer = params["layer"]
    if (layer["kind"] == "finding" and field["projection"] == "projection") or field["slices"] == 1:
        name = plane.get("display_stem")
        if name:
            for factor in (2**i for i in range(scale.bit_length()-1, -1, -1)):
                path = name + ('.npy' if factor == 1 else f'-s{factor}.npy')
                try:
                    if Path(path).is_symlink():
                        continue
                    raw = np.load(path, mmap_mode='r', allow_pickle=False)
                    step = scale//factor
                    raw[y//factor:y//factor+height*step:step, x//factor:x//factor+width*step:step].astype("<f8").tofile(params["output"])
                    return None
                except (OSError, ValueError):
                    continue
    with ExitStack() as stack:
        entry = get_entries([plane], stack)[0]
        native = entry.get('native_levels', {})
        if scale > 1 and native:
            factor = max((s for s in native if s <= scale), default=1)
            if factor > 1:
                level = native[factor]
                y, x, scale = y//factor, x//factor, scale//factor
                entry = dict(entry, read=lambda c,z,y,x,reader=entry['coarse_read']: reader(c,z,y,x,level))
        batch = max(1, 1024//scale)
        for row in range(0, height, batch):
            end_row = min(row + batch, height)
            first_y = y + row*scale
            last_y = y + (end_row-1)*scale + 1
            for col in range(0, width, batch):
                end_col = min(col + batch, width)
                first_x = x + col*scale
                last_x = x + (end_col-1)*scale + 1
                data = plane_data(field, plane, entry, params["layer"],
                                  slice(first_y,last_y), slice(first_x,last_x))
                out[row:end_row,col:end_col] = data[::scale,::scale]
    out.tofile(params["output"])
    return None


def pixel(params):
    field, planes = params["field"], params["planes"]
    x, y = params["x"], params["y"]
    with ExitStack() as stack:
        entries = get_entries(planes, stack)
        return [
            float(plane_data(field, plane, entry, params["layer"], slice(y,y+1),slice(x,x+1))[0,0])
            for plane, entry in zip(planes,entries,strict=True)
        ]


def tissue_mask(stack):
    projected = np.maximum.reduce(stack)
    low, high = np.quantile(projected, [.10, .99])
    if high <= low:
        return projected > 0
    # Smooth so the mask also includes spots just below the stain in tissue.
    smooth = ndimage.gaussian_filter(projected.astype(float), 2)
    return (smooth > low + .03*(high-low)) | (projected >= high)


def quality(params):
    records = []
    for field in params["fields"]:
        try:
            records.append(quality_field(field))
        except Exception as error:
            records.append(dict(field=field["id"], error=str(error)))
    return records


def section_focus(field, plane, entry):
    blocks = []
    for y,x in area_windows((field['height'],field['width']), 2048):
        width,height = x.stop-x.start,y.stop-y.start
        # Read distributed patches inside the block, without materializing
        # a full multi-channel view or interpreting tile boundaries as blur.
        scores = []
        for a in np.linspace(y.start,max(y.start,y.stop-96),3,dtype=int):
            for b in np.linspace(x.start,max(x.start,x.stop-96),3,dtype=int):
                signal = plane_data(field,plane,entry,{'kind':'finding'},
                    slice(a,min(a+96,y.stop)),slice(b,min(b+96,x.stop)))
                score = focus_score(signal)
                if score is not None:
                    scores.append(score)
        blocks.append(dict(x=x.start,y=y.start,width=width,height=height,
                           focus=float(np.median(scores)) if scores else None))
    good = [b['focus'] for b in blocks if b['focus'] is not None]
    if good:
        median = np.median(good)
        lower = float(median - 3*np.median(np.abs(np.asarray(good)-median)))
        for b in blocks:
            b['flagged'] = b['focus'] is not None and b['focus'] < lower
    return blocks


def quality_field(field):
    channels = []
    projected = []
    planes = field["planes"]
    with ExitStack() as stack:
        entries = get_entries(planes, stack)
        stitched = max(field['width'],field['height']) > 4000 and any(e.get('tiff_tiled') for e in entries)
        blocks = []
        nuclei = field["nuclei"]
        if stitched and nuclei is not None:
            blocks = section_focus(field,planes[nuclei],entries[nuclei])
        focus_stack = [sample_plane(entries[nuclei], planes[nuclei]["channel"], z)
                       for z in range(field["slices"])] if nuclei is not None else None
        for i, (plane, entry) in enumerate(zip(planes, entries, strict=True)):
            images = focus_stack if i == nuclei else [
                sample_plane(entry, plane["channel"], z) for z in range(field["slices"])
            ]
            projection = images[field["sharpest"]] if field["projection"] == "sharpest" else np.maximum.reduce(images)
            projected.append(projection)
            bg = ndimage.gaussian_filter(ndimage.percentile_filter(projection, 20, size=7), 2)
            h, w = bg.shape
            dy, dx = max(1,h//5), max(1,w//5)
            middle = float(np.median(bg[h//2-dy//2:h//2+max(1,dy//2),w//2-dx//2:w//2+max(1,dx//2)]))
            corners = (bg[:dy,:dx],bg[:dy,-dx:],bg[-dy:,:dx],bg[-dy:,-dx:])
            corner = min(float(np.median(c)) for c in corners)
            bit_depth = entry["channels"][plane["channel"]]["bit_depth"]
            ceiling = (1 << bit_depth)-1 if bit_depth is not None else None
            # Count saturated pixels at source resolution. The tissue mask
            # uses a smooth, low-threshold preview of the nuclei (or this channel).
            tissue = tissue_mask(focus_stack if focus_stack is not None else images)
            sat, num = 0, 0
            if ceiling is not None:
                height, width = field["height"], field["width"]
                stride_y, stride_x = (height + 223)//224, (width+223)//224
                for z in range(field["slices"]):
                    for y in range(0,height,1024):
                        for x in range(0,width,1024):
                            end_y,end_x = min(y+1024,height),min(x+1024,width)
                            mask = tissue[np.ix_(np.arange(y,end_y)//stride_y,np.arange(x,end_x)//stride_x)]
                            raw = window(entry, plane["channel"], z, slice(y,end_y),slice(x,end_x))
                            sat += np.count_nonzero(mask & (raw >= ceiling))
                            num += np.count_nonzero(mask)
            channels.append(dict(background=float(np.quantile(projection,.20)), corner=corner/middle if middle > 0 and not stitched else None,
                                 saturated=sat/num if num else None, dim=float(np.quantile(projection,.999))/ceiling if ceiling else None))
    score = focus_score(projected[field["nuclei"]]) if field["nuclei"] is not None and not stitched else None
    if len(field["auto_channels"]) >= 2:
        bright = []
        for c in field["auto_channels"]:
            values = projected[c]
            low, high = np.quantile(values, [.5,.995])
            bright.append(values >= low + .5*(high-low) if high > low else np.zeros(values.shape,bool))
        objects, count = ndimage.label(np.logical_or.reduce(bright))
        hit = np.logical_and.reduce(bright)
        labels = np.unique(objects[hit])
        count_hit = int(np.count_nonzero(labels))
        yx = ndimage.center_of_mass(hit, objects, labels[labels > 0][:12])
        points = [[min(field["width"]-1,round(x*(field["width"]//224+bool(field["width"]%224)))),
                   min(field["height"]-1,round(y*(field["height"]//224+bool(field["height"]%224))))] for y,x in yx]
    else:
        count, count_hit, points = 0, 0, []
    return dict(field=field["id"], channels=channels, focus=score, objects=count, hits=count_hit, points=points, stitched=stitched, blocks=blocks)


def probe():
    import io
    import czifile, liffile, nd2, oirfile, tifffile, imagecodecs, zarr
    from PIL import Image

    values = np.array([[0,1],[45,4095]],dtype=np.uint16)
    buffer = io.BytesIO()
    tifffile.imwrite(buffer, values, compression="deflate", metadata=None)
    buffer.seek(0)
    assert np.array_equal(tifffile.imread(buffer), values)
    return True


if __name__ == "__main__":
    params = json.load(sys.stdin)
    task = params.pop("task")
    actions = {
        "probe": lambda _: probe(), "inspect": lambda p: detect_with_reader(p["path"],p.get("display_stem"),dab=True) if p.get("dab") else detect(p["path"], p.get("display_stem")),
        "quality": quality, "tile": tile, "pixel": pixel, "display_request":display_request,
        "image_calibration": image_calibration, "calibration_tile": calibration_tile, "area_suggestions": area_suggestions,
        "measure_areas": measure_field, "vessel_hand_counts":vessel_hand_counts, "vessel_square_counts":vessel_square_counts, "area_tables": area_tables, "area_overlay": area_overlay,
        "tissue_preview":tissue_preview, "draft_area_tile":draft_area_tile,
        "qupath_import": qupath_import, "qupath_tables":combine_qupath_tables, "qupath_export": qupath_export, "qupath_changes": match_qupath_changes,
        "probe_cells": probe_cells, "probe_classical": probe_classical, "probe_cuda": probe_cuda,
        "find_cells": find_cells, "edit_cells": edit_cells, "remeasure_cells": remeasure_cells,
        "found_cells": found_cells,
        "sample_shares": lambda p: sample_shares(p["path"]),
        "outlines": outlines, "hand_score": hand_score, "thresholds": cell_thresholds,
        "check_cell_data": check_cell_data, "nucleus_agreement": nucleus_agreement,
        "report_fields": representative_fields,
        "write_cell_tables": write_cell_tables, "paper_panels": paper_panels,
    }
    try:
        from contextlib import redirect_stdout
        with redirect_stdout(sys.stderr):
            result = actions[task](params)
        print(json.dumps(result, allow_nan=False))
    except Exception as error:
        print(json.dumps({"error": str(error) or type(error).__name__}))
