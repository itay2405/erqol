"""Walking graph for erqol's route finder, built from the game's own navmeshes (the ones enemies path on).

    python navgraph.py "<game>/erqol/erqol_nav.bin"

Every navmesh face is bucketed into a CELL x CELL metre column; faces in one column that touch become one
node (so a bridge and the river under it stay apart). Nodes link where their faces share an edge, along
Havok "user edges" (drop-downs and jumps, one way), and across map tiles / legacy dungeon seams where
open borders meet. Positions are in erqol's global frame (see world.rs to_global).

File (little endian): b"ERNV", u32 version, u32 nodes, u32 links, then per node f32 x, f32 y, f32 z, u8 world,
then u32 first-link offsets (nodes + 1), then u32 link targets (bit 31: one-way drop/jump).
"""
import struct, sys, os, collections
from concurrent.futures import ProcessPoolExecutor
import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from archive import Archive, dcx, path_hash
from keys import KEYS
from fmgx import bnd4
from hktag import Tagfile
from regulation import binder, rows

CELL = 16.0
VERSION = 1
# Open world, underground and the legacy dungeons that sit in the world frame. Caves, catacombs and
# other interiors are placed at their entrance by the game's map conversion, so routes end at the entrance.
AREAS = [60, 61, 10, 11, 12, 13, 14, 15, 16, 20, 21, 22, 25, 28]
SKIP = {'m11_10_00_00'}  # Roundtable Hold: no physical place in the world
NONE = 0xFFFFFFFF
FACE = np.dtype([('se', '<i4'), ('su', '<i4'), ('ne', '<i2'), ('nu', '<i2'), ('cl', '<i2'), ('p', '<u2')])
EDGE = np.dtype([('a', '<i4'), ('b', '<i4'), ('oe', '<u4'), ('of', '<u4'), ('fl', 'u1'), ('p', 'u1'), ('c', '<u2')])

_arcs = None


def arcs():
    global _arcs
    if _arcs is None:
        _arcs = []
        for n in KEYS:
            try:
                _arcs.append(Archive(n))
            except Exception:
                pass
    return _arcs


def read(p):
    for a in arcs():
        d = a.read(p)
        if d:
            return d


def map_names():
    out = []
    for area in AREAS:
        rng = range(100) if area in (60, 61) else range(21)
        for x in rng:
            for z in (rng if area in (60, 61) else (0,)):
                nm = f'm{area:02d}_{x:02d}_{z:02d}_00'
                if nm in SKIP:
                    continue
                h = path_hash(f'/map/m{area:02d}/{nm}/{nm}.nvmhktbnd.dcx')
                if any(h in a.files for a in arcs()):
                    out.append(nm)
    return out


def conv_table():
    f = binder()
    return [r for _, r in rows(f, 'WorldMapLegacyConvParam', 'WORLD_MAP_LEGACY_CONV_PARAM_ST')]


def to_global(conv, area, gx, gz, depth=0):
    """(world, offset) such that global = local + offset, or None."""
    if area in (60, 61):
        return area, np.array([gx * 256.0, 0.0, gz * 256.0])
    if depth > 4:
        return None
    for c in conv:
        if (c['src_area_no'], c['src_grid_x_no'], c['src_grid_z_no']) == (area, gx, gz):
            r = to_global(conv, c['dst_area_no'], c['dst_grid_x_no'], c['dst_grid_z_no'], depth + 1)
            if r is None:
                return None
            d = np.array([c['dst_pos_x'] - c['src_pos_x'], c['dst_pos_y'] - c['src_pos_y'], c['dst_pos_z'] - c['src_pos_z']])
            return r[0], r[1] + d
    return None


def meshes(nm):
    """Navmeshes (faces, edges, vertices) in one map's binder: the 'n' files are the full player-size meshes."""
    a = int(nm[1:3])
    d = dcx(read(f'/map/m{a:02d}/{nm}/{nm}.nvmhktbnd.dcx'))
    for name, data in bnd4(d):
        if not (name.startswith('n') and name.endswith('.hkx')):
            continue
        t = Tagfile(data)
        ti = t.type_index('hkaiNavMesh')
        for _, base, _ in t.find('hkaiNavMesh'):
            fo, fc = t.array(base, 'faces', ti)
            eo, ec = t.array(base, 'edges', ti)
            vo, vc = t.array(base, 'vertices', ti)
            if not fc:
                continue
            F = np.frombuffer(t.d, FACE, fc, fo).copy()
            E = np.frombuffer(t.d, EDGE, ec, eo).copy()
            V = np.frombuffer(t.d, '<f4', vc * 4, vo).reshape(-1, 4)[:, :3].astype(np.float64)
            yield F, E, V


