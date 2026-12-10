"""Static AOB scan of eldenring.exe: python -I aob.py <exe> "<pattern>" ... ; prints file offset + RVA of each match."""
import re, sys, struct
def sections(d):
    pe = struct.unpack_from('<I', d, 0x3C)[0]; n = struct.unpack_from('<H', d, pe+6)[0]; opt = struct.unpack_from('<H', d, pe+20)[0]
    s = pe+24+opt; out=[]
    for i in range(n):
        name, vsize, va, rsize, raw = struct.unpack_from('<8sIIII', d, s+i*40)
        out.append((name.rstrip(b'\0').decode(), va, vsize, raw, rsize))
    return out
def rva(secs, off):
    for n, va, vs, raw, rs in secs:
        if raw <= off < raw+rs: return va+off-raw, n
    return None, None
def compile_pat(p):
    return re.compile(b''.join(b'.' if t in ('?','??') else re.escape(bytes([int(t,16)])) for t in p.split()), re.S)
if __name__ == '__main__':
    d = open(sys.argv[1],'rb').read(); secs = sections(d)
    for p in sys.argv[2:]:
        hits = [m.start() for m in compile_pat(p).finditer(d)]
        print(f'{len(hits)} hit(s): {p}')
        for h in hits[:5]:
            r, n = rva(secs, h); print(f'   off={h:#x} rva={r:#x} {n}')
