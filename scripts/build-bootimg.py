#!/usr/bin/env python3
"""Cria build/boot.img para o aparelho escolhido (LUNAR_DEVICE; sem nada, o
Mi 8 Lite). Não toca no aparelho.

Formato: cabeçalho v0, com o device tree colado ao kernel. Os endereços vêm de
devices/<nome>/build.conf.
"""
import gzip, hashlib, os, pathlib, re, struct

root = pathlib.Path(__file__).resolve().parent.parent
device = root / "devices" / os.environ.get("LUNAR_DEVICE", "platina")
read = lambda f: dict(re.findall(r'^(\w+)="(.*)"$', (device / f).read_text(), re.M))
conf, name = read("build.conf"), read("device.conf")["compatible"]
at = lambda key: int(conf[key], 0)
# LUNAR_KOUT: outra pasta de compilação do kernel, para experiências
boot = pathlib.Path(os.environ.get("LUNAR_KOUT", root / "build" / conf["KERNEL_OUT"])) / "arch/arm64/boot"
PAGE = at("BOOT_PAGE")
CMDLINE = conf["CMDLINE"].encode()

dtb = (boot / "dts" / conf["DTB"]).read_bytes()
kernel = gzip.compress((boot / "Image").read_bytes(), 9, mtime=0) + dtb
ramdisk = (root / "build/initramfs.cpio.gz").read_bytes()
assert dtb[:4] == b"\xd0\x0d\xfe\xed" and name.encode() in dtb

sha = hashlib.sha1()
for part in (kernel, ramdisk, b""):
    sha.update(part + struct.pack("<I", len(part)))
header = struct.pack(
    "<8s10I16s512s32s1024s", b"ANDROID!",
    len(kernel), at("BOOT_KERNEL"), len(ramdisk), at("BOOT_RAMDISK"), 0, at("BOOT_SECOND"),
    at("BOOT_TAGS"), PAGE, 0, 0, b"LunarOS", CMDLINE, sha.digest(), b"")
pad = lambda b: b + b"\0" * (-len(b) % PAGE)
img = pad(header) + pad(kernel) + pad(ramdisk)
assert len(img) <= at("BOOT_LIMIT"), "imagem grande demais"
(root / "build/boot.img").write_bytes(img)
print(f"build/boot.img: {len(img) / 1e6:.1f} MB (kernel {len(kernel) / 1e6:.1f}, sistema {len(ramdisk) / 1e6:.1f})")
