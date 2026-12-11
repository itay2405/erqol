"""Pick the fully revealed variant of every map tile and decode it."""
import io, re
from PIL import Image
from archive import bxf4, tpf


def load(bhd_path='mt.bhd', bdt_path='mt.bdt'):
    """{(map, level, x, y): tpf bytes} choosing the fully revealed variant (mask list in 71_maptile.mtmskbnd)."""
    bhd = open(bhd_path, 'rb').read()
    bdt = open(bdt_path, 'rb').read()
    vs = {}
    for n, d in bxf4(bhd, bdt):
        p = n.split('\\')[-1].split('.')[0].split('_')
        vs.setdefault((p[2], p[3], int(p[4]), int(p[5])), []).append((int(p[6], 16), d))
    full = {}
    for i, m in enumerate(('M00', 'M01', 'M10', 'M11')):
        xml = open(f'msk{i}.bin', encoding='utf-8').read()
        for tid, mask in re.findall(r'id="(\d+)" mask="(\d+)"', xml):
            tid = int(tid)  # level*10000 + x*100 + y
            full[(m, f'L{tid // 10000}', tid // 100 % 100, tid % 100)] = int(mask)
    out = {}
    for k, v in vs.items():
        exact = [d for o, d in v if o == full.get(k)]
        if exact:
            out[k] = exact[0]
            continue
        out[k] = min(v, key=lambda e: e[0])[1]  # not in the mask list: the plain tile
    return out


def image(data):
    dds = next(tpf(data))[1]
    return Image.open(io.BytesIO(dds)).convert('RGBA')
