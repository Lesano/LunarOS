#!/usr/bin/env python3
"""Toca no telemóvel e guarda capturas: ecra.py "tap 60 747;wait 1;shot nome;..."
Tudo numa só ligação. As capturas ficam em build/telemovel/<nome>.png."""
import base64, gzip, pathlib, re, struct, subprocess, sys, zlib
root = pathlib.Path(__file__).resolve().parent.parent
out = root / "build/telemovel"; out.mkdir(parents=True, exist_ok=True)
steps = [s.strip() for s in sys.argv[1].split(";") if s.strip()]
names = [s.split()[1] for s in steps if s.startswith("shot ")]
cmds = [re.sub(r"^shot .*", "screen", re.sub(r"^wait ", "/bin/sleep ", s)) for s in steps]
r = subprocess.run([root / "scripts/telemovel.sh", ";".join(cmds)], capture_output=True, text=True, timeout=110)
for part in r.stdout.split("### ")[1:]:
    cmd, _, body = part.partition("\n")
    if cmd.strip() == "screen":
        name = names.pop(0)
        try:
            d = gzip.decompress(base64.b64decode("".join(re.findall(r"^[A-Za-z0-9+/=]+$", body, re.M))))
        except Exception as e:
            print(f"{name}: captura estragada ({e})"); continue
        _, size, _, px = d.split(b"\n", 3)
        w, h = map(int, size.split())
        c = lambda t, b: struct.pack(">I", len(b)) + t + b + struct.pack(">I", zlib.crc32(t + b))
        raw = b"".join(b"\0" + px[y * w * 3:(y + 1) * w * 3] for y in range(h))
        (out / f"{name}.png").write_bytes(b"\x89PNG\r\n\x1a\n" + c(b"IHDR", struct.pack(">2I5B", w, h, 8, 2, 0, 0, 0))
                                         + c(b"IDAT", zlib.compress(raw, 6)) + c(b"IEND", b""))
        print(f"{name}: guardada")
    elif not cmd.startswith(("tap", "swipe", "key", "/bin/sleep")) or "erro" in body:
        print(cmd, body.replace("lunar> ", "").strip(), sep="\n")
if r.stderr: print(r.stderr[-400:])
