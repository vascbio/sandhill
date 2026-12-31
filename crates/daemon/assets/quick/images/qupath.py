"""QuPath 0.7 object GeoJSON and measurement tables in source pixel coordinates."""

import uuid


def geo_features(document):
    if isinstance(document, list):
        return document
    if document.get('type') == 'FeatureCollection':
        return document['features']
    if document.get('type') == 'Feature':
        return [document]
    raise ValueError('Export objects from QuPath as GeoJSON.')


def polygon_geometry(geometry, shape):
    if geometry is None:
        raise ValueError('A QuPath object is missing its geometry.')
    kind, coordinates = geometry.get('type'), geometry.get('coordinates')
    polygons = [coordinates] if kind == 'Polygon' else coordinates if kind == 'MultiPolygon' else []
    if not polygons:
        raise ValueError('Choose QuPath cells or annotations with polygon outlines.')
    height, width = shape
    for rings in polygons:
        if not rings:
            raise ValueError('A QuPath polygon needs an exterior boundary.')
        for ring in rings:
            if len(ring) < 4 or ring[0] != ring[-1] or any(
                len(point) != 2 or not (0 <= point[0] <= width and 0 <= point[1] <= height) for point in ring
            ):
                raise ValueError('QuPath outlines must be closed and within the selected field.')
    # Validate with the original floating point coordinates. Keep the
    # source geometry verbatim, including its plane, for the return trip.
    if geometry.get('plane', {}).get('t', 0) != 0 or geometry.get('plane', {}).get('z', 0) != 0:
        raise ValueError('QuPath objects must use the first time point and the projected image plane.')
    return [{'rings': rings} for rings in polygons]


def load_qupath_table(path, ids):
    if path is None:
        return {}
    with open(path, encoding='utf-8-sig', newline='') as stream:
        first = stream.readline()
        stream.seek(0)
        reader = csv.DictReader(stream, delimiter='\t' if '\t' in first else ',')
        if 'Object ID' not in (reader.fieldnames or []):
            raise ValueError('Include Object ID when exporting the QuPath measurement table.')
        table = {}
        for row in reader:
            if None in row:
                raise ValueError('A QuPath table row has more values than columns.')
            id = row['Object ID']
            if id in ids:
                if id in table:
                    first_image = table[id].get('Image') or 'Unnamed image'
                    next_image = row.get('Image') or 'Unnamed image'
                    raise ValueError(f'QuPath Object ID {id} is repeated in the table for {first_image} and {next_image}.')
                table[id] = row
        return table


def qupath_type(feature):
    p = feature.get('properties') or {}
    if (p.get('metadata') or {}).get('Sandhill object') == 'cell':
        return 'cell'
    return p.get('objectType', p.get('object_type', 'annotation'))


def qupath_class(props):
    classification = props.get('classification') or {}
    return ': '.join(classification.get('names') or [classification.get('name') or ''])


def import_ids(folder):
    index = folder/'object-ids.txt'
    if index.is_file():
        return set(index.read_text().splitlines())
    with (folder/'objects.geojson').open() as stream:
        return {feature['id'] for feature in geo_features(json.load(stream))}


def check_dab_source(source, params):
    """Only check declarations that exist. Ordinary GeoJSON still needs visual review."""
    if not isinstance(source, dict):
        raise ValueError('Unknown original image metadata. Export the original photo again.')
    for key, expected in [('width',params['width']), ('height',params['height']),
                          ('sha256',params['field_sha256']), ('scale',1), ('downsample',1),
                          ('orientation',1), ('rotation',0), ('mirrored',False),
                          ('units','px'), ('offset',[0,0]), ('cropped',False)]:
        if key in source and source[key] != expected:
            raise ValueError(f'Original photo mismatch ({key}). Export from the same full image without resizing, flipping or cropping.')
    if source.get('crop') not in (None, [0,0,params['width'],params['height']]):
        raise ValueError('These coordinates refer to a crop. Export on the full original photo.')


