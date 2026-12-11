"""List NPC dialogue scripts (talk ESDs) per map: writes esd.txt (local only), lines '<esd id>\t<map>'.
The game reports the ESD id of the conversation in progress (CSPopupMenu.current_talk_id)."""
import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from itemlocs import read
from archive import dcx
from fmgx import bnd4
cands = [(a, b, c) for a in range(10, 46) for b in range(0, 20) for c in range(0, 4)]
cands += [(w, x, z) for w in (60, 61) for x in range(0, 64) for z in range(0, 64)]
out = []
for m in cands:
    name = 'm%02d_%02d_%02d_00' % m
    raw = read(f'/script/talk/{name}.talkesdbnd.dcx')
    if not raw: continue
    for fn, _ in bnd4(dcx(raw)):
        if fn.startswith('t') and fn.endswith('.esd'): out.append((int(fn[1:-4]), name))
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'esd.txt'), 'w') as f:
    for i, n in sorted(out): f.write(f"{i}\t{n}\n")
print(len(out), "scripts")
