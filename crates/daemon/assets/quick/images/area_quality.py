"""Experiment-wide illumination and single-stain calibration."""

def projected_grid(field, plane, entry, budget=224, brightness=False):
    if field["projection"] == "sharpest":
        zs = [field["sharpest"]]
    elif brightness:
        zs = range(field["sum_first"], field["sum_first"] + field["sum_count"])
    else:
        zs = range(field["slices"])
    reducer = np.add if brightness else np.maximum
    return reducer.reduce([sample_plane(entry, plane["channel"], z, budget) for z in zs])


def quality_grid(field, brightness=False):
    data = {}
    with ExitStack() as stack:
        entries = get_entries(field["planes"], stack)
        for channel, source in field["channels"].items():
            plane = field["planes"][source]
            data[channel] = projected_grid(field, plane, entries[source], brightness=brightness)
    return data


def flat_surface(values, shape=(16, 16)):
    smooth = ndimage.gaussian_filter(ndimage.percentile_filter(values, 20, size=7), 3)
    mid = float(np.median(smooth))
    if mid <= 0:
        return None
    points = np.meshgrid(*(np.linspace(0, n-1, k) for n, k in zip(smooth.shape, shape)), indexing='ij')
    return np.clip(ndimage.map_coordinates(smooth, points, order=1) / mid, .25, 4.)


def corrected_window(field, entries, channels, y, x, layer):
    model = field.get('correction') or {}
    matrix = model.get('matrix', {})
    needed = set(channels)
    for c in channels:
        needed.update(map(int, matrix.get(str(c), {})))
    planes = field['planes']
    raw = {c: plane_data(field, planes[c], entries[c], layer, y, x) for c in sorted(needed)}
    selected = dict(model, base=model.get('brightness_base', model.get('base'))) if layer['kind'] == 'brightness' else model
    return correct_values(raw, channels, selected, field['height'], field['width'], y, x)


def correct_values(raw, channels, model, height, width, y, x):
    def flat(c):
        grid = model.get('flat', {}).get(str(c))
        if grid is None:
            return raw[c]
        grid = np.asarray(grid)
        yy = np.arange(y.start, y.stop)*(grid.shape[0]-1) / max(1, height-1)
        xx = np.arange(x.start, x.stop)*(grid.shape[1]-1) / max(1, width-1)
        factors = ndimage.map_coordinates(grid, np.meshgrid(yy, xx, indexing='ij'), order=1)
        return raw[c] / factors

    corrected = {c: flat(c) for c in raw}
    out = {}
    for c in channels:
        weights = model.get('matrix', {}).get(str(c))
        if not weights:
            out[c] = corrected[c]
            continue
        # Unmix above the field's own channel baseline to preserve the
        # background. Every channel is read from the same untouched array.
        bg = model['base']
        signal = sum(weight*(corrected[int(source)] - bg[source])
                     for source, weight in weights.items())
        out[c] = np.maximum(0, signal + bg[str(c)])
    return out


def image_calibration(params):
    fields = params['fields']
    flat = {}
    fits = defaultdict(list)
    baselines, brightness_baselines = {}, {}
    if params['settings']['flat_field']:
        surfaces = defaultdict(list)
        for field in fields:
            if field['display_only'] or field['role'] != 'sample':
                continue
            for c, grid in quality_grid(field).items():
                surface = flat_surface(grid)
                if surface is not None:
                    surfaces[c].append(surface)
        flat = {c: np.median(grids, axis=0).tolist() for c, grids in surfaces.items()}

    controls = params['settings']['single_stains']
    for field in fields:
        if field['id'] not in controls:
            continue
        source = str(controls[field['id']])
        grids = quality_grid(field)
        h, w = grids[source].shape
        corrected = correct_values({int(c): v for c, v in grids.items()}, list(map(int, grids)),
                                   {'flat': flat}, h, w, slice(0, h), slice(0, w))
        x = corrected[int(source)].ravel()
        low, high = np.quantile(x, [.2, .99])
        good = x >= low+.25*(high-low)
        if high <= low or np.count_nonzero(good) < 8:
            raise ValueError('A single-stained control has too little stain to measure bleed-through.')
        dx = x[good]-low
        for c, values in corrected.items():
            if str(c) == source or c not in params['markers']:
                continue
            y = values.ravel()
            dy = y[good] - np.median(y[x <= low])
            ratio = max(0., float(np.median(dy/dx)))
            fits[source, str(c)].append((field['id'], ratio))

    pairs = [dict(channels=list(map(int, pair)), fraction=float(np.median([ratio for _, ratio in rows])),
                  fields=[field for field, _ in rows])
             for pair, rows in sorted(fits.items())]
    matrix = {}
    if params['settings']['unmix']:
        markers = params['markers']
        if set(markers) - set(controls.values()):
            raise ValueError('Choose a single-stained control for each marker before correcting bleed-through.')
        mixing = np.eye(len(markers))
        for pair in pairs:
            source, target = pair['channels']
            mixing[markers.index(target), markers.index(source)] = pair['fraction']
        if np.linalg.cond(mixing) > 20:
            raise ValueError('The controls do not separate the dyes reliably enough to correct them.')
        matrix = {str(c): {str(src): float(a) for src, a in zip(markers, weights) if a != 0}
                  for c, weights in zip(markers, np.linalg.inv(mixing), strict=True)}
        for field in fields:
            if field['display_only']:
                continue
            for brightness, rows in ((False, baselines), (True, brightness_baselines)):
                if brightness and (field['slices'] == 1 or field['projection'] == 'sharpest'):
                    rows[field['id']] = baselines[field['id']]
                    continue
                grids = quality_grid(field, brightness)
                h, w = next(iter(grids.values())).shape
                corrected = correct_values({int(c): v for c, v in grids.items()}, markers,
                                           {'flat': flat}, h, w, slice(0, h), slice(0, w))
                rows[field['id']] = {str(c): float(np.quantile(values, .2))
                                     for c, values in corrected.items()}
    return dict(flat=flat, pairs=pairs, matrix=matrix, baselines=baselines,
                brightness_baselines=brightness_baselines)


def calibration_tile(params):
    field = params['field']
    scale, x, y = params['scale'], params['x'], params['y']
    source = params['source']
    out = np.empty((params['height'], params['width']), dtype='<f8')
    with ExitStack() as stack:
        entries = get_entries(field['planes'], stack)
        for ys, xs in area_windows(out.shape, max(1,512//scale)):
            yr = slice(y+ys.start*scale, y+(ys.stop-1)*scale+1)
            xr = slice(x+xs.start*scale, x+(xs.stop-1)*scale+1)
            out[ys,xs] = corrected_window(field, entries, [source], yr, xr, params['layer'])[source][::scale,::scale]
    out.tofile(params['output'])
