"""Keep a test game run out of the user's way: keep the ELDEN RING window on the main screen,
give focus back to the window the user had, and mute only eldenring.exe's audio session.
python stealth.py <prev_hwnd>"""
import ctypes, sys, time
u = ctypes.windll.user32
prev = int(sys.argv[1]) if len(sys.argv) > 1 else 0
hwnd = 0
for _ in range(240):
    hwnd = u.FindWindowW(None, "ELDEN RING™") or u.FindWindowW(None, "ELDEN RING")
    if hwnd: break
    time.sleep(0.25)
if not hwnd: sys.exit("no game window")
muted = False
for i in range(120):
    if i == 0: u.SetWindowPos(hwnd, 0, 0, 0, 2560, 1080, 0x0010)  # main screen, SWP_NOACTIVATE
    if prev and u.GetForegroundWindow() != prev:
        u.AllowSetForegroundWindow(-1); u.SetForegroundWindow(prev)
    if not muted:
        try:
            from pycaw.pycaw import AudioUtilities
            for s in AudioUtilities.GetAllSessions():
                if s.Process and s.Process.name().lower() == "eldenring.exe":
                    s.SimpleAudioVolume.SetMute(1, None); muted = True
        except Exception: pass
    time.sleep(0.5)
print("placed, muted" if muted else "placed, NOT muted")
