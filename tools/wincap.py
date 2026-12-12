"""Capture ONLY the ELDEN RING window (PrintWindow, full content) to a PNG: python -I wincap.py out.png [scale]"""
import ctypes, sys
from ctypes import wintypes as w
from PIL import Image
u, g = ctypes.windll.user32, ctypes.windll.gdi32
u.SetProcessDPIAware()
hwnd = u.FindWindowW(None, "ELDEN RING™") or u.FindWindowW(None, "ELDEN RING")
if not hwnd: sys.exit("game window not found")
r = w.RECT(); u.GetClientRect(hwnd, ctypes.byref(r)); W, H = r.right, r.bottom
hdc = u.GetDC(hwnd); mdc = g.CreateCompatibleDC(hdc); bmp = g.CreateCompatibleBitmap(hdc, W, H); g.SelectObject(mdc, bmp)
if u.GetForegroundWindow() == hwnd:
    # Copy the game's area of the screen: no message to the game, so no DX12 stall (PrintWindow
    # with full content hitched the game and was waiting on it when it hung, 2026-12-12).
    pt = w.POINT(0, 0); u.ClientToScreen(hwnd, ctypes.byref(pt)); sdc = u.GetDC(None)
    ok = g.BitBlt(mdc, 0, 0, W, H, sdc, pt.x, pt.y, 0x00CC0020); u.ReleaseDC(None, sdc); ok = f"bitblt {ok}"
else:
    ok = u.PrintWindow(hwnd, mdc, 3)  # PW_CLIENTONLY | PW_RENDERFULLCONTENT
class BIH(ctypes.Structure):
    _fields_=[("biSize",w.DWORD),("biWidth",w.LONG),("biHeight",w.LONG),("biPlanes",w.WORD),("biBitCount",w.WORD),("biCompression",w.DWORD),("biSizeImage",w.DWORD),("biXPelsPerMeter",w.LONG),("biYPelsPerMeter",w.LONG),("biClrUsed",w.DWORD),("biClrImportant",w.DWORD)]
bih = BIH(ctypes.sizeof(BIH), W, -H, 1, 32, 0, 0, 0, 0, 0, 0)
buf = ctypes.create_string_buffer(W*H*4); g.GetDIBits(mdc, bmp, 0, H, buf, ctypes.byref(bih), 0)
img = Image.frombuffer("RGB", (W, H), buf, "raw", "BGRX", 0, 1)
s = float(sys.argv[2]) if len(sys.argv) > 2 else 0.5
img.resize((int(W*s), int(H*s))).save(sys.argv[1]); print(f"{W}x{H} printwindow={ok}")
g.DeleteObject(bmp); g.DeleteDC(mdc); u.ReleaseDC(hwnd, hdc)
