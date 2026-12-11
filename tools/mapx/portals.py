"""Adds lifts and ladders to a navigation pack built by navgraph.py.

Lifts (assets flagged "move object") and ladders (flagged "ladder") in AssetEnvironmentGeometryParam are
found in every map's MSB. Around each one, the pack's nodes are grouped by height; levels that walking
can't connect (or only by a long way round) get a link both ways, so routes ride the lift or climb the
ladder. The pack is rewritten as version 2 with a portal table at the end (kind, bottom, top) for the map.

    python portals.py erqol_nav.bin
"""
import heapq, struct, sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
from scipy.spatial import cKDTree
import navgraph as ng
from msb import params, wstr
from archive import dcx
from regulation import binder, rows

LIFT, LADDER, GRAND = 1, 2, 3
# Horizontal reach around the asset (nodes are 16 m cell centres) and the most height a ride can cover.
REACH = {LIFT: 14.0, LADDER: 9.0}
RISE = {LIFT: 260.0, LADDER: 40.0}


def kinds():
    out = {}
    for rid, r in rows(binder(), 'AssetEnvironmentGeometryParam', 'ASSET_GEOMETORY_PARAM_ST'):
        if r['bits_3c'] & 1: out[rid] = LADDER
        elif r['bits_3c'] & 2: out[rid] = LIFT
    return out


def assets(nm, want):
    raw = ng.read(f'/map/mapstudio/{nm}.msb.dcx')
    if not raw: return
    d = dcx(raw)
    P = params(d)
    models = [wstr(d, o + struct.unpack_from('<q', d, o)[0]) for o in P['MODEL_PARAM_ST']]
    for o in P['PARTS_PARAM_ST']:
        typ, _, midx = struct.unpack_from('<iii', d, o + 0xC)
        if typ != 13 or not 0 <= midx < len(models): continue
        m = models[midx]
        try: rid = int(m[3:6]) * 1000 + int(m[7:10])
        except ValueError: continue
        if rid in want:
            yield want[rid], m, struct.unpack_from('<3f', d, o + 0x20)


def load(path):
    d = open(path, 'rb').read()
    n, m = struct.unpack_from('<II', d, 8)
    pos = np.frombuffer(d, '<f4', n * 3, 16).reshape(n, 3).copy()
    world = np.frombuffer(d, 'u1', n, 16 + n * 12).copy()
    fo = 16 + n * 13
    first = np.frombuffer(d, '<u4', n + 1, fo).copy()
    link = np.frombuffer(d, '<u4', m, fo + (n + 1) * 4).copy()
    return pos, world, first, link


def area_sizes(first, link, labels=False):
    from scipy.sparse import csr_matrix
    from scipy.sparse.csgraph import connected_components
    n = len(first) - 1
    src = np.repeat(np.arange(n), np.diff(first))
    g = csr_matrix((np.ones(len(link)), (src, link & 0x7FFFFFFF)), shape=(n, n))
    _, lab = connected_components(g, directed=False)
    return (np.bincount(lab)[lab], lab) if labels else np.bincount(lab)[lab]


def grand_lifts():
    from archive import Archive
    from fmgx import bnd4, fmg
    import graces
    names = {}
    for n, d in bnd4(dcx(Archive('Data0').read('/msg/engus/item.msgbnd.dcx'))):
        if n.split('.')[0] == 'PlaceName': names.update(fmg(d))
    text = {rid: r['text_id1'] for rid, r in rows(binder(), 'BonfireWarpParam', 'BONFIRE_WARP_PARAM_ST')}
    for rid, _, w, x, z in graces.graces():
        nm = names.get(text[rid], '')
        if nm.startswith('Grand Lift'): yield nm, w, x, z