def check_dab_object(feature, params):
    from shapely.geometry import shape
    props = feature['properties']
    measures = props.get('measurements') or {}
    if isinstance(measures,dict):
        check_dab_source({k:measures['Source '+k] for k in ('width','height')
                          if 'Source '+k in measures},params)
    if feature.get('id') in (None,'','PathAnnotationObject','PathCellObject'):
        raise ValueError('Every object needs a stable QuPath Object ID for review and reimport.')
    if qupath_type(feature) == 'annotation':
        return
    nucleus = feature.get('nucleusGeometry')
    if not nucleus or nucleus.get('type') != 'Polygon':
        raise ValueError('Export one nuclear polygon per cell. A cell boundary alone cannot be scored.')
    polygon_geometry(nucleus, (params['height'],params['width']))
    outer, inner = shape(feature['geometry']), shape(nucleus)
    if not inner.is_valid or inner.is_empty or not outer.is_valid or not outer.covers(inner):
        raise ValueError('The nuclear outline must be valid and inside its own cell.')


def qupath_import(params):
    with open(params['geojson'], encoding='utf-8-sig') as stream:
        document = json.load(stream)
        features = geo_features(document)
    if params.get('dab') and isinstance(document,dict):
        check_dab_source(document.get('source',{}), params)
    regions, cells, seen, classes = [], {}, set(), defaultdict(lambda: {'annotations':0, 'cells':0})
    annotations = {}
    for feature in features:
        if feature.get('type') != 'Feature':
            raise ValueError('The QuPath export contains an invalid object.')
        properties = feature.get('properties') or {}
        feature['properties'] = properties
        kind = qupath_type(feature)
        shape = params['height'], params['width']
        polygons = polygon_geometry(feature['geometry'], shape)
        if params.get('dab'):
            check_dab_object(feature,params)
        id = feature.get('id')
        if not id or id in ('PathAnnotationObject', 'PathCellObject'):
            id = str(uuid.uuid4())
            feature['id'] = id
        if not isinstance(id, str) or any(ch in id for ch in ('\n','\r')):
            raise ValueError('QuPath Object IDs must be single-line strings.')
        if id in seen:
            raise ValueError(f"QuPath Object ID {id} is repeated in {params['name']}.")
        seen.add(id)
        if kind == 'annotation':
            if (properties.get('metadata') or {}).get('Sandhill object') == 'vessel':
                continue
            name = qupath_class(properties)
            classes[name]['annotations'] += 1
            mapped = params.get('class_regions', {}).get(name)
            if mapped == '':
                continue
            if mapped is None:
                mapped = {'tumor':'Tumour', 'tumour':'Tumour', 'stroma':'Stroma'}.get(name.casefold())
            title = mapped or properties.get('name') or name or 'QuPath region ' + str(len(regions)+1)
            annotations[id] = properties.get('classification')
            regions.append(dict(id=id, field=params['field'], name=title, polygons=polygons,
                                exclude=name.casefold() == 'excluded' or (mapped or '').casefold() == 'excluded'
                                or (mapped is None and name.casefold().startswith('ignore')) or params['exclude']))
        elif kind in ('cell', 'detection'):
            original_nucleus = (properties.get('metadata') or {}).get('Sandhill nucleus')
            if original_nucleus is not None and 'nucleusGeometry' not in feature:
                feature['nucleusGeometry'] = json.loads(original_nucleus)
            if feature.get('nucleusGeometry') is not None:
                polygon_geometry(feature['nucleusGeometry'], shape)
            cells[id] = feature
            classes[qupath_class(properties)]['cells'] += 1
        else:
            raise ValueError('Choose cells, detections or annotated regions in QuPath.')
    collisions = []
    for previous in params.get('previous', []):
        shared = sorted(seen & import_ids(Path(previous['folder'])))
        if shared:
            listed = ', '.join(shared[:5]) + (f' and {len(shared)-5} more' if len(shared)>5 else '')
            collisions.append(f"{params['name']} and {previous['name']}: {listed}")
    if collisions:
        raise ValueError('QuPath Object IDs repeat across images. ' + '. '.join(collisions))
    table = load_qupath_table(params['measurements'], cells.keys())
    if params['measurements'] and cells and not table:
        raise ValueError('No Object IDs in the table match the cells in this field.')
    if params['output']:
        folder = Path(params['output'])
        with (folder / 'objects.geojson').open('w') as stream:
            json.dump(dict(type='FeatureCollection', features=features), stream, allow_nan=False)
        write_qupath_table(folder, cells, table, params['name'])
        (folder/'object-ids.txt').write_text(''.join(i+'\n' for i in sorted(seen)))
    return dict(regions=regions, cells=len(cells), joined=len(table), classes=dict(classes), annotations=annotations)


