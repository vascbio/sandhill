"""Positive areas, vessel profiles and separate measurements of regions."""

import csv


AREA_LAYER = {'kind': 'finding'}


def prepared_field(field, entries, window, channels, sigma, context=None):
    expanded, core = halo(window, (field['height'], field['width']),
                          context or tuple(ceil(4*s) for s in sigma))
    raw = corrected_window(field, entries, channels, *expanded, AREA_LAYER)
    return {c: ndimage.gaussian_filter(v.astype(np.float64), sigma)[core]
            for c, v in raw.items()}


def region_polys(region):
    return [p['rings'] for p in region['polygons']]


def included_pixels(region, regions, window):
    if region['polygons']:
        return polygon_pixels(region_polys(region), window)
    return ~polygon_pixels([p for other in regions for p in region_polys(other)], window)


def tissue_sample_windows(length):
    # Sample native-resolution patches evenly across the axis. Small fields
    # use every pixel, while a large field needs at most eight patches per axis.
    edges = np.linspace(0, length, min(8, ceil(length / 32)) + 1, dtype=int)
    for start, stop in zip(edges[:-1], edges[1:], strict=True):
        width = min(32, stop - start)
        centre = (start + stop - width) // 2
        yield slice(centre, centre + width)


def tissue_values(field, entries, whole_field, sigma):
    if whole_field:
        return {}
    channels = field['channels']
    samples = {c: [] for c in channels}
    xs = list(tissue_sample_windows(field['width']))
    for y in tissue_sample_windows(field['height']):
        for x in xs:
            values = prepared_field(field, entries, (y, x), channels, sigma)
            for c, pixels in values.items():
                samples[c].append(pixels.ravel())
    result = {}
    for c, patches in samples.items():
        values = np.concatenate(patches)
        lo, hi = np.quantile(values, [.1, .99])
        if lo == hi:
            hi = np.max(values)
        # A uniform positive offset has no spatial evidence of tissue.
        if hi > lo:
            result[c] = float(lo + .03*(hi-lo))
    return result


def tissue_support(window, values, levels, whole):
    y, x = window
    shape = y.stop-y.start, x.stop-x.start
    if whole:
        return np.ones(shape, bool)
    mask = np.zeros(shape, bool)
    for c, level in levels.items():
        mask |= values[c] > level
    return mask


def eligible_window(field, window, values):
    mask = np.ones(next(iter(values.values())).shape, bool)
    for excluded in field['exclusions']:
        mask &= ~polygon_pixels(region_polys(excluded), window)
    return mask


def tissue_window(field, window, values, levels, whole):
    return tissue_support(window, values, levels, whole) & eligible_window(field, window, values)


def area_sigma(field, microns):
    sigma = tuple(microns / s for s in reversed(field['spacing']))
    if max(sigma) > 64:
        raise ValueError('This pixel size makes the area smoothing radius too large.')
    return sigma


