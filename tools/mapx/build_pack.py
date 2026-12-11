"""Build erqol_map.pak: fully revealed L0 map tiles of the game's own world map.

Layers: 0 = Lands Between (M00), 1 = underground (M01), 2 = Realm of Shadow (M10).
Format: b'ERQM', u32 count, count * (u8 layer, u8 x, u8 y, u8 0, u32 offset, u32 len), JPEG blobs.
Tile (x, y) covers world x in [7040 + 256x, +256), z in [6016 + 256y, +256); image top = north.
"""
import io, struct, sys
import numpy as np
from tiles import load, image

def extract():
    """Pull the map tile binder and mask list out of the game archives (read-only)."""
    import os
    from archive import Archive, dcx
    if all(os.path.exists(f) for f in ('mt.bhd', 'mt.bdt', 'msk0.bin')): return
    a = Archive('Data0')
    open('mt.bhd', 'wb').write(a.read('/menu/71_maptile.tpfbhd'))
    open('mt.bdt', 'wb').write(a.read('/menu/71_maptile.tpfbdt'))
    d = dcx(a.read('/menu/71_maptile.mtmskbnd.dcx'))
    cnt, = struct.unpack_from('<i', d, 0xC); hs, = struct.unpack_from('<q', d, 0x20)
    for i in range(cnt):  # MENU_MapTile_M00/M01/M10/M11.mtmsk (XML: tile id -> full reveal mask)
        o = 0x40 + i * hs
        size, = struct.unpack_from('<q', d, o + 8); doff, = struct.unpack_from('<I', d, o + hs - 12)
        open(f'msk{i}.bin', 'wb').write(d[doff:doff + size])

def main(out):
    extract()
    t = load()
    blobs = []
    for li, m in enumerate(('M00', 'M01', 'M10')):
        for x in range(41):
            for y in range(41):
                k = (m, 'L0', x, y)
                if k not in t: continue
                im = image(t[k]).convert('RGB')
                if np.asarray(im).max() < 12: continue  # empty void
                b = io.BytesIO(); im.save(b, 'JPEG', quality=90, subsampling=0)
                blobs.append((li, x, y, b.getvalue()))
    hdr = 8 + 12 * len(blobs)
    out_b = bytearray(b'ERQM' + struct.pack('<I', len(blobs)))
    off = hdr
    for li, x, y, d in blobs:
        out_b += struct.pack('<BBBBII', li, x, y, 0, off, len(d)); off += len(d)
    for *_, d in blobs: out_b += d
    open(out, 'wb').write(out_b)
    print(len(blobs), 'tiles', len(out_b) // 1024 // 1024, 'MiB')

if __name__ == '__main__':
    main(sys.argv[1])
