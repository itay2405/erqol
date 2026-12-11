"""Read rows of a param from regulation.bin (read-only)."""
import struct
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from archive import dcx, GAME
from layout import layout

KEY = bytes.fromhex('99BFFC366A6BC8C6F5827D093602D676C42892A01C207FB024D3AF4E493FEF99')


def binder():
    raw = open(GAME + '/regulation.bin', 'rb').read()
    dec = Cipher(algorithms.AES(KEY), modes.CBC(raw[:16])).decryptor()
    d = dcx(dec.update(raw[16:]) + dec.finalize())
    assert d[:4] == b'BND4', d[:4]
    cnt, = struct.unpack_from('<i', d, 0xC)
    hs, = struct.unpack_from('<q', d, 0x20)
    out = {}
    for i in range(cnt):
        o = 0x40 + i * hs
        size, = struct.unpack_from('<q', d, o + 8)
        doff, fid, noff = struct.unpack_from('<IiI', d, o + hs - 12)
        e = noff
        while d[e:e + 2] != b'\0\0':
            e += 2
        out[d[noff:e].decode('utf-16le').split('\\')[-1]] = d[doff:doff + size]
    return out


def rows(files, param, struct_name):
    p = files[param + '.param']
    n, = struct.unpack_from('<H', p, 0x0A)
    lay, size = layout(struct_name)
    for i in range(n):
        rid, _, doff = struct.unpack_from('<IIQ', p, 0x40 + i * 24)
        r = {k: struct.unpack_from({'u8': 'B', 'i8': 'b', 'u16': 'H', 'i16': 'h', 'u32': 'I', 'i32': 'i', 'f32': 'f'}[t], p, doff + o)[0]
             for k, (o, t) in lay.items() if t in ('u8', 'u16', 'u32', 'i32', 'f32', 'i16', 'i8')}
        yield rid, r
