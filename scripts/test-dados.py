#!/usr/bin/env python3
"""Espaço de dados: usa a mesma imagem que vai para o telemóvel (build/dados.img)."""
import os, pathlib, struct, subprocess, sys, threading, time
root = pathlib.Path(__file__).resolve().parent.parent
ok = True
def check(name, r):
    global ok
    ok &= bool(r)
    print(("ok    " if r else "FALHA ") + name, flush=True)

START = 2048 * 512
def disk(name, label=None):
    """Disco GPT com uma partição userdata, a partir da imagem do fastboot."""
    path = root / "build" / name
    with open(root / "build/dados.img", "rb") as f, open(path, "wb") as o:
        magic, *_, blk, blocks, chunks, _ = struct.unpack("<I4H4I", f.read(28))
        assert magic == 0xED26FF3A
        o.truncate(START + blocks * blk + (1 << 20))
        at = START
        for _ in range(chunks):
            kind, _, n, total = struct.unpack("<2H2I", f.read(12))
            if kind == 0xCAC1:
                o.seek(at); o.write(f.read(total - 12))
            at += n * blk
        if label:
            o.seek(START + 1024 + 0x78); o.write(label.ljust(16, b"\0"))
    table = f"label: gpt\nstart=2048, size={blocks * blk // 512}, name=userdata\n"
    subprocess.run(["/usr/sbin/sfdisk", "-q", "--no-tell-kernel", path], input=table.encode(), check=True)
    return path

def boot(path, cmds):
    """Arranca, escreve comandos no shell e corta a energia."""
    p = subprocess.Popen([root / "scripts/run-qemu.sh"], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                         stderr=subprocess.STDOUT, env={**os.environ, "LUNAR_DISK": str(path)})
    out = bytearray()
    def read():
        while b := os.read(p.stdout.fileno(), 4096):
            out.extend(b)
    threading.Thread(target=read, daemon=True).start()
    def wait(t, limit):
        end = time.time() + limit
        while t not in out and time.time() < end and p.poll() is None:
            time.sleep(0.1)
    wait(b"lunar> ", 40); time.sleep(6)
    for c in cmds:
        p.stdin.write(c.encode() + b"\n"); p.stdin.flush(); time.sleep(0.7)
    if cmds[-1] == "poweroff":
        try: p.wait(20)
        except subprocess.TimeoutExpired: pass
    p.kill(); p.wait()
    return out.decode(errors="replace")

mode = sys.argv[1]
if mode == "guardar":
    d = disk("teste-dados.img")
    r = subprocess.run([root / "scripts/test-wifi.py"], env={**os.environ, "LUNAR_DISK": str(d)},
                       capture_output=True, text=True)
    check("ecrã do Wi-Fi com disco (" + str(r.stdout.count("ok  ")) + " verificações)", r.returncode == 0)
    if r.returncode: print(r.stdout)
    t = boot(d, ["storage", "cat /data/wifi", "poweroff"])
    check("51 GB à vista", " MB em /data" in t and "livres de 5" in t)
    check("rede e palavra-passe sobrevivem ao corte de energia", "Vizinho\tLunar123" in t)
    # A partição sozinha, para o verificador
    e = subprocess.run(["/usr/sbin/e2fsck", "-fn", f"{d}?offset={START}"], capture_output=True, text=True)
    check("sistema de ficheiros sem erros depois de desligar", e.returncode == 0 and "recover" not in e.stdout)
    if e.returncode: print(e.stdout[-1500:], e.stderr)
else:
    d = disk("teste-alheio.img", b"data")
    before = subprocess.run(["sha256sum", d], capture_output=True).stdout if False else open(d, "rb").read(8 << 20)
    t = boot(d, ["storage", "poweroff"])
    check("recusa uma partição que não é nossa", "não é do LunarOS" in t)
    check("e não lhe escreve nada", open(d, "rb").read(8 << 20) == before)
d.unlink()
sys.exit(not ok)
