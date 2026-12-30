#!/usr/bin/env python3
"""Converte uma imagem com buracos no formato "sparse" do fastboot."""
import os, struct, sys

BLK = 4096
src, dst = sys.argv[1:3]
f = open(src, "rb")
size = os.path.getsize(src)
chunks, pos = [], 0  # (tem dados, bloco inicial, blocos)
while pos < size:
    try:
        data = os.lseek(f.fileno(), pos, os.SEEK_DATA) // BLK * BLK
    except OSError:
        data = size
    if data > pos:
        chunks.append((False, pos // BLK, (data - pos) // BLK))
    if data >= size:
        break
    end = min(size, -(-os.lseek(f.fileno(), data, os.SEEK_HOLE) // BLK) * BLK)
    chunks.append((True, data // BLK, (end - data) // BLK))
    pos = end
with open(dst, "wb") as o:
    o.write(struct.pack("<I4H4I", 0xED26FF3A, 1, 0, 28, 12, BLK, size // BLK, len(chunks), 0))
    for has, start, n in chunks:
        o.write(struct.pack("<2H2I", 0xCAC1 if has else 0xCAC3, 0, n, 12 + (n * BLK if has else 0)))
        if has:
            f.seek(start * BLK)
            for _ in range(n):
                o.write(f.read(BLK))
print(f"{dst}: {os.path.getsize(dst) / 1e6:.1f} MB para {size / 1e9:.1f} GB, {len(chunks)} partes")
