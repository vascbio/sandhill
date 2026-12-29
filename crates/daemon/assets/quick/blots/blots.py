# Western blot: reading the imager's pictures, finding lanes and measuring
# bands (docs/design/western-qpcr-plan.md, sections 3 to 5). Run by the
# daemon with sandhill-imaging's Python: one JSON request on stdin, one JSON
# reply on stdout. Nothing here writes outside the folders it is given.
import json
import math

import sys
from pathlib import Path

import numpy as np
from scipy import ndimage, signal

FLOAT16_TOP = 65504.0
TOPS = (255, 1023, 4095, 16383, 65535)


def plain(value):
    """Numbers JSON can carry."""
    if isinstance(value, dict):
        return {k: plain(v) for k, v in value.items()}
    if isinstance(value, (list, tuple)):
        return [plain(v) for v in value]
    if isinstance(value, np.generic):
        value = value.item()
    if isinstance(value, float) and not math.isfinite(value):
        return None
    return value


# ---- Reading -----------------------------------------------------------------

def read_picture(path, page=0):
    """The picture's pixels and what the file is. Colour pictures whose three
    colours are equal are read as grey; a transparency layer is never
    counted; float16 infinities are kept as infinities (saturated)."""
    path = Path(path)
    suffix = path.suffix.lower()
    info = {"pages": 1, "software": "", "compression": "", "colour": "grey",
            "alpha": False, "float": False, "stored_bits": 8, "mdgel": False}
    if suffix in (".tif", ".tiff", ".gel"):
        import tifffile
        with tifffile.TiffFile(str(path)) as tif:
            info["pages"] = len(tif.pages)
            p = tif.pages[min(page, len(tif.pages) - 1)]
            arr = p.asarray()
            info["software"] = str(p.software or "")
            # ImageJ writes its version in the description, not the
            # Software tag: a file it saved is named as ImageJ's (Q1142).
            description = str(getattr(p, "description", "") or "")
            if description.startswith("ImageJ="):
                version = description.split("\n", 1)[0][len("ImageJ="):].strip()
                info["software"] = f"ImageJ {version}".strip()
            info["compression"] = str(getattr(p.compression, "name", p.compression))
            info["stored_bits"] = int(p.bitspersample)
            info["photometric"] = str(getattr(p.photometric, "name", p.photometric))
            if getattr(tif, "is_mdgel", False):
                info["mdgel"] = True
                meta = tif.mdgel_metadata or {}
                if meta.get("FileTag") == 128:
                    # Molecular Dynamics GEL: the square roots are stored.
                    scale = meta.get("ScalePixel", 1)
                    if isinstance(scale, (tuple, list)) and len(scale) == 2 and scale[1]:
                        scale = scale[0] / scale[1]
                    try:
                        scale = float(scale)
                    except (TypeError, ValueError):
                        scale = 1.0
                    arr = arr.astype(np.float64) ** 2 * scale
    elif suffix in (".png", ".jpg", ".jpeg", ".bmp"):
        from PIL import Image
        with Image.open(str(path)) as im:
            info["compression"] = "JPEG" if suffix in (".jpg", ".jpeg") else suffix[1:].upper()
            info["stored_bits"] = 16 if im.mode in ("I;16", "I;16B", "I") else 8
            arr = np.asarray(im)
    else:
        raise ValueError(f"{path.name} isn't a picture Sandhill reads.")
    if arr.ndim == 3 and arr.shape[0] in (3, 4) and arr.shape[-1] not in (3, 4):
        arr = np.moveaxis(arr, 0, -1)
    if arr.ndim == 3 and arr.shape[-1] in (2, 4):
        info["alpha"] = True
        arr = arr[..., : arr.shape[-1] - 1]
    if arr.ndim == 3 and arr.shape[-1] == 3:
        r, g, b = arr[..., 0], arr[..., 1], arr[..., 2]
        if np.array_equal(r, g) and np.array_equal(g, b):
            info["colour"] = "grey stored as colour"
            arr = r
        else:
            info["colour"] = "colour"
            arr = (0.299 * r.astype(np.float64) + 0.587 * g + 0.114 * b)
    elif arr.ndim == 3 and arr.shape[-1] == 1:
        arr = arr[..., 0]
    if arr.ndim != 2:
        raise ValueError(f"{path.name}: a picture of {arr.ndim} dimensions isn't a blot.")
    info["dtype"] = str(arr.dtype)
    info["float"] = arr.dtype.kind == "f" and not info["mdgel"]
    if arr.dtype == np.float16:
        info["stored_bits"] = 16
    return arr, info