def mask_geometry(mask, y, x):
    from shapely import box, union_all
    from shapely.geometry import mapping
    boxes = []
    for row, pixels in enumerate(mask):
        edges = np.flatnonzero(np.diff(np.pad(pixels, 1)))
        boxes.extend(box(x+left, y+row, x+right, y+row+1)
                     for left, right in zip(edges[::2], edges[1::2], strict=True))
    return mapping(union_all(boxes)) if boxes else None


def pixel_outline(mask, y, x):
    """A mask's exact pixel edges as GeoJSON with numpy alone: the shapes
    mask_geometry gives, for vessels, which the base sandhill-imaging
    exports without the cell add-ons' Shapely."""
    m = np.pad(np.asarray(mask, dtype=bool), 1)
    inner = m[1:-1, 1:-1]
    steps = {}
    # Each pixel side on the background is one step, walked with the pixel
    # on its right: pixel (r, c) spans corners (c, r) to (c+1, r+1).
    for rows, cols, (ox, oy), step in (
        (*np.nonzero(inner & ~m[:-2, 1:-1]), (0, 0), (1, 0)),
        (*np.nonzero(inner & ~m[1:-1, 2:]), (1, 0), (0, 1)),
        (*np.nonzero(inner & ~m[2:, 1:-1]), (1, 1), (-1, 0)),
        (*np.nonzero(inner & ~m[1:-1, :-2]), (0, 1), (0, -1)),
    ):
        for r, c in zip(rows.tolist(), cols.tolist()):
            steps.setdefault((c+ox, r+oy), []).append(step)

    def turn(heading, options):
        # Right first: pieces that touch only at a corner stay apart.
        dx, dy = heading
        return next(s for s in ((-dy, dx), heading, (dy, -dx), (-dx, -dy)) if s in options)

    loops = []
    while steps:
        start = next(iter(steps))
        first = steps[start][0]
        point, heading, ring = start, first, [start]
        while True:
            steps[point].remove(heading)
            if not steps[point]:
                del steps[point]
            point = (point[0]+heading[0], point[1]+heading[1])
            options = steps.get(point, [])
            step = turn(heading, options + [first] if point == start else options)
            if point == start and step == first and first not in options:
                break
            if step != heading:
                ring.append(point)
            heading = step
        if heading == first:
            ring = ring[1:]  # the start was not a corner
        # A ring that meets itself at a corner is split there: the outline
        # and a hole touching it, as Shapely gives them.
        path, seen = [], {}
        for p in ring:
            if p in seen:
                i = seen[p]
                loops.append(path[i:])
                for q in path[i+1:]:
                    del seen[q]
                path = path[:i+1]
            else:
                seen[p] = len(path)
                path.append(p)
        loops.append(path)

    def area(loop):
        return sum(a[0]*b[1] - b[0]*a[1] for a, b in zip(loop, loop[1:] + loop[:1])) / 2

    def inside(point, loop):
        px, py = point
        hit = False
        for (x0, y0), (x1, y1) in zip(loop, loop[1:] + loop[:1]):
            if (y0 > py) != (y1 > py) and px < x0 + (py-y0) * (x1-x0) / (y1-y0):
                hit = not hit
        return hit

    outers = sorted((loop for loop in loops if area(loop) > 0), key=area)
    holes = {id(o): [] for o in outers}
    for hole in (loop for loop in loops if area(loop) < 0):
        (x0, y0), (x1, y1) = hole[0], hole[1]
        dx, dy = (x1 > x0) - (x1 < x0), (y1 > y0) - (y1 < y0)
        # A background pixel's centre just left of the hole's first side.
        centre = (x0 + (dx+dy)/2, y0 + (dy-dx)/2)
        owner = next((o for o in outers if inside(centre, o)), None)
        if owner is not None:
            holes[id(owner)].append(hole)

    def closed(loop):
        return [[float(px+x), float(py+y)] for px, py in loop + loop[:1]]

    polygons = [[closed(o)] + [closed(h) for h in holes[id(o)]] for o in outers]
    if not polygons:
        return None
    if len(polygons) == 1:
        return dict(type='Polygon', coordinates=polygons[0])
    return dict(type='MultiPolygon', coordinates=polygons)


