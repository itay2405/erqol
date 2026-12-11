"""Real keyboard/mouse input to the game window (user allowed this for the 2026-12-10 overnight test).
usage: python keys.py focus | key <name> [hold_s] | hold <name> <s> | wait <s> | click <x> <y> | drag <x0> <y0> <x1> <y1> | mmove <dx> <dy> | type <text> ... (chained)"""
import ctypes, sys, time
from ctypes import wintypes as w
u = ctypes.windll.user32
SC = {'esc':1,'1':2,'2':3,'3':4,'4':5,'q':16,'w':17,'e':18,'r':19,'t':20,'y':21,'u':22,'i':23,'o':24,'p':25,'enter':28,'ctrl':29,
      'a':30,'s':31,'d':32,'f':33,'g':34,'h':35,'j':36,'k':37,'l':38,'shift':42,'z':44,'x':45,'c':46,'v':47,'b':48,'n':49,'m':50,
      'space':57,'f1':59,'f2':60,'f3':61,'f4':62,'f5':63,'f6':64,'f7':65,'f8':66,'f9':67,'f10':68,'f11':87,'f12':88,'minus':12,'equals':13,'tab':15,
      'up':(72,1),'down':(80,1),'left':(75,1),'right':(77,1),'backspace':14}
VK = {'f5':0x74,'f6':0x75,'f7':0x76,'f8':0x77,'f11':0x7A,'f12':0x7B}
class KI(ctypes.Structure): _fields_=[('wVk',w.WORD),('wScan',w.WORD),('dwFlags',w.DWORD),('time',w.DWORD),('extra',ctypes.c_size_t)]
class MI(ctypes.Structure): _fields_=[('dx',w.LONG),('dy',w.LONG),('data',w.DWORD),('dwFlags',w.DWORD),('time',w.DWORD),('extra',ctypes.c_size_t)]
class U_(ctypes.Union): _fields_=[('ki',KI),('mi',MI),('pad',ctypes.c_byte*32)]
class INP(ctypes.Structure): _fields_=[('type',w.DWORD),('u',U_)]
def send(i): u.SendInput(1, ctypes.byref(i), ctypes.sizeof(INP))
def key(name, down):
    sc = SC[name]; ext = 0
    if isinstance(sc, tuple): sc, ext = sc[0], 1
    i = INP(type=1); i.u.ki = KI(VK.get(name, 0), sc, 0x8 | (0 if down else 2) | ext, 0, 0); send(i)
def game():
    res = []
    @ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
    def cb(h, _):
        b = ctypes.create_unicode_buffer(64); u.GetWindowTextW(h, b, 64)
        if b.value.startswith('ELDEN RING'): res.append(h)
        return True
    u.EnumWindows(cb, 0); return res[0] if res else None
def focus():
    h = game(); u.ShowWindow(h, 9)
    # Alt tap lets SetForegroundWindow succeed from a background process.
    key_vk = lambda vk, d: send(INP(type=1, u=U_(ki=KI(vk, 0, 0 if d else 2, 0, 0))))
    key_vk(0x12, True); key_vk(0x12, False); u.SetForegroundWindow(h); time.sleep(0.5)
a = sys.argv[1:] if __name__ == "__main__" else []; i = 0
while i < len(a):
    c = a[i]
    if c == 'focus': focus(); i += 1
    elif c == 'wait': time.sleep(float(a[i+1])); i += 2
    elif c in ('key', 'hold'):
        t = float(a[i+2]) if i+2 < len(a) and a[i+2].replace('.','',1).isdigit() else 0.08
        key(a[i+1], True); time.sleep(t); key(a[i+1], False); time.sleep(0.12)
        i += 3 if t != 0.08 or (i+2 < len(a) and a[i+2] == '0.08') else 2
    elif c == 'click':
        h = game(); r = w.RECT(); u.GetWindowRect(h, ctypes.byref(r)); pt = w.POINT(0, 0); u.ClientToScreen(h, ctypes.byref(pt))
        u.SetCursorPos(pt.x + int(a[i+1]), pt.y + int(a[i+2])); time.sleep(0.1)
        for f in (2, 4): send(INP(type=0, u=U_(mi=MI(0, 0, 0, f, 0, 0)))); time.sleep(0.06)
        i += 3
    elif c == 'drag':  # left-drag between two client points: drag x0 y0 x1 y1
        h = game(); pt = w.POINT(0, 0); u.ClientToScreen(h, ctypes.byref(pt))
        x0, y0, x1, y1 = (int(v) for v in a[i+1:i+5])
        u.SetCursorPos(pt.x + x0, pt.y + y0); time.sleep(0.1)
        send(INP(type=0, u=U_(mi=MI(0, 0, 0, 2, 0, 0)))); time.sleep(0.1)
        for k in range(1, 21): u.SetCursorPos(pt.x + x0 + (x1 - x0) * k // 20, pt.y + y0 + (y1 - y0) * k // 20); time.sleep(0.02)
        time.sleep(0.1); send(INP(type=0, u=U_(mi=MI(0, 0, 0, 4, 0, 0)))); time.sleep(0.06)
        i += 5
    elif c in ('wheel', 'hover'):  # wheel x y notches (+ = up/zoom in) | hover x y: put the cursor on a client point
        h = game(); pt = w.POINT(0, 0); u.ClientToScreen(h, ctypes.byref(pt))
        u.SetCursorPos(pt.x + int(a[i+1]), pt.y + int(a[i+2])); time.sleep(0.15)
        if c == 'hover': i += 3; continue
        n = int(a[i+3])
        for _ in range(abs(n)): send(INP(type=0, u=U_(mi=MI(0, 0, ctypes.c_ulong(120 if n > 0 else -120 & 0xFFFFFFFF).value, 0x0800, 0, 0)))); time.sleep(0.12)
        i += 4
    elif c == 'mmove':  # relative mouse move in 20 steps (turns the camera)
        dx, dy = int(a[i+1]), int(a[i+2])
        for _ in range(20): send(INP(type=0, u=U_(mi=MI(dx // 20, dy // 20, 0, 1, 0, 0)))); time.sleep(0.01)
        i += 3
    elif c == 'type':
        for ch in a[i+1]: key(ch if ch != ' ' else 'space', True); time.sleep(0.03); key(ch if ch != ' ' else 'space', False); time.sleep(0.05)
        i += 2
    else: raise SystemExit('bad ' + c)