def summary(arr, info):
    """Size, depth, the brightest pixel, the saturated pixels, and whether the
    bands are dark on light (film, colour stains) or bright on dark."""
    values = arr.astype(np.float64)
    finite = np.isfinite(values)
    infinite = int((~finite).sum())
    good = values[finite]
    lo, hi = np.percentile(good, [0.1, 99.9]) if good.size else (0.0, 0.0)
    ground = float(np.median(good)) if good.size else 0.0
    dark = bool(ground > (lo + hi) / 2.0)
    brightest = float(good.max()) if good.size else 0.0
    darkest = float(good.min()) if good.size else 0.0
    top = None
    saturated = 0
    real_bits = None
    if info["float"]:
        top = FLOAT16_TOP if arr.dtype == np.float16 else None
        saturated = infinite + (int((good >= FLOAT16_TOP).sum()) if top else 0)
    elif dark and info["stored_bits"] <= 8:
        # A dark-band 8-bit copy runs out of range at its darkest value, 0.
        top = 0.0
        saturated = int((good == 0).sum()) if darkest == 0 else 0
    else:
        bits = info["stored_bits"]
        if arr.dtype.kind in "ui":
            for b in (8, 10, 12, 14, 16):
                if brightest <= 2 ** b - 1 and b <= max(bits, 8):
                    real_bits = b
                    break
        if brightest in TOPS and arr.dtype.kind in "ui":
            top = brightest
            saturated = int((good == brightest).sum())
        else:
            top = float(2 ** (real_bits or bits) - 1)
    return {
        "width": int(arr.shape[1]), "height": int(arr.shape[0]),
        "brightest": brightest, "darkest": darkest, "top": top,
        "saturated": saturated, "infinite": infinite, "real_bits": real_bits,
        "dark_bands": dark, "ground": ground, "low": float(lo), "high": float(hi),
        "distinct": int(np.unique(good[:: max(1, good.size // 2_000_000)]).size),
    }


def signal_of(arr, dark):
    """Signal as "away from the ground": dark bands are turned bright."""
    values = arr.astype(np.float64)
    top = values[np.isfinite(values)].max() if np.isfinite(values).any() else 0.0
    values = np.where(np.isfinite(values), values, top)
    return (values.max() - values) if dark else values


def turned(values, degrees):
    if not degrees:
        return values
    return ndimage.rotate(values, degrees, reshape=False, order=1, mode="nearest")


def display(arr, dark, out, width=1600):
    """Two pictures for looking only: dark bands on light, and as saved."""
    from PIL import Image
    values = arr.astype(np.float64)
    finite = np.isfinite(values)
    fill = values[finite].max() if finite.any() else 0.0
    values = np.where(finite, values, fill)
    lo, hi = np.percentile(values, [0.5, 99.95])
    if hi <= lo:
        hi = lo + 1.0
    scaled = np.clip((values - lo) / (hi - lo), 0, 1)
    shown = {"saved": scaled, "dark": scaled if dark else 1.0 - scaled}
    written = {}
    for name, picture in shown.items():
        im = Image.fromarray((picture * 255 + 0.5).astype(np.uint8), mode="L")
        if im.width > width:
            im = im.resize((width, max(1, round(im.height * width / im.width))), Image.Resampling.LANCZOS)
        file = Path(out).with_name(Path(out).name + f"-{name}.png")
        im.save(file)
        written[name] = str(file)
    scale = min(1.0, width / arr.shape[1])
    return written, scale


def read_action(request):
    out = []
    for item in request["pictures"]:
        try:
            arr, info = read_picture(item["path"], item.get("page", 0))
            facts = summary(arr, info)
            facts.update(info)
            if item.get("display"):
                Path(item["display"]).parent.mkdir(parents=True, exist_ok=True)
                files, scale = display(arr, facts["dark_bands"], item["display"])
                facts["display"] = files
                facts["display_scale"] = scale
            out.append({"id": item["id"], "facts": facts})
        except Exception as error:  # noqa: BLE001 - said in the step
            out.append({"id": item["id"], "error": str(error)})
    return {"pictures": out}


def display_action(request):
    """The pictures shown, turned as Straighten… turns them before the
    lanes are found, so the lanes drawn on them line up."""
    out = []
    for item in request["pictures"]:
        arr, info = read_picture(item["path"], item.get("page", 0))
        facts = summary(arr, info)
        values = arr.astype(np.float64)
        finite = np.isfinite(values)
        values = np.where(finite, values, values[finite].max() if finite.any() else 0.0)
        values = turned(values, item.get("turn", 0.0))
        Path(item["display"]).parent.mkdir(parents=True, exist_ok=True)
        files, scale = display(values, facts["dark_bands"], item["display"])
        out.append({"id": item["id"], "display": files, "display_scale": scale})
    return {"pictures": out}


# ---- Lanes -----------------------------------------------------------------

def load_signal(item, turn):
    arr, info = read_picture(item["path"], item.get("page", 0))
    facts = summary(arr, info)
    return turned(signal_of(arr, facts["dark_bands"]), turn), facts


def column_curve(values, rows=None):
    h = values.shape[0]
    a, b = rows if rows else (int(h * 0.05), int(h * 0.95))
    part = values[a:b]
    ground = np.percentile(part, 10)
    return np.clip(part - ground, 0, None).sum(axis=0)


def period(curve):
    c = curve - ndimage.uniform_filter1d(curve, size=max(3, curve.size // 8))
    c = c - c.mean()
    ac = np.correlate(c, c, mode="full")[c.size - 1:]
    if ac[0] <= 0:
        return None
    ac = ac / ac[0]
    lo = max(4, curve.size // 60)
    peaks, _ = signal.find_peaks(ac[lo: curve.size // 2], height=0.1)
    return float(peaks[0] + lo) if peaks.size else None


def best_lag(a, b, limit):
    """The shift of `b` against `a` that matches best, in columns."""
    a = (a - a.mean()) / (a.std() or 1)
    b = (b - b.mean()) / (b.std() or 1)
    scores = []
    for lag in range(-limit, limit + 1):
        if lag >= 0:
            scores.append(float(np.dot(a[: a.size - lag], b[lag:])))
        else:
            scores.append(float(np.dot(a[-lag:], b[: b.size + lag])))
    best = int(np.argmax(scores))
    lag = float(best - limit)
    if 0 < best < len(scores) - 1:
        # A fraction of a column, from the parabola through the best three.
        a, b, c = scores[best - 1], scores[best], scores[best + 1]
        bend = a - 2 * b + c
        if bend < 0:
            lag += 0.5 * (a - c) / bend
    return lag, max(scores)


def lane_slant(values, spacing):
    """How far the lanes lean, columns per row: each strip of the picture
    that holds bands is matched against the whole, and a line is fitted to
    the shifts."""
    h = values.shape[0]
    full = column_curve(values)
    if full.std() <= 0:
        return 0.0
    limit = int(max(2, (spacing or 20) * 0.45))
    edges = np.linspace(int(h * 0.03), int(h * 0.97), 9).astype(int)
    rows, lags, weights = [], [], []
    for a, b in zip(edges[:-1], edges[1:]):
        c = column_curve(values, (a, b))
        if c.std() < 0.15 * full.std() * (b - a) / (0.9 * h):
            continue
        lag, _ = best_lag(full, c, limit)
        rows.append((a + b) / 2)
        lags.append(lag)
        weights.append(c.std())
    if len(rows) < 2 or (max(rows) - min(rows)) < h * 0.2:
        return 0.0
    slope, _ = np.polyfit(rows, lags, 1, w=np.sqrt(weights))
    # A lean of under 4 columns across the picture, or one seen in only two
    # strips by under 3 columns, is taken for straight.
    if abs(slope * h) < 4 or (len(rows) == 2 and abs(lags[1] - lags[0]) < 3):
        return 0.0
    return float(slope)


def straight_curve(values, slant, rows=None):
    """The column curve with each row moved back by the lanes' lean."""
    if not slant:
        return column_curve(values, rows)
    h, w = values.shape
    a, b = rows if rows else (int(h * 0.05), int(h * 0.95))
    ground = np.percentile(values[a:b], 10)
    out = np.zeros(w)
    for y in range(a, b):
        shift = int(round(slant * y))
        row = np.clip(values[y] - ground, 0, None)
        if shift > 0:
            out[: w - shift] += row[shift:]
        elif shift < 0:
            out[-shift:] += row[: w + shift]
        else:
            out += row
    return out


def flattened(values):
    """The picture less a slowly changing ground (a grey opening wider than a
    lane and taller than a band), so an uneven membrane neither makes lanes
    nor leans them."""
    h, w = values.shape
    small = ndimage.gaussian_filter(values, 1.5)
    ground = ndimage.grey_opening(small, size=(max(3, h // 8), max(3, w // 6)))
    return np.clip(small - ndimage.uniform_filter(ground, size=(max(3, h // 16), max(3, w // 12))), 0, None)


def comb(smooth, spacing):
    """The lanes' middles: wells are evenly spaced, so an even comb of
    lanes is fitted over the part of the picture with signal, then each
    middle settles on its own lane. Lanes inside the comb with nothing in
    them are kept; nothing is placed beyond the outer lanes with signal."""
    w = smooth.size
    curve = np.sqrt(np.clip(smooth - smooth.min(), 0, None))
    top = curve.max()
    if top <= 0 or not spacing:
        return np.array([], int)
    present = np.nonzero(curve > 0.25 * top)[0]
    xa, xb = present[0], present[-1]
    step = float(spacing)
    best, phase = -1.0, 0.0
    for offset in np.arange(0, step, 0.5):
        teeth = np.arange(offset, w, step)
        teeth = teeth[(teeth >= xa - step / 2) & (teeth <= xb + step / 2)]
        if teeth.size == 0:
            continue
        score = float(np.interp(teeth, np.arange(w), curve).sum())
        if score > best:
            best, phase = score, offset
    teeth = np.arange(phase, w, step)
    teeth = teeth[(teeth >= xa - step / 3) & (teeth <= xb + step / 3)]
    middles = []
    for t in teeth:
        a = int(max(0, t - step / 3))
        b = int(min(w, t + step / 3 + 1))
        part = curve[a:b] - curve[a:b].min()
        middle = float(a + (part * np.arange(part.size)).sum() / part.sum()) if part.sum() > 0 else float(t)
        middles.append(middle)
    # An outer tooth is dropped when its lane is weak (under half the
    # median lane) and shows no clear hill between dips on both sides: a
    # smear or the membrane's edge, not a lane. Empty lanes inside the
    # comb stay.
    floor = smooth.min()

    def hill(m):
        x = int(round(m))
        a = int(max(0, m - step / 2))
        b = int(min(w - 1, m + step / 2))
        top = smooth[x] - floor
        if top <= 0 or x <= a or x >= b:
            return 0.0
        dip = max(smooth[a:x].min(), smooth[x:b + 1].min()) - floor
        return (top - dip) / top

    if len(middles) > 1:
        at = [smooth[int(round(m))] - floor for m in middles]
        median = float(np.median(at))
        while len(middles) > 1 and at[0] < 0.5 * median and hill(middles[0]) < 0.3:
            middles.pop(0)
            at.pop(0)
        while len(middles) > 1 and at[-1] < 0.5 * median and hill(middles[-1]) < 0.3:
            middles.pop()
            at.pop()
    return np.array(middles)


def find_lanes(values):
    """The lanes: the picture less its slow ground, the lean measured and
    taken out, then an even comb fitted to the columns' curve."""
    values = flattened(values)
    w = values.shape[1]
    curve = column_curve(values)
    first = period(ndimage.gaussian_filter1d(curve, max(1.0, w / 300)))
    slant = lane_slant(values, first)
    curve = straight_curve(values, slant)
    smooth = ndimage.gaussian_filter1d(curve, max(1.0, w / 300))
    spacing = period(smooth) or first
    middles = comb(smooth, spacing)
    if middles.size == 0:
        return [], 0.0, curve
    step = float(np.median(np.diff(middles))) if middles.size > 1 else float(spacing or w / 10)
    edges = []
    for a, b in zip(middles[:-1], middles[1:]):
        lo = int(a + (b - a) / 4)
        hi = int(b - (b - a) / 4) + 1
        edges.append(int(lo + np.argmin(smooth[lo:hi])) if hi > lo else int((a + b) / 2))
    left = max(0, int(round(middles[0] - step / 2)))
    right = min(w - 1, int(round(middles[-1] + step / 2)))
    bounds = [left] + edges + [right]
    lanes = [[float(bounds[i]), float(bounds[i + 1])] for i in range(len(bounds) - 1)]
    return lanes, slant, curve


def even_lanes(count, ends):
    a, b = ends
    width = (b - a) / count
    return [[a + i * width, a + (i + 1) * width] for i in range(count)]


def lanes_action(request):
    turn = request.get("turn", 0.0)
    total = None
    for item in request["pictures"]:
        values, _ = load_signal(item, turn)
        span = np.percentile(values, 99.9) - np.percentile(values, 1)
        normal = (values - np.percentile(values, 1)) / (span or 1)
        total = normal if total is None else total + normal
    if request.get("count"):
        lanes = even_lanes(int(request["count"]), request["ends"])
        slant = float(request.get("slant") or 0.0)
        curve = straight_curve(total, slant)
    else:
        lanes, slant, curve = find_lanes(total)
    marker = marker_guess(total, lanes, slant)
    step = max(1, curve.size // 800)
    return {"lanes": lanes, "slant": slant, "marker": marker,
            "curve": curve[::step].tolist(), "curve_step": step}


# ---- Profiles, bands and backgrounds ------------------------------------------------

def lane_columns(lane, slant, y, width, middle=False):
    l, r = lane
    if middle:
        w = r - l
        l, r = l + w / 10, r - w / 10
    shift = slant * y
    a = int(round(l + shift))
    b = int(round(r + shift))
    return max(0, a), min(width, max(a + 1, b))


def profile(values, lane, slant, middle=True):
    """The lane's brightness down the picture, averaged across its middle
    four fifths."""
    h, w = values.shape
    out = np.empty(h)
    for y in range(h):
        a, b = lane_columns(lane, slant, y, w, middle)
        out[y] = values[y, a:b].mean() if b > a else 0.0
    return out


def rolled(p, radius):
    """The line a ball of the given radius (in rows) rolls along under the
    profile: a grey opening."""
    size = max(3, int(2 * radius) | 1)
    return ndimage.grey_opening(p, size=size, mode="nearest")


def smooth(p, h):
    return ndimage.gaussian_filter1d(p, max(1.0, h / 500))


def box_around(ps, base, peak, h):
    """From the dip above the peak to the dip below it, never further than
    1.3 times the band's width at half its height on each side, so a
    sloping or uneven ground doesn't widen the box."""
    lift = ps - base
    height = lift[peak]
    if height <= 0:
        return peak, peak
    up = peak
    while up > 0 and lift[up - 1] > 0.5 * height and peak - up < h // 4:
        up -= 1
    down = peak
    while down < ps.size - 1 and lift[down + 1] > 0.5 * height and down - peak < h // 4:
        down += 1
    fwhm = max(2, down - up + 1)
    limit = max(2, int(round(1.3 * fwhm)))
    top = peak
    while top > 0 and peak - top < limit:
        if lift[top - 1] > lift[top] or lift[top - 1] <= 0.02 * height:
            break
        top -= 1
    bottom = peak
    while bottom < ps.size - 1 and bottom - peak < limit:
        if lift[bottom + 1] > lift[bottom] or lift[bottom + 1] <= 0.02 * height:
            break
        bottom += 1
    return top, bottom


def whole_band(ps, base, peak, h):
    """The whole band (Q1141): out from the peak to where the band falls
    back to a tenth of its height above the background, through any dip
    that stays above it, never further than a quarter of the picture."""
    lift = ps - base
    height = lift[peak]
    if height <= 0:
        return peak, peak
    cut = 0.1 * height
    top = peak
    while top > 0 and lift[top - 1] > cut and peak - top < h // 4:
        top -= 1
    bottom = peak
    while bottom < ps.size - 1 and lift[bottom + 1] > cut and bottom - peak < h // 4:
        bottom += 1
    return top, bottom


def joined(ps, base, peak, edge, step, h):
    """A second peak beyond the box's edge (step -1 above it, +1 below),
    joined to the band by a dip that stays above a tenth of its height and
    at least a quarter of its height: The whole band would take both."""
    lift = ps - base
    height = lift[peak]
    if height <= 0 or lift[edge] <= 0.1 * height:
        return False
    at, reach = edge, 0
    while 0 < at + step < ps.size and lift[at + step] > lift[at] and reach < h // 4:
        at += step
        reach += 1
    return at != edge and lift[at] >= 0.25 * height


def bridged(ps, boxes):
    """The profile with each band bridged by a straight line between its
    ends, so the ball rolls under the ground, not under the band's
    shoulders, on a sloping membrane."""
    out = ps.copy()
    for t, b in boxes:
        # A quarter of the box beyond each end, clear of the band's tails.
        margin = max(2, (b - t) // 4)
        t, b = t - margin, b + margin
        if t <= 3 or b >= ps.size - 4:
            continue
        left = float(ps[t - 3:t].mean())
        right = float(ps[b + 1:b + 4].mean())
        out[t:b + 1] = np.minimum(out[t:b + 1], np.linspace(left, right, b - t + 1))
    return out


def peak_near(ps, base, row, reach, nearest=False):
    """A real peak within `reach` rows of `row`: a local maximum, never the
    window's edge climbing towards another band; the highest, or with
    `nearest` the nearest of those at least a third as high. None when
    there is no peak there (the band is missing in that lane)."""
    lift = ps - base
    a = max(1, int(row - reach))
    b = min(ps.size - 1, int(row + reach) + 1)
    if b <= a:
        return None
    window = lift[a:b]
    inner = [i for i in range(1, window.size - 1) if window[i] >= window[i - 1] and window[i] > window[i + 1]]
    if not inner:
        return None
    best = max(inner, key=lambda i: window[i])
    if nearest:
        tall = [i for i in inner if window[i] >= window[best] / 3]
        best = min(tall, key=lambda i: abs(a + i - row))
    return int(a + best)


def half_width(ps, base, peak):
    lift = ps - base
    height = lift[peak]
    up = peak
    while up > 0 and lift[up - 1] > 0.5 * height:
        up -= 1
    down = peak
    while down < ps.size - 1 and lift[down + 1] > 0.5 * height:
        down += 1
    return max(2, (down - up + 1) // 2)


def lane_shift(pa, ba, pb, bb, centre, span, limit):
    """How many rows lane b's bands sit below lane a's around `centre`:
    the two profiles matched over every band near there, so a lane without
    the band asked for still shows how far it leans. None when the two
    don't match well enough to say."""
    a0, a1 = max(0, int(centre - span)), min(pa.size, int(centre + span) + 1)
    a, b = (pa - ba)[a0:a1], (pb - bb)[a0:a1]
    if a.size < 4 * limit or a.std() == 0 or b.std() == 0:
        return None
    lag, score = best_lag(a, b, limit)
    return lag if score / a.size >= 0.5 else None


def follow(profiles, bases, order, start, row, h, reach_first):
    """The band in every lane, followed lane to lane from the one clicked,
    so bands that lean are kept (phase 0's change 9). Each lane's lean
    against the one before comes from matching their profiles over every
    band near the row (`lane_shift`); the search is centred there and
    stays within one and a half band widths of it. A peak counts only when
    it stands clear of that lane's noise (three times) and is at least a
    twentieth of the band clicked; where there is none, the box sits where
    the lean puts the band."""
    seed = peak_near(profiles[start], bases[start], row, reach_first)
    if seed is None:
        seed = int(row)
    seed_lift = profiles[start][seed] - bases[start][seed]
    # One and a half band widths: enough for bands that lean from lane to
    # lane, never as far as the next band.
    reach = max(4, 3 * half_width(profiles[start], bases[start], seed))
    span = max(8 * reach, h / 6)
    limit = max(8, int(h / 40))
    found = {start: seed}
    for direction in (1, -1):
        expected, before = float(seed), start
        i = order.index(start) + direction
        while 0 <= i < len(order):
            lane = order[i]
            ps, base = profiles[lane], bases[lane]
            lag = lane_shift(profiles[before], bases[before], ps, base, expected, span, limit)
            centre = expected + (lag or 0.0)
            at = peak_near(ps, base, centre, reach, nearest=True)
            if at is not None:
                lift = ps[at] - base[at]
                if lift >= 3 * noise(ps, base, []) and lift >= 0.05 * seed_lift:
                    centre = float(at)
            expected, before = centre, lane
            found[lane] = int(round(centre))
            i += direction
    return found


def noise(p, base, boxes):
    keep = np.ones(p.size, bool)
    for t, b in boxes:
        keep[max(0, t - 2): b + 3] = False
    rest = (p - base)[keep]
    if rest.size < 10:
        rest = p - base
    mad = np.median(np.abs(rest - np.median(rest)))
    return float(1.4826 * mad)


def measure(values, original, top, lane, slant, t, b, base_rows, background, dark):
    """A band's volume over the whole lane width: its light above the
    background, added up over the box."""
    h, w = values.shape
    raw = 0.0
    pixels = 0
    saturated = 0
    border = []
    for y in range(t, b + 1):
        a, c = lane_columns(lane, slant, y, w)
        row = values[y, a:c]
        raw += float(row.sum())
        pixels += row.size
        if original is not None and top is not None:
            o = original[y, a:c]
            if dark and top == 0:
                saturated += int((o == 0).sum())
            else:
                saturated += int((~np.isfinite(o)).sum() + (o >= top).sum())
    if background == "box":
        for y in list(range(max(0, t - 3), t)) + list(range(b + 1, min(h, b + 4))):
            a, c = lane_columns(lane, slant, y, w)
            border.extend(values[y, a:c].tolist())
        per = float(np.median(border)) if border else 0.0
        bg = per * pixels
    else:
        bg = 0.0
        for y in range(t, b + 1):
            a, c = lane_columns(lane, slant, y, w)
            bg += base_rows[y] * (c - a)
    return {"volume": raw - bg, "raw": raw, "background": bg, "pixels": pixels,
            "saturated": saturated}


def bands_action(request):
    turn = request.get("turn", 0.0)
    slant = request.get("slant", 0.0)
    lanes = request["lanes"]
    # A dilution series' lanes are measured too, for the linear range.
    measured = [i for i, lane in enumerate(lanes) if lane.get("holds", "sample") in ("sample", "series")]
    background = request.get("background", "profile")
    out_bands, totals, profiles_out, notes = [], [], {}, []
    for item in request["pictures"]:
        arr, info = read_picture(item["path"], item.get("page", 0))
        facts = summary(arr, info)
        dark = facts["dark_bands"]
        values = turned(signal_of(arr, dark), turn)
        # Saturation is counted on the stored values, never on blurred ones.
        raw = arr.astype(np.float64)
        original = ndimage.rotate(raw, turn, reshape=False, order=0, mode="nearest") if turn else raw
        h = values.shape[0]
        top = facts["top"]
        asks = [a for a in request.get("asks", []) if a["picture"] == item["id"]]
        fixes = [f for f in request.get("fixes", []) if f["picture"] == item["id"]]
        profs = {i: profile(values, [lanes[i]["left"], lanes[i]["right"]], slant) for i in range(len(lanes))}
        smooths = {i: smooth(profs[i], h) for i in profs}
        first = {i: rolled(smooths[i], h / 10) for i in profs}
        boxes = {i: [] for i in profs}
        found = []
        wholes = set()
        for k, ask in enumerate(asks):
            start = ask["lane"]
            if start not in measured:
                start = min(measured, key=lambda i: abs(i - ask["lane"])) if measured else ask["lane"]
            rows = follow(smooths, first, measured, start, ask["row"], h, max(6, h * 0.01))
            box = whole_band if ask.get("whole") else box_around
            for lane, peak in rows.items():
                t, b = box(smooths[lane], first[lane], peak, h)
                fixed = next((f for f in fixes if f["band"] == ask.get("band", k) and f["lane"] == lane), None)
                if fixed:
                    t, b = int(fixed["top"]), int(fixed["bottom"])
                    peak = int(t + np.argmax(smooths[lane][t:b + 1] - first[lane][t:b + 1]))
                found.append((ask.get("band", k), lane, peak, t, b, fixed is not None))
                if ask.get("whole"):
                    wholes.add(ask.get("band", k))
                boxes[lane].append((t, b))
        tallest = max([b - t for (_, _, _, t, b, _) in found], default=int(h / 20))
        radius = max(5, 2 * tallest)
        bases = {i: rolled(bridged(smooths[i], boxes[i]), radius) for i in profs}
        # The boxes again on the final background, unless fixed by hand.
        found = [
            (band, lane, peak, *(whole_band if band in wholes else box_around)(smooths[lane], bases[lane], peak, h), fixed)
            if not fixed else (band, lane, peak, t, b, fixed)
            for band, lane, peak, t, b, fixed in found
        ]
        boxes = {i: [(t, b) for (_, lane, _, t, b, _) in found if lane == i] for i in profs}
        picture_bands = []
        for band, lane, peak, t, b, fixed in found:
            lanebox = [lanes[lane]["left"], lanes[lane]["right"]]
            m = measure(values, original, top, lanebox, slant, t, b, bases[lane], background, dark)
            lift = float(smooths[lane][peak] - bases[lane][peak])
            n = noise(profs[lane], bases[lane], boxes[lane])
            alone = band not in wholes and not fixed
            picture_bands.append(dict(m, picture=item["id"], band=band, lane=lane, peak=peak,
                                      top=t, bottom=b, height=lift, noise=n, fixed=fixed,
                                      joined_above=bool(alone and joined(smooths[lane], bases[lane], peak, t, -1, h)),
                                      joined_below=bool(alone and joined(smooths[lane], bases[lane], peak, b, 1, h))))
        # The faint mark (Q1046, settled by Q1140): under three times the
        # noise, or under a tenth of the same band in its strongest lane.
        for band in {b["band"] for b in picture_bands}:
            same = [b for b in picture_bands if b["band"] == band]
            strongest = max((b["volume"] for b in same), default=0.0)
            for b in same:
                b["below_noise"] = bool(b["height"] < 3 * b["noise"])
                b["below_tenth"] = bool(strongest > 0 and b["volume"] < 0.1 * strongest)
                b["faint"] = b["below_noise"] or b["below_tenth"]
        out_bands.extend(picture_bands)
        if item.get("total"):
            totals.extend(total_protein(values, lanes, slant, request.get("total_ends"), item["id"]))
        if request.get("profiles"):
            step = max(1, h // 600)
            profiles_out[item["id"]] = {
                str(i): {"profile": profs[i][::step].tolist(), "background": bases[i][::step].tolist(),
                         "step": step, "radius": radius}
                for i in profs
            }
    if request.get("profiles"):
        Path(request["profiles"]).parent.mkdir(parents=True, exist_ok=True)
        Path(request["profiles"]).write_text(json.dumps(plain(profiles_out)))
    return {"bands": out_bands, "totals": totals, "notes": notes}


def total_protein(values, lanes, slant, ends, picture):
    """Each whole lane, from the top end to the bottom one, above the ground
    measured in the gaps between lanes and in empty lanes."""
    h, w = values.shape
    t, b = (int(ends[0]), int(ends[1])) if ends else (int(h * 0.02), int(h * 0.98) - 1)
    inside = np.zeros((h, w), bool)
    for lane in lanes:
        if lane.get("holds", "sample") in ("sample", "marker", "series"):
            for y in range(t, b + 1):
                a, c = lane_columns([lane["left"], lane["right"]], slant, y, w)
                inside[y, a:c] = True
    rows = slice(t, b + 1)
    ground_pixels = values[rows][~inside[rows]]
    ground = float(np.median(ground_pixels)) if ground_pixels.size else 0.0
    out = []
    for i, lane in enumerate(lanes):
        if lane.get("holds", "sample") not in ("sample", "series"):
            continue
        total = 0.0
        pixels = 0
        for y in range(t, b + 1):
            a, c = lane_columns([lane["left"], lane["right"]], slant, y, w)
            total += float(values[y, a:c].sum())
            pixels += c - a
        out.append({"picture": picture, "lane": i, "volume": total - ground * pixels,
                    "ground": ground, "pixels": pixels})
    return out


def marker_guess(values, lanes, slant):
    """Lane 1 looks like a size marker: sharp, evenly spread bands and no
    smear, unlike the lanes beside it."""
    if len(lanes) < 3:
        return None
    h = values.shape[0]
    profs = [smooth(profile(values, lane, slant), h) for lane in lanes]
    first = profs[0] - rolled(profs[0], h / 10)
    span = first.max()
    if span <= 0:
        return None
    peaks, props = signal.find_peaks(first, prominence=0.15 * span, width=(1, h / 25))
    if peaks.size < 5:
        return None
    others = np.median(np.array(profs[1:]), axis=0)
    r = np.corrcoef(profs[0], others)[0, 1] if np.std(others) > 0 else 0.0
    troughs = [first[a:b].min() for a, b in zip(peaks[:-1], peaks[1:])]
    if np.median(troughs) > 0.3 * np.median(first[peaks]) or r > 0.8:
        return None
    return {"lane": 0, "rows": peaks.tolist()}


# ---- The blot for a figure and the uncropped blots (section 8) ----------------------

def shown_values(item):
    """A picture for a figure: the imager's own pixels, turned as
    Straighten… turned them, as dark bands on light (a bright-band picture
    is turned over), with one linear range for the region given."""
    arr, info = read_picture(item["path"], item.get("page", 0))
    facts = summary(arr, info)
    values = arr.astype(np.float64)
    finite = np.isfinite(values)
    values = np.where(finite, values, values[finite].max() if finite.any() else 0.0)
    return turned(values, item.get("turn", 0.0)), facts["dark_bands"]


def linear(values, dark, low=None, high=None):
    """One linear range for every pixel (no gamma): the 0.1th and 99.9th
    percentiles, unless given. Returns the grey to draw and the range."""
    if low is None or high is None:
        low, high = (float(v) for v in np.percentile(values, [0.1, 99.9]))
    if high <= low:
        high = low + 1.0
    scaled = np.clip((values - low) / (high - low), 0, 1)
    return (scaled if dark else 1.0 - scaled), low, high


def lane_block(values, lanes, slant, top, bottom):
    """Rows top to bottom of lanes that sat side by side, from the first
    lane's left edge to the last one's right, following the slant."""
    rows = []
    left = min(l[0] for l in lanes)
    right = max(l[1] for l in lanes)
    width = int(round(right - left))
    h, w = values.shape
    for y in range(int(math.floor(top)), int(math.ceil(bottom))):
        y = min(max(y, 0), h - 1)
        x0 = int(round(left + slant * y))
        x0 = min(max(x0, 0), max(0, w - width))
        rows.append(values[y, x0:x0 + width])
    return np.array(rows)


def figure_fonts(words):
    """The figure's fonts, with the computer's for letters that matplotlib's
    own lacks, and what to say of those of `words` that none has."""
    import matplotlib
    matplotlib.use("Agg")
    fonts = matplotlib.rcParams["font.family"] = [*matplotlib.rcParams["font.family"], *lettered_fonts()]
    return NO_FONT if letters_lacking(words, fonts) else None


NO_FONT = "Each empty box is a letter that Python finds no font for on this computer."


def narrow(value, distance):
    """Whether a lane's `value` stands level over it: three letters do, as "2 h",
    and as many Chinese ones, twice as wide, where the lanes stand so far apart."""
    import unicodedata
    wide = sum(unicodedata.east_asian_width(letter) in "WF" for letter in value)
    return len(value) <= 3 and (not wide or 6.5 * (len(value) + wide) / 2 < distance)


def figure_action(request):
    header = request.get("header", [])
    no_font = figure_fonts([word for line in header for word in (line.get("label", ""), *line.get("values", []),
                                                                 *(span["label"] for span in line.get("spans", [])))]
                           + [strip["protein"] for strip in request["strips"]])
    import matplotlib.pyplot as plt
    out = Path(request["out"])
    out.mkdir(parents=True, exist_ok=True)
    lanes = request["lanes"]          # the lanes shown, in order: [left, right, gel number]
    splits = set(request.get("splits", []))
    strips = []
    for strip in request["strips"]:
        values, dark = shown_values(strip["picture"])
        runs, run = [], [lanes[0]]
        for i, lane in enumerate(lanes[1:], start=1):
            if i in splits:
                runs.append(run)
                run = [lane]
            else:
                run.append(lane)
        runs.append(run)
        blocks = [lane_block(values, r, strip.get("slant", 0.0), strip["top"], strip["bottom"]) for r in runs]
        both = np.concatenate([b.ravel() for b in blocks])
        _, low, high = linear(both, dark)
        shown = [linear(b, dark, low, high)[0] for b in blocks]
        strips.append({"protein": strip["protein"], "blocks": shown, "low": low, "high": high,
                       "marks": strip.get("marks", []), "top": strip["top"], "bottom": strip["bottom"]})
    gap = 6                            # pixels of white where lanes didn't sit side by side
    width = sum(b.shape[1] for b in strips[0]["blocks"]) + gap * (len(strips[0]["blocks"]) - 1)
    heights = [s["blocks"][0].shape[0] for s in strips]
    dpi = max(150.0, width / 4.0)
    point = dpi / 72.0
    left_px, right_px = 70 * point, 40 * point
    head_px = (14 * len(header) + 6) * point
    space = 5 * point
    total_h = head_px + sum(heights) + space * (len(strips) - 1) + (14 if no_font else 4) * point
    total_w = left_px + width + right_px
    fig = plt.figure(figsize=(total_w / dpi, total_h / dpi), dpi=dpi)
    fx = lambda px: px / total_w
    fy = lambda px: 1 - px / total_h
    # Lanes' centres along the strip, for the labels over them.
    centres, x = [], 0
    for b, run in zip(strips[0]["blocks"], runs):
        start = min(l[0] for l in run)
        for l in run:
            centres.append(x + ((l[0] + l[1]) / 2 - start))
        x += b.shape[1] + gap
    apart = min((b - a for a, b in zip(centres, centres[1:])), default=width) / point
    for row, line in enumerate(header):
        y = (14 * row + 10) * point
        if line.get("spans"):
            for span in line["spans"]:
                a, b = centres[span["from"]], centres[span["to"]]
                fig.text(fx(left_px + (a + b) / 2), fy(y), span["label"], ha="center", va="center", fontsize=7)
                fig.add_artist(plt.Line2D([fx(left_px + a - 8 * point), fx(left_px + b + 8 * point)],
                                          [fy(y + 6 * point)] * 2, color="black", linewidth=0.6))
        else:
            fig.text(fx(left_px - 4 * point), fy(y), line.get("label", ""), ha="right", va="center", fontsize=7)
            for c, value in zip(centres, line["values"]):
                fig.text(fx(left_px + c), fy(y), value, ha="center", va="center", fontsize=6.5,
                         rotation=0 if narrow(value, apart) else 35)
    y = head_px
    for s in strips:
        h = s["blocks"][0].shape[0]
        x = left_px
        for block in s["blocks"]:
            ax = fig.add_axes([fx(x), fy(y + h), block.shape[1] / total_w, h / total_h])
            ax.imshow(block, cmap="gray", vmin=0, vmax=1, interpolation="nearest", aspect="auto")
            ax.set_xticks([])
            ax.set_yticks([])
            for side in ax.spines.values():
                side.set_linewidth(0.6)
            x += block.shape[1] + gap
        fig.text(fx(left_px - 4 * point), fy(y + h / 2), s["protein"], ha="right", va="center", fontsize=7.5)
        for row, kda in s["marks"]:
            at = y + (row - s["top"]) / max(1e-9, s["bottom"] - s["top"]) * h
            fig.add_artist(plt.Line2D([fx(left_px + width + 2 * point), fx(left_px + width + 6 * point)],
                                      [fy(at)] * 2, color="black", linewidth=0.6))
            label = f"{kda:g}"
            fig.text(fx(left_px + width + 8 * point), fy(at), label, ha="left", va="center", fontsize=6.5)
        y += h + space
    if any(s["marks"] for s in strips):
        fig.text(fx(left_px + width + 8 * point), fy(head_px - 4 * point), "kDa", ha="left", va="bottom", fontsize=6.5)
    if no_font:
        fig.text(fx(4 * point), fy(total_h - 3 * point), no_font, ha="left", va="bottom", fontsize=6)
    files = {}
    for kind, suffix in (("png", ".png"), ("pdf", ".pdf"), ("tiff", ".tif")):
        file = out / ("blot-figure" + suffix)
        fig.savefig(file, dpi=dpi, **({"pil_kwargs": {"compression": "tiff_lzw"}} if kind == "tiff" else {}))
        files[kind] = str(file)
    plt.close(fig)
    return {"files": files, "dpi": dpi,
            "strips": [{"protein": s["protein"], "low": s["low"], "high": s["high"]} for s in strips]}


def uncropped_action(request):
    """Every whole picture on its own page: its lanes numbered and named,
    the marker's sizes, lanes not used marked X, and the cuts boxed (PLOS
    ONE, JCB, Nature); then the list of original files with their SHA-256."""
    no_font = figure_fonts([word for item in request["pictures"] for word in (item["name"], *(lane[2] for lane in item.get("lanes", [])),
                                                                              *(cut["label"] for cut in item.get("cuts", [])))])
    import matplotlib.pyplot as plt
    from matplotlib.backends.backend_pdf import PdfPages
    out = Path(request["out"])
    out.mkdir(parents=True, exist_ok=True)
    pdf_file = out / "uncropped-blots.pdf"
    with PdfPages(pdf_file) as pdf:
        for item in request["pictures"]:
            values, dark = shown_values(item)
            shown, low, high = linear(values, dark)
            h, w = shown.shape
            fig = plt.figure(figsize=(8.27, 11.69))
            ax = fig.add_axes([0.1, 0.12, 0.8, 0.76])
            ax.imshow(shown, cmap="gray", vmin=0, vmax=1, interpolation="nearest")
            ax.set_xlim(0, w)
            ax.set_ylim(h, 0)
            ax.set_xticks([])
            ax.set_yticks([])
            slant = item.get("slant", 0.0)
            for n, lane in enumerate(item.get("lanes", []), start=1):
                left, right, name, used = lane
                mid = (left + right) / 2
                ax.text(mid, -h * 0.01, str(n), ha="center", va="bottom", fontsize=7)
                ax.text(mid + slant * h, h * 1.01, name, ha="right", va="top", fontsize=6, rotation=45)
                if not used:
                    ax.text(mid + slant * h / 2, h / 2, "X", ha="center", va="center", fontsize=14, color="#c0392b")
            for row, kda in item.get("marker", []):
                ax.text(-w * 0.01, row, f"{kda:g}", ha="right", va="center", fontsize=6)
            for cut in item.get("cuts", []):
                ax.add_patch(plt.Rectangle((cut["left"], cut["top"]), cut["right"] - cut["left"],
                                           cut["bottom"] - cut["top"], fill=False, edgecolor="#c0392b", linewidth=1))
                ax.text(cut["right"] + w * 0.01, (cut["top"] + cut["bottom"]) / 2, cut["label"],
                        ha="left", va="center", fontsize=6, color="#c0392b")
            fig.text(0.1, 0.95, item["name"], fontsize=9, ha="left")
            fig.text(0.1, 0.93, f"SHA-256 {item['sha256']}", fontsize=6, ha="left", family="monospace")
            fig.text(0.1, 0.915, f"{item['width']} × {item['height']} pixels, {item['bits']}-bit; shown with one linear range,"
                     f" {low:g} to {high:g}, every pixel alike", fontsize=6.5, ha="left")
            if no_font:
                fig.text(0.1, 0.9, no_font, fontsize=6.5, ha="left")
            pdf.savefig(fig)
            plt.close(fig)
    originals = out / "originals.tsv"
    with open(originals, "w") as f:
        f.write("file\tsha256\twidth\theight\tbits\n")
        for item in request["pictures"]:
            f.write(f"{item['name']}\t{item['sha256']}\t{item['width']}\t{item['height']}\t{item['bits']}\n")
    return {"pdf": str(pdf_file), "originals": str(originals)}


ACTIONS = {"read": read_action, "display": display_action, "lanes": lanes_action,
           "bands": bands_action, "figure": figure_action, "uncropped": uncropped_action}

if __name__ == "__main__":
    real_stdout = sys.stdout
    sys.stdout = sys.stderr
    try:
        request = json.load(sys.stdin)
        reply = ACTIONS[request["action"]](request)
    except Exception as error:  # noqa: BLE001 - the daemon says it
        reply = {"error": str(error)}
    real_stdout.write(json.dumps(plain(reply)))
    real_stdout.flush()
