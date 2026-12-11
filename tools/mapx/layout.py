"""repr(C) field offsets of generated param structs (primitive fields only)."""
import os, re
# A fromsoftware-rs checkout next to this repo, or set FROMSOFTWARE_RS to its path.
SRC = os.path.join(os.environ.get('FROMSOFTWARE_RS', os.path.join(os.path.dirname(__file__), '..', '..', '..', 'fromsoftware-rs')), 'crates/eldenring/src/param/generated.rs')
SZ = {'u8': 1, 'i8': 1, 'u16': 2, 'i16': 2, 'u32': 4, 'i32': 4, 'f32': 4, 'u64': 8, 'i64': 8, 'f64': 8}
def layout(name):
    s = open(SRC, encoding='utf-8').read()
    body = re.search(r'pub struct %s \{(.*?)\n\}' % name, s, re.S).group(1)
    off, out = 0, {}
    for f, ty in re.findall(r'^\s*(?:pub\s+)?(\w+):\s*([^,]+),', body, re.M):
        m = re.match(r'\[(\w+);\s*(\d+)\]', ty)
        base, n = (m.group(1), int(m.group(2))) if m else (ty.strip(), 1)
        a = SZ[base]
        off = (off + a - 1) // a * a
        out[f] = (off, base)
        off += a * n
    return out, off
