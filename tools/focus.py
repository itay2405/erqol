"""python focus.py game  -> bring ELDEN RING to front, print previous hwnd
   python focus.py <hwnd> -> give focus back to that window"""
import ctypes, sys
u = ctypes.windll.user32
def front(h):
    fg = u.GetForegroundWindow()
    t1 = u.GetWindowThreadProcessId(fg, None); t2 = ctypes.windll.kernel32.GetCurrentThreadId()
    u.AttachThreadInput(t2, t1, True); u.SetForegroundWindow(h); u.AttachThreadInput(t2, t1, False)
if sys.argv[1] == "game":
    print(u.GetForegroundWindow()); front(u.FindWindowW(None, "ELDEN RING™"))
else:
    front(int(sys.argv[1]))
