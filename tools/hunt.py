"""Walk to the nearest hostile using real input + the dev 'aim' readout. usage: python hunt.py [max_steps]"""
import ctypes, os, sys, time, re, subprocess
G = r"C:\Program Files (x86)\Steam\steamapps\common\ELDEN RING\Game\erqol"
sys.path.insert(0, os.path.dirname(__file__))
import keys as K
def aim():
    open(G + r"\dev_cmd.txt", "w").write(os.environ.get("AIM", "aim") + "\n"); time.sleep(1.1)
    l = open(G + r"\dev_out.txt").read().strip().splitlines()[-1]
    m = re.search(r"ang=(-?[\d.]+) dist=([\d.]+)", l)
    return (float(m.group(1)), float(m.group(2))) if m else (None, None)
def mouse(dx):
    for _ in range(abs(int(dx)) // 40 + 1):
        step = max(-40, min(40, dx)); dx -= step
        K.send(K.INP(type=0, u=K.U_(mi=K.MI(int(step), 0, 0, 1, 0, 0)))); time.sleep(0.01)
K.focus()
for i in range(int(sys.argv[1]) if len(sys.argv) > 1 else 40):
    a, d = aim()
    print(i, a, d, flush=True)
    if a is None: break
    if d < 3.5: break
    if abs(a) > 0.2: mouse(a * 1000)
    K.key('w', True); K.key('space', True); time.sleep(min(1.2, 0.15 * d)); K.key('space', False); K.key('w', False)
def lmb():
    for f in (2, 4): K.send(K.INP(type=0, u=K.U_(mi=K.MI(0, 0, 0, f, 0, 0)))); time.sleep(0.07)
if len(sys.argv) > 2:
    for j in range(int(sys.argv[2])):
        a, d = aim()
        print('atk', j, a, d, flush=True)
        if a is None: break
        if abs(a) > 0.15: mouse(a * 1000)
        if d > 3.0: K.key('w', True); time.sleep(0.4); K.key('w', False)
        lmb(); time.sleep(0.5)