def build_map(args):
    """Nodes and links of one map, in global coordinates. Runs in a worker process."""
    nm, world, off = args[:3]
    # Footprints (x0, z0, x1, z1) of legacy dungeons: tile ground inside one may meet the dungeon anywhere,
    # not just at the tile's edge, so open edges there are offered for stitching too.
    boxes = args[3] if len(args) > 3 else []
    is_tile = int(nm[1:3]) in (60, 61)
    nodes, links, ports = [], set(), []  # ports: (x, y, z, node) on open borders, for stitching
    for F, E, V in meshes(nm):
        V = V + off
        fc = len(F)
        # Face centroid and area (faces are convex polygons; fan-triangulate).
        cen = np.zeros((fc, 3))
        area = np.zeros(fc)
        for i in range(fc):
            s, n = F['se'][i], F['ne'][i]
            p = V[E['a'][s:s + n]]
            cen[i] = p.mean(0)
            v1, v2 = p[1:-1] - p[0], p[2:] - p[0]
            area[i] = 0.5 * np.abs(v1[:, 0] * v2[:, 2] - v1[:, 2] * v2[:, 0]).sum()
        cell = np.floor(cen[:, [0, 2]] / CELL).astype(np.int64)
        # Open-world tiles carry flat placeholder sheets (one exact height over the whole tile, e.g. under
        # the sea). They aren't ground: drop faces lying exactly on such a height.
        keep = np.ones(fc, bool)
        if is_tile:
            ys, cnt = np.unique(np.round(V[:, 1], 2), return_counts=True)
            flat = ys[cnt.argmax()]
            # (Sea-floor sheets sit below sea level and can share a tile with real coast.)
            # Real flat ground (Liurnia's shallow lake: 39% of its tiles at 237.6 m) must stay; placeholders cover
            # (nearly) the whole tile or sit at/below sea level.
            if cnt.max() >= 0.9 * len(V) or (flat <= 0.5 and cnt.max() > 0.08 * len(V)):
                for i in range(fc):
                    s, n = F['se'][i], F['ne'][i]
                    if np.all(np.abs(V[E['a'][s:s + n], 1] - flat) < 0.02):
                        keep[i] = False
        par = np.arange(fc)

        def find(x):
            r = x
            while par[r] != r:
                r = par[r]
            while par[x] != r:
                par[x], x = r, par[x]
            return r
        # Regular edges: everything from startEdgeIndex for numEdges. User edges follow at startUserEdgeIndex.
        for i in range(fc):
            s, n = F['se'][i], F['ne'][i]
            for o in E['of'][s:s + n]:
                if o != NONE and o < fc and keep[i] and keep[o] and cell[o, 0] == cell[i, 0] and cell[o, 1] == cell[i, 1]:
                    a, b = find(i), find(int(o))
                    if a != b:
                        par[a] = b
        roots = np.array([find(i) for i in range(fc)])
        roots[~keep] = -1
        uniq, comp = np.unique(roots, return_inverse=True)
        if uniq[0] == -1:
            comp -= 1  # dropped faces get -1
            uniq = uniq[1:]
        base = len(nodes)
        for k in range(len(uniq)):
            m = comp == k
            w = area[m] + 1e-6
            mean = (cen[m] * w[:, None]).sum(0) / w.sum()
            # Stand the node on a real face: the member face closest to the weighted centre.
            idx = np.nonzero(m)[0]
            j = idx[np.argmin(((cen[idx] - mean) ** 2).sum(1))]
            nodes.append((cen[j, 0], cen[j, 1], cen[j, 2], world))
        node_of = np.where(comp >= 0, comp + base, -1)
        for i in range(fc):
            if not keep[i]:
                continue
            s, n = F['se'][i], F['ne'][i]
            for e in range(s, s + n):
                o = E['of'][e]
                if o == NONE:
                    a, b = V[E['a'][e]], V[E['b'][e]]
                    if is_tile:
                        lx, lz = (a[0] + b[0]) * 0.5 - off[0], (a[2] + b[2]) * 0.5 - off[2]
                        mx, mz = lx + off[0], lz + off[2]
                        if min(abs(abs(lx) - 128), abs(abs(lz) - 128)) > 1.5 and not any(
                                x0 <= mx <= x1 and z0 <= mz <= z1 for x0, z0, x1, z1 in boxes):
                            continue
                    L = np.linalg.norm(b - a)
                    for t in np.linspace(0, 1, max(2, int(L) + 1)):
                        p = a + (b - a) * t
                        ports.append((p[0], p[1], p[2], int(node_of[i])))
                elif o < fc and keep[o] and node_of[o] != node_of[i]:
                    x, y = int(node_of[i]), int(node_of[o])
                    links.add((min(x, y), max(x, y), 0))
            su, nu = F['su'][i], F['nu'][i]
            for e in range(su, su + nu):
                o = E['of'][e]
                if o != NONE and o < fc and keep[o] and node_of[o] != node_of[i]:
                    links.add((int(node_of[i]), int(node_of[o]), 1))
    return nm, nodes, links, ports