def seams(pos, world, first, link, r=3.0):
    from scipy.sparse import csr_matrix
    from scipy.sparse.csgraph import connected_components
    n = len(first) - 1
    src = np.repeat(np.arange(n), np.diff(first))
    _, lab = connected_components(csr_matrix((np.ones(len(link)), (src, link & 0x7FFFFFFF)), shape=(n, n)), directed=False)
    size = np.bincount(lab)[lab]
    ids = np.nonzero(size >= 300)[0]
    p = pos[ids].astype(np.float64)
    p[:, 1] *= 2.0
    p[:, 0] += world[ids] * 1e6  # never across worlds
    pairs = cKDTree(p).query_pairs(r, output_type='ndarray')
    pairs = ids[pairs]
    pairs = pairs[lab[pairs[:, 0]] != lab[pairs[:, 1]]]
    adj = [list(link[first[i]:first[i + 1]]) for i in range(n)]
    for a, b in pairs:
        adj[a].append(int(b))
        adj[b].append(int(a))
    first2 = np.zeros(n + 1, '<u4')
    first2[1:] = np.cumsum([len(x) for x in adj])
    return first2, np.array([t for x in adj for t in x], '<u4'), len(pairs)


def walk_dist(first, link, pos, a, b, limit):
    """Walking distance a -> b over plain links, or inf past `limit` metres."""
    dist = {a: 0.0}
    q = [(0.0, a)]
    while q:
        g, u = heapq.heappop(q)
        if u == b: return g
        if g > limit or g > dist.get(u, 1e18): continue
        for l in link[first[u]:first[u + 1]]:
            if l & 0x80000000: continue
            v = int(l)
            ng_ = g + float(np.linalg.norm(pos[u] - pos[v]))
            if ng_ < dist.get(v, 1e18):
                dist[v] = ng_
                heapq.heappush(q, (ng_, v))
    return float('inf')


def levels(idx, pos):
    """Group node indices by height (a gap over 3 m starts a new level)."""
    idx = sorted(idx, key=lambda i: pos[i][1])
    out, cur = [], [idx[0]]
    for i in idx[1:]:
        if pos[i][1] - pos[cur[-1]][1] > 3.0:
            out.append(cur)
            cur = []
        cur.append(i)
    out.append(cur)
    return out


