"""Dump the game's dialogue: TalkParam id -> line text (TalkMsg), for authoring talk: quest conditions.
Writes talk.txt (local only: game text)."""
import sys
from fmgx import bnd4, fmg
from archive import Archive, dcx
from regulation import binder, rows

def talk_text():
    out = {}
    for arc in (Archive('DLC'), Archive('Data0')):
        for p in ('/msg/engus/menu_dlc02.msgbnd.dcx', '/msg/engus/menu_dlc01.msgbnd.dcx', '/msg/engus/menu.msgbnd.dcx'):
            raw = arc.read(p)
            if not raw: continue
            for n, d in bnd4(dcx(raw)):
                if n.split('.')[0].split('_dlc')[0] == 'TalkMsg':
                    for k, v in fmg(d).items():
                        if v: out.setdefault(k, v)
    return out

if __name__ == '__main__':
    T = talk_text()
    f = binder()
    with open('talk.txt', 'w', encoding='utf-8') as o:
        for rid, r in rows(f, 'TalkParam', 'TALK_PARAM_ST'):
            t = T.get(r['msg_id'])
            if t: o.write(f"{rid}\t{r['msg_id']}\t{t.replace(chr(10), ' ')}\n")
    print(len(T), 'lines')
