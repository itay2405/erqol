"""python -I dis.py <exe> <rva_hex> [before] [after] : disassemble around an RVA."""
import sys, os; sys.path.insert(0, os.path.dirname(os.path.abspath(__file__))); import capstone, aob
d=open(sys.argv[1],'rb').read(); secs=aob.sections(d)
def off(r):
    for n,va,vs,raw,rs in secs:
        if va<=r<va+rs: return raw+r-va
r=int(sys.argv[2],16); b=int(sys.argv[3]) if len(sys.argv)>3 else 48; a=int(sys.argv[4]) if len(sys.argv)>4 else 64
md=capstone.Cs(capstone.CS_ARCH_X86,capstone.CS_MODE_64)
o=off(r-b)
for i in md.disasm(d[o:o+b+a], r-b):
    print(f"{'>>' if i.address==r else '  '}{i.address:#x}: {i.bytes.hex():24} {i.mnemonic} {i.op_str}")
