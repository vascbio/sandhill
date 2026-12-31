"""Cell finding and measurement on native-resolution image windows."""

from contextlib import ExitStack
from pathlib import Path
import csv
import math


def probe_cells(params):
    import importlib.metadata
    import instanseg
    import torch
    if 'cellpose' in params['versions']:
        from cellpose import models
    return all(importlib.metadata.version(name) == version
               for name, version in params['versions'].items())


def otsu(values):
    values = np.asarray(values)
    if not len(values) or np.min(values) == np.max(values):
        return None, 0.
    counts, edges = np.histogram(values, bins=256)
    centres = (edges[:-1] + edges[1:]) / 2
    n = counts.cumsum()[:-1]
    left = (centres * counts).cumsum()[:-1]
    total = (centres * counts).sum()
    between = (total * n - left * len(values))**2 / np.maximum(1, n * (len(values) - n))
    i = int(between.argmax())
    variance = np.var(values)
    separation = between[i] / (len(values)**2 * variance) if variance else 0.
    return float(edges[i + 1]), float(separation)


def cell_windows(height, width, block):
    for y in range(0, height, block):
        for x in range(0, width, block):
            yield y, min(y+block, height), x, min(x+block, width)


def soft_nuclei(nucleus, spacing, diameter):
    smooth = ndimage.gaussian_filter(nucleus.astype(np.float32), np.maximum(.5, .65 / spacing))
    step = max(1, int(np.sqrt(smooth.size / 250000)))
    cut, _ = otsu(smooth[::step, ::step].ravel())
    if cut is None:
        return np.zeros(nucleus.shape, np.int32)
    foreground = ndimage.binary_fill_holes(smooth > cut)
    distances = ndimage.distance_transform_edt(foreground, sampling=spacing)
    size = 2 * np.maximum(1, (diameter / (3 * spacing)).astype(int)) + 1
    peaks = (distances == ndimage.maximum_filter(distances, size=size)) & foreground
    peaks &= distances >= min(1., diameter / 8)
    markers, _ = ndimage.label(peaks)
    if not np.any(markers):
        return markers
    topography = np.round(255 * (1 - distances / distances.max())).astype(np.uint8)
    markers[~foreground] = -1
    watershed = ndimage.watershed_ift(topography, markers)
    return np.where(foreground & (watershed > 0), watershed, 0).astype(np.int32)


def estimate_diameter(arrays, spacing):
    nucleus = arrays[0]
    smooth = ndimage.gaussian_filter(nucleus.astype(np.float32), np.maximum(.5, .65 / spacing))
    cut, _ = otsu(smooth.ravel())
    if cut is None:
        return 10.
    labels, count = ndimage.label(smooth > cut)
    areas = np.bincount(labels.ravel(), minlength=count+1)[1:] * np.prod(spacing)
    plausible = areas[(areas >= 10) & (areas <= 500)]
    return float(2 * np.sqrt(np.median(plausible) / np.pi)) if len(plausible) else 10.


def probe_cuda(_params):
    import torch
    return torch.version.cuda is not None and torch.version.cuda.startswith('12.9')


def make_finder(params):
    method, device = params['settings']['finder'], params['device']
    if method == 'classical':
        return None, import_version('scipy')
    import torch
    torch.set_num_threads(1)
    if device == 'mps':
        import platform
        release = platform.mac_ver()[0]
        if release and int(release.split('.')[0]) < 14:
            raise ValueError("Apple GPU cell finding needs macOS 14 or newer.")
    if device == 'mps' and not torch.backends.mps.is_available():
        raise ValueError("Apple GPU acceleration is unavailable. Run again with Processor selected.")
    if device == 'cuda':
        cards = [i for i in range(torch.cuda.device_count()) if torch.cuda.get_device_capability(i) >= (8,0)]
        if not cards:
            raise ValueError('CUDA could not open a supported NVIDIA card. Run again on the processor.')
        torch.cuda.set_device(cards[0])
    model = Path(params['model'])
    if not model.is_file():
        raise ValueError("The local model is missing. Use Check and Repair.")
    if method == 'instanseg':
        from instanseg import InstanSeg
        finder = InstanSeg(torch.jit.load(str(model), map_location='cpu').eval(), device=device,
                          image_reader='skimage.io', verbosity=0)
    else:
        os.environ['CELLPOSE_LOCAL_MODELS_PATH'] = str(model.parent)
        from cellpose import models
        def local_only(*args, **kwargs):
            raise ValueError("The local Cellpose model is missing. Use Check and Repair.")
        models.cache_model_path = local_only
        finder = models.CellposeModel(pretrained_model=str(model), device=torch.device(device),
                                      use_bfloat16=False)
    return finder, import_version('torch')


def import_version(name):
    from importlib.metadata import version
    return version(name)


def probe_classical(_params):
    import shapely
    import skimage.segmentation
    return shapely.__version__ == '2.2.0' and skimage.__version__ == '0.26.0'


def predict(finder, params, arrays, spacing, diameter):
    method = params['settings']['finder']
    if finder is None:
        return soft_nuclei(arrays[0], spacing, diameter), None
    whole = len(arrays) > 1
    image = np.stack(arrays, axis=-1).astype(np.float32)
    if method == 'instanseg':
        micron = float(np.sqrt(np.prod(spacing)))
        original_shape = image.shape[:2]
        factors = spacing / micron
        if not np.allclose(factors, 1):
            image = ndimage.zoom(image, (*factors, 1), order=1)
        shape = image.shape[:2]
        image = np.pad(image, [(0, max(0, 32-n)) for n in shape] + [(0, 0)], mode='edge')
        labels, _ = finder.eval_small_image(image, pixel_size=micron,
                                            target="all_outputs" if whole else 'nuclei')
        labels = labels.cpu().numpy()[0, :, :shape[0], :shape[1]].astype(np.int32)
        if shape != original_shape:
            y = np.minimum(shape[0]-1, (np.arange(original_shape[0]) * factors[0]).round().astype(int))
            x = np.minimum(shape[1]-1, (np.arange(original_shape[1]) * factors[1]).round().astype(int))
            labels = labels[:, y[:, None], x]
        return labels[0], labels[1] if whole else None
    nuclei = finder.eval(image[..., :1], channel_axis=-1)[0]
    cells = finder.eval(image, channel_axis=-1)[0] if whole else None
    return nuclei, cells


