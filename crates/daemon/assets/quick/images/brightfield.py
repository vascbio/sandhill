"""Transmitted light. The original and separated stains share pixel coordinates."""


def dab_photo(path):
    from PIL import Image, ImageOps
    with Image.open(path) as photo:
        if photo.mode not in ('RGB', 'RGBA') or getattr(photo, 'n_frames', 1) != 1:
            raise ValueError('Choose one original RGB DAB photo per file.')
        if photo.mode == 'RGBA' and photo.getchannel('A').getextrema()[0] != 255:
            raise ValueError('Use an original photo without transparent regions.')
        if photo.format == 'TIFF' and max(photo.tag_v2.get(258, (8,))) > 8:
            raise ValueError('Use an 8-bit per colour photo. Higher depths need a separate colour review.')
        rgb = np.asarray(ImageOps.exif_transpose(photo).convert('RGB'))
    h, w = rgb.shape[:2]
    # Standard haematoxylin and DAB absorbance directions. Estimate clear glass
    # once per photo. Never estimate from the current tile or screen contrast.
    basis = np.array([[.650, .704, .286], [.268, .570, .776]], dtype=np.float32)
    inverse = np.linalg.pinv(basis)
    sample = rgb[::max(1,h//512), ::max(1,w//512)]
    white = np.percentile(sample, 99.9, axis=(0,1)).astype(np.float32)
    if min(white) < 128:
        raise ValueError('No clear background. Check the original exposure.')
    def read(c,z,y,x):
        patch = rgb[y,x]
        if c >= 2:
            return patch[:,:,c-2]
        od = np.maximum(0, np.log((white+1)/(patch.astype(np.float32)+1)))
        return np.rint(1000*np.maximum(0, od @ inverse[:,c])).astype(np.uint16)
    names = ['Haematoxylin', 'DAB', 'Red', 'Green', 'Blue']
    channels = [channel(n,bit_depth=16 if i<2 else 8) for i,n in enumerate(names)]
    for ch, colour in zip(channels, ['#648aff','#c08040','#ff0000','#00ff00','#0000ff']):
        ch['colour'] = colour
    yield image('YXC',(h,w,5), np.uint16, read, channels=channels,
                settings={'brightfield':'DAB','white_rgb':','.join(str(round(v)) for v in white)})


def grade_nucleus(edit, masks, bounds, removed, grades, next_id):
    """Store the centre as a hit target only. Never read its colour as a grade."""
    grade = edit['grade']
    if grade not in range(4):
        raise ValueError("Choose negative, weak, moderate or strong.")
    if edit.get('cell'):
        cell = edit['cell']
    else:
        x, y = map(int, edit['point'])
        height, width = masks[1].shape
        if not (0 <= x < width and 0 <= y < height):
            raise ValueError('Mark inside the original image.')
        cell = (edit.get('result_cells') or [next_id])[0]
        if cell in bounds:
            raise ValueError('This mark already exists.')
        roi = slice(max(0,y-2), min(height,y+3)), slice(max(0,x-2), min(width,x+3))
        if set(np.unique(masks[1][roi])) - removed - {0}:
            raise ValueError('A mark is already here. Select it to change the grade.')
        for mask in masks:
            mask[roi] = cell
        bounds[cell] = roi
    grades[cell] = grade
    return cell
