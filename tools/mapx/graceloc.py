"""Where each grace really is: BonfireWarpParam's position is where travel puts you (up to ~20 m away);
the grace itself is the map part whose entity id is the param's bonfire_entity_id. Writes
../../data/grace_pos.tsv (param id, area, grid x, grid z, map-local x y z), embedded in the DLL.
    python graceloc.py
"""
import struct, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import navgraph as ng
from msb import params
from archive import dcx
from regulation import binder, rows


def entities(nm):
    """entity id -> local position, for every part in a map."""
    raw = ng.read(f'/map/mapstudio/{nm}.msb.dcx')
    if not raw: return {}
    d = dcx(raw)
    out = {}
    for o in params(d)['PARTS_PARAM_ST']:
        eo = struct.unpack_from('<q', d, o + 0x60)[0]
        if not eo: continue
        ent = struct.unpack_from('<I', d, o + eo)[0]
        if ent: out[ent] = struct.unpack_from('<3f', d, o + 0x20)
    return out


def main():
    cache, out, miss = {}, [], 0
    for rid, r in rows(binder(), 'BonfireWarpParam', 'BONFIRE_WARP_PARAM_ST'):
        if not r['eventflag_id'] or not r['bonfire_entity_id']: continue
        nm = 'm%02d_%02d_%02d_00' % (r['area_no'], r['grid_x_no'], r['grid_z_no'])
        if nm not in cache: cache[nm] = entities(nm)
        e = str(r['bonfire_entity_id'])
        own = ('m%s_%s_00_00' % (e[0:2], e[2:4]) if len(e) == 8 else
               'm%d_%s_%s_00' % (60 if e[:2] == '10' else 61, e[2:4], e[4:6]) if len(e) == 10 and e[:2] in ('10', '20') else nm)
        p = None
        for m in dict.fromkeys([nm, own]):
            if m not in cache: cache[m] = entities(m)
            if (q := cache[m].get(r['bonfire_entity_id'])) is not None: p, nm = q, m; break
        if p is None:
            miss += 1
            continue
        out.append(f'{rid}\t{nm[1:3]}\t{nm[4:6]}\t{nm[7:9]}\t{p[0]:.2f}\t{p[1]:.2f}\t{p[2]:.2f}')
    open(os.path.join(os.path.dirname(__file__), '../../data/grace_pos.tsv'), 'w', newline='\n').write('\n'.join(out) + '\n')
    print(len(out), 'graces placed,', miss, 'not found (they keep the travel position)')


if __name__ == '__main__':
    main()