def matched_labels(nuclei, cells, spacing, settings):
    nuclei = nuclei.astype(np.int32, copy=False)
    ids, counts = np.unique(nuclei, return_counts=True)
    remove = ids[(ids > 0) & (counts * np.prod(spacing) < settings['min_nucleus_um2'])]
    nuclei[np.isin(nuclei, remove)] = 0
    if not np.any(nuclei):
        return nuclei, np.zeros(nuclei.shape, np.int32)
    distance, nearest = ndimage.distance_transform_edt(nuclei == 0, sampling=spacing, return_indices=True)
    grown = np.where(distance <= settings['growth_um'], nuclei[tuple(nearest)], 0)
    if cells is None:
        return nuclei, grown
    # Assign a whole-cell mask to the nucleus with most pixels inside it.
    # For an unmatched nucleus use its grown mask in the remaining space.
    pairs, votes = np.unique(np.stack((cells[nuclei > 0], nuclei[nuclei > 0]), axis=1),
                             axis=0, return_counts=True)
    mapping = np.zeros(int(cells.max()) + 1, np.int32)
    matched = set()
    for i in np.argsort(-votes, kind='stable'):
        cell, nucleus = map(int, pairs[i])
        if cell and not mapping[cell] and nucleus not in matched:
            mapping[cell] = nucleus
            matched.add(nucleus)
    result = mapping[cells]
    use_growth = (result == 0) & ~np.isin(grown, list(matched))
    result[use_growth] = grown[use_growth]
    result[nuclei > 0] = nuclei[nuclei > 0]
    return nuclei, result


