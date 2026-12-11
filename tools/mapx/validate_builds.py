"""Check data/builds.toml against the game (item names, graces, bosses) and write data/build_ids.tsv:
item name -> kind (weapon / goods / talisman) and param id, so the mod can read requirements and
attack rating for items you don't own yet.
    python validate_builds.py
"""
import os, sys, tomllib
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from validate_quests import refdata
from fmgx import bnd4, fmg
from archive import Archive, dcx

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
STATS = 8


def names():
    """lowercase name -> (kind, lowest param id), from the game's item name tables."""
    out = {}
    for arc in (Archive('DLC'), Archive('Data0')):
        for p in ('/msg/engus/item_dlc02.msgbnd.dcx', '/msg/engus/item_dlc01.msgbnd.dcx', '/msg/engus/item.msgbnd.dcx'):
            raw = arc.read(p)
            if not raw: continue
            for n, d in bnd4(dcx(raw)):
                kind = {'WeaponName': 'weapon', 'GoodsName': 'goods', 'AccessoryName': 'talisman'}.get(n.split('.')[0].split('_dlc')[0])
                if not kind: continue
                for k, v in fmg(d).items():
                    v = v.strip().lower()
                    if v and (v not in out or k < out[v][1]): out[v] = (kind, k)
    return out


def main():
    d = tomllib.load(open(os.path.join(ROOT, 'data', 'builds.toml'), 'rb'))
    items, graces, bosses = refdata()
    ids = names()
    bad, used = [], {}
    nst = len(d['stage'])
    for b in d['build']:
        if len(b['stats']) != nst or any(len(s) != STATS for s in b['stats']): bad.append(f"{b['id']}: stats must be {nst} stages x {STATS}")
        if sorted(b['order']) != sorted(['vigor', 'mind', 'endurance', 'strength', 'dexterity', 'intelligence', 'faith', 'arcane']): bad.append(f"{b['id']}: order")
        for s in b['stats']:
            if sum(s) - 79 > 170: bad.append(f"{b['id']}: a stage needs level {sum(s) - 79}")
        for it in b['item']:
            n = it['name']
            if n.lower() not in items: bad.append(f"{b['id']}: no item named {n!r}")
            if n.lower() in ids: used[n] = ids[n.lower()]
            if not 0 <= it['stage'] < nst: bad.append(f"{b['id']} {n}: stage")
            k, _, v = it.get('at', 'none:').partition(':')
            ok = {'item': lambda: v.lower() in items, 'grace': lambda: v.lower() in graces, 'boss': lambda: v.isdigit() and int(v) in bosses, 'none': lambda: True}.get(k, lambda: False)()
            if not ok: bad.append(f"{b['id']} {n}: at {it['at']!r}")
            if it.get('temp') and not any(x['name'] == it['temp'] for x in b['item']): bad.append(f"{b['id']} {n}: temp {it['temp']!r} isn't in the build")
    with open(os.path.join(ROOT, 'data', 'build_ids.tsv'), 'w', newline='\n') as f:
        for n, (kind, k) in sorted(used.items()): f.write(f'{n}\t{kind}\t{k}\n')
    print('\n'.join(bad) or f"ok: {len(d['build'])} builds, {sum(len(b['item']) for b in d['build'])} items, {len(used)} ids")
    return not bad


if __name__ == '__main__':
    sys.exit(0 if main() else 1)
