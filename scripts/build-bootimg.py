#!/usr/bin/env python3
"""Cria build/boot.img para o Mi 8 Lite (platina). Não toca no aparelho.

Endereços e formato (cabeçalho v0, device tree colado ao kernel) iguais aos
usados pelo postmarketOS neste aparelho.
"""
import gzip, hashlib, pathlib, struct

root = pathlib.Path(__file__).resolve().parent.parent
boot = root / "build/kernel/arch/arm64/boot"
PAGE = 4096
LIMIT = 0x3FFC000  # máximo aceite pelo fastboot do platina
# lunar.silencio: sem texto no ecrã. Para ver o kernel a arrancar, trocar por
# loglevel=7. panic=10: reinicia se falhar.
CMDLINE = b"console=tty0 loglevel=3 lunar.silencio vt.global_cursor_default=0 panic=10 consoleblank=0 pd_ignore_unused clk_ignore_unused"

dtb = (boot / "dts/qcom/sdm660-xiaomi-platina.dtb").read_bytes()
kernel = gzip.compress((boot / "Image").read_bytes(), 9, mtime=0) + dtb
ramdisk = (root / "build/initramfs.cpio.gz").read_bytes()
assert dtb[:4] == b"\xd0\x0d\xfe\xed" and b"xiaomi,platina" in dtb

sha = hashlib.sha1()
for part in (kernel, ramdisk, b""):
    sha.update(part + struct.pack("<I", len(part)))
header = struct.pack(
    "<8s10I16s512s32s1024s", b"ANDROID!",
    len(kernel), 0x00008000, len(ramdisk), 0x01000000, 0, 0x00F00000,
    0x00000100, PAGE, 0, 0, b"LunarOS", CMDLINE, sha.digest(), b"")
pad = lambda b: b + b"\0" * (-len(b) % PAGE)
img = pad(header) + pad(kernel) + pad(ramdisk)
assert len(img) <= LIMIT, "imagem grande demais"
(root / "build/boot.img").write_bytes(img)
print(f"build/boot.img: {len(img) / 1e6:.1f} MB (kernel {len(kernel) / 1e6:.1f}, sistema {len(ramdisk) / 1e6:.1f})")
