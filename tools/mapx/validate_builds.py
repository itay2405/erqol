"""Check data/builds.toml against the game and write what the mod needs at runtime:
  data/build_ids.tsv    item name -> kind (weapon / goods / talisman / gem) and param id
  data/build_items.tsv  item name, kind label, stage, waypoint spec, where-to-get text, Str/Dex/Int/Fai/Arc needed
Stages and sources come from data/acquire.tsv (acquire.py); "Name@3" in a build overrides the stage.
    python validate_builds.py
"""
import os, sys, tomllib
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from validate_quests import refdata
from fmgx import bnd4, fmg
from archive import Archive, dcx
from regulation import binder, rows

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', '..')
SPECS = ['Strength', 'Dexterity', 'Intelligence', 'Faith', 'Arcane']
MIN_PER_SPEC = 20


def names():
    """lowercase name -> (kind, lowest param id, exact name), from the game's item name tables."""
    out = {}
    for arc in (Archive('DLC'), Archive('Data0')):
        for p in ('/msg/engus/item_dlc02.msgbnd.dcx', '/msg/engus/item_dlc01.msgbnd.dcx', '/msg/engus/item.msgbnd.dcx'):
            raw = arc.read(p)
            if not raw: continue
            for n, d in bnd4(dcx(raw)):
                kind = {'WeaponName': 'weapon', 'GoodsName': 'goods', 'AccessoryName': 'talisman', 'GemName': 'gem'}.get(n.split('.')[0].split('_dlc')[0])
                if not kind: continue
                for k, v in fmg(d).items():
                    v = v.strip()
                    if v and (v.lower() not in out or k < out[v.lower()][1]): out[v.lower()] = (kind, k, v)
    return out


def split(n):
    name, _, st = n.partition('@')
    return name, (int(st) if st else None)


def main():
    d = tomllib.load(open(os.path.join(ROOT, 'data', 'builds.toml'), 'rb'))
    items, graces, bosses = refdata()
    ids = names()
    f = binder()
    weap = dict(rows(f, 'EquipParamWeapon', 'EQUIP_PARAM_WEAPON_ST'))
    magic = dict(rows(f, 'Magic', 'MAGIC_PARAM_ST'))
    acq = {}
    for l in open(os.path.join(ROOT, 'data', 'acquire.tsv'), encoding='utf-8'):
        n, st, at, text = l.rstrip('\n').split('\t')
        acq[n] = (int(st) if st else None, at, text)
    nst = len(d['stage'])
    bad, out, per = [], {}, {s: 0 for s in SPECS}
    seen = set()
    for b in d['build']:
        bid = b['id']
        if bid in seen: bad.append(f"{bid}: duplicate id")
        seen.add(bid)
        if b['spec'] not in per: bad.append(f"{bid}: spec {b['spec']!r}")
        else: per[b['spec']] += 1
        fin = b['final']
        if len(fin) != 8 or any(not 1 <= v <= 99 for v in fin): bad.append(f"{bid}: final must be 8 values 1-99")
        if sum(fin) - 79 > 200: bad.append(f"{bid}: final level {sum(fin) - 79}")
        for raw in b['items'] + b.get('temp', []):
            n, st = split(raw)
            if n.lower() not in ids: bad.append(f"{bid}: no item named {n!r}"); continue
            kind, pid, exact = ids[n.lower()]
            if exact != n: bad.append(f"{bid}: {n!r} is spelled {exact!r} in the game")
            a = acq.get(n, (None, '', ''))
            stage = st if st is not None else a[0]
            if stage is None or not 0 <= stage < nst: bad.append(f"{bid}: no stage for {n!r} (add '@N' or a source in acquire.py)"); continue
            if not a[2]: bad.append(f"{bid}: no source text for {n!r}")
            k, _, v = (a[1] or 'none:').partition(':')
            ok = {'item': lambda: v.lower() in items, 'grace': lambda: v.lower() in graces, 'boss': lambda: v.isdigit() and int(v) in bosses, 'none': lambda: True}.get(k, lambda: False)()
            if not ok: bad.append(f"{bid} {n}: at {a[1]!r}")
            req = [0] * 5
            label = {'talisman': 'Talisman', 'gem': 'Ash of War'}.get(kind, '')
            if kind == 'weapon':
                w = weap[pid]
                req = [w['proper_strength'], w['proper_agility'], w['proper_magic'], w['proper_faith'], w['proper_luck']]
                label = 'Catalyst' if any(x in n for x in ('Staff', 'Seal', 'Scepter')) else 'Weapon'
            elif kind == 'goods':
                if pid in magic:
                    m = magic[pid]
                    req = [0, 0, m['requirement_intellect'], m['requirement_faith'], m['requirement_luck']]
                    label = 'Sorcery' if req[2] else 'Incantation'
                elif pid % 1000000 >= 200000: label = 'Spirit ash'
                else: label = 'Item'
            # Gear you keep must be usable with the final stats (Strength may be two-handed: x1.5).
            if raw in b['items'] and req != [0] * 5:
                have = [fin[3], fin[4], fin[5], fin[6], fin[7]]
                short = [(lbl, r) for lbl, r, h, two in zip(['Str', 'Dex', 'Int', 'Fai', 'Arc'], req, have, [True, False, False, False, False]) if r > (int(h * 1.5) if two else h)]
                if short: bad.append(f"{bid}: final stats can't use {n} (needs {short})")
            out[n] = (label, kind, pid, stage if st is None else st, a[1], a[2], req)
            if st is not None: out[n + '@' + str(st)] = out[n]
    for s, c in per.items():
        if c < MIN_PER_SPEC: bad.append(f"only {c} {s} builds (want {MIN_PER_SPEC}+)")
    with open(os.path.join(ROOT, 'data', 'build_ids.tsv'), 'w', newline='\n', encoding='utf-8') as fh:
        for n, (_, kind, pid, *_r) in sorted(out.items()):
            if '@' not in n: fh.write(f'{n}\t{kind}\t{pid}\n')
    with open(os.path.join(ROOT, 'data', 'build_items.tsv'), 'w', newline='\n', encoding='utf-8') as fh:
        for n, (label, _, _, st, at, text, req) in sorted(out.items()):
            fh.write('\t'.join([n, label, str(st), at, text] + [str(r) for r in req]) + '\n')
    print('\n'.join(bad) or f"ok: {len(d['build'])} builds ({', '.join(f'{c} {s}' for s, c in per.items())}), {len(out)} items")
    return not bad


if __name__ == '__main__':
    sys.exit(0 if main() else 1)