def area_suggestions(params):
    by_channel = defaultdict(list)
    blinded = params['groups_hidden']
    marker_ids = {m['channel']: m for m in params['markers']}
    for field in params['fields']:
        with ExitStack() as stack:
            entries = get_entries(field['planes'], stack)
            sigma = area_sigma(field, params['settings']['smoothing_um'])
            levels = tissue_values(field, entries, params['settings']['whole_field'], sigma)
            # Sample all active channels in the same window, retaining the
            # region exclusions used by the full-resolution measurement.
            shape = field['height'], field['width']
            ys = np.linspace(0, shape[0]-1, min(shape[0], 128), dtype=int)
            xs = np.linspace(0, shape[1]-1, min(shape[1], 128), dtype=int)
            for y, x in area_windows(shape):
                iy = ys[(ys >= y.start) & (ys < y.stop)]
                ix = xs[(xs >= x.start) & (xs < x.stop)]
                if not len(iy) or not len(ix):
                    continue
                values = prepared_field(field, entries, (y,x), field['channels'], sigma)
                grid = np.ix_(iy-y.start, ix-x.start)
                tissue = tissue_window(field, (y,x), values, levels, params['settings']['whole_field'])[grid]
                for channel, source in field['measured'].items():
                    if np.any(tissue):
                        points = np.column_stack([np.broadcast_to(ix, tissue.shape)[tissue],
                                                  np.broadcast_to(iy[:, None], tissue.shape)[tissue]])
                        by_channel[int(channel)].append((field, values[source][grid][tissue], points))
    answers = []
    for channel, marker in marker_ids.items():
        data = by_channel[channel]
        samples = [row for row in data if row[0]['role'] == 'sample']
        controls = [row for row in data if row[0]['role'] in ('no_primary', 'isotype')]
        def pooled(rows):
            return np.concatenate([v for _, v, _ in rows]) if rows else np.array([])
        values, control = pooled(samples), pooled(controls)
        if control.size:
            cutoff, method, weak = float(np.quantile(control, .99)), 'control', len(control) < 200
        elif values.size:
            log_cut, separation = otsu(log_intensity(values))
            cutoff = float(np.sign(log_cut)*np.expm1(abs(log_cut))) if log_cut is not None else float(values[0])
            above = np.mean(values > cutoff)
            method, weak = 'otsu', separation < .65 or min(above, 1-above) < .05
        else:
            cutoff, method, weak = None, 'manual', True
        line = next((row['value'] for row in params['thresholds'] if row['channel'] == channel and row['method'] == 'manual'), cutoff)
        def histogram(data):
            transformed = log_intensity(data)
            if not transformed.size:
                return dict(edges=[], counts=[], pixels=0, positive=0)
            counts, edges = np.histogram(transformed, bins=48)
            return dict(edges=edges.tolist(), counts=counts.tolist(), pixels=len(data),
                        positive=int(np.count_nonzero(data > line)))
        groups = {}
        if not blinded:
            for group in sorted({f['group'] for f, _, _ in samples if f['group'] is not None}):
                groups[group] = histogram(pooled([row for row in samples if row[0]['group'] == group]))
        examples = []
        if line is not None:
            for above in (False, True):
                nearest = {}
                for field, data, points in samples:
                    candidates = np.flatnonzero((data > line) == above)
                    if not len(candidates):
                        continue
                    i = candidates[np.argmin(abs(data[candidates] - line))]
                    name, value = field['blind'] if blinded else field['sample'], float(data[i])
                    hit = (abs(value-line), dict(field=field['id'], sample=name, value=value,
                                                 x=int(points[i, 0]), y=int(points[i, 1]), above=above))
                    if name not in nearest or hit[0] < nearest[name][0]:
                        nearest[name] = hit
                examples.extend(row for _, row in sorted(nearest.values(), key=lambda hit: hit[0])[:3])
        counts = defaultdict(int)
        for field, values_in_field, _ in controls:
            counts[field['id']] += len(values_in_field)
        answers.append(dict(channel=channel, label=marker['label'], suggestion=cutoff, method=method,
                            weak=bool(weak), histogram=histogram(values), control_histogram=histogram(control),
                            control_pixels=len(control), control_fields=dict(counts),
                            examples=examples, groups=groups, control_level=cutoff if control.size else None))
    return answers


