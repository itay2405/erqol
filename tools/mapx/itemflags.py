"""name(lower) -> set of 'already received' event flags, from ItemLotParam_map/_enemy."""
import pickle, os
from fmgx import bnd4, fmg
from archive import Archive, dcx
from regulation import binder, rows
CAT = {1: 'GoodsName', 2: 'WeaponName', 3: 'ProtectorName', 4: 'AccessoryName', 5: 'GemName'}
def names():
    out = {v: {} for v in CAT.values()}
    for arc in (Archive('DLC'), Archive('Data0')):
        for p in ('/msg/engus/item_dlc02.msgbnd.dcx', '/msg/engus/item_dlc01.msgbnd.dcx', '/msg/engus/item.msgbnd.dcx'):
            raw = arc.read(p)
            if not raw: continue
            for n, d in bnd4(dcx(raw)):
                base = n.split('.')[0].split('_dlc')[0]
                if base in out:
                    for k, v in fmg(d).items(): out[base].setdefault(k, v)
    return out
def item_flags():
    if os.path.exists('itemflags.pkl'): return pickle.load(open('itemflags.pkl', 'rb'))
    N = names(); f = binder(); res = {}
    for param in ('ItemLotParam_map', 'ItemLotParam_enemy'):
        for rid, r in rows(f, param, 'ITEMLOT_PARAM_ST'):
            for i in range(1, 9):
                iid, cat = r[f'lot_item_id0{i}'], r[f'lot_item_category0{i}']
                flag = r[f'get_item_flag_id0{i}'] or r['get_item_flag_id']
                if not iid or cat not in CAT or not flag: continue
                nm = N[CAT[cat]].get(iid) or (N[CAT[cat]].get(iid - iid % 100) if cat == 2 else None)
                if nm: res.setdefault(nm.strip().lower(), set()).add(flag)
    pickle.dump(res, open('itemflags.pkl', 'wb'))
    return res
if __name__ == '__main__':
    r = item_flags(); print(len(r))
    for n in ["fingerslayer blade", "unalloyed gold needle", "dark moon ring", "spectral steed whistle", "miniature ranni", "cursemark of death",
              "academy glintstone key", "rold medallion", "dectus medallion (left)", "millicent's prosthesis", "alexander's innards", "sewer-gaol key",
              "mending rune of the fell curse", "mending rune of perfect order", "baldachin's blessing", "weathered dagger", "seedbed curse"]:
        print(n, sorted(r.get(n, []))[:6])
