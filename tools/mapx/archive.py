"""Minimal reader for Elden Ring's encrypted BHD5/BDT archives (read-only).

Formats follow SoulsFormats (BHD5, DCX KRAK, BXF4, TPF). Oodle comes from the
game's own oo2core_6_win64.dll.
"""
import ctypes, struct, os
from cryptography.hazmat.primitives.serialization import load_pem_public_key
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from keys import KEYS

GAME = os.environ.get("ER_GAME", r"C:/Program Files (x86)/Steam/steamapps/common/ELDEN RING/Game")  # set ER_GAME if installed elsewhere


def path_hash(p):
    p = p.replace('\\', '/').lower()
    if not p.startswith('/'):
        p = '/' + p
    h = 0
    for c in p:
        h = (h * 0x85 + ord(c)) & 0xFFFFFFFFFFFFFFFF
    return h


def rsa_decrypt(data, pem):
    pub = load_pem_public_key(pem.encode()).public_numbers()
    n, e = pub.n, pub.e
    k = (n.bit_length() + 7) // 8
    out = bytearray()
    for i in range(0, len(data), k):
        m = pow(int.from_bytes(data[i:i + k], 'big'), e, n)
        out += m.to_bytes(k - 1, 'big')
    return bytes(out)


class Archive:
    def __init__(self, name):
        self.name = name
        raw = open(os.path.join(GAME, name + '.bhd'), 'rb').read()
        bhd = rsa_decrypt(raw, KEYS[name])
        assert bhd[:4] == b'BHD5', name
        nb, boff = struct.unpack_from('<ii', bhd, 0x10)
        self.files = {}
        for b in range(nb):
            cnt, off = struct.unpack_from('<ii', bhd, boff + b * 8)
            for i in range(cnt):
                h, pad, unpad, doff, sha, aes = struct.unpack_from('<QiiqqQ', bhd, off + i * 40)
                self.files[h] = (pad, unpad, doff, aes)
        self.bhd = bhd
        self.bdt = os.path.join(GAME, name + '.bdt')

    def read(self, path):
        e = self.files.get(path_hash(path))
        if not e:
            return None
        pad, unpad, doff, aes = e
        with open(self.bdt, 'rb') as f:
            f.seek(doff)
            data = bytearray(f.read(pad))
        if aes:
            key = self.bhd[aes:aes + 16]
            n, = struct.unpack_from('<i', self.bhd, aes + 16)
            dec = Cipher(algorithms.AES(key), modes.ECB()).decryptor()
            for r in range(n):
                s, t = struct.unpack_from('<qq', self.bhd, aes + 20 + r * 16)
                if s == -1 or s >= t:
                    continue
                data[s:t] = dec.update(bytes(data[s:t]))
        return bytes(data[:unpad] if unpad else data)


_oodle = None


def dcx(data):
    """Unwrap a DCX container (KRAK/Oodle or DFLT/zlib)."""
    if data[:4] != b'DCX\0':
        return data
    usize, csize = struct.unpack_from('>II', data, 0x1C)
    fmt = data[0x28:0x2C]
    dca = data.index(b'DCA\0')
    start = dca + struct.unpack_from('>I', data, dca + 4)[0]
    comp = data[start:start + csize]
    if fmt == b'ZSTD':
        from compression import zstd  # Python 3.14+
        return zstd.decompress(comp)
    if fmt == b'DFLT':
        import zlib
        return zlib.decompress(comp)
    assert fmt == b'KRAK', fmt
    global _oodle
    if _oodle is None:
        os.add_dll_directory(GAME)
        _oodle = ctypes.WinDLL(os.path.join(GAME, 'oo2core_6_win64.dll'))
        _oodle.OodleLZ_Decompress.restype = ctypes.c_int64
        _oodle.OodleLZ_Decompress.argtypes = [ctypes.c_char_p, ctypes.c_int64, ctypes.c_void_p, ctypes.c_int64] + [ctypes.c_int] * 3 + [ctypes.c_void_p, ctypes.c_int64, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_void_p, ctypes.c_int64, ctypes.c_int]
    out = ctypes.create_string_buffer(usize)
    n = _oodle.OodleLZ_Decompress(comp, len(comp), out, usize, 1, 0, 0, None, 0, None, None, None, 0, 3)
    assert n == usize, (n, usize)
    return out.raw


def bxf4(bhd, bdt):
    """Yield (name, bytes) for a split BXF4 binder."""
    assert bhd[:4] == b'BHF4'
    count, = struct.unpack_from('<i', bhd, 0x0C)
    hsize, = struct.unpack_from('<q', bhd, 0x20)
    unicode = bhd[0x30]
    for i in range(count):
        o = 0x40 + i * hsize
        size, = struct.unpack_from('<q', bhd, o + 8)
        # layout (hsize 0x24): flags, -1, compSize q, uncompSize q, offset u32, id i32, nameOff u32
        doff, fid, noff = struct.unpack_from('<IiI', bhd, o + hsize - 12)
        if unicode:
            e = bhd.index(b'\0\0', noff)
            while (e - noff) % 2:
                e = bhd.index(b'\0\0', e + 1)
            name = bhd[noff:e].decode('utf-16le')
        else:
            name = bhd[noff:bhd.index(b'\0', noff)].decode('shift_jis')
        yield name, bdt[doff:doff + size]


def tpf(data):
    """Yield (name, dds bytes) from a PC TPF."""
    data = dcx(data)
    assert data[:4] == b'TPF\0', data[:4]
    count, = struct.unpack_from('<i', data, 8)
    enc = data[0xE]
    for i in range(count):
        off, size, fmt, typ, mips, fl, noff = struct.unpack_from('<IiBBBBI', data, 0x10 + i * 20)
        if enc == 1:
            e = noff
            while data[e:e + 2] != b'\0\0':
                e += 2
            name = data[noff:e].decode('utf-16le')
        else:
            name = data[noff:data.index(b'\0', noff)].decode('shift_jis')
        yield name, dcx(data[off:off + size])
