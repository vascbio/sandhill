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
    selected = dict(model, base=model.get('brightness_base', model.get('base')),
                    dark_multiplier=field['sum_count'] if field['projection'] == 'projection' else 1) if layer['kind'] == 'brightness' else model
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
        dark = model.get('dark', {}).get(str(c))
        offset = ndimage.map_coordinates(np.asarray(dark), np.meshgrid(yy,xx,indexing='ij'),order=1) if dark is not None else 0
        return (raw[c] - offset*model.get('dark_multiplier',1)) / factors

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


def lab_flat(field, channel, pair):
    base = field['channels'].get(channel)
    if base is None:
        raise ValueError('Match the flat-field reference to a confirmed channel.')
    frames = []
    with ExitStack() as stack:
        target = get_entries([field['planes'][base]], stack)[0]
        expected = target['channels'][field['planes'][base]['channel']]['settings']
        for kind in ('bright','dark'):
            _, reader = open_reader(pair[kind]['path'], stack)
            entry = next(reader)
            if ((entry['width'],entry['height'],entry['slices']) != (field['width'],field['height'],1)
                    or len(entry['channels']) != 1):
                raise ValueError('Each lab reference must have one plane of the field’s dimensions.')
            for key in ('pixel_x_um','pixel_y_um'):
                actual = entry.get(key)
                if actual and target.get(key) and not np.isclose(actual,target[key]):
                    raise ValueError('The lab reference has a different pixel size.')
            settings = entry['channels'][0]['settings']
            if any(key in settings and key in expected and settings[key] != expected[key]
                   for key in ('gain','exposure','binning')):
                raise ValueError('The lab reference used different acquisition settings.')
            if entry['serial_settings'].get('objective') and target['serial_settings'].get('objective') and entry['serial_settings']['objective'] != target['serial_settings']['objective']:
                raise ValueError('The lab reference used a different objective.')
            frames.append(sample_plane(entry,0,0))
    bright,dark = frames
    values = ndimage.gaussian_filter(bright-dark, 3)
    if np.median(values) <= 0:
        raise ValueError('The flat-field reference must be brighter than the dark image.')
    points = np.meshgrid(*(np.linspace(0,n-1,16) for n in values.shape),indexing='ij')
    surface = ndimage.map_coordinates(values,points,order=1)/np.median(values)
    return np.clip(surface,.25,4).tolist(), ndimage.map_coordinates(dark,points,order=1).tolist()


def unmixing_matrix(markers, pairs):
    mixing = np.eye(len(markers))
    for pair in pairs:
        if pair['suggest_correction']:
            source, target = pair['channels']
            mixing[markers.index(target), markers.index(source)] = pair['fraction']
    if np.linalg.cond(mixing) > 20:
        raise ValueError('The controls do not separate the dyes reliably enough to correct them.')
    return {str(c): {str(src): float(a) for src, a in zip(markers, weights) if a != 0}
            for c, weights in zip(markers, np.linalg.inv(mixing), strict=True)}


def calibration_baseline(field, markers, flat, dark, brightness=False):
    grids = quality_grid(field, brightness)
    h, w = next(iter(grids.values())).shape
    corrected = correct_values({int(c):v for c,v in grids.items()},markers,
                               {'flat':flat,'dark':dark},h,w,slice(0,h),slice(0,w))
    return {str(c):float(np.quantile(values,.2)) for c,values in corrected.items()}


def image_calibration(params):
    fields = params['fields']
    flat, dark = {}, {}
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
        for c, pair in params.get('references', {}).items():
            used = [f for f in fields if f['role'] == 'sample' and c in f['channels']]
            if not used or any((f['width'],f['height']) != (used[0]['width'], used[0]['height']) for f in used):
                raise ValueError('The lab references need fields of the same dimensions.')
            flat[c],dark[c] = lab_flat(used[0],c,pair)

    controls = params['settings']['single_stains']
    for field in fields:
        if field['id'] not in controls:
            continue
        source = str(controls[field['id']])
        grids = quality_grid(field)
        h, w = grids[source].shape
        corrected = correct_values({int(c): v for c, v in grids.items()}, list(map(int, grids)),
                                   {'flat': flat, 'dark':dark}, h, w, slice(0, h), slice(0, w))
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
            keep = np.linspace(0, len(dx)-1, min(len(dx),256), dtype=int)
            fits[source, str(c)].append(dict(field=field['id'], fraction=ratio,
                                             points=np.column_stack((dx[keep],dy[keep])).tolist()))

    pairs = [dict(channels=list(map(int, pair)), fraction=float(np.median([r['fraction'] for r in rows])),
                  fields=[r['field'] for r in rows], controls=rows)
             for pair, rows in sorted(fits.items())]
    for pair in pairs:
        pair["suggest_correction"] = pair["fraction"] > .05
    matrix = {}
    if params['settings']['unmix']:
        markers = params['markers']
        if set(markers) - set(controls.values()):
            raise ValueError('Choose a single-stained control for each marker before correcting bleed-through.')
        matrix = unmixing_matrix(markers,pairs)
        for field in fields:
            if field['display_only']:
                continue
            for brightness, rows in ((False, baselines), (True, brightness_baselines)):
                if brightness and (field['slices'] == 1 or field['projection'] == 'sharpest'):
                    rows[field['id']] = baselines[field['id']]
                    continue
                rows[field['id']] = calibration_baseline(field,markers,flat,dark,brightness)
    return dict(flat=flat, dark=dark, pairs=pairs, matrix=matrix, baselines=baselines,
                brightness_baselines=brightness_baselines)


def calibration_tile(params):
    field = params['field']
    proposed = params.get('proposed')
    if proposed:
        markers = proposed['markers']
        flat = field['correction']['flat']
        dark = field['correction']['dark']
        local = dict(field, channels={str(c):c for c in markers})
        base = calibration_baseline(local,markers,flat,dark)
        matrix = unmixing_matrix(markers,proposed['pairs'])
        field = dict(field, correction=dict(field['correction'], matrix=matrix, base=base))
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