def source_boxes(labels):
    boxes = {}
    for ys, xs in area_windows(labels.shape):
        tile = labels[ys, xs]
        ids, indexes = np.unique(tile, return_inverse=True)
        index = indexes.reshape(tile.shape) + (ids[0] != 0)
        for i, (rows, cols) in zip(ids[ids != 0], ndimage.find_objects(index), strict=True):
            a, b, c, d = rows.start+ys.start, rows.stop+ys.start, cols.start+xs.start, cols.stop+xs.start
            u, v, w, z = boxes.get(i, (a,b,c,d))
            boxes[i] = min(a,u), max(b,v), min(c,w), max(d,z)
    return boxes


def region_feature(region, saved):
    polygons = []
    if not region['polygons']:
        return None
    for p in region['polygons']:
        polygons.append([ring if ring[0] == ring[-1] else ring + [ring[0]] for ring in p['rings']])
    geometry = dict(type='Polygon', coordinates=polygons[0]) if len(polygons) == 1 else dict(
        type='MultiPolygon', coordinates=polygons)
    # QuPath's class is what Bring from QuPath reads a region by: a region
    # written by name alone would come back as No class, left out.
    p = dict(objectType='annotation', name=region['name'])
    classification = saved.get(region['id'], {'name':'Excluded' if region['exclude'] else region['name']})
    if classification:
        p['classification'] = classification
    return dict(type='Feature', id=region['id'], geometry=geometry, properties=p)


def write_qupath_table(folder, cells, joined, name):
    columns = ['Image', 'Object ID', 'Object type', 'Classification']
    rows = []
    for id, feature in cells.items():
        props = feature['properties']
        c = qupath_class(props)
        raw = props.get('measurements', {})
        if isinstance(raw, list):
            raw = {m['name']: m['value'] for m in raw if 'name' in m and 'value' in m}
        row = dict(raw, **joined.get(id, {}))
        row.update({'Image': row.get('Image', name), 'Object ID': id, 'Object type': qupath_type(feature),
                    'Classification': c or row.get('Classification', '')})
        columns.extend(key for key in row if key not in columns)
        rows.append(row)
    with (folder / 'measurements.tsv').open('w', newline='') as stream:
        writer = csv.DictWriter(stream, columns, delimiter='\t')
        writer.writeheader()
        writer.writerows(rows)


def combine_qupath_tables(params):
    header = []
    for each in params['tables']:
        with Path(each).open(newline='') as stream:
            header.extend(name for name in next(csv.reader(stream)) if name not in header)
    count = 0
    seen = {}
    with Path(params['output']).open('w',newline='') as stream:
        writer = csv.DictWriter(stream, header)
        writer.writeheader()
        for each in params['tables']:
            with Path(each).open(newline='') as source:
                for row in csv.DictReader(source):
                    id, name = row['Object ID'], row['Image']
                    if id in seen:
                        raise ValueError(f'QuPath Object ID {id} is repeated for {seen[id]} and {name}.')
                    seen[id] = name
                    writer.writerow(row)
                    count += 1
    return count


def threshold_class(row, thresholds):
    names = []
    for marker in thresholds:
        mean = row.get('mean_'+str(marker['channel']))
        if mean:
            result = 'Positive' if float(mean) > marker['value'] else 'Negative'
            # QuPath's PathClass components must be unique.
            names.append(marker['marker'] + ': ' + result)
    if len(names) == 1:
        return {'names':names[0].rsplit(': ',1)}
    if names:
        return {'names':names}
    return None


def qupath_vessels(params, stack):
    for channel, path in params.get('vessels', {}).items():
        labels = cell_labels(Path(path), stack)
        for vessel, (a,b,c,d) in source_boxes(labels).items():
            id = str(uuid.uuid5(uuid.NAMESPACE_URL, f"{params['identity']}:vessel:{channel}:{vessel}"))
            geometry = pixel_outline(labels[a:b,c:d] == vessel, a, c)
            yield dict(type='Feature', id=id, geometry=geometry, properties=dict(
                objectType='annotation', name=f'Vessel {vessel}', classification=dict(name='Vessel'),
                metadata={'Sandhill object':'vessel'},
                measurements={'Channel':int(channel), 'Vessel':int(vessel)}))