def vessel_profiles(folder, signal, domain, eligibility, coverage, spacing, settings, labels_out, rings_out):
    shape = signal.shape
    pixel = np.prod(spacing)
    if max(settings['close_gap_um']/2, settings['ring_um'])/min(spacing) > 64:
        raise ValueError('The closing or coverage radius is too large for this pixel size.')
    close = ellipse(settings['close_gap_um']/2, spacing)
    padding = tuple(n-1 for n in close.shape)
    closed = area_mask(folder, 'closed', shape)
    for window in area_windows(shape):
        expanded, core = halo(window, shape, padding)
        # Pad the field exterior for a closing that preserves foreground
        # against field and region boundaries.
        image = np.pad(signal[expanded], tuple((p,p) for p in padding), mode='edge')
        smooth = ndimage.binary_closing(image, structure=close)
        core = tuple(slice(s.start+p, s.stop+p) for s, p in zip(core, padding, strict=True))
        closed[window] = smooth[core] & domain[window]

    def enclosed(holes, hole_ids):
        inside = holes.sizes > 0
        inside[holes.edge] = False
        for window in area_windows(shape):
            ids = hole_ids(window)
            inside[np.unique(ids[~eligibility[window]])] = False
        return inside

    holes = AreaComponents(folder, shape, lambda w: ~closed[w], diagonals=False)
    inside = enclosed(holes, holes.read)
    small = inside & (holes.sizes*pixel <= settings['fill_hole_um2'])
    for window in area_windows(shape):
        closed[window] |= small[holes.read(window)]
    holes.close()
    profiles = AreaComponents(folder, shape, lambda w: closed[w])
    keep = (profiles.sizes > 0) & (profiles.sizes*pixel >= settings['min_vessel_um2'])
    ordered = np.zeros(len(keep), np.uint32)
    chosen = np.flatnonzero(keep)
    if len(chosen) > 1_000_000:
        raise ValueError('There are too many vessel profiles to measure within the memory limit.')
    ordered[chosen] = np.arange(1, len(chosen)+1)
    for window in area_windows(shape):
        labels_out[window] = ordered[profiles.read(window)]
    sizes = profiles.sizes[chosen] * pixel
    profiles.close()

    holes = AreaComponents(folder, shape, lambda w: labels_out[w] == 0, diagonals=False)
    inside = enclosed(holes, holes.read)
    neighbours = defaultdict(set)
    hulls = {}
    ring_size = np.zeros(len(chosen)+1, dtype=np.uint64)
    ring_hits = np.zeros_like(ring_size)
    ring = ellipse(settings['ring_um'], spacing) if coverage is not None else np.ones((1,1), bool)
    padding = tuple(max(1, n//2) for n in ring.shape)
    for window in area_windows(shape):
        expanded, core = halo(window, shape, padding)
        around = labels_out[expanded]
        local = around[core]
        y, x = window
        local_holes = holes.read(expanded)
        h, w = around.shape
        for dy, dx in ((1,0), (-1,0), (0,1), (0,-1)):
            y0, y1 = max(0,-dy), min(h,h-dy)
            x0, x1 = max(0,-dx), min(w,w-dx)
            a = around[y0:y1,x0:x1]
            b = local_holes[y0+dy:y1+dy,x0+dx:x1+dx]
            use = (a > 0) & inside[b]
            for vessel, hole in np.unique(np.column_stack((a[use],b[use])), axis=0):
                neighbours[hole].add(vessel)
        ids, indexed = np.unique(local, return_inverse=True)
        indexed = indexed.reshape(local.shape) + (ids[0] != 0)
        mapping = ids[ids != 0]
        for index, box in enumerate(ndimage.find_objects(indexed)):
            i = mapping[index]
            ys, xs = box
            part = local[box] == i
            yy = np.flatnonzero(np.any(part, axis=1))
            span = part[yy]
            ends = np.concatenate((np.column_stack((yy, np.argmax(span, axis=1))),
                                   np.column_stack((yy, span.shape[1]-1-np.argmax(span[:, ::-1], axis=1)))))
            ends += [y.start + ys.start, x.start + xs.start]
            hulls[i] = hull_points(np.unique(np.vstack((hulls.get(i, np.empty((0,2))), ends)), axis=0))
        if coverage is not None:
            covered = coverage[window]
            allowed = domain[window] & (local == 0) & ~inside[local_holes[core]]
            for i in np.unique(around):
                if i == 0:
                    continue
                around_i = around == i
                yy, xx = np.where(around_i)
                yr = slice(max(0, yy.min()-padding[0]), min(h, yy.max()+padding[0]+1))
                xr = slice(max(0, xx.min()-padding[1]), min(w, xx.max()+padding[1]+1))
                dilated = np.zeros((h,w), bool)
                dilated[yr,xr] = ndimage.binary_dilation(around_i[yr,xr], structure=ring)
                band = dilated[core] & allowed
                ring_size[i] += np.count_nonzero(band)
                ring_hits[i] += np.count_nonzero(band & covered)
                current = rings_out[window]
                current[band & (current == 0)] = i
    lumens = defaultdict(float)
    for hole, neighbours_in_hole in neighbours.items():
        if len(neighbours_in_hole) == 1:
            lumens[next(iter(neighbours_in_hole))] += float(holes.sizes[hole]*pixel)
    holes.close()
    touches = defaultdict(list)
    for edge, strip in [('top', labels_out[0]), ('left', labels_out[:,0]),
                        ('bottom', labels_out[-1]), ('right', labels_out[:,-1])]:
        for label in np.unique(strip):
            if label:
                touches[label].append(edge)
    rows = []
    for i, size in enumerate(sizes, 1):
        fraction = float(ring_hits[i]/ring_size[i]) if ring_size[i] else None
        edges = touches[i]
        home = hulls[i].min(axis=0).astype(int)
        rows.append(dict(vessel=i, edges=','.join(edges), counted=not any(e in edges for e in ('bottom','right')),
                         block=f'{home[1]//2048},{home[0]//2048}', area_um2=float(size), diameter_um=float(2*np.sqrt(size/np.pi)),
                         longest_um=longest_width(hulls[i], spacing), lumen_um2=lumens.get(i),
                         ring_um2=float(ring_size[i]*pixel) if coverage is not None else None,
                         ring_positive_um2=float(ring_hits[i]*pixel) if coverage is not None else None,
                         ring_fraction=fraction, covered=(fraction >= settings['covered_fraction'])
                         if fraction is not None else None))
    return rows


def prepare_area_blocks(params, shape, lines, folder):
    import resource
    field, settings = params['field'], params['settings']
    work = Path(params['checkpoint'])
    progress_path = work/'progress.json'
    names = ['tissue','eligible']+['positive-'+c for c in lines]
    data = {}
    completed = []
    if progress_path.is_file() and all((work/(name+'.npy')).is_file() for name in names):
        status = json.loads(progress_path.read_text())
        completed = status['blocks']
        data = {name:np.load(work/(name+'.npy'),mmap_mode='r+',allow_pickle=False) for name in names}
    if not data:
        data = {name:area_mask(work,name,shape) for name in names}
    resumed = len(completed)
    blocks = list(area_windows(shape, 2048))
    def publish(state):
        memory = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
        if sys.platform != 'darwin':
            memory *= 1024
        status = dict(phase=state,field=field['id'],completed=len(completed),total=len(blocks),
                      resumed=resumed,blocks=completed, block_pixels=2048, overlap_um=64,
                      peak_memory_bytes=memory)
        for name in (progress_path,Path(params['progress'])):
            temporary = name.with_suffix('.new')
            temporary.write_text(json.dumps(status))
            os.replace(temporary,name)
        return status
    publish('preparing')
    if resumed < len(blocks):
        with ExitStack() as stack:
            entries = get_entries(field['planes'], stack)
            sigma = area_sigma(field, settings['smoothing_um'])
            context = tuple(max(ceil(4*s),ceil(32/d)) for s,d in zip(sigma,reversed(field['spacing'])))
            estimated_bytes = math.prod(512+2*p for p in context) * 24 * len(field['channels'])
            if max(context) > 1024 or estimated_bytes > 2 * 1024**3:
                raise ValueError('The physical overlap is too large for this pixel size.')
            thresholds = tissue_values(field, entries, settings['whole_field'], sigma)
            for y,x in blocks[resumed:]:
                active = 0
                for part in area_windows((y.stop-y.start,x.stop-x.start), 512):
                    window = tuple(slice(w.start+offset.start,w.stop+offset.start)
                                   for w,offset in zip(part,(y,x),strict=True))
                    values = prepared_field(field,entries,window,field['channels'],sigma,context)
                    data['eligible'][window] = eligible_window(field,window,values)
                    tissue = tissue_support(window,values,thresholds,settings['whole_field']) & data['eligible'][window]
                    data['tissue'][window] = tissue
                    active += int(np.count_nonzero(tissue))
                    if not np.any(tissue):
                        for c in lines:
                            data['positive-'+c][window] = False
                        continue
                    for c,line in lines.items():
                        data['positive-'+c][window] = (values[field['measured'][c]] > line) & tissue
                for mask in data.values():
                    mask.flush()
                completed.append(dict(x=x.start,y=y.start,width=x.stop-x.start,height=y.stop-y.start,tissue_pixels=active))
                publish('preparing')
    # Components use all the prepared blocks. Work copies spare the
    # checkpoint when a later pass removes small or out-of-region pieces.
    for name in names:
        output = area_mask(folder,name,shape)
        for window in area_windows(shape):
            output[window] = data[name][window]
    return publish('joining')


def measure_field(params):
    field, settings = params['field'], params['settings']
    folder = Path(params['output'])
    shape = field['height'], field['width']
    spacing = tuple(reversed(field['spacing']))
    pixel = float(np.prod(spacing))
    choices = params['choices']
    lines = {str(t['channel']): t['value'] for t in params['thresholds']}
    # Reserve room for the disk-backed masks and the possible label and ring
    # layers. Memory use is governed by the block size and label summaries.
    disk = shutil.disk_usage(folder)
    stored = (1 + len(lines) + 4*sum(m['vessels']*(1+(m['coverage'] is not None)) for m in choices))
    needed = (stored + len(lines) + 20) * shape[0] * shape[1]
    if disk.free < min(20_000_000_000, disk.total//10) + needed:
        raise ValueError('There is not enough free disk space for area measurement masks.')
    progress = prepare_area_blocks(params, shape, lines, folder)
    tissue = np.load(folder/'tissue.npy',mmap_mode='r+',allow_pickle=False)
    eligible = np.load(folder/'eligible.npy',mmap_mode='r+',allow_pickle=False)
    signals = {c:np.load(folder/('positive-'+c+'.npy'),mmap_mode='r+',allow_pickle=False) for c in lines}
    fields, vessels = [], []
    for region in field['regions'] + [None]:
        for c, mask in signals.items():
            if region is not None:
                mask = area_mask(folder, 'region-positive-'+c, shape)
                for window in area_windows(shape):
                    mask[window] = signals[c][window] & included_pixels(region, field['regions'], window)
        if region is None:
            domain, positive, allowed = tissue, signals, eligible
        else:
            domain = area_mask(folder, 'region-tissue', shape)
            allowed = area_mask(folder, 'region-eligible', shape)
            for window in area_windows(shape):
                selected = included_pixels(region, field['regions'], window)
                domain[window] = tissue[window] & selected
                allowed[window] = eligible[window] & selected
            positive = {c: np.load(folder / ('region-positive-'+c+'.npy'), mmap_mode='r+') for c in lines}
        # The phase 3 vessel floor applies to closed profiles independently
        # of the positive-area speck floor. Compute profiles first.
        area = float(sum(np.count_nonzero(domain[w]) for w in area_windows(shape)) * pixel)
        common = dict(field=field['id'], sample=field['sample'], region=region['id'] if region else None,
                      region_name=region['name'] if region else None)
        for m in choices:
            if not m['vessels']:
                continue
            c = str(m['channel'])
            coverage = positive.get(str(m['coverage']))
            with tempfile.TemporaryDirectory(prefix='profiles-', dir=folder) as scratch:
                masks = folder if region is None else Path(scratch)
                labels = area_mask(masks, 'vessels-'+c, shape, '<u4')
                rings = area_mask(masks, 'rings-'+c, shape, '<u4') if coverage is not None else None
                rows = vessel_profiles(Path(scratch), positive[c], domain, allowed, coverage, spacing, settings, labels, rings)
                if region is None:
                    save_area_layer(folder, 'vessels-'+c, labels)
                    if rings is not None:
                        save_area_layer(folder, 'rings-'+c, rings)
                del labels, rings
            vessels.extend(dict(common, channel=m['channel'], coverage_channel=m['coverage'], **row) for row in rows)
        fields.append(dict(common, channel=None, tissue_um2=area, positive_um2=None, positive_fraction=None))
        for c, mask in positive.items():
            filter_components(folder, mask, ceil(settings['min_positive_um2']/pixel))
            above = float(sum(np.count_nonzero(mask[w]) for w in area_windows(shape)) * pixel)
            fields.append(dict(common, channel=int(c), tissue_um2=area, positive_um2=above,
                               positive_fraction=above/area if area else None))
        if region is not None:
            del domain, positive, mask, allowed
            for name in ['region-tissue', 'region-eligible']+['region-positive-'+c for c in lines]:
                (folder / (name+'.npy')).unlink()
    save_area_layer(folder, 'tissue', tissue)
    for c, mask in signals.items():
        save_area_layer(folder, 'positive-'+c, mask)
    (folder / 'eligible.npy').unlink()
    if (folder / 'components.npy').exists():
        (folder / 'components.npy').unlink()
    import resource
    memory = resource.getrusage(resource.RUSAGE_SELF).ru_maxrss
    progress['peak_memory_bytes'] = memory if sys.platform == 'darwin' else memory*1024
    return dict(fields=fields, vessels=vessels, progress=progress)


def save_area_layer(folder, name, mask):
    label_file(folder / (name+'.tif'), mask)
    (folder / (name+'.npy')).unlink()


def tissue_preview(params):
    field, settings = params['field'], params['settings']
    folder = Path(params['output'])
    shape = field['height'], field['width']
    needed = 2 * math.prod(shape)
    if not disk_space(folder,needed)['can_prepare']:
        raise ValueError('There is not enough free disk space for the tissue preview.')
    mask = area_mask(folder, 'tissue', shape)
    blocks, pixels = [], 0
    with ExitStack() as stack:
        entries = get_entries(field['planes'], stack)
        sigma = area_sigma(field,settings['smoothing_um'])
        levels = tissue_values(field, entries, settings['whole_field'], sigma)
        for y,x in area_windows(shape,2048):
            active = 0
            for yy,xx in area_windows((y.stop-y.start,x.stop-x.start)):
                window = (slice(y.start+yy.start,y.start+yy.stop),slice(x.start+xx.start,x.start+xx.stop))
                values = prepared_field(field,entries,window,field['channels'],sigma)
                tissue = tissue_window(field,window,values,levels,settings['whole_field'])
                mask[window] = tissue
                active += int(np.count_nonzero(tissue))
            pixels += active
            blocks.append(dict(x=x.start,y=y.start,width=x.stop-x.start,height=y.stop-y.start,tissue_pixels=active))
    save_area_layer(folder,'tissue',mask)
    return dict(tissue_pixels=pixels, tissue_um2=pixels*math.prod(field['spacing']), blocks=blocks)


def draft_area_tile(params):
    field, settings = params['field'], params['settings']
    channel = field['measured'][str(params['channel'])]
    y, x, scale = params['y'],params['x'],params['scale']
    h, w = params['height'],params['width']
    raw_y = y+np.arange(-1,h+1)*scale
    raw_x = x+np.arange(-1,w+1)*scale
    ys, xs = np.clip(raw_y,0,field['height']-1),np.clip(raw_x,0,field['width']-1)
    sample = np.zeros((h+2,w+2),bool)
    sigma = area_sigma(field,settings['smoothing_um'])
    with ExitStack() as stack:
        entries = get_entries(field['planes'],stack)
        levels = tissue_values(field, entries, settings['whole_field'], sigma)
        for a,b in area_windows(sample.shape,max(1,512//scale)):
            yy,xx = ys[a],xs[b]
            window = slice(int(yy[0]),int(yy[-1])+1),slice(int(xx[0]),int(xx[-1])+1)
            data = prepared_field(field,entries,window,field['channels'],sigma)
            mask = tissue_window(field,window,data,levels,settings['whole_field'])
            binary = (data[channel] > params['value']) & mask
            sample[a,b] = binary[np.ix_(yy-yy[0],xx-xx[0])]
    sample[(raw_y<0)|(raw_y>=field['height'])] = False
    sample[:,(raw_x<0)|(raw_x>=field['width'])] = False
    (sample & ~ndimage.binary_erosion(sample))[1:-1,1:-1].astype('<u4').tofile(params['output'])
    return None


def square_vessels(params):
    with ExitStack() as stack:
        masks = {}
        for item in params['squares']:
            path = Path(item['source'])
            if path not in masks:
                masks[path] = cell_labels(path, stack)
            square = item['square']
            left, top, right, bottom = square['pixels']
            mask = masks[path]
            ids = set()
            for ys,xs in area_windows((bottom-top,right-left)):
                patch = mask[top+ys.start:top+ys.stop,left+xs.start:left+xs.stop]
                ids.update(map(int,np.unique(patch)))
            ids.discard(0)
            cut = (set(map(int,np.unique(mask[bottom-1,left:right]))) |
                   set(map(int,np.unique(mask[top:bottom,right-1])))) & ids
            details = {k:item[k] for k in ('square','field_name','region_name')}
            yield item,details,ids-cut,cut


def vessel_square_counts(params):
    coverage = None
    if params['vessels_table'] is not None:
        coverage = defaultdict(dict)
        fields = {item['square']['field'] for item in params['squares']}
        with open(params['vessels_table'],newline='') as stream:
            for row in csv.DictReader(stream):
                if row['field'] in fields and not row['region'] and int(row['channel']) == params['channel']:
                    if row['covered']:
                        coverage[row['field']][int(row['vessel'])] = row['covered'].casefold() == 'true'
    rows = []
    for _, detail, ids, cut in square_vessels(params):
        values = coverage[detail['square']['field']] if coverage is not None else None
        covered = sum(values.get(i,False) for i in ids) if values is not None else None
        judged = sum(i in values for i in ids) if values is not None else None
        rows.append(dict(detail,vessels=len(ids),edge_excluded=len(cut),covered=covered,coverage_measured=judged))
    return rows


def vessel_hand_counts(params):
    rows = []
    for item,detail,ids,cut in square_vessels(params):
        sandhill = len(ids)
        hand = len(item['marks'])
        difference = sandhill-hand
        rows.append(dict(detail,marks=item['marks'],sandhill=sandhill,by_hand=hand,edge_excluded=len(cut),
                         difference=difference,difference_fraction=difference/hand if hand else None,
                         within_15_percent=100*abs(difference) <= 15*hand,excluded_vessel_ids=sorted(cut)))
    return rows


def area_overlay(params):
    y, x, scale = params['y'], params['x'], params['scale']
    height, width = params['height'], params['width']
    out = np.zeros((height, width), dtype='<u4')
    with ExitStack() as stack:
        mask = cell_labels(params['mask'], stack)
        if params.get('edge'):
            area_edge(params, mask, out)
            out.tofile(params['output'])
            return
        batch = max(1, 512//scale)
        for ys, xs in area_windows(out.shape, batch):
            yr = slice(y+ys.start*scale, y+(ys.stop-1)*scale+1)
            xr = slice(x+xs.start*scale, x+(xs.stop-1)*scale+1)
            out[ys,xs] = mask[yr,xr][::scale,::scale]
    out.tofile(params['output'])


def area_edge(params, mask, out):
    scale, x, y = params['scale'], params['x'], params['y']
    # One output pixel of context prevents tile seams from becoming edges.
    h, w = out.shape
    ys = np.clip(y + np.arange(-1,h+1)*scale, 0, mask.shape[0]-1)
    xs = np.clip(x + np.arange(-1,w+1)*scale, 0, mask.shape[1]-1)
    sample = np.zeros((h+2,w+2), bool)
    for a,b in area_windows(sample.shape, max(1,512//scale)):
        yy,xx = ys[a],xs[b]
        sample[a,b] = mask[int(yy[0]):int(yy[-1])+1,int(xx[0]):int(xx[-1])+1][np.ix_(yy-yy[0],xx-xx[0])]
    if y == 0:
        sample[0] = False
    if x == 0:
        sample[:,0] = False
    if y+h*scale >= mask.shape[0]:
        sample[-1] = False
    if x+w*scale >= mask.shape[1]:
        sample[:,-1] = False
    out[:] = (sample & ~ndimage.binary_erosion(sample))[1:-1,1:-1]


def area_tables(params):
    folder = Path(params['output'])
    fields, vessels = [], []
    for path in params['partials']:
        with open(path) as stream:
            result = json.load(stream)
        fields.extend(result['fields'])
        vessels.extend(result['vessels'])
    identity = ['field','sample','region','region_name']
    field_cols = identity + ['channel','tissue_um2','positive_um2','positive_fraction']
    vessel_cols = identity + ['channel','coverage_channel','vessel','area_um2','diameter_um','longest_um','lumen_um2',
                             'ring_um2','ring_positive_um2','ring_fraction','covered','edges','counted','block']
    by_field = defaultdict(list)
    for row in vessels:
        by_field[row['field'],row['region'],row['channel']].append(row)
    labels = {row['channel']: row['label'] for row in params['markers']}
    choices = {row['channel']: row for row in params['choices']}
    sizes = {'vessel_size': ('area_um2', 'vessel area (µm²)'),
             'vessel_diameter': ('diameter_um', 'equivalent diameter (µm)'),
             'vessel_width': ('longest_um', 'longest width (µm)'),
             'vessel_lumen': ('lumen_um2', 'lumen area (µm²)'),
             'ring_coverage': ('ring_fraction', 'median ring coverage')}
    measures, rows = {}, []
    for row in fields:
        c = row['channel']
        area = row['tissue_um2']
        def add(id, label, value, numerator, denominator, *, selected=False, pooling='ratio', column=None):
            measures[id] = dict(id=id, label=label, selected=selected, pooling=pooling,
                                vessel_column=column, channel=c)
            rows.append(dict({k:row[k] for k in identity}, measure=id, value=value,
                             numerator=numerator, denominator=denominator, cells=0))
        if c is None:
            add('tissue_area', 'Tissue area (µm²)', area, area, 1, pooling='sum')
            continue
        label = labels[c]
        positive = row['positive_um2']
        choice = choices[c]
        if choice.get('positive_area', True):
            add(f'area_fraction_{c}', f'{label}-positive area share', row['positive_fraction'], positive, area, selected=True)
            add(f'positive_area_{c}', f'{label}-positive area (µm²)', positive, positive, 1, pooling='sum')
        if not choice['vessels']:
            continue
        candidates = by_field[row['field'],row['region'],c]
        profiles = [v for v in candidates if v['counted']]
        edge_excluded = len(candidates)-len(profiles)
        add(f'vessel_edge_excluded_{c}', f'{label} vessels left out at counting edges',
            edge_excluded, edge_excluded, 1, pooling='sum')
        count = len(profiles)
        sqmm = area / 1e6
        add(f'vessel_count_{c}', f'{label} vessel count', count, count, 1, pooling='sum')
        add(f'vessel_density_{c}', f'{label} vessel density (per mm²)', count/sqmm if sqmm else None,
            count, sqmm, selected=True)
        if choice['coverage'] is not None:
            coverage = [v['covered'] for v in profiles if v['covered'] is not None]
            add(f'vessels_covered_{c}', f'{label} vessels covered by {labels[choice["coverage"]]}',
                sum(coverage)/len(coverage) if coverage else None, sum(coverage), len(coverage), selected=True)
        for id, (column, title) in sizes.items():
            if id == 'ring_coverage' and choice['coverage'] is None:
                continue
            values = [v[column] for v in profiles if v[column] is not None
                      and (id == 'ring_coverage' or not v['edges'])]
            add(f'{id}_{c}', f'{label} {title}', float(np.median(values)) if values else None,
                None, None, pooling='median_vessel', column=column)
    for name, columns, data in [
        ('areas', field_cols, fields), ('vessels', vessel_cols, vessels),
        ('comparison_fields', identity+['measure','value','numerator','denominator','cells'], rows),
    ]:
        with (folder/(name+'.csv')).open('w', newline='') as stream:
            writer = csv.DictWriter(stream, columns)
            writer.writeheader()
            writer.writerows(data)
    return dict(measures=list(measures.values()), edge_excluded=[
        {k: row[k] for k in ('field','sample','region','measure','value')}
        for row in rows if row['measure'].startswith('vessel_edge_excluded_')
    ])
