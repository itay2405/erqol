"""Minimal Elden Ring MSB reader: param tables, entry names, raw offsets."""
import struct
def wstr(d, o):
    e = o
    while d[e:e+2] != b'\0\0': e += 2
    return d[o:e].decode('utf-16le', errors='replace')
def params(d):
    off, out = 0x10, {}
    while off and off < len(d):
        ver, cnt, noff = struct.unpack_from('<iiq', d, off)
        offs = struct.unpack_from(f'<{cnt}q', d, off + 16)
        out[wstr(d, noff)] = list(offs[:-1])
        off = offs[-1]
    return out
