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
                    raise ValueError('The measurement table repeats an Object ID for this field.')
                table[id] = row
        return table


def qupath_type(feature):
    p = feature.get('properties') or {}
    return p.get('objectType', p.get('object_type', 'annotation'))


def qupath_import(params):
    with open(params['geojson'], encoding='utf-8-sig') as stream:
        features = geo_features(json.load(stream))
    if not features:
        raise ValueError('The QuPath export has no objects.')
    regions, cells, seen = [], {}, set()
    for feature in features:
        if feature.get('type') != 'Feature':
            raise ValueError('The QuPath export contains an invalid object.')
        properties = feature.get('properties') or {}
        feature['properties'] = properties
        kind = qupath_type(feature)
        shape = params['height'], params['width']
        polygons = polygon_geometry(feature['geometry'], shape)
        id = feature.get('id')
        if not id or id in ('PathAnnotationObject', 'PathCellObject'):
            id = str(uuid.uuid4())
            feature['id'] = id
        if not isinstance(id, str) or id in seen:
            raise ValueError('QuPath Object IDs must be unique.')
        seen.add(id)
        if kind == 'annotation':
            classification = properties.get('classification') or {}
            name = properties.get('name') or classification.get('name') or 'QuPath region ' + str(len(regions)+1)
            regions.append(dict(id=id, field=params['field'], name=name, polygons=polygons,
                                exclude=bool(properties.get('isLocked') and classification.get('name') == 'Excluded')
                                or classification.get('name') == 'Excluded' or params['exclude']))
        elif kind in ('cell', 'detection'):
            if feature.get('nucleusGeometry') is not None:
                polygon_geometry(feature['nucleusGeometry'], shape)
            cells[id] = feature
        else:
            raise ValueError('Choose cells, detections or annotated regions in QuPath.')
    table = load_qupath_table(params['measurements'], cells.keys())
    if params['measurements'] and cells and not table:
        raise ValueError('No Object IDs in the table match the cells in this field.')
    folder = Path(params['output'])
    with (folder / 'objects.geojson').open('w') as stream:
        json.dump(dict(type='FeatureCollection', features=features), stream, allow_nan=False)
    write_qupath_table(folder, cells, table, params['name'])
    return dict(regions=regions, cells=len(cells), joined=len(table))


def mask_geometry(mask, y, x):
    from shapely import box, union_all
    from shapely.geometry import mapping
    boxes = []
    for row, pixels in enumerate(mask):
        edges = np.flatnonzero(np.diff(np.pad(pixels, 1)))
        boxes.extend(box(x+left, y+row, x+right, y+row+1)
                     for left, right in zip(edges[::2], edges[1::2], strict=True))
    return mapping(union_all(boxes)) if boxes else None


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


def region_feature(region):
    polygons = []
    for p in region['polygons']:
        polygons.append([ring if ring[0] == ring[-1] else ring + [ring[0]] for ring in p['rings']])
    geometry = dict(type='Polygon', coordinates=polygons[0]) if len(polygons) == 1 else dict(
        type='MultiPolygon', coordinates=polygons)
    p = dict(objectType='annotation', name=region['name'])
    if region['exclude']:
        p['classification'] = dict(name='Excluded')
    return dict(type='Feature', id=region['id'], geometry=geometry, properties=p)


def write_qupath_table(folder, cells, joined, name):
    columns = ['Image', 'Object ID', 'Object type', 'Classification']
    rows = []
    for id, feature in cells.items():
        props = feature['properties']
        c = (props.get('classification') or {}).get('name', '')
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


def qupath_export(params):
    source = params.get('source')
    folder = Path(params['output'])
    regions = [region_feature(r) for r in params['regions']]
    cells, joined = {}, {}
    if source is not None:
        source = Path(source)
        with ExitStack() as stack:
            labels = cell_labels(source / 'cells.tif', stack)
            nuclei = cell_labels(source / 'nuclei.tif', stack)
            boxes = source_boxes(labels)
            for row in cell_rows(source / 'cells.csv'):
                if row['excluded'] == 'removed':
                    continue
                cell_id = int(row['cell'])
                a, b, c, d = boxes[cell_id]
                outline = mask_geometry(labels[a:b,c:d] == cell_id, a, c)
                nucleus = mask_geometry(nuclei[a:b,c:d] == cell_id, a, c)
                id = str(uuid.uuid5(uuid.NAMESPACE_URL, params['identity'] + ':' + row['cell']))
                data = {key: float(value) for key, value in row.items()
                        if key not in ('cell', 'excluded') and value}
                properties = dict(objectType='cell', measurements=data)
                feature = dict(type='Feature', id=id, geometry=outline, properties=properties)
                if nucleus is not None:
                    feature['nucleusGeometry'] = nucleus
                cells[id] = feature
    saved = params.get('imported')
    imported = {}
    if saved is not None:
        saved = Path(saved)
        with (saved / 'objects.geojson').open() as stream:
            imported = {item['id']: item for item in geo_features(json.load(stream)) if qupath_type(item) != 'annotation'}
        cells.update(imported)
        joined = load_qupath_table(saved / 'measurements.tsv', imported.keys())
    with (folder / 'objects.geojson').open('w') as stream:
        json.dump(dict(type='FeatureCollection', features=regions + list(cells.values())), stream, allow_nan=False)
    write_qupath_table(folder, cells, joined, params['name'])
    return len(cells)


def qupath_measures(params):
    """Convert per-object table columns to numeric measures for sample pooling."""
    import hashlib

    columns = {}
    rows = []
    for source in params['sources']:
        with open(source['table'], newline='') as stream:
            reader = csv.DictReader(stream, delimiter='\t')
            for row in reader:
                for column, cell in row.items():
                    if column in ('Image', 'Object ID', 'Object type', 'Classification'):
                        continue
                    v = number(cell)
                    if v is None:
                        continue
                    id = 'qupath_' + hashlib.sha256(column.encode()).hexdigest()[:16]
                    columns[id] = column
                    rows.append(dict(field=source['field'], sample=source['sample'], measure=id, value=v))
    groups = defaultdict(list)
    for row in rows:
        groups[row['field'], row['sample'], row['measure']].append(row['value'])
    with (Path(params['output']) / 'objects.csv').open('w', newline='') as stream:
        writer = csv.DictWriter(stream, ['field','sample','measure','value'])
        writer.writeheader()
        writer.writerows(rows)
    with (Path(params['output']) / 'object_fields.csv').open('w', newline='') as stream:
        writer = csv.DictWriter(stream, ['field','sample','measure','value','numerator','denominator','cells'])
        writer.writeheader()
        for (field,sample,id), values in groups.items():
            writer.writerow(dict(field=field, sample=sample, measure=id, value=float(np.median(values)), cells=len(values)))
    return [dict(id=id, label='QuPath · '+name, selected=False, pooling='median_object') for id, name in sorted(columns.items())]
