"""Optional Bio-Formats fallback. Java only reads local files and windows."""

def bioformats(path, stack):
    import os
    import struct
    import subprocess

    worker = subprocess.Popen([
        os.environ['SANDHILL_BIOFORMATS_JAVA'], '-Xmx1g', '-Djava.awt.headless=true',
        '-Djava.io.tmpdir='+os.environ['TMPDIR'], '-cp', os.environ['SANDHILL_BIOFORMATS_JAR'],
        os.environ['SANDHILL_BIOFORMATS_BRIDGE'], path,
    ], stdin=subprocess.PIPE, stdout=subprocess.PIPE)

    def finish():
        worker.stdin.close()
        if worker.poll() is None:
            worker.terminate()
        worker.wait()
        worker.stdout.close()

    stack.callback(finish)

    def exact(n):
        result = worker.stdout.read(n)
        if len(result) != n:
            raise ValueError('Bio-Formats could not read this image window.')
        return result

    def ints(n):
        return struct.unpack('>'+'i'*n, exact(4*n))

    def payload(limit):
        length, = ints(1)
        if not 0 <= length <= limit:
            raise ValueError('Bio-Formats returned an unexpected window size.')
        return exact(length)

    root = local_xml(payload(64*1024*1024))
    count, = ints(1)
    series = [(ints(9), payload(64).decode('ascii')) for _ in range(count)]
    kinds = {'uint8':'u1','uint16':'u2','uint32':'u4','int8':'i1','int16':'i2','int32':'i4','float':'f4','double':'f8'}
    for i, (shape, kind) in enumerate(series):
        width, height, nc, nz, nt, samples, bits, little, interleaved = shape
        vsi_rgb = Path(path).suffix.casefold() == '.vsi' and samples > 1
        if vsi_rgb and all(d[0][5] > 1 for d in series):
            raise ValueError('Olympus VSI brightfield is handled by the whole-slide workflow.')
        dtype = np.dtype(('<' if little else '>')+kinds[kind])
        attributes, channels, settings, stage = ome_info(root, i)
        pixel = tuple(spacing(attributes.get('PhysicalSize'+d), attributes.get('PhysicalSize'+d+'Unit','µm')) for d in 'XYZ')
        # Bio-Formats too takes a plain TIFF's print resolution for its size.
        name, pixel_from = Path(path).name.casefold(), 'microscope'
        if name.endswith(('.ome.tif', '.ome.tiff')):
            pixel_from = 'ome'
        elif name.endswith(('.tif', '.tiff')):
            pixel_from = 'resolution'
            if any(um is not None and um > PRINT_UM for um in pixel[:2]):
                pixel = (None, None, pixel[2])
        for channel in channels:
            if dtype.kind == 'u' and channel['bit_depth'] is None:
                channel['bit_depth'] = bits

        def read(c, z, y, x, i=i, dtype=dtype, samples=samples, interleaved=interleaved):
            w, h = x.stop-x.start, y.stop-y.start
            command = f'{i} {c//samples} {z} {x.start} {y.start} {w} {h}\n'
            worker.stdin.write(command.encode('ascii'))
            worker.stdin.flush()
            data = np.frombuffer(payload(w*h*samples*dtype.itemsize), dtype=dtype)
            if interleaved:
                return data.reshape(h,w,samples)[:,:,c%samples]
            return data.reshape(samples,h,w)[c%samples]

        yield image('TCZSYX', (nt,nc,nz,samples,height,width), dtype, read,
                    name=attr(root.findall('Image')[i], 'Name') if root is not None and i < len(root.findall('Image')) else None,
                    channels=channels, pixel=pixel, stage=stage, settings=settings,
                    display=samples in (3,4) and bits <= 8, thumbnail=vsi_rgb,
                    pixel_from=pixel_from)