def cell_as_annotation(feature):
    properties = feature['properties']
    properties['objectType'] = 'annotation'
    metadata = properties.setdefault('metadata', {})
    metadata['Sandhill object'] = 'cell'
    nucleus = feature.pop('nucleusGeometry', None)
    if nucleus is not None:
        metadata['Sandhill nucleus'] = json.dumps(nucleus, separators=(',', ':'))


def export_counts(params, regions):
    source, imported = params.get('source'), params.get('imported')
    cells = 0
    if source:
        cells = sum(row['excluded'] != 'removed' for row in cell_rows(Path(source)/'cells.csv'))
    elif imported:
        with (Path(imported)/'objects.geojson').open() as stream:
            cells = sum(qupath_type(f) != 'annotation' for f in geo_features(json.load(stream)))
    vessels = 0
    if params['vessels'] and params.get('vessels_table'):
        with Path(params['vessels_table']).open(newline='') as stream:
            vessels = sum(row['field'] == params['field'] and not row['region'] and row['channel'] in params['vessels']
                          for row in csv.DictReader(stream))
    exclusions = sum(r['exclude'] for r in regions)
    return dict(cells=cells,vessels=vessels,regions=len(regions)-exclusions,exclusions=exclusions)


def qupath_export(params):
    source = params.get('source')
    if params['output'] is None:
        return export_counts(params, [r for r in params['regions'] if r['polygons']])
    imported_classes = {}
    if params.get('prior_annotations'):
        path = Path(params['prior_annotations'])/'objects.geojson'
        with path.open() as stream:
            imported_classes = {feature['id']:feature['properties'].get('classification')
                                for feature in geo_features(json.load(stream)) if qupath_type(feature) == 'annotation'}
    imported_classes.update(params['annotation_classes'])
    regions = [f for r in params['regions'] if (f := region_feature(r,imported_classes)) is not None]
    folder = Path(params['output'])
    cells, joined = {}, {}
    with ExitStack() as stack:
        vessels = list(qupath_vessels(params,stack))
    if source is not None:
        source = Path(source)
        with ExitStack() as stack:
            labels = cell_labels(source / 'cells.tif', stack)
            nuclei = cell_labels(source / 'nuclei.tif', stack)
            boxes = source_boxes(labels)
            carry = read_qupath_cells(source)
            for row in cell_rows(source / 'cells.csv'):
                if row['excluded'] == 'removed':
                    continue
                cell_id = int(row['cell'])
                a, b, c, d = boxes[cell_id]
                outline = mask_geometry(labels[a:b,c:d] == cell_id, a, c)
                nucleus = mask_geometry(nuclei[a:b,c:d] == cell_id, a, c)
                id = str(uuid.uuid5(uuid.NAMESPACE_URL, params['identity'] + ':' + row['cell']))
                data = sandhill_qupath_values(row)
                properties = dict(objectType='cell', measurements=data)
                classification = threshold_class(row, params.get('thresholds', []))
                if classification:
                    properties['classification'] = classification
                feature = dict(type='Feature', id=id, geometry=outline, properties=properties)
                if nucleus is not None:
                    feature['nucleusGeometry'] = nucleus
                saved_cell = carry.get(str(cell_id))
                if saved_cell:
                    prior = saved_cell['feature']
                    id = prior['id']
                    feature['id'] = id
                    if identical_qupath_outline(prior, labels, nuclei, boxes[cell_id], cell_id):
                        feature['geometry'] = prior['geometry']
                        feature.pop('nucleusGeometry', None)
                        if 'nucleusGeometry' in prior:
                            feature['nucleusGeometry'] = prior['nucleusGeometry']
                    original = prior['properties'].get('classification')
                    if original:
                        feature['properties']['classification'] = original
                    joined[id] = saved_cell.get('values', {})
                cells[id] = feature
    saved = params.get('imported')
    imported = {}
    if saved is not None:
        saved = Path(saved)
        with (saved / 'objects.geojson').open() as stream:
            imported = {item['id']: item for item in geo_features(json.load(stream)) if qupath_type(item) != 'annotation'}
        cells.update(imported)
        joined.update(load_qupath_table(saved / 'measurements.tsv', imported.keys()))
    if params.get('cells_as_annotations'):
        for feature in cells.values():
            cell_as_annotation(feature)
    with (folder / 'objects.geojson').open('w') as stream:
        json.dump(dict(type='FeatureCollection', features=regions + vessels + list(cells.values())), stream, allow_nan=False)
    write_qupath_table(folder, cells, joined, params['name'])
    if cells:
        with (folder/'measurements.tsv').open(newline='') as source, (folder/'cells.csv').open('w',newline='') as stream:
            tsv = csv.reader(source, delimiter='\t')
            csv.writer(stream).writerows(tsv)
    exclusions = sum(r['exclude'] for r in params['regions'] if r['polygons'])
    return {'cells':len(cells), 'vessels':len(vessels), 'regions':len(regions)-exclusions,'exclusions':exclusions}


