"""Minimal Elden Ring EMEVD reader: events, instructions (bank, id, raw args) and parameter slots.
Instruction names/arg types from DarkScript3's er-common.emedf.json (path in EMEDF env var or argv)."""
import struct, json, os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

FMT = {0: ('B', 1), 1: ('H', 2), 2: ('I', 4), 3: ('b', 1), 4: ('h', 2), 5: ('i', 4), 6: ('f', 4)}

def load_emedf(path):
    d = json.load(open(path, encoding='utf-8-sig'))
    return {(c['index'], i['index']): (i['name'], [a['type'] for a in i['args']]) for c in d['main_classes'] for i in c['instrs']}

def parse(b):
    assert b[:4] == b'EVD\0'
    (ne, oe, ni, oi, _, _, _, _, npar, opar, _, _, _, oargs, _, _) = struct.unpack_from('<16q', b, 16)
    events = []
    for e in range(ne):
        eid, ic, io, pc, po, rest, _ = struct.unpack_from('<5q2i', b, oe + e * 48)
        ins = []
        for k in range(ic):
            bank, iid, alen, aoff, _ = struct.unpack_from('<2i3q', b, oi + io + k * 32)
            ins.append((bank, iid, b[oargs + aoff: oargs + aoff + alen]))
        params = []
        for k in range(pc):
            idx, tgt, src, cnt, _ = struct.unpack_from('<4q', b, opar + po + k * 32) + (0,)
            params.append((idx, tgt, src, cnt))
        events.append((eid, ins, params))
    return events

def args(raw, types):
    """Decode args by emedf types; the last type repeats (variadic Parameters lists)."""
    out, o = [], 0
    for i in range(10**6):
        if o >= len(raw): break
        t = types[min(i, len(types) - 1)] if types else 5
        f, sz = FMT[t]
        o = (o + sz - 1) // sz * sz
        if o + sz > len(raw): break
        out.append((o, struct.unpack_from('<' + f, raw, o)[0])); o += sz
    return out
