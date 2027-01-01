"""Discos a fingir com a partição de dados, e arranques só com o terminal."""
import os, pathlib, struct, subprocess, threading, time
root = pathlib.Path(__file__).resolve().parent.parent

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

def boot(path, cmds, until=None):
    """Arranca, escreve comandos no shell e corta a energia. `until`: um comando
    e o que ele tem de responder antes de se começar."""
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
    end = time.time() + 40
    while until and time.time() < end:
        n = len(out)
        p.stdin.write(until[0].encode() + b"\n"); p.stdin.flush(); time.sleep(0.7)
        if until[1].encode() in out[n:]:
            break
    for c in cmds:
        p.stdin.write(c.encode() + b"\n"); p.stdin.flush(); time.sleep(0.7)
    if cmds[-1] == "poweroff":
        try: p.wait(20)
        except subprocess.TimeoutExpired: pass
    p.kill(); p.wait()
    return out.decode(errors="replace")