def main(path):
    want = kinds()
    conv = ng.conv_table()
    pos, world, first, link = load(path)
    # Seams first: separate large areas whose nodes nearly touch (fog walls, gates, map borders the
    # builder's 0.75 m stitch missed) are one walkable area.
    first, link, nseam = seams(pos, world, first, link)
    print('seam links', nseam)
    sizes, area = area_sizes(first, link, labels=True)
    big = sizes >= 300
    trees = {w: (cKDTree(pos[world == w][:, [0, 2]]), np.nonzero(world == w)[0]) for w in np.unique(world)}
    found = []
    for nm in ng.map_names():
        g = ng.to_global(conv, int(nm[1:3]), int(nm[4:6]), int(nm[7:9]))
        if g is None: continue
        for kind, model, p in assets(nm, want):
            found.append((kind, model, g[0], np.array(p) + g[1], nm))
    print(len(found), 'lift/ladder assets')
    # The two Grand Lifts are scripted platforms, not flagged assets: they stand by graces of that name.
    for name, w, x, z in grand_lifts():
        found.append((GRAND, name, w, np.array([x, np.nan, z]), ''))
    extra, portals = [], []
    seen = set()
    for kind, model, w, p, nm in found:
        if w not in trees: continue
        tree, ids = trees[w]
        if kind == GRAND:
            near = [int(ids[k]) for k in tree.query_ball_point([p[0], p[2]], 150.0)]
            # Lowest and highest levels that belong to large walkable areas; the lift is where their landings
            # sit right above each other (the closest pair across, not the grace beside it).
            near = [i for i in near if big[i]]
            if not near: continue
            lv = levels(near, pos)
            if len(lv) < 2: print('grand lift', model, 'has one level'); continue
            # Bottom landing: the level of the node nearest the grace (the grace stands at the bottom).
            g0 = min(near, key=lambda i: (pos[i][0] - p[0]) ** 2 + (pos[i][2] - p[2]) ** 2)
            lo = np.array(next(l for l in lv if g0 in l))
            # Top landing: higher by over 50 m and in another walkable area than the bottom (that's what the
            # lift joins); falls back to the highest level.
            hi = np.array([i for i in near if pos[i][1] > pos[lo[0]][1] + 50 and area[i] != area[lo[0]]] or lv[-1])
            dd = np.hypot(pos[lo][:, None, 0] - pos[hi][None, :, 0], pos[lo][:, None, 2] - pos[hi][None, :, 2])
            ka, kb = np.unravel_index(dd.argmin(), dd.shape)
            a, b = int(lo[ka]), int(hi[kb])
            print('grand lift', model, 'landings %.0f m apart, %.0f m from the grace' % (dd[ka, kb], np.hypot(pos[a][0] - p[0], pos[a][2] - p[2])))
            extra += [(a, b), (b, a)]
            portals.append((LIFT, w, pos[a], pos[b]))
            print('grand lift', model, 'rise %.0f m' % (pos[b][1] - pos[a][1]))
            continue
        near = [int(ids[k]) for k in tree.query_ball_point([p[0], p[2]], REACH[kind])]
        near = [i for i in near if abs(pos[i][1] - p[1]) < RISE[kind]]
        if len(near) < 2: continue
        lv = levels(near, pos)
        if len(lv) < 2: continue
        # The asset's own level (lifts rest at one end, ladders stand on the bottom).
        here = min(range(len(lv)), key=lambda k: min(abs(pos[i][1] - p[1]) for i in lv[k]))
        if min(abs(pos[i][1] - p[1]) for i in lv[here]) > 6.0: continue
        a = min(lv[here], key=lambda i: (pos[i][0] - p[0]) ** 2 + (pos[i][2] - p[2]) ** 2)
        others = [k for k in range(len(lv)) if k != here]
        # Ladders go to the next level up only; lifts to the furthest level (their other stop).
        if kind == LADDER:
            up = [k for k in others if k > here]
            if not up: continue
            others = [min(up)]
        else:
            # A lift's other stop: a level in a different walkable area if there is one (that's what the
            # lift is for), else the furthest level.
            away = [k for k in others if not any(area[i] == area[a] for i in lv[k]) and any(big[i] for i in lv[k])]
            others = [max(away or others, key=lambda k: abs(pos[lv[k][0]][1] - p[1]))]
        for k in others:
            b = min(lv[k], key=lambda i: (pos[i][0] - p[0]) ** 2 + (pos[i][2] - p[2]) ** 2)
            rise = abs(float(pos[b][1] - pos[a][1]))
            if rise < 4.0 or (a, b) in seen: continue
            # Already walkable without a big detour: not a real shortcut (stairs next to a ladder, a door).
            if walk_dist(first, link, pos, a, b, 3 * rise + 40) < 3 * rise + 40: continue
            seen.add((a, b))
            extra += [(a, b), (b, a)]
            lo, hi = (a, b) if pos[a][1] < pos[b][1] else (b, a)
            portals.append((kind, w, pos[lo], pos[hi]))
    print('linked', len(portals), 'portals:', sum(1 for p in portals if p[0] == LIFT), 'lifts,', sum(1 for p in portals if p[0] == LADDER), 'ladders')
    # Rewrite with the new links (one-way bit set: they're not walking) and the portal table.
    n = len(pos)
    adj = [list(link[first[i]:first[i + 1]]) for i in range(n)]
    for a, b in extra: adj[a].append(b | 0x80000000)
    first2 = np.zeros(n + 1, '<u4')
    first2[1:] = np.cumsum([len(x) for x in adj])
    with open(path, 'wb') as f:
        f.write(b'ERNV' + struct.pack('<III', 2, n, int(first2[-1])))
        f.write(pos.astype('<f4').tobytes())
        f.write(world.astype('u1').tobytes())
        f.write(first2.tobytes())
        f.write(np.array([t for x in adj for t in x], '<u4').tobytes())
        f.write(struct.pack('<I', len(portals)))
        for kind, w, lo, hi in portals:
            f.write(struct.pack('<BB2x6f', kind, int(w), *lo, *hi))
    print('wrote', path, os.path.getsize(path) // 1024, 'KiB')


if __name__ == '__main__':
    main(sys.argv[1] if len(sys.argv) > 1 else 'erqol_nav.bin')
