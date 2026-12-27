"""The tissue that areas are a share of: one mask for a whole field.

The picture smoothed by `tissue_smoothing_um` says where there is tissue, so
that the dim tissue between nuclei counts. Such a picture reaches past the
tissue's true edge, by almost twice its σ, so within that reach the picture
smoothed by `smoothing_um` draws the edge. It is worked out on bins of about
1 µm (a pixel, when that is larger), for a pixel of any size, and kept in a
file: the preview, the lines, the outlines and the measurement read the same
mask, and no block of a large picture has a tissue of its own.
"""

from math import floor


BIN_UM = 1
# The edge goes where most of the places within this σ are above the
# background, so specks on the glass don't move it.
TISSUE_EDGE_UM = 3
# How far the large smoothing reaches past an edge, in its own σ.
TISSUE_REACH = 2
# A field that is tissue all over has no glass to set the line of the smoothed
# picture by. Where this share of the places around are above the background
# without it, they are tissue too.
TISSUE_SOLID = .7
# The least rise above the glass, in grey levels. In a channel with next to no
# signal 3% of the range is less than the tiles of a stitched 8-bit slide
# differ by on bare glass, and whole tiles became tissue. It does next to
# nothing at 12 or 16 bits, and pictures of decimal numbers have no such level.
TISSUE_RISE = .25


def tissue_level(values, least):
    lo, hi = np.quantile(values, [.1, .99])
    if lo == hi:
        hi = np.max(values)
    # A uniform positive offset has no spatial evidence of tissue.
    return float(lo + max(least, .03*(hi-lo))) if hi > lo else None


def tissue_sample_windows(shape):
    # Evenly spread over the field. A field of up to 2,048 bins a side is
    # read whole.
    def along(length):
        edges = np.linspace(0, length, min(16, ceil(length/128))+1, dtype=int)
        for start, stop in zip(edges[:-1], edges[1:], strict=True):
            width = min(128, stop-start)
            first = (start+stop-width)//2
            yield slice(int(first), int(first+width))
    xs = list(along(shape[1]))
    return [(y, x) for y in along(shape[0]) for x in xs]


def binned(values, step):
    starts = [np.arange(0, n, s) for n, s in zip(values.shape, step, strict=True)]
    counts = [np.diff(np.append(a, n)) for a, n in zip(starts, values.shape, strict=True)]
    total = np.add.reduceat(np.add.reduceat(values, starts[0], axis=0), starts[1], axis=1)
    return total / np.outer(*counts)


def within(mask, radius, spacing):
    """The places no farther than `radius` from the mask."""
    if not np.any(mask):
        return np.zeros(mask.shape, bool)
    return ndimage.distance_transform_edt(~mask, sampling=spacing) <= radius


class Tissue:
    """Reads the kept mask in the picture's own pixels."""

    def __init__(self, field, settings, entries, stack):
        self.whole = settings['whole_field']
        self.step = tissue_bins(field)[0]
        if self.whole:
            return
        path = Path(field['tissue'])
        if not path.is_file():
            build_tissue(field, settings, entries, path)
        self.mask = cell_labels(path, stack)

    def read(self, window):
        if self.whole:
            return np.ones([s.stop-s.start for s in window], bool)
        rows, cols = (np.arange(s.start, s.stop)//n for s, n in zip(window, self.step, strict=True))
        part = self.mask[int(rows[0]):int(rows[-1])+1, int(cols[0]):int(cols[-1])+1] != 0
        return part[np.ix_(rows-rows[0], cols-cols[0])]


def tissue_bins(field):
    spacing = tuple(reversed(field['spacing']))
    step = tuple(max(1, floor(BIN_UM/s + 1e-6)) for s in spacing)
    shape = tuple(ceil(n/s) for n, s in zip((field['height'], field['width']), step, strict=True))
    return step, shape, tuple(s*n for s, n in zip(spacing, step, strict=True))


def build_tissue(field, settings, entries, path):
    step, shape, spacing = tissue_bins(field)
    channels = field['channels']
    if not disk_space(path.parent, math.prod(shape)*(4*len(channels)+2))['can_prepare']:
        raise ValueError('There is not enough free disk space to find the tissue.')
    large = settings['tissue_smoothing_um']
    sigmas = [tuple(um/s for s in spacing) for um in (settings['smoothing_um'], large, TISSUE_EDGE_UM)]
    fine, coarse, edge = sigmas
    with tempfile.TemporaryDirectory(prefix='tissue-', dir=path.parent) as scratch:
        folder = Path(scratch)
        bins = {c: area_mask(folder, f'bins-{c}', shape, '<f4') for c in channels}
        size = tuple(field[k] for k in ('height', 'width'))
        for part in area_windows(shape, max(1, 1024//max(step))):
            window = tuple(slice(s.start*n, min(s.stop*n, full))
                           for s, n, full in zip(part, step, size, strict=True))
            raw = corrected_window(field, entries, channels, *window, AREA_LAYER)
            for c, values in raw.items():
                bins[c][part] = binned(values.astype(np.float64), step)

        def smoothed(c, window, sigma):
            expanded, core = halo(window, shape, tuple(ceil(4*s) for s in sigma))
            return ndimage.gaussian_filter(bins[c][expanded].astype(np.float64), sigma)[core]

        def least(c):
            stored = plane_data(field, field['planes'][c], entries[c], AREA_LAYER, slice(0, 1), slice(0, 1))
            return TISSUE_RISE if stored.dtype.kind in 'biu' else 0

        samples = tissue_sample_windows(shape)
        levels = {(c, i): tissue_level(np.concatenate([smoothed(c, w, sigma).ravel() for w in samples]), least(c))
                  for c in channels for i, sigma in enumerate((fine, coarse))}

        def above(window, i):
            mask = np.zeros([s.stop-s.start for s in window], bool)
            for c in channels:
                if levels[c, i] is not None:
                    mask |= smoothed(c, window, sigmas[i]) > levels[c, i]
            return mask

        tissue = area_mask(folder, 'tissue', shape)
        reach, gap = TISSUE_REACH*large, settings['tissue_gap_um']/2
        around = tuple(ceil(2*gap/s)+2 for s in spacing)
        rim = tuple(ceil(gap/s)+2 for s in spacing)
        for window in area_windows(shape, 1024):
            outer, core = halo(window, shape, around)
            wide, inner = halo(outer, shape, tuple(ceil(4*max(a, b)) for a, b in zip(coarse, edge, strict=True)))
            seen = above(outer, 1)
            bright = above(wide, 0).astype(np.float32)
            solid = ndimage.gaussian_filter(bright, edge)[inner] > .5
            dense = ndimage.gaussian_filter(bright, coarse)[inner] > TISSUE_SOLID
            # Past the picture's border, tissue goes on as it was there.
            def beyond(mask):
                return np.pad(mask, tuple((p, p) for p in rim), mode='edge')
            # No dark place narrower than the gap is left between solid ones.
            closed = ~within(~within(beyond(solid & (seen | dense)), gap, spacing), gap, spacing)
            deep = ~within(~beyond(seen), reach, spacing)
            part = tuple(slice(s.start+p, s.stop+p) for s, p in zip(core, rim, strict=True))
            tissue[window] = (closed | deep)[part]
        finished = folder / 'tissue.tif'
        label_file(finished, tissue)
        os.replace(finished, path)
