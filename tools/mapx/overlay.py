import sys, pickle
from tiles import *
from PIL import ImageDraw
m, area, X0, Z0, x0, y0, w = sys.argv[1], int(sys.argv[2]), float(sys.argv[3]), float(sys.argv[4]), int(sys.argv[5]), int(sys.argv[6]), int(sys.argv[7])
t = load(); G = pickle.load(open('graces_named.pkl', 'rb'))
img = Image.new('RGB', (w, w))
for (mm, l, x, y), d in t.items():
    if mm == m and l == 'L0':
        px, py = x * 256 - x0, (40 - y) * 256 - y0
        if -256 < px < w and -256 < py < w: img.paste(image(d).convert('RGB'), (px, py))
dr = ImageDraw.Draw(img)
for name, rid, a, world, gx, gz in G:
    if world != area or (len(sys.argv) > 8 and a != int(sys.argv[8])): continue
    px, py = gx - X0 - x0, 41 * 256 - (gz - Z0) - y0
    R = max(6, w // 250); dr.ellipse((px - R, py - R, px + R, py + R), fill=(255, 0, 255)); dr.text((px + R + 2, py - 6), name, fill=(255, 255, 0))
img.resize((1000, 1000)).save('ovl.jpg', quality=88)
