"""Where a person would click Kerwin's two bands (phase 4's gate): on each
picture, in the siLUC lane, HSP90 is the strongest band and PTEN the
strongest below it; with "ends", where the lanes start and stop. Usage: python -IB kerwin.py <request JSON>, with the
picture's path and the lane's left and right edges; prints one JSON line
with the two rows. Reads the picture only."""
import json
import sys

import numpy as np
import tifffile
from scipy import ndimage

request = json.loads(sys.argv[1])
picture = tifffile.imread(request["path"]).astype(float)
if picture.ndim == 3:
    picture = picture[..., :3].mean(axis=2)
# Dark bands on light: the signal is how dark each row is.
signal = picture.max() - picture
if request.get("ends"):
    # Where a person drags the ends of "How many lanes?": from the
    # marker's left edge (the first column dark down most of its length)
    # to the right edge of the last band in the row of the strongest
    # bands (HSP90).
    height, width = signal.shape
    # The row where the most columns are dark: HSP90 across every lane,
    # not a marker band.
    cut = np.percentile(signal, 5) + 0.5 * (np.percentile(signal, 99.5) - np.percentile(signal, 5))
    rows = ndimage.gaussian_filter1d((signal > cut).mean(axis=1), 3)
    row = int(np.argmax(rows))
    stripe = signal[max(0, row - height // 100):row + height // 100 + 1].mean(axis=0)
    stripe = ndimage.gaussian_filter1d(stripe, 3)
    floor, top = np.percentile(stripe, 5), stripe.max()
    dark = np.nonzero(stripe > floor + 0.4 * (top - floor))[0]
    columns = ndimage.gaussian_filter1d(np.median(signal, axis=0), 3)
    low, high = np.percentile(columns, 5), columns.max()
    marker = np.nonzero(columns > low + 0.4 * (high - low))[0]
    left = min(dark[0], marker[0]) if marker.size else dark[0]
    print(json.dumps({"ends": [float(left), float(dark[-1])]}))
    sys.exit(0)
left, right = request["left"], request["right"]
width = right - left
middle = signal[:, int(left + width * 0.2):int(right - width * 0.2) + 1]
profile = ndimage.gaussian_filter1d(middle.mean(axis=1), 3)
height = len(profile)
hsp90 = int(np.argmax(profile))
low, high = hsp90 + int(0.08 * height), min(height, hsp90 + int(0.45 * height))
pten = low + int(np.argmax(profile[low:high]))
print(json.dumps({"hsp90": hsp90, "pten": pten}))
