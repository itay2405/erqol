"""Minimal reader for Havok 2018 tagfiles (TAG0), enough to pull navmesh arrays out of Elden Ring's .hkx.

Layout follows HKLib / SoulsFormats' tagfile notes: a tree of big-endian sized sections; TYPE holds
type names (TNA1), field names (FST1) and bodies (TBDY); INDX/ITEM lists every object in DATA.
"""
import struct


def sections(d, o, end):
    while o < end:
        hdr, = struct.unpack_from('>I', d, o)
        size = hdr & 0x3FFFFFFF
        yield d[o + 4:o + 8].decode(), o + 8, o + size
        o += size


def varint(d, o):
    b = d[o]
    if b & 0x80 == 0:
        return b, o + 1
    k = b >> 3
    if 0x10 <= k <= 0x17:
        return ((b << 8) | d[o + 1]) & 0x3FFF, o + 2
    if 0x18 <= k <= 0x1B:
        return ((b << 16) | (d[o + 1] << 8) | d[o + 2]) & 0x1FFFFF, o + 3
    if k == 0x1C:
        return int.from_bytes(d[o:o + 4], 'big') & 0x7FFFFFF, o + 4
    if k == 0x1D:
        return int.from_bytes(d[o:o + 5], 'big') & 0x7FFFFFFFF, o + 5
    if k == 0x1E:
        return int.from_bytes(d[o:o + 8], 'big') & 0x7FFFFFFFFFFFFFF, o + 8
    raise ValueError(f'varint 0x{b:x} at {o}')


class Type:
    def __init__(self, name):
        self.name, self.params, self.parent, self.flags = name, [], 0, 0
        self.sub = 0
        self.pointer = 0
        self.size = self.align = 0
        self.members = []  # (name, flags, offset, type index)


class Tagfile:
    def __init__(self, d):
        self.d = d
        (tag, s, e), = list(sections(d, 0, len(d)))
        assert tag == 'TAG0'
        for tag, s2, e2 in sections(d, s, e):
            if tag == 'DATA':
                self.data = s2
            elif tag == 'TYPE':
                self._types(s2, e2)
            elif tag == 'INDX':
                for t3, s3, e3 in sections(d, s2, e2):
                    if t3 == 'ITEM':
                        self.items = [struct.unpack_from('<III', d, o) for o in range(s3, e3, 12)]

    def _types(self, s, e):
        d = self.d
        strs = {}
        for tag, a, b in sections(d, s, e):
            strs[tag] = d[a:b].split(b'\0')
        tstr, fstr = strs.get('TSTR') or strs.get('TST1'), strs.get('FSTR') or strs.get('FST1')
        for tag, a, b in sections(d, s, e):
            if tag in ('TNAM', 'TNA1'):
                n, o = varint(d, a)
                self.types = [Type('')]
                for _ in range(n - 1):
                    ni, o = varint(d, o)
                    t = Type(tstr[ni].decode())
                    pc, o = varint(d, o)
                    for _ in range(pc):
                        pn, o = varint(d, o)
                        pv, o = varint(d, o)
                        t.params.append((tstr[pn].decode(), pv))
                    self.types.append(t)
        for tag, a, b in sections(d, s, e):
            if tag in ('TBOD', 'TBDY'):
                o = a
                while o < b:
                    ti, o = varint(d, o)
                    if ti == 0:
                        continue
                    t = self.types[ti]
                    t.parent, o = varint(d, o)
                    t.flags, o = varint(d, o)
                    if t.flags & 1:
                        t.sub, o = varint(d, o)
                    if t.flags & 2 and t.sub & 0xF >= 6:
                        t.pointer, o = varint(d, o)
                    if t.flags & 4:
                        _, o = varint(d, o)
                    if t.flags & 8:
                        t.size, o = varint(d, o)
                        t.align, o = varint(d, o)
                    if t.flags & 0x10:
                        _, o = varint(d, o)
                    if t.flags & 0x20:
                        mc, o = varint(d, o)
                        mc &= 0xFFFF  # high bits carry flags (seen on hkPropertyId)
                        for _ in range(mc):
                            mn, o = varint(d, o)
                            mf, o = varint(d, o)
                            mo, o = varint(d, o)
                            mt, o = varint(d, o)
                            t.members.append((fstr[mn].decode(), mf, mo, mt))
                    if t.flags & 0x40:
                        ic, o = varint(d, o)
                        for _ in range(ic):
                            _, o = varint(d, o)
                            _, o = varint(d, o)
                    if t.flags & 0x80:
                        _, o = varint(d, o)

    def all_members(self, ti):
        """Members of a type including its parents, as name -> (offset, type index)."""
        out = {}
        while ti:
            t = self.types[ti]
            for n, _, off, mt in t.members:
                out.setdefault(n, (off, mt))
            ti = t.parent
        return out

    def find(self, name):
        """(item index, data offset, count) of every item whose type is `name`."""
        return [(i, self.data + off, cnt) for i, (ti, off, cnt) in enumerate(self.items) if (ti & 0xFFFFFF) < len(self.types) and self.types[ti & 0xFFFFFF].name == name]

    def array(self, base, member, ti):
        """(data offset, count) of an hkArray member of the object at `base`."""
        off, _ = self.all_members(ti)[member]
        idx, = struct.unpack_from('<Q', self.d, base + off)
        if idx == 0 or idx >= len(self.items):
            return 0, 0
        _, o, c = self.items[idx]
        return self.data + o, c

    def type_index(self, name):
        return next(i for i, t in enumerate(self.types) if t.name == name)