def main(out):
    names = map_names()
    conv = conv_table()
    jobs = []
    for nm in names:
        a, x, z = int(nm[1:3]), int(nm[4:6]), int(nm[7:9])
        g = to_global(conv, a, x, z)
        if g is None:
            print('no placement for', nm)
            continue
        jobs.append((nm, g[0], g[1]))
    print(len(jobs), 'maps')
    nodes, links, ports = [], set(), []
    # Legacy dungeons first: their footprints decide where tile ground is stitched to them.
    legacy = [j for j in jobs if int(j[0][1:3]) not in (60, 61)]
    tiles = [j for j in jobs if int(j[0][1:3]) in (60, 61)]
    results = []
    with ProcessPoolExecutor(max(1, os.cpu_count() - 2)) as ex:
        boxes = {60: [], 61: []}
        for r in ex.map(build_map, legacy):
            results.append(r)
            pts = np.array([(x, z) for x, y, z, w in r[1]]) if r[1] else None
            if pts is not None and r[1][0][3] in boxes:
                boxes[r[1][0][3]].append((*(pts.min(0) - 8), *(pts.max(0) + 8)))
        print(len(legacy), 'legacy maps,', sum(map(len, boxes.values())), 'footprints', flush=True)
        results += ex.map(build_map, [(nm, w, off, boxes[w]) for nm, w, off in tiles])
    if True:
        for k, (nm, n, l, p) in enumerate(results):
            base = len(nodes)
            nodes += n
            links |= {(a + base, b + base, j) for a, b, j in l}
            ports += [(x, y, z, i + base) for x, y, z, i in p]
            if k % 50 == 0:
                print(k, nm, len(nodes), len(links), len(ports), flush=True)
    # Stitch open borders: points of different meshes within 1 m across and 2 m up/down.
    grid = collections.defaultdict(list)
    for x, y, z, i in ports:
        grid[(round(x / 1.0), round(z / 1.0))].append((x, y, z, i))
    stitched = 0
    for (gx, gz), pts in grid.items():
        near = [q for dx in (-1, 0, 1) for dz in (-1, 0, 1) for q in grid.get((gx + dx, gz + dz), ())]
        for x, y, z, i in pts:
            for x2, y2, z2, j in near:
                if j > i and abs(y - y2) < 2.0 and (x - x2) ** 2 + (z - z2) ** 2 < 1.0 and nodes[i][3] == nodes[j][3]:
                    if (i, j, 0) not in links:
                        links.add((i, j, 0))
                        stitched += 1
    print('nodes', len(nodes), 'links', len(links), 'stitched', stitched)
    adj = [[] for _ in nodes]
    for a, b, jump in links:
        if jump:
            adj[a].append(b | 0x80000000)
        else:
            adj[a].append(b)
            adj[b].append(a)
    with open(out, 'wb') as f:
        f.write(b'ERNV' + struct.pack('<III', VERSION, len(nodes), sum(len(a) for a in adj)))
        f.write(np.array([(x, y, z) for x, y, z, _ in nodes], '<f4').tobytes())
        f.write(np.array([w for *_, w in nodes], 'u1').tobytes())
        first = np.zeros(len(nodes) + 1, '<u4')
        first[1:] = np.cumsum([len(a) for a in adj])
        f.write(first.tobytes())
        f.write(np.array([t for a in adj for t in a], '<u4').tobytes())
    print('wrote', out, os.path.getsize(out) // 1024, 'KiB')
    # Lifts, ladders and seams (rewrites the pack as version 2).
    import portals
    portals.main(out)


if __name__ == '__main__':
    main(sys.argv[1] if len(sys.argv) > 1 else 'erqol_nav.bin')
