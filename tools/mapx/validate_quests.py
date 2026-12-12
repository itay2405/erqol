from pathlib import Path
"""Check every boss/grace/item reference in data/quests.toml against the game's own data."""
import re, sys, pickle, os, tomllib
from fmgx import bnd4, fmg
from archive import Archive, dcx
from regulation import binder, rows

CACHE = 'refdata.pkl'
def refdata():
    if os.path.exists(CACHE): return pickle.load(open(CACHE, 'rb'))
    items, places = set(), {}
    a = Archive('DLC'), Archive('Data0')
    for arc in a:
        for p in ('/msg/engus/item_dlc02.msgbnd.dcx', '/msg/engus/item_dlc01.msgbnd.dcx', '/msg/engus/item.msgbnd.dcx'):
            raw = arc.read(p)
            if not raw: continue
            for n, d in bnd4(dcx(raw)):
                base = n.split('.')[0].split('_dlc')[0]
                if base in ('GoodsName', 'WeaponName', 'ProtectorName', 'AccessoryName', 'GemName'):
                    items |= {v.strip().lower() for v in fmg(d).values() if v.strip()}
                if base == 'PlaceName':
                    for k, v in fmg(d).items(): places.setdefault(k, v)
    f = binder()
    graces = {places.get(r['text_id1'], '').lower() for _, r in rows(f, 'BonfireWarpParam', 'BONFIRE_WARP_PARAM_ST') if r['eventflag_id']}
    from layout import layout
    bosses = {rid for rid, r in rows(f, 'GameAreaParam', 'GAME_AREA_PARAM_ST') if r['defeat_boss_flag_id']}
    data = (items, graces, bosses)
    pickle.dump(data, open(CACHE, 'wb'))
    return data

def main(*paths):
    items, graces, bosses = refdata()
    esd = [l.split('\t')[0] for l in open(Path(__file__).with_name('esd.txt'))] if Path(__file__).with_name('esd.txt').exists() else []
    def talk_ok(v):
        # Without esd.txt (python talkesd.py) only the format can be checked.
        return v.isdigit() and 4 <= len(v) <= 9 and (not esd or any(e.startswith(v) for e in esd))
    from itemflags import item_flags
    lotflags = set().union(*item_flags().values())
    db = {'quest': [], 'choice': []}
    for path in paths:
        d = tomllib.load(open(path, 'rb'))
        db['quest'] += d.get('quest', []); db['choice'] += d.get('choice', [])
    def check(qid, specs):
        for where, spec in specs:
            for alt in filter(None, (y.strip() for x in spec.split(' | ') for y in x.split(' & '))):
                if alt == 'manual': continue
                k, _, v = alt.partition(':')
                v = v.strip()
                ok = {'item': lambda: v.lower() in items, 'grace': lambda: v.lower() in graces,
                      'boss': lambda: v.isdigit() and int(v) in bosses, 'flag': lambda: v.isdigit() and (not 400000 <= int(v) < 401000 or int(v) in lotflags), 'talk': lambda: talk_ok(v), 'pos': lambda: len(v.split(',')) == 6 and v.split(',')[0] in ('60', '61')}.get(k, lambda: False)()
                if not ok: bad.append(f"{qid} {where}: {alt}")
    bad = []
    ids = set()
    for q in db['quest']:
        if q['id'] in ids: bad.append(f"{q['id']}: duplicate id")
        ids.add(q['id'])
        specs = [('start', q.get('start', '')), ('npc_at', q.get('npc_at', '')), ('fail', q.get('fail', ''))] + [(f"step {i}", s.get(k, '')) for i, s in enumerate(q['step']) for k in ('done', 'at', 'npc_at')]
        check(q['id'], specs)
    for c in db.get('choice', []):
        check(c['id'], [('alert', c.get('alert', '')), ('near', c.get('near', '')), ('unless', c.get('unless', '')), ('when', c.get('when', ''))] + [(f"option {i}", o.get('detect', '')) for i, o in enumerate(c['option'])])
    manual = sum(1 for q in db['quest'] for s in q['step'] if s.get('done', 'manual') == 'manual')
    print(f"{len(db['quest'])} quests, {sum(len(q['step']) for q in db['quest'])} steps, {manual} manual-only")
    for b in bad: print('BAD', b)
    return not bad

if __name__ == '__main__':
    sys.exit(0 if main(*sys.argv[1:]) else 1)