def image_plane(field, entries, channel, layer, y, x):
    y0, y2, dy = y.indices(field['height'])
    x0, x2, dx = x.indices(field['width'])
    if dx == 1 and dy == 1:
        return corrected_window(field, entries, [channel], slice(y0, y2), slice(x0, x2), layer)[channel]
    out = np.empty((len(range(y0, y2, dy)), len(range(x0, x2, dx))))
    bh, bw = max(dy, 512//dy*dy), max(dx, 512//dx*dx)
    for top in range(y0, y2, bh):
        for left in range(x0, x2, bw):
            data = corrected_window(field, entries, [channel], slice(top, min(y2, top+bh)),
                                    slice(left, min(x2, left+bw)), layer)[channel]
            sampled = data[::dy, ::dx]
            row, col = (top-y0)//dy, (left-x0)//dx
            out[row:row+sampled.shape[0], col:col+sampled.shape[1]] = sampled
    return out


def label_file(path, image):
    import tifffile
    block = 256
    def tiles():
        for y, y2, x, x2 in cell_windows(*image.shape, block):
            tile = np.zeros((block, block), np.int32)
            tile[:y2-y, :x2-x] = image[y:y2, x:x2]
            yield tile
    tifffile.imwrite(path, tiles(), shape=image.shape, dtype=np.int32, tile=(block, block),
                     compression='deflate', bigtiff=image.size > 500_000_000, metadata=None)


def cell_labels(path, stack, manual=False):
    import tifffile
    import zarr
    source = stack.enter_context(tifffile.TiffFile(path))
    if manual:
        # Editing needs the whole label plane. Decode once instead of issuing
        # one Zarr range request per scanline of a microscope photograph.
        return source.asarray(out='memmap' if source.pages[0].size > 4096**2 else None)
    store = source.series[0].aszarr()
    stack.callback(store.close)
    return zarr.open(store, mode='r')


def start_masks(folder, shape, stack):
    paths = [folder / 'nuclei-work.npy', folder / 'cells-work.npy']
    for path in paths:
        stack.callback(path.unlink, missing_ok=True)
    return [np.lib.format.open_memmap(path, mode='w+', dtype=np.int32, shape=shape) for path in paths]


def find_cells(params):
    field, settings = params['field'], params['settings']
    spacing = np.asarray(field['spacing'][::-1])
    folder = Path(params['output'])
    shape = field['height'], field['width']
    finding = {'kind': 'finding'}
    if field.get('dab'):
        with ExitStack() as stack:
            masks = start_masks(folder, shape, stack)
            result = publish_cells(folder, field, {}, masks, spacing, settings, params['regions'])
        return dict(result, diameter_um=None, runtime_version='Manual nuclear grades')
    channels = [field['nuclei'], *field['edges']]
    with ExitStack() as stack:
        entries = get_entries(field['planes'], stack)
        finder, version = make_finder(params)
        untouched = dict(field, correction=None)
        def window_data(y, x):
            return [image_plane(untouched, entries, i, finding, y, x) for i in channels]
        diameter = settings.get('nucleus_diameter_um')
        if diameter is None:
            height, width = shape
            y = min(768, height)
            x = min(768, width)
            diameter = estimate_diameter(window_data(slice((height-y)//2, (height+y)//2),
                                                      slice((width-x)//2, (width+x)//2)), spacing)
        masks = start_masks(folder, shape, stack)
        start = 1
        halo = min(768, max(48, int(math.ceil((diameter * 2 + settings['growth_um']) / min(spacing)))))
        block = min(1024, max(256, round(512 * .5 / min(spacing))))
        for y, y2, x, x2 in cell_windows(*shape, block):
            top, left = max(0, y-halo), max(0, x-halo)
            bottom, right = min(shape[0], y2+halo), min(shape[1], x2+halo)
            region = slice(top, bottom), slice(left, right)
            nuclei, cells = predict(finder, params, window_data(*region), spacing, diameter)
            nuclei, cells = matched_labels(nuclei, cells, spacing, settings)
            ids = np.unique(nuclei)
            ids = ids[ids > 0]
            if not len(ids):
                continue
            centres = ndimage.center_of_mass(nuclei > 0, nuclei, ids)
            keep = [i for i, (cy, cx) in zip(ids, centres) if y <= cy+top < y2 and x <= cx+left < x2]
            translate = np.zeros(int(nuclei.max())+1, np.int32)
            translate[keep] = np.arange(start, start+len(keep))
            start += len(keep)
            for image, labels in zip(masks, (nuclei, cells)):
                target = image[region]
                mapped = translate[labels]
                write = (mapped > 0) & (target == 0)
                target[write] = mapped[write]
        # The nucleus and its whole-cell mask must have the same identifier.
        for y, y2, x, x2 in cell_windows(*shape, 256):
            ns = masks[0][y:y2, x:x2]
            cs = masks[1][y:y2, x:x2]
            cs[ns > 0] = ns[ns > 0]
        result = publish_cells(folder, field, entries, masks, spacing, settings, params['regions'])
    return dict(result, diameter_um=diameter, runtime_version=version)


def background(field, entries, cells, settings, removed):
    sy = max(1, math.ceil(field['height']/512))
    sx = max(1, math.ceil(field['width']/512))
    sample = slice(None, None, sy), slice(None, None, sx)
    labels = cells[sample]
    outside = (labels == 0) | np.isin(labels, list(removed))
    tissue = tissue_mask([image_plane(field, entries, field['nuclei'],
                                      {'kind': 'finding'}, *sample)])
    values = {}
    for channel in field['measurements']:
        source = channel['source']
        if source is None:
            continue
        pixels = image_plane(field, entries, source, {'kind': 'brightness'}, *sample)
        finite = np.isfinite(pixels)
        if settings['preparation'] == 'culture':
            population = pixels[outside & finite]
        else:
            population = pixels[tissue & finite]
            if population.size:
                population = population[population <= np.quantile(population, .1)]
        if not population.size:
            population = pixels[finite]
        values[channel['channel']] = float(np.median(population)) if population.size else 0.
    return values


def publish_cells(folder, field, entries, masks, spacing, settings, regions, removed=(), grades=None):
    nuclei, cells = masks
    values = ({m['channel']:0 for m in field['measurements']} if field.get('dab') else
              background(field, entries, cells, settings, removed) if not field['display_only'] else {})
    ball = settings['background']
    rolling = ball['kind'] == 'rolling_ball'
    if rolling:
        radius = ball['radius_um']
        hy, hx = (radius / spacing).astype(int)
        if (1+2*hy)*(1+2*hx) > 260000:
            raise ValueError("Use a smaller rolling-ball radius for this pixel size.")
        y, x = np.ogrid[-hy:hy+1, -hx:hx+1]
        inside = (y*spacing[0]/radius)**2 + (x*spacing[1]/radius)**2
        footprint = inside <= 1.
        structure = (np.sqrt(np.maximum(0, 1-inside))-1) * radius/np.sqrt(np.prod(spacing))
    cuts = {}
    if not field['display_only']:
        y = slice(None, None, max(1, math.ceil(field['height']/224)))
        x = slice(None, None, max(1, math.ceil(field['width']/224)))
        for marker in field['measurements']:
            if marker['auto'] and marker['source'] is not None:
                sample = image_plane(field, entries, marker['source'], {'kind':'finding'}, y, x)
                low, high = np.quantile(sample, [.5, .995])
                if high > low:
                    cuts[marker['channel']] = (low+high)/2
    # Keep the outline labels independent of the decision to leave an object out.
    slices = ndimage.find_objects(cells)
    nucleus_slices = ndimage.find_objects(nuclei, max_label=len(slices))
    count = excluded = ungraded = 0
    regions = [polygon_mask(polygon, cells.shape) for polygon in regions]
    marks = field['measurements']
    mnames = [k for m in marks for k in (f"mean_{m['channel']}", f"median_{m['channel']}")]
    with (folder / 'cells.csv').open('w', newline='') as stream:
        areas = ['nucleus_area_px2', 'area_px2'] if field.get('pixels') else ['nucleus_area_um2','area_um2']
        writer = csv.DictWriter(stream, ['cell', 'x', 'y', *areas, 'roundness',
                                         'edge', 'excluded', 'autofluorescent', 'display_only', *(['manual_grade'] if field.get('dab') else []), *mnames])
        writer.writeheader()
        # A tile read is reused by neighbouring cells. Read the planes in
        # windows, so even a large field needn't load all its channels.
        from functools import lru_cache
        def correct(channel, y, y2, x, x2):
            if not rolling:
                return image_plane(field, entries, channel, {'kind':'brightness'},
                                   slice(y,y2), slice(x,x2))
            top, left = max(0, y-hy), max(0, x-hx)
            raw = image_plane(field, entries, channel, {'kind':'brightness'},
                              slice(top, y2+hy), slice(left, x2+hx)).astype(float)
            local = ndimage.grey_erosion(raw, footprint=footprint, structure=structure, mode='nearest')
            return (raw-local)[y-top:y2-top, x-left:x2-left]
        @lru_cache(maxsize=12)
        def pixels(channel, y, x):
            return correct(channel, y, min(y+256, field['height']), x, min(x+256, field['width']))
        def region_pixels(channel, roi):
            (y, y2), (x, x2) = [(item.start, item.stop) for item in roi]
            if y//256 == (y2-1)//256 and x//256 == (x2-1)//256:
                py, px = (y//256)*256, (x//256)*256
                return pixels(channel, py, px)[y-py:y2-py, x-px:x2-px]
            return correct(channel, y, y2, x, x2)
        for i, (roi, nr) in enumerate(zip(slices, nucleus_slices), 1):
            if roi is None:
                continue
            cell = cells[roi] == i
            nucleus = None if nr is None else nuclei[nr] == i
            ys, xs = np.nonzero(nucleus if nucleus is not None else cell)
            centre = nr if nr is not None else roi
            y, x = float(ys.mean()+centre[0].start), float(xs.mean()+centre[1].start)
            area = float(cell.sum()*np.prod(spacing))
            # Pixel-edge perimeter with separate calibration along each axis.
            perimeter = (np.count_nonzero(np.diff(np.pad(cell, 1), axis=0))*spacing[1] +
                         np.count_nonzero(np.diff(np.pad(cell, 1), axis=1))*spacing[0])
            edge = any(s.start == 0 or s.stop == full for s, full in zip(roi, cells.shape))
            row = dict(cell=i, x=x, y=y, nucleus_area_um2=None if nucleus is None else
                       float(nucleus.sum()*np.prod(spacing)), area_um2=area,
                       roundness=min(1., 4*np.pi*area/perimeter**2), edge=int(edge),
                       display_only=int(field['display_only']))
            if field.get('pixels'):
                row['area_px2'] = row.pop('area_um2')
                row['nucleus_area_px2'] = row.pop('nucleus_area_um2')
            auto_high = []
            if field.get('dab'):
                row['manual_grade'] = (grades or {}).get(i, '')
            for mark in ([] if field.get('dab') else marks):
                channel, source = mark['channel'], mark['source']
                if source is None or field['display_only']:
                    continue
                use_nucleus = mark['compartment'] == 'nucleus'
                compartment, bounds = (nucleus, nr) if use_nucleus else (cell, roi)
                if compartment is None:
                    continue
                raw = region_pixels(source, bounds)[compartment]
                raw = raw[np.isfinite(raw)]
                if raw.size:
                    corrected = raw if rolling else raw - values[channel]
                    row[f'mean_{channel}'] = float(np.mean(corrected))
                    row[f'median_{channel}'] = float(np.median(corrected))
                if mark['auto']:
                    finding = image_plane(field, entries, source, {'kind':'finding'}, *roi)
                    auto_high.append(channel in cuts and float(np.mean(finding[cell])) >= cuts[channel])
            in_region = any(
                rim[0].start <= y < rim[0].stop and rim[1].start <= x < rim[1].stop
                and mask[int(y)-rim[0].start, int(x)-rim[1].start] for rim, mask in regions)
            candidate = len(auto_high) >= 2 and all(auto_high)
            row['autofluorescent'] = int(candidate)
            row['excluded'] = 'removed' if i in removed else 'region' if in_region else ''
            if not row['excluded'] and row.get('manual_grade') == '':
                ungraded += 1
            writer.writerow(row)
            count += 1
            excluded += int(candidate and not row['excluded'])
    label_file(folder / 'nuclei.tif', nuclei)
    label_file(folder / 'cells.tif', cells)
    return dict(cells=count, ungraded=ungraded, autofluorescence=excluded, background={} if rolling else values)


def polygon_mask(points, shape):
    from PIL import Image, ImageDraw
    pts = [(min(shape[1]-1, round(x)), min(shape[0]-1, round(y))) for x, y in points]
    x, y = (min(p[i] for p in pts) for i in (0, 1))
    x2, y2 = (min(shape[1-i], max(p[i] for p in pts)+1) for i in (0, 1))
    mask = Image.new('1', (x2-x, y2-y))
    ImageDraw.Draw(mask).polygon([(a-x, b-y) for a, b in pts], fill=1)
    return (slice(y, y2), slice(x, x2)), np.asarray(mask)


def cell_rows(path, auto=False):
    with open(path, newline='') as stream:
        for row in csv.DictReader(stream):
            if auto and not row['excluded'] and row.get('autofluorescent') == '1':
                row['excluded'] = 'autofluorescence'
            yield row


def edit_cells(params):
    source, folder = Path(params['source']), Path(params['output'])
    field = params['field']
    shape = field['height'], field['width']
    spacing = np.asarray(field['spacing'][::-1])
    removed, effects, grades = set(), [], {}
    stored = read_qupath_cells(source)
    with ExitStack() as stack:
        masks = start_masks(folder, shape, stack)
        if (source/'cells.tif').is_file():
            for mask, filename in zip(masks, ('nuclei.tif', 'cells.tif')):
                original = cell_labels(source / filename, stack, field.get('dab'))
                for y, y2, x, x2 in cell_windows(*shape, 256):
                    mask[y:y2, x:x2] = original[y:y2, x:x2]
        nuclei, cells = masks
        bounds = {i: region for i, region in enumerate(ndimage.find_objects(cells), 1)
                  if region is not None}
        next_id = max(max(bounds, default=0), params['last_fix_id']) + 1
        for edit in params['corrections']:
            kind = edit['kind']
            targets = edit.get('cells', [edit['cell']] if 'cell' in edit else [])
            if any(cell not in bounds or cell in removed for cell in targets):
                raise ValueError("A selected cell is unavailable or was already removed.")
            if field.get('dab') and kind == 'grade':
                cell = grade_nucleus(edit, masks, bounds, removed, grades, next_id)
                next_id = max(next_id, cell+1)
                effects.append([cell])
            elif kind == 'remove':
                removed.add(edit['cell'])
                effects.append([])
            elif kind in ('qupath', 'qupath_group'):
                group = edit['changes'] if kind == 'qupath_group' else [edit]
                if kind == 'qupath_group':
                    for cell in targets:
                        for mask in masks:
                            view = mask[bounds[cell]]
                            view[view == cell] = 0
                saved = iter(edit.get('result_cells', []))
                written = []
                for change in group:
                    known = change.get('cell')
                    if change['change'] == 'remove':
                        removed.add(known)
                        continue
                    saved_id = next(saved, None)
                    cell = known or saved_id or next_id
                    if not known and cell in bounds:
                        raise ValueError('This QuPath cell ID is already in use.')
                    if change['change'] != 'measurements':
                        feature = change['feature']
                        if field.get('dab'):
                            nucleus = feature.get('nucleusGeometry')
                            if not nucleus or nucleus['type'] != 'Polygon':
                                raise ValueError("Export individual nuclear outlines from QuPath. A cell boundary cannot substitute for a nucleus.")
                            feature = dict(feature, geometry=nucleus)
                            grades.pop(cell, None)
                        bounds[cell] = apply_qupath_geometry(masks, bounds, feature, cell, removed)
                    stored[str(cell)] = dict(feature=change['feature'], values=change['values'])
                    written.append(cell)
                    next_id = max(next_id, cell+1)
                effects.append(written)
            elif kind == 'merge':
                first, second = edit['cells']
                first_box, second_box = bounds[first], bounds.pop(second)
                for image in masks:
                    view = image[second_box]
                    view[view == second] = first
                bounds[first] = tuple(slice(min(a.start, b.start), max(a.stop, b.stop))
                                      for a, b in zip(first_box, second_box))
                effects.append([first])
            else:
                saved_ids = edit.get('result_cells')
                new_id = saved_ids[-1] if saved_ids else next_id
                if new_id in bounds or not 0 < new_id < 1 << 28:
                    raise ValueError("This field has reached its cell identifier limit.")
                if kind == 'split':
                    cell = edit['cell']
                    roi = bounds[cell]
                    split_cell(masks, roi, cell, new_id, edit['line'])
                    effects.append([cell, new_id])
                elif kind == 'draw':
                    if field.get('dab'):
                        edit = dict(edit, nucleus=edit['outline'])
                    roi = draw_cell(nuclei, cells, edit, new_id)
                    effects.append([new_id])
                else:
                    raise ValueError("Unknown cell fix.")
                bounds[new_id] = roi
                next_id = max(next_id, new_id + 1)
        entries = get_entries(field['planes'], stack)
        measured = publish_cells(folder, field, entries, masks, spacing, params['settings'],
                                 params['regions'], removed, grades)
        if stored:
            (folder/'qupath_cells.json').write_text(json.dumps(stored))
        return dict(measured, fix_results=effects)


def remeasure_cells(params):
    field, settings = params['field'], params['settings']
    folder, source = Path(params['output']), Path(params['source'])
    shape = field['height'], field['width']
    spacing = np.asarray(field['spacing'][::-1])
    removed = {int(row['cell']) for row in cell_rows(source/'cells.csv') if row['excluded'] == 'removed'}
    with ExitStack() as stack:
        masks = start_masks(folder, shape, stack)
        for mask, name in zip(masks, ('nuclei.tif','cells.tif'), strict=True):
            labels = cell_labels(source/name, stack)
            for window in area_windows(shape):
                mask[window] = labels[window]
        entries = get_entries(field['planes'], stack)
        result = publish_cells(folder, field, entries, masks, spacing, settings, params['regions'], removed)
        if (source/'qupath_cells.json').is_file():
            shutil.copyfile(source/'qupath_cells.json', folder/'qupath_cells.json')
        return result


def cell_in_region(row, region, regions):
    # Cell table centroids index pixel centers. Use the same scan conversion
    # as the region's pixel measures.
    x, y = int(float(row['x'])), int(float(row['y']))
    window = slice(y,y+1), slice(x,x+1)
    return included_pixels(region, regions, window)[0,0]


def split_cell(masks, roi, cell, new_id, line):
    (x0, y0), (x1, y1) = line
    dx, dy = x1-x0, y1-y0
    y, x = np.ogrid[roi[0].start:roi[0].stop, roi[1].start:roi[1].stop]
    cross = dx*(y-y0) - dy*(x-x0)
    next_side = cross > 0
    owned = masks[1][roi] == cell
    along = (dx*(x-x0) + dy*(y-y0)) / (dx*dx+dy*dy)
    cut = along[owned & (np.abs(cross) <= max(abs(dx), abs(dy))/2)]
    if (not cut.size or cut.min() < 0 or cut.max() > 1 or
            not np.any(owned & next_side) or not np.any(owned & ~next_side)):
        raise ValueError("Draw the split line all the way across the selected cell.")
    for image in masks:
        view = image[roi]
        view[(view == cell) & next_side] = new_id


def draw_cell(nuclei, cells, edit, cell):
    from shapely.geometry import Polygon
    outline = Polygon(edit['outline'])
    if not outline.is_valid or outline.area <= 0:
        raise ValueError("Draw one closed cell outline without crossings.")
    roi, region = polygon_mask(edit['outline'], cells.shape)
    current = cells[roi]
    if np.any(current[region]):
        raise ValueError("The drawn outline overlaps an existing cell.")
    current[region] = cell
    if edit.get('nucleus') is not None:
        nucleus = Polygon(edit['nucleus'])
        if not nucleus.is_valid or nucleus.area <= 0 or not outline.covers(nucleus):
            raise ValueError("Draw the nucleus wholly inside the cell outline.")
        bounds, mask = polygon_mask(edit['nucleus'], cells.shape)
        if np.any(cells[bounds][mask] != cell):
            raise ValueError("Draw the nucleus wholly inside the cell outline.")
        nuclei[bounds][mask] = cell
    return roi


def outlines(params):
    path = Path(params['source'])
    scale = params['scale']
    start_x, start_y = params['x'], params['y']
    width, height = params['width'], params['height']
    flags = {}
    thresholds = [line for line in (params.get('threshold'), params.get('second_threshold')) if line]
    marks = {int(row['cell']): row for row in cell_rows(path / 'cells.csv', params['auto'])}
    for i, row in marks.items():
        flag = 4 if row['excluded'] else 1
        if flag == 1 and params.get('dab'):
            flag = {'0':1,'1':2,'2':3,'3':5}.get(row.get('manual_grade'),6)
        elif flag == 1 and thresholds:
            readings = [row.get('mean_'+str(line['channel']), '') for line in thresholds]
            positive = [bool(value and (float(value) >= line['value'] if params.get('dab') else float(value) > line['value'])) for value, line in zip(readings, thresholds)]
            if len(thresholds) == 1:
                flag = 2 if positive[0] else (1 if readings[0] else 0)
            else:
                flag = 5 if all(positive) else 2 if positive[0] else 3 if positive[1] else (1 if any(readings) else 0)
        flags[i] = flag
    lut = np.zeros(max(flags, default=0)+1, dtype=np.uint32)
    for i, flag in flags.items():
        lut[i] = flag
    # Each pixel is id << 4 | flags. Interior and outline pixels both
    # have IDs for hit testing. Bit 0x8 denotes an outline.
    with ExitStack() as stack:
        data = cell_labels(path / ('nuclei.tif' if params.get('nucleus') else 'cells.tif'), stack, params.get('dab'))
        left, top = start_x-scale, start_y-scale
        right = start_x + width*scale
        bottom = start_y + height*scale
        view = np.zeros((height+2, width+2), np.uint32)
        for row, y in enumerate(range(top, bottom+1, scale)):
            if 0 <= y < data.shape[0]:
                x = max(0, left)
                length = math.ceil((min(data.shape[1], right+1)-x)/scale)
                if length > 0:
                    first = int(left < 0)
                    view[row, first:first+length] = data[y, x:x+length*scale:scale]
        labels = view[1:-1, 1:-1]
        edge = ((labels != view[:-2, 1:-1]) | (labels != view[2:, 1:-1]) |
                (labels != view[1:-1, :-2]) | (labels != view[1:-1, 2:])) & (labels > 0)
        encoded = (labels << 4) | lut[labels] | (edge.astype(np.uint32) << 3)
        encoded.astype('<u4').tofile(params['output'])
    return None


def hand_score(params):
    totals = dict(hand_marked=0, found=0, matched=0, missed=0, extra=0, merged=0)
    details = []
    for item in params['counts']:
        patch, points = item['patch'], item['marks']
        y, x = patch['y'], patch['x']
        y2, x2 = y + patch['height'], x + patch['width']
        source = Path(item['source'])
        with ExitStack() as stack:
            nuclei = cell_labels(source / 'nuclei.tif', stack)
            hits = [int(nuclei[int(py), int(px)]) for px, py in points]
        kept = {int(row['cell']) for row in cell_rows(source/'cells.csv', params['auto']) if not row['excluded']
                and x <= float(row['x']) < x2 and y <= float(row['y']) < y2 and (row.get('nucleus_area_um2') or row.get('nucleus_area_px2'))}
        matched = len(kept.intersection(hits))
        counts = dict(hand_marked=len(points), found=len(kept), matched=matched,
                      missed=len(points)-matched, extra=len(kept)-matched,
                      merged=sum(i in kept for i in hits)-matched)
        details.append(dict(patch=patch, **counts))
        for key, value in counts.items():
            totals[key] += value
    return dict(**totals, patches=details,
                recall=totals['matched']/totals['hand_marked'] if totals['hand_marked'] else None,
                precision=totals['matched']/totals['found'] if totals['found'] else None)


def accepted_rows(fields):
    for field in fields:
        for row in cell_rows(Path(field['folder'])/'cells.csv', field['auto']):
            if (not row['excluded'] and not int(row['display_only'])
                    and not any(cell_in_region(row, region, []) for region in field.get('exclusions', []))):
                yield field, row


def log_intensity(values):
    values = np.asarray(values)
    return np.sign(values) * np.log1p(np.abs(values))


def cell_thresholds(params):
    answers = []
    pixels = list(accepted_rows(params['fields']))
    for marker in params['markers']:
        c = marker['channel']
        col = f'mean_{c}'
        pairs = [(field, row) for field, row in pixels if row.get(col)]
        sample = [(f, r) for f, r in pairs if f['role'] == 'sample']
        controls = [float(r[col]) for f, r in pairs if f['role'] in ('no_primary', 'isotype')]
        control_fields = defaultdict(int)
        for f, _ in pairs:
            if f['role'] in ('no_primary', 'isotype'):
                control_fields[f['field']] += 1
        values = np.array([float(row[col]) for _, row in sample])
        weak = False
        if controls:
            cutoff = float(np.quantile(controls, .99))
            method = 'control'
            weak = len(controls) < 200
        elif values.size:
            log_cut, separation = otsu(log_intensity(values))
            cutoff = float(np.sign(log_cut)*np.expm1(abs(log_cut))) if log_cut is not None else float(values[0])
            above = np.mean(values > cutoff)
            method = 'otsu'
            weak = separation < .65 or min(above, 1-above) < .05
        else:
            cutoff, method, weak = None, 'manual', True
        selected = next((t['value'] for t in params['thresholds'] if t['channel'] == c), cutoff)
        def histogram(items):
            transformed = log_intensity(items)
            if not len(transformed):
                return dict(edges=[], counts=[], positive=0, cells=0)
            counts, edges = np.histogram(transformed, bins=48)
            return dict(edges=edges.tolist(), counts=counts.tolist(),
                        positive=int(np.count_nonzero(np.asarray(items) > selected)), cells=len(transformed))
        groups = {}
        if not params['groups_hidden']:
            grouped = defaultdict(list)
            for field, row in sample:
                if field['group'] is not None:
                    grouped[field['group']].append(float(row[col]))
            groups = {name: histogram(items) for name, items in sorted(grouped.items())}
        examples = []
        if selected is not None:
            for above in (False, True):
                seen = set()
                candidates = [(f, r) for f, r in sample if (float(r[col]) > selected) == above]
                candidates.sort(key=lambda pair: (abs(float(pair[1][col])-selected),
                                                   pair[0]['field'], int(pair[1]['cell'])))
                for field, row in candidates:
                    if field['blind'] in seen:
                        continue
                    seen.add(field['blind'])
                    examples.append(dict(field=field['field'], sample=field['blind'] if params['groups_hidden']
                                         else field['sample'], cell=int(row['cell']), x=float(row['x']), y=float(row['y']),
                                         above=above, value=float(row[col])))
                    if len(seen) == 3:
                        break
        answers.append(dict(channel=c, label=marker['marker'], suggestion=cutoff, method=method,
                            weak=bool(weak), control_cells=len(controls), histogram=histogram(values),
                            control_fields=control_fields, groups=groups, examples=examples,
                            control_level=cutoff if controls else None,
                            control_histogram=histogram(controls)))
    return answers


def cell_columns(channels, fields):
    pixels = any(f.get('pixels') for f in fields)
    return ['field', 'sample', 'role', 'cell', 'x', 'y', 'nucleus_area_um2', 'area_um2',
            *(['nucleus_area_px2','area_px2'] if pixels else []),
            'roundness', 'edge', 'excluded', 'autofluorescent', 'display_only',
            *(f'{metric}_{c}' for c in channels for metric in ('mean', 'median'))]


def found_cells(params):
    summaries = []
    with (Path(params['output'])/'cells.csv').open('w', newline='') as stream:
        writer = csv.DictWriter(stream, cell_columns(params['channels'],params['fields']), extrasaction='ignore')
        writer.writeheader()
        for f in params['fields']:
            sizes = []
            for row in cell_rows(Path(f['folder'])/'cells.csv', f['auto']):
                writer.writerow(dict(row, field=f['field'], sample=f['sample'], role=f['role']))
                if not row['excluded'] and row['edge'] == '0' and row.get('nucleus_area_um2'):
                    sizes.append(float(row['nucleus_area_um2']))
            upper = max(1., params['min_nucleus_um2'] * 1.1, max(sizes, default=0.))
            counts, edges = np.histogram(sizes, bins=56, range=(0., upper))
            summaries.append(dict(field=f['field'], edges_um2=edges.tolist(), counts=counts.tolist()))
    return summaries


def sample_shares(path):
    samples = defaultdict(lambda: defaultdict(lambda: [0, 0]))
    with open(path, newline='') as stream:
        for row in csv.DictReader(stream):
            if row.get('region'):
                continue
            measure = row['measure']
            if measure.startswith('positive_') or measure == 'double_positive':
                totals = samples[row['sample']][measure]
                totals[0] += int(row['numerator'])
                totals[1] += int(row['denominator'])
    return [dict(sample=sample, measure=measure, numerator=n, denominator=d, share=n/d if d else None)
            for sample, totals in sorted(samples.items()) for measure, (n, d) in totals.items()]


def numeric_qupath_agreement(pairs):
    result = {}
    for name, values in pairs.items():
        original, measured = np.asarray(values).T
        enough = len(values) >= 2 and np.ptp(original) > 0 and np.ptp(measured) > 0
        result[name] = dict(compared=len(values),
                            correlation=float(np.corrcoef(original, measured)[0,1]) if enough else None)
    return result


def record_qupath_numeric(row, prior, pairs, markers):
    equivalents = {'cell: area µm^2':'area_um2', 'nucleus: area µm^2':'nucleus_area_um2'}
    for channel, marker in markers.items():
        equivalents[f'cell: {marker.casefold()} mean'] = f'mean_{channel}'
        equivalents[f'nucleus: {marker.casefold()} mean'] = f'mean_{channel}'
    for name, value in prior.items():
        key = equivalents.get(name.casefold().replace('μ','µ'))
        if key and row.get(key):
            try:
                a,b = float(value),float(row[key])
            except ValueError:
                continue
            if np.isfinite(a) and np.isfinite(b):
                pairs[name].append((a,b))


def dab_grade(value, limit, bands):
    return sum(value >= line for line in [limit, *bands])


def dab_summary(counts):
    n = sum(counts)
    points = sum(i*k for i,k in enumerate(counts))
    return dict(counts=counts, total=n, percent=100*(n-counts[0])/n if n else None,
                h_score=100*points/n if n else None)


def write_cell_tables(params):
    bands = params.get('dab_bands')
    donors = defaultdict(lambda:[0]*4)
    scores = []
    folder = Path(params['output'])
    extrema = []
    cutoffs = {item['channel']:item['value'] for item in params['thresholds']}
    channels = sorted(cutoffs)
    double = params.get('double_positive')
    quadrants = [0, 0, 0, 0]
    scatter = []
    considered = 0
    rng = np.random.default_rng(496)
    imported = {f['field']: read_qupath_cells(Path(f['folder'])) for f in params['fields']}
    extra_columns = sorted({name for cells in imported.values() for cell in cells.values() for name in cell['values']})
    agreement = [0, 0]
    numeric = defaultdict(list)
    with (folder/'cells.csv').open('w', newline='') as cell_file, (folder/'fields.csv').open('w', newline='') as field_file:
        columns = (['field','sample','role','cell','x','y','excluded','manual_grade','strength']
                   if bands else cell_columns(params['channels'],params['fields']))
        fields = [*columns,
                  *(f'positive_{c}' for c in channels), 'region', 'region_name', 'qupath_object_id', 'qupath_class',
                  *('QuPath: '+name for name in extra_columns)]
        cells_csv = csv.DictWriter(cell_file, fields, extrasaction='ignore')
        fields_csv = csv.writer(field_file)
        cells_csv.writeheader()
        fields_csv.writerow(['field', 'sample', 'measure', 'numerator', 'denominator', 'value', 'cells', 'region', 'region_name'])
        scopes = [(f, region) for f in params['fields'] for region in [None]+f.get('regions', [])]
        for f, region in scopes:
            identity = [region['id'], region['name']] if region else ['', '']
            kept = 0
            counts = [0]*4
            sizes, rounds = [], []
            measures = defaultdict(list)
            positives = defaultdict(int)
            denominators = defaultdict(int)
            for row in cell_rows(Path(f['folder'])/'cells.csv', f['auto']):
                if region and not cell_in_region(row, region, f['regions']):
                    continue
                if not row['excluded'] and any(cell_in_region(row, omitted, []) for omitted in f.get('exclusions', [])):
                    row['excluded'] = 'region'
                row.update(field=f['field'], sample=f['sample'], role=f['role'],
                           region=identity[0], region_name=identity[1])
                if not row['excluded']:
                    kept += 1
                    if not bands and not int(row['edge']):
                        if row.get('area_um2'):
                            sizes.append(float(row['area_um2']))
                        rounds.append(float(row['roundness']))
                    for c, limit in cutoffs.items():
                        value = row.get(f'mean_{c}', '')
                        if bands:
                            value = row.get('manual_grade')
                            if value not in ('0','1','2','3'):
                                raise ValueError(f"Grade nucleus {row['cell']} in {f['field']} before scoring.")
                        if value:
                            value = float(value)
                            if bands:
                                grade = int(value)
                                counts[grade] += 1
                                row['strength'] = ['Negative','Weak','Moderate','Strong'][grade]
                                positive = int(grade > 0)
                            else:
                                positive = int(value > limit)
                            row[f'positive_{c}'] = positive
                            if positive and not bands:
                                measures[c].append(value)
                            denominators[c] += 1
                            positives[c] += positive
                    if double:
                        a, b = double['channels']
                        left, right = (row.get(f'positive_{c}') for c in (a,b))
                        if left is not None and right is not None:
                            index = left + 2*right
                            if f['role'] == 'sample' and not region:
                                quadrants[index] += 1
                                considered += 1
                                point = [float(log_intensity(float(row[f'mean_{c}']))) for c in (a,b)]
                                k = len(scatter) if len(scatter) < 2048 else rng.integers(considered)
                                if k == len(scatter) and len(scatter) < 2048:
                                    scatter.append(point)
                                elif k < len(scatter):
                                    scatter[k] = point
                            denom = double['denominator']
                            if denom == 'all' or (left if denom == 'first' else right):
                                denominators['double_positive'] += 1
                                positives['double_positive'] += left * right
                prior = imported[f['field']].get(row['cell'])
                if prior:
                    feature = prior['feature']
                    label = qupath_class(feature['properties'])
                    row.update({'QuPath: '+name:value for name,value in prior['values'].items()})
                    row.update(qupath_object_id=feature['id'], qupath_class=label)
                    parts = [p.strip().casefold() for p in label.split(':')]
                    candidates = [c for c in channels if params['marker_names'].get(str(c),'').casefold() in parts]
                    if len(channels) == 1 and not candidates:
                        candidates = channels
                    if not region and f['role'] == 'sample' and not row['excluded']:
                        record_qupath_numeric(row, prior['values'], numeric, params['marker_names'])
                        for c in candidates:
                            name = params['marker_names'].get(str(c),'').casefold()
                            outcome = None
                            if name in parts and parts.index(name)+1 < len(parts):
                                outcome = parts[parts.index(name)+1]
                            if outcome is None and len(channels) == 1:
                                outcome = parts[-1]
                            positive = row.get(f'positive_{c}')
                            if positive is not None and outcome in ('positive','negative'):
                                agreement[1] += 1
                                agreement[0] += positive == (outcome == 'positive')
                cells_csv.writerow(row)
            if f['role'] != 'sample':
                continue
            def field_row(name, value, n='', d=''):
                fields_csv.writerow([f['field'], f['sample'], name, n, d, value, kept, *identity])
            if bands:
                stat = dab_summary(counts)
                scores.append(dict(sample=f['sample'],field=f['field'],region=identity[1],**stat))
                pooled = donors[f['sample'],identity[1]]
                for i, count in enumerate(counts):
                    pooled[i] += count
                    field_row(['negative','weak','moderate','strong'][i],count,count,1)
                field_row('h_score',stat['h_score'],100*sum(i*k for i,k in enumerate(counts)),stat['total'])
            field_row('cell_count', kept, kept, 1)
            if not bands:
                field_row('cell_area', float(np.median(sizes)) if sizes else '')
                field_row('cell_roundness', float(np.median(rounds)) if rounds else '')
            for c in channels:
                denom = denominators[c]
                measure = f'positive_{c}'
                field_row(measure, positives[c]/denom if denom else '',
                          positives[c], denom)
                if not bands:
                    field_row(f'brightness_{c}', float(np.median(measures[c])) if measures[c] else '')
            if double:
                numerator, denominator = positives['double_positive'], denominators['double_positive']
                field_row('double_positive', numerator/denominator if denominator else '', numerator, denominator)
            if region is None:
                extrema.append(dict(field=f['field'], cells=kept, sample=f['sample']))
    def share(n):
        return quadrants[3]/n if n else None
    extra = {}
    if bands:
        pooled = [dict(sample=s, field='', region=r, **dab_summary(counts))
                  for (s,r),counts in sorted(donors.items())]
        extra['dab_scores'] = pooled + scores
        with (folder/'patients.csv').open('w',newline='') as stream:
            patients = csv.writer(stream)
            patients.writerow(['patient','region','negative','weak','moderate','strong','total','positive_percent','h_score'])
            for score in pooled:
                patients.writerow([score['sample'],score['region'],*score['counts'],score['total'],score['percent'],score['h_score']])
    return dict(**extra,fields=extrema, qupath_agreement=dict(matched=agreement[0], compared=agreement[1], numeric=numeric_qupath_agreement(numeric),
                disagreement=1-agreement[0]/agreement[1] if agreement[1] else None), sample_shares=sample_shares(folder/'fields.csv'), quadrants=quadrants if double else None,
                scatter=scatter if double else None, double_shares=dict(
                    all=share(sum(quadrants)), first=share(quadrants[1]+quadrants[3]),
                    second=share(quadrants[2]+quadrants[3])) if double else None)


def paper_font(size, label=''):
    """DejaVu Sans, which comes with matplotlib, or for a `label` with a letter
    that it lacks the computer's font that has the most of them.

    Pillow's own font has no µ, no ² and no Greek letters: a scale bar read
    "20 ▯m", and a marker "▯SMA". It looks for no letter in a second font.
    """
    from importlib.util import find_spec
    from PIL import ImageFont
    if not label.isascii():
        fonts = ['DejaVu Sans', *lettered_fonts()]
        best = min(fonts, key=lambda font: len(letters_lacking([label], [font])))
        if best != fonts[0]:
            file = font_file(best)
            return ImageFont.truetype(str(file), size, index=getattr(file, 'face_index', 0))
    matplotlib = Path(find_spec('matplotlib').origin).parent
    return ImageFont.truetype(matplotlib/'mpl-data/fonts/ttf/DejaVuSans.ttf', size)


def paper_panels(params):
    from PIL import Image, ImageDraw
    field = params['field']
    shape = field['height'], field['width']
    output = Path(params['output'])
    spacing = field['spacing'][0]
    diagonal = min(shape)
    target = max(spacing, diagonal*spacing/6)
    unit = 10**math.floor(math.log10(target))
    scale_um = max(v*unit for v in (1, 2, 5) if v*unit <= target)
    bar = max(1, round(scale_um/spacing))
    names = []
    inset = max(2, round(diagonal*.025))
    size = max(10, min(80, round(diagonal*.025)))
    font = paper_font(size)
    def save(stem, label, image):
        pen = ImageDraw.Draw(image)
        y = image.height-inset
        pen.line([(inset, y), (inset+bar, y)], fill='white', width=max(1,inset//4))
        pen.text((inset, y-max(2,inset//4)), f'{scale_um:g} µm', font=font, anchor='lb',
                 fill='white', stroke_width=1, stroke_fill='black')
        pen.text((inset, inset), label, font=paper_font(size, label), fill='white', stroke_width=1, stroke_fill='black')
        for ext in ('tiff', 'png', 'pdf'):
            name = f'{stem}.{ext}'
            image.save(output/name, **({'compression':'tiff_adobe_deflate'} if ext == 'tiff' else {}))
            names.append((name, label))
    with ExitStack() as stack:
        entries = get_entries(field['planes'], stack)
        merge = np.zeros((*shape, 3), dtype=np.uint8)
        active = [row for row in params['channels'] if row['source'] is not None]
        for row in active:
            label, source = row['marker'], row['source']
            lo, hi = row['range']['low'], row['range']['high']
            rgb = row['rgb']
            gray = np.zeros(shape, np.uint8)
            for y, y2, x, x2 in cell_windows(*shape, 512):
                region = slice(y, y2), slice(x, x2)
                raw = image_plane(field, entries, source, {'kind':'finding'}, *region).astype(float)
                level = np.nan_to_num(np.clip((raw-lo)/max(hi-lo, 1.e-12),0,1))
                gray[region] = (level*255).round().astype(np.uint8)
                patch = merge[region]
                # The colours add up, as on screen (the app's images/mix.rs).
                patch[:] = np.minimum(patch+(level[..., None]*rgb).round(), 255)
            save(f"channel-{row['channel']+1}", label, Image.fromarray(gray))
        save('merge', ' + '.join(row['marker'] for row in active), Image.fromarray(merge))
        vessel = params.get('vessels')
        if vessel:
            labels = cell_labels(Path(vessel['path']), stack)
            for window in area_windows(shape):
                expanded, core = halo(window, shape, (1,1))
                values = labels[expanded]
                padded = np.pad(values, 1)
                edge = np.zeros(values.shape, bool)
                h,w = values.shape
                for dy,dx in ((-1,0),(1,0),(0,-1),(0,1)):
                    edge |= values != padded[1+dy:1+dy+h,1+dx:1+dx+w]
                outline = (values[core] != 0) & edge[core]
                merge[window][outline] = (255, 216, 77)
            save(f"vessels-{vessel['channel']+1}", vessel['marker'] + ' vessel outlines', Image.fromarray(merge))
    lacks = [] if (words := ''.join(label for _, label in names)).isascii() else letters_lacking([words], ['DejaVu Sans', *lettered_fonts()])
    return dict(files=names, scale_um=scale_um, no_font=no_font_for(lacks) if lacks else None)


def check_cell_data(params):
    fields = [f for f in params['fields'] if f['role'] == 'sample']
    channels = params['channels']
    if params['has_single_stained']:
        return dict(bleed_through=params.get('measured_bleed', []), used_single_stained=True)
    pair_values = defaultdict(list)
    for field in fields:
        rows = [r for r in cell_rows(Path(field['folder'])/'cells.csv', field['auto']) if not r['excluded']]
        for i, a in enumerate(channels):
            for b in channels[i+1:]:
                values = [(float(r[f'mean_{a}']), float(r[f'mean_{b}'])) for r in rows
                          if r.get(f'mean_{a}') and r.get(f'mean_{b}')]
                if len(values) >= 3:
                    pair_values[a,b].append((field['field'], field['sample'], values))
    notes = []
    def correlation(values):
        values = np.asarray(values)
        if np.min(np.ptp(values, axis=0)) == 0:
            return 0.
        return float(np.corrcoef(values.T)[0,1])
    for (a,b), observations in pair_values.items():
        samples = defaultdict(list)
        for _, sample, values in observations:
            samples[sample].extend(values)
        by_sample = {sample: min(correlation(values),1.) for sample, values in samples.items()}
        r = correlation([pair for _, _, values in observations for pair in values])
        if r > .8 and all(value > .8 for value in by_sample.values()):
            notes.append(dict(channels=[a,b], correlation=min(r, 1.), by_sample=by_sample,
                              fields=[field for field, _, _ in observations],
                              note="Single-stained controls can tell whether this is bleed-through."))
    return dict(bleed_through=notes, used_single_stained=False)


def nucleus_agreement(params):
    with ExitStack() as stack:
        ref = cell_labels(params['reference'], stack)
        alt = cell_labels(params['classical'], stack)
        reference, _, matches = nucleus_counts(ref, alt)
    return [matches, reference]


def nucleus_counts(ref, alt):
    """Count labels and one-to-one matches at IoU >= 0.5."""
    from collections import Counter
    import numpy as np

    if ref.ndim != 2 or ref.shape != alt.shape:
        raise ValueError(f"Nucleus masks must have the same two-dimensional shape: {ref.shape} vs {alt.shape}.")
    sizes, alternatives, pair_counts = Counter(), Counter(), Counter()
    for y, y2, x, x2 in cell_windows(*ref.shape, 384):
        a = ref[y:y2, x:x2].ravel()
        b = alt[y:y2, x:x2].ravel()
        for counts, labels in ((sizes, a), (alternatives, b)):
            ids, n = np.unique(labels[labels > 0], return_counts=True)
            counts.update(dict(zip(ids, map(int, n))))
        hit = (a > 0) & (b > 0)
        # Both images contain nonnegative integer labels. Use one dtype so
        # combining images with different integer types preserves their IDs.
        pairs = np.column_stack((a[hit].astype(np.uint64), b[hit].astype(np.uint64)))
        ids, n = np.unique(pairs, axis=0, return_counts=True)
        pair_counts.update(dict(zip(map(tuple, ids), map(int, n))))
    matches, used_a, used_b = 0, set(), set()
    ranked = sorted(((n/(sizes[a]+alternatives[b]-n), a, b)
                     for (a,b), n in pair_counts.items()), reverse=True)
    for iou, a, b in ranked:
        if iou < .5:
            break
        if a not in used_a and b not in used_b:
            used_a.add(a)
            used_b.add(b)
            matches += 1
    return len(sizes), len(alternatives), matches


def representative_fields(params):
    candidates = {row['field']: row['group'] or '' for row in params['candidates']}
    measure = params['measure']
    values, pool = defaultdict(list), defaultdict(list)
    with open(params['fields'], newline='') as stream:
        for row in csv.DictReader(stream):
            if not row.get('region') and row['measure'] == measure and row['value'] and row['field'] in candidates:
                values[candidates[row['field']]].append((float(row['value']),row['field']))
    if params['samples']:
        with open(params['samples'], newline='') as stream:
            for row in csv.DictReader(stream):
                if row['measure'] == measure and row['value']:
                    pool[row['group']].append(float(row['value']))
    result = []
    for group in dict.fromkeys(candidates.values()):
        fields = values[group]
        if fields:
            middle = np.median(pool[group] or [value for value, _ in fields])
            result.append(min(fields, key=lambda item: (abs(item[0]-middle),item[1]))[1])
        else:
            result.append(min(f for f, g in candidates.items() if g == group))
    return result