def sandhill_qupath_values(row):
    return {key: float(value) for key, value in row.items()
            if key not in ('cell', 'excluded') and value}


def unchanged_qupath_values(incoming, table, saved, row, thresholds):
    current = sandhill_qupath_values(row)
    native = {key: str(value) for key, value in current.items()}
    prior = (saved or {}).get('feature', {}).get('properties', {})
    old_table = (saved or {}).get('values', {})
    props = incoming['properties']
    metadata = {'Image', 'Object ID', 'Object type', 'Classification'}
    extras = {k:v for k,v in table.items() if k not in metadata and v and v != native.get(k)}
    old_extras = {k:v for k,v in old_table.items() if k not in metadata and v and v != native.get(k)}
    expected = prior.get('classification') or threshold_class(row, thresholds)
    return (qupath_class(props) == qupath_class({'classification':expected}) and extras == old_extras
            and props.get('measurements', {}) in (current, prior.get('measurements', {})))


def read_qupath_cells(folder):
    path = folder/'qupath_cells.json'
    return json.loads(path.read_text()) if path.is_file() else {}


def match_qupath_changes(params):
    folder = Path(params['imported'])
    with (folder/'objects.geojson').open() as stream:
        imported = {f['id']:f for f in geo_features(json.load(stream)) if qupath_type(f) != 'annotation'}
    if params.get('dab'):
        # Compare like with like. The saved mask represents the nucleus alone.
        for obj in imported.values():
            obj['geometry'] = obj['nucleusGeometry']
    table = load_qupath_table(folder/'measurements.tsv', imported)
    imported_ids = set(imported)
    outputs = []
    known, overlaps = {}, {}
    if params['source']:
        source = Path(params['source'])
        saved = read_qupath_cells(source)
        with ExitStack() as stack:
            labels = cell_labels(source/'cells.tif', stack, params.get('dab'))
            nuclei = cell_labels(source/'nuclei.tif', stack, params.get('dab'))
            boxes = source_boxes(labels)
            for row in cell_rows(source/'cells.csv'):
                if row['excluded'] == 'removed':
                    continue
                cell = int(row['cell'])
                id = str(uuid.uuid5(uuid.NAMESPACE_URL, params['identity'] + ':' + row['cell']))
                prior = saved.get(row['cell'])
                if prior:
                    id = prior['feature']['id']
                known[id] = cell
                incoming = imported.get(id)
                if incoming:
                    if identical_qupath_outline(incoming, labels, nuclei, boxes[cell], cell):
                        values = table.get(id, {})
                        if not unchanged_qupath_values(incoming, values, prior, row, params.get('thresholds', [])):
                            outputs.append(dict(kind='qupath', change='measurements', cell=cell,
                                                feature=incoming, values=values))
                        imported.pop(id)
            for id, feature in imported.items():
                window = geometry_window(feature['geometry'], labels.shape)
                pixels = geometry_pixels(feature['geometry'], window)
                overlaps[id] = set(map(int, np.unique(labels[window][pixels]))) - {0}
    for id, cell in known.items():
        if params['complete'] and id not in imported_ids:
            outputs.append(dict(kind='remove', change='remove', cell=cell))
    for id, feature in imported.items():
        cell = known.get(id)
        outputs.append(dict(kind='qupath', change='reshape' if cell else 'draw',
                            **({'cell':cell} if cell else {}), feature=feature, values=table.get(id, {})))
    if params.get('dab') and outputs:
        if any(edit['change'] != 'draw' for edit in outputs):
            raise ValueError('A previously reviewed QuPath object changed. Undo its import or use a separate analysis to preserve the original grades.')
        return [dict(kind='qupath_group', change='draw', cells=[], changes=outputs)]
    return linked_qupath_changes(outputs, overlaps)


