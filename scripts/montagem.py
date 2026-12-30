#!/usr/bin/env python3
"""Junta capturas numa só imagem: montagem.py saida.png a.png b.png ..."""
import struct, sys, zlib
K = 3  # redução

def read(f):
    d = open(f, "rb").read()
    w, h = struct.unpack(">2I", d[16:24])
    i, z = 33, b""
    while i < len(d):
        n = struct.unpack(">I", d[i:i + 4])[0]
        if d[i + 4:i + 8] == b"IDAT":
            z += d[i + 8:i + 8 + n]
        i += n + 12
    return w, h, zlib.decompress(z)

ims = [read(f) for f in sys.argv[2:]]
rows = []
for y in range(0, ims[0][1], K):
    r = b"\0"
    for w, h, p in ims:
        o = y * (w * 3 + 1) + 1
        l = p[o:o + w * 3]
        r += bytes(sum(l[x * 3 + c + 3 * j] for j in range(K)) // K for x in range(0, w, K) for c in range(3))
        r += b"\x60" * 24
    rows.append(r)
ch = lambda t, b: struct.pack(">I", len(b)) + t + b + struct.pack(">I", zlib.crc32(t + b))
open(sys.argv[1], "wb").write(b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">2I5B", (len(rows[0]) - 1) // 3, len(rows), 8, 2, 0, 0, 0))
                              + ch(b"IDAT", zlib.compress(b"".join(rows))) + ch(b"IEND", b""))
