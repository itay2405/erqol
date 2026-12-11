"""World item locations: MSB treasure events (part + ItemLotParam_map id) -> item name, pickup flag,
map tile and map-local position. Writes ../../data/item_locs.tsv (embedded in the DLL).
    python itemlocs.py
"""
import struct, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from archive import Archive, dcx
from msb import params
from regulation import binder, rows
from itemflags import names, CAT

ARCS = [Archive(a) for a in ('Data0', 'Data1', 'Data2', 'Data3', 'DLC')]
def read(p):
    for a in ARCS:
        r = a.read(p)
        if r: return r

def maps():
    cands = [(a, b, c) for a in range(10, 46) for b in range(0, 20) for c in range(0, 4)]
    cands += [(w, x, z) for w in (60, 61) for x in range(0, 64) for z in range(0, 64)]
    for m in cands:
        raw = read('/map/mapstudio/m%02d_%02d_%02d_00.msb.dcx' % m)
        if raw: yield m, dcx(raw)

def treasures(d):
    P = params(d)
    parts = P['PARTS_PARAM_ST']
    for o in P['EVENT_PARAM_ST']:
        etype = struct.unpack_from('<i', d, o + 12)[0]
        if etype != 4: continue
        toff = struct.unpack_from('<q', d, o + 0x20)[0]
        part, lot = struct.unpack_from('<i4xi', d, o + toff + 8)
        if 0 <= part < len(parts) and lot > 0:
            yield lot, struct.unpack_from('<3f', d, parts[part] + 0x20)

def main():
    N = names(); f = binder()
    lots = {rid: r for rid, r in rows(f, 'ItemLotParam_map', 'ITEMLOT_PARAM_ST')}
    out, nmaps = [], 0
    for m, d in maps():
        nmaps += 1
        tr = list(treasures(d))
        ids = {l for l, _ in tr}
        for lot, pos in tr:
            k = 0
            while lot + k in lots and (k == 0 or lot + k not in ids) and k < 10:
                r = lots[lot + k]
                for i in range(1, 9):
                    iid, cat = r[f'lot_item_id0{i}'], r[f'lot_item_category0{i}']
                    flag = r[f'get_item_flag_id0{i}'] or r['get_item_flag_id']
                    if not iid or cat not in CAT: continue
                    nm = N[CAT[cat]].get(iid) or (N[CAT[cat]].get(iid - iid % 100) if cat == 2 else None)
                    if nm: out.append(f"{nm.strip()}\t{m[0]}\t{m[1]}\t{m[2]}\t{pos[0]:.1f}\t{pos[1]:.1f}\t{pos[2]:.1f}\t{flag}")
                k += 1
    out = sorted(set(out))
    open('../../data/item_locs.tsv', 'w', encoding='utf-8', newline='\n').write('\n'.join(out) + '\n')
    print(nmaps, 'maps', len(out), 'item spots')

if __name__ == '__main__':
    main()