def linked_qupath_changes(edits, overlaps):
    # A split/merge may keep one UUID or replace them all. Infer the
    # operation only when changed outlines share pixels with edited labels.
    touches = {}
    for i, edit in enumerate(edits):
        if edit['change'] in ('reshape', 'draw'):
            labels = overlaps.get(edit['feature']['id'], set())
            for label in labels:
                touches.setdefault(label, set()).add(i)
        if edit['change'] in ('reshape', 'remove'):
            touches.setdefault(edit['cell'], set()).add(i)
    linked = defaultdict(set)
    for related in touches.values():
        # Draws near the same unchanged cell are independent and validation
        # will reject any actual overlap with that cell.
        if not any(edits[i]['change'] in ('reshape', 'remove') for i in related):
            continue
        for i in related:
            linked[i].update(related)
    emitted, results = set(), []
    for i, edit in enumerate(edits):
        if i in emitted:
            continue
        group, pending = set(), [i]
        while pending:
            j = pending.pop()
            if j not in group:
                group.add(j)
                pending.extend(linked[j] - group)
        emitted.update(group)
        if len(group) == 1:
            results.append(edit)
            continue
        children = [edits[j] for j in sorted(group)]
        targets = [e['cell'] for e in children if 'cell' in e]
        envelopes = sum(e['change'] != 'remove' for e in children)
        change = ('split' if len(targets) == 1 and envelopes > 1 else
                  'merge' if len(targets) > 1 and envelopes == 1 else 'reshape')
        results.append(dict(kind='qupath_group', change=change, cells=targets, changes=children))
    return results


def geometry_pixels(geometry, window):
    if not geometry:
        return np.zeros((window[0].stop-window[0].start,window[1].stop-window[1].start), bool)
    rings = geometry['coordinates']
    return polygon_pixels([rings] if geometry['type']=='Polygon' else rings, window)


def geometry_window(geometry, shape, previous=None):
    polygons = geometry['coordinates']
    rings = [polygons] if geometry['type']=='Polygon' else polygons
    vertices = np.concatenate([np.asarray(p[0]) for p in rings])
    lo = np.floor(vertices.min(axis=0)).astype(int)[::-1]
    hi = np.ceil(vertices.max(axis=0)).astype(int)[::-1]
    if previous:
        lo = np.minimum(lo, [p.start for p in previous])
        hi = np.maximum(hi, [p.stop for p in previous])
    return tuple(slice(max(0,a), min(n,b)) for a,b,n in zip(lo,hi,shape,strict=True))


def identical_qupath_outline(feature, cells, nuclei, bbox, cell):
    a,b,c,d = bbox
    old = (slice(a,b), slice(c,d))
    window = geometry_window(feature['geometry'], cells.shape, old)
    for geometry, mask in ((feature['geometry'], cells),(feature.get('nucleusGeometry'),nuclei)):
        if not np.array_equal(geometry_pixels(geometry, window), mask[window] == cell):
            return False
    return True


def apply_qupath_geometry(masks, bounds, feature, cell, removed):
    nuclei,cells = masks
    window = geometry_window(feature['geometry'], cells.shape, bounds.get(cell))
    outline = geometry_pixels(feature['geometry'], window)
    nucleus = geometry_pixels(feature.get('nucleusGeometry'), window)
    if np.any(nucleus & ~outline):
        raise ValueError('The QuPath nucleus must fit inside its cell outline.')
    for member, mask in ((outline,cells),(nucleus,nuclei)):
        view = mask[window]
        occupied = set(np.unique(view[member])) - {0, cell}
        if not occupied.issubset(removed):
            raise ValueError('A QuPath outline overlaps a different cell. Remove or reshape that cell first.')
        view[view == cell] = 0
        view[member] = cell
    if not np.any(cells[window] == cell):
        raise ValueError("A QuPath outline contains no pixel centers.")
    return window
