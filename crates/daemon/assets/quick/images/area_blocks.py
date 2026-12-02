"""Windowed binary masks and connected components for calibrated area measures."""

from array import array
from math import ceil
from scipy.spatial import ConvexHull, distance


def area_windows(shape, block=512):
    h, w = shape
    for y in range(0, h, block):
        for x in range(0, w, block):
            yield slice(y, min(h, y+block)), slice(x, min(w, x+block))


def halo(window, shape, padding):
    expanded = tuple(slice(max(0, s.start-p), min(n, s.stop+p))
                     for s, n, p in zip(window, shape, padding, strict=True))
    core = tuple(slice(s.start-e.start, s.stop-e.start) for s, e in zip(window, expanded, strict=True))
    return expanded, core


def area_mask(folder, name, shape, dtype='bool'):
    return np.lib.format.open_memmap(folder / (name+'.npy'), mode='w+', dtype=dtype, shape=shape)


def ellipse(radius, spacing):
    ry, rx = (ceil(radius / step) for step in spacing)
    y, x = np.ogrid[-ry:ry+1, -rx:rx+1]
    return (y*spacing[0])**2 + (x*spacing[1])**2 <= radius**2


def polygon_pixels(polygons, window):
    """Even-odd scan conversion at pixel centres, retaining polygon holes."""
    y, x = window
    shape = y.stop-y.start, x.stop-x.start
    out = np.zeros(shape, bool)
    for polygon in polygons:
        part = np.zeros(shape, bool)
        for ring in polygon:
            points = np.asarray(ring)
            if len(points) < 3 or (points[:, 0].max() <= x.start or points[:, 0].min() >= x.stop):
                continue
            first = max(y.start, ceil(points[:, 1].min()-.5))
            last = min(y.stop, ceil(points[:, 1].max()-.5))
            left, right = points, np.roll(points, -1, axis=0)
            for row in range(first, last):
                line = row+.5
                hit = (left[:, 1] > line) != (right[:, 1] > line)
                a, b = left[hit], right[hit]
                cross = np.sort(a[:, 0]+(line-a[:, 1])*(b[:, 0]-a[:, 0])/(b[:, 1]-a[:, 1]))
                for start, stop in zip(cross[::2], cross[1::2], strict=True):
                    lo, hi = max(x.start, ceil(start-.5)), min(x.stop, ceil(stop-.5))
                    if lo < hi:
                        part[row-y.start, lo-x.start:hi-x.start] ^= True
        out |= part
    return out


class AreaComponents:
    """Label one block at a time, joining components across seams in both axes."""

    def __init__(self, folder, shape, source, diagonals=True):
        self.labels = area_mask(folder, 'components', shape, '<u4')
        parents = array('I', [0])
        sizes = array('Q', [0])
        border = array('I')
        h, w = shape
        offsets = (-1, 0, 1) if diagonals else (0,)
        structure = np.ones((3, 3), bool) if diagonals else None

        def root(i):
            while parents[i] != i:
                parents[i] = parents[parents[i]]
                i = parents[i]
            return i

        def join(a, b):
            valid = (a != 0) & (b != 0)
            for i, j in np.unique(np.column_stack((a[valid], b[valid])), axis=0):
                i, j = root(i), root(j)
                if i != j:
                    if sizes[i] < sizes[j]:
                        i, j = j, i
                    parents[j] = i
                    sizes[i] += sizes[j]

        for ys, xs in area_windows(shape):
            ids, count = ndimage.label(source((ys, xs)), structure)
            first = len(parents)-1
            if first+count > 20_000_000:
                raise ValueError('There are too many disconnected pieces to join within the memory limit.')
            parents.extend(range(first+1, first+count+1))
            sizes.extend(np.bincount(ids.ravel(), minlength=count+1)[1:])
            ids = ids.astype(np.uint32)
            ids[ids > 0] += first
            self.labels[ys, xs] = ids
            if ys.start:
                for dx in offsets:
                    lo, hi = max(xs.start, -dx), min(xs.stop, w-dx)
                    join(ids[0, lo-xs.start:hi-xs.start], self.labels[ys.start-1, lo+dx:hi+dx])
            if xs.start:
                for dy in offsets:
                    lo, hi = max(ys.start, ys.start-dy), min(ys.stop, ys.stop-dy)
                    join(ids[lo-ys.start:hi-ys.start, 0], self.labels[lo+dy:hi+dy, xs.start-1])
            # The block above on the right is already installed. The only
            # diagonal to the block below on the left is joined by that block.
            if ys.start == 0:
                border.extend(np.unique(ids[0]))
            if ys.stop == h:
                border.extend(np.unique(ids[-1]))
            if xs.start == 0:
                border.extend(np.unique(ids[:, 0]))
            if xs.stop == w:
                border.extend(np.unique(ids[:, -1]))

        self.roots = np.fromiter((root(i) for i in range(len(parents))), dtype=np.uint32, count=len(parents))
        self.sizes = np.asarray(sizes)
        self.edge = np.unique(self.roots[np.asarray(border)])
        self.sizes[self.roots != np.arange(len(parents), dtype=np.uint32)] = 0

    def close(self):
        self.labels._mmap.close()

    def read(self, window):
        return self.roots[self.labels[window]]


def filter_components(folder, mask, minimum):
    if minimum <= 1:
        return
    components = AreaComponents(folder, mask.shape, lambda w: mask[w])
    keep = components.sizes >= minimum
    for window in area_windows(mask.shape):
        mask[window] = keep[components.read(window)]
    components.close()


def hull_points(points):
    if len(points) <= 2:
        return points
    # The hull of the union of pixel rectangles is the hull of the centres,
    # enlarged by one pixel rectangle. Collinear centre points still count.
    from scipy.spatial import QhullError
    try:
        return points[ConvexHull(points).vertices]
    except QhullError:
        axis = np.argmax(np.ptp(points, axis=0))
        return points[[np.argmin(points[:, axis]), np.argmax(points[:, axis])]]


def longest_width(points, spacing):
    corners = np.array([[-.5, -.5], [-.5, .5], [.5, -.5], [.5, .5]])
    points = hull_points((points[:, None] + corners).reshape(-1, 2)) * spacing
    # Chunk the distance search as well. Even a long, complex border is
    # measured without storing a quadratic matrix.
    return max(float(distance.cdist(p, points, 'sqeuclidean').max())
               for p in np.array_split(points, ceil(len(points)/128)))**.5
