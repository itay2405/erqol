import struct
from archive import Archive, dcx
def bnd4(d):
    cnt, = struct.unpack_from('<i', d, 0xC); hs, = struct.unpack_from('<q', d, 0x20)
    for i in range(cnt):
        o = 0x40 + i * hs
        size, = struct.unpack_from('<q', d, o + 8); doff, fid, noff = struct.unpack_from('<IiI', d, o + hs - 12)
        e = noff
        while d[e:e + 2] != b'\0\0': e += 2
        yield d[noff:e].decode('utf-16le').split('\\')[-1], d[doff:doff + size]
def fmg(d):
    gc, sc = struct.unpack_from('<ii', d, 0xC); so, = struct.unpack_from('<q', d, 0x18)
    out = {}
    for g in range(gc):
        oi, first, last, _ = struct.unpack_from('<iiii', d, 0x28 + g * 16)
        for i in range(first, last + 1):
            off, = struct.unpack_from('<q', d, so + (oi + i - first) * 8)
            if off:
                e = off
                while d[e:e + 2] != b'\0\0': e += 2
                out[i] = d[off:e].decode('utf-16le')
    return out
def place_names():
    names = {}
    for arc in ('DLC', 'Data0'):
        a = Archive(arc)
        for p in ('/msg/engus/item_dlc02.msgbnd.dcx', '/msg/engus/item_dlc01.msgbnd.dcx', '/msg/engus/item.msgbnd.dcx'):
            raw = a.read(p)
            if not raw: continue
            for n, d in bnd4(dcx(raw)):
                if n.startswith('PlaceName'):
                    for k, v in fmg(d).items(): names.setdefault(k, v)
        if names: return names
    return names
