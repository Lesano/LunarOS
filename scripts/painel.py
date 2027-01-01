#!/usr/bin/env python3
"""Arranca o LunarOS no QEMU e simula toques. Usado por test-ui.py e test-wifi.py."""
import json, os, pathlib, socket, struct, subprocess, sys, tempfile, time, zlib

root = pathlib.Path(__file__).resolve().parent.parent
out = root / "build/capturas"
out.mkdir(parents=True, exist_ok=True)
tmp = tempfile.mkdtemp()
sock = f"{tmp}/qmp"
# Um registo por teste, para poderem correr ao mesmo tempo
log_file = root / "build" / ("-".join([pathlib.Path(sys.argv[0]).stem, *sys.argv[1:]]) + ".log")
EXTRA = os.environ.get("LUNAR_QEMU", "").split()
serial = open(log_file, "wb")
# Os testes começam no sistema já preparado
os.environ.setdefault("LUNAR_SETUP", "nao")
p = subprocess.Popen([root / "scripts/run-qemu.sh", "-qmp", f"unix:{sock},server,nowait", *EXTRA],
                     stdin=subprocess.PIPE, stdout=serial, stderr=subprocess.STDOUT)
W, H = 390, 2280 / (1080 / 390)  # unidades do design
ok = True

def item(name):
    """Meio de uma linha da página principal das Definições (ver settings.rs)."""
    rows = "wifi rede bluetooth visual bateria ecra som idioma hardware sobre".split()
    return 114 + 63 * rows.index(name) + 28.5

def check(name, r):
    global ok
    ok &= bool(r)
    print(("ok    " if r else "FALHA ") + name, flush=True)

def qmp(cmd, **args):
    f.write(json.dumps({"execute": cmd, "arguments": args}) + "\n")
    f.flush()
    while True:
        r = json.loads(f.readline())
        if "error" in r:
            raise RuntimeError(r)
        if "return" in r:
            return

def send(*ev):
    qmp("input-send-event", events=list(ev))

def pos(x, y):
    send(*({"type": "abs", "data": {"axis": a, "value": int(v * 32767)}}
           for a, v in (("x", x / W), ("y", y / H))))

def btn(down):
    send({"type": "btn", "data": {"button": "left", "down": down}})

def power(hold=0.1):
    for down in (True, False):
        if not down:
            time.sleep(hold)
        send({"type": "key", "data": {"key": {"type": "qcode", "data": "power"}, "down": down}})

def volume(up, hold=0.1):
    for down in (True, False):
        send({"type": "key", "data": {"key": {"type": "qcode", "data": "volumeup" if up else "volumedown"}, "down": down}})
        if down:
            time.sleep(hold)

def tap(x, y, hold=0.1):
    pos(x, y); btn(True); time.sleep(hold); btn(False)

def swipe(x, y1, y2, release=True):
    pos(x, y1); btn(True)
    for i in range(1, 7):
        pos(x, y1 + (y2 - y1) * i / 6); time.sleep(0.05)
    if release:
        btn(False)

def shot(name=None):
    qmp("screendump", filename=f"{tmp}/s.ppm")
    d = open(f"{tmp}/s.ppm", "rb").read()
    _, size, _, px = d.split(b"\n", 3)
    w, h = map(int, size.split())
    if name:
        raw = b"".join(b"\0" + px[y * w * 3:(y + 1) * w * 3] for y in range(h))
        ch = lambda t, b: struct.pack(">I", len(b)) + t + b + struct.pack(">I", zlib.crc32(t + b))
        (out / f"{name}.png").write_bytes(
            b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">2I5B", w, h, 8, 2, 0, 0, 0))
            + ch(b"IDAT", zlib.compress(raw, 1)) + ch(b"IEND", b""))
    def at(x, y):
        o = (int(y * h / H) * w + int(x * w / W)) * 3
        return px[o:o + 3].hex()
    at.size, at.px = (w, h), px
    return at

def expect(name, cond, save=None, limit=25):
    """Espera a tela cumprir a condição e ficar parada (fim da animação)."""
    end, hits, prev, t0 = time.time() + limit, 0, None, time.time()
    while hits < 3 and time.time() < end:
        a = shot()
        hits = (hits + 1 if a.px == prev else 1) if cond(a) else 0
        prev = a.px
        time.sleep(0.25)
    if save:
        shot(save)
    check(f"{name} ({time.time() - t0:.1f}s)", hits >= 3)

def dark(a):
    """Imagem preta. Com o painel desligado, o QEMU escreve ao centro "Display
    output is not active": essas linhas não contam."""
    (w, h), k = a.size, 3
    mid = h // 2
    return max(a.px[:(mid - 30) * w * k]) < 9 and max(a.px[(mid + 10) * w * k:]) < 9

BG, FG, SHEET, SURFACE = "08090c", "e8e4d8", "101116", "15161b"

dock = H - 76
home = lambda a: a(10, 300) == BG and a(25, dock) == SURFACE and a(10, 2) == BG and a(10, H - 5) == BG and a(195, H - 11) == FG
lock = lambda a: a.size == (1080, 2280) and a(25, dock) == BG and a(195, H - 11) == FG

def start(ready="[ui] pronta em 1080x2280", also="[ui] dados lidos"):
    """Até ler os dados, o bloqueio ignora o dedo: também se espera por isso."""
    global f
    end = time.time() + 45
    done = lambda: all(t.encode() in log_file.read_bytes() for t in (ready, also))
    while not done() and time.time() < end and p.poll() is None:
        time.sleep(0.3)
    check("interface iniciou", done())
    s = socket.socket(socket.AF_UNIX); s.connect(sock)
    f = s.makefile("rw"); f.readline(); qmp("qmp_capabilities")

def wait_data():
    end = time.time() + 20
    while b"[ui] dados lidos" not in log_file.read_bytes() and time.time() < end:
        time.sleep(0.2)
    check("dados lidos", b"[ui] dados lidos" in log_file.read_bytes())

def finish():
    if p.poll() is None:
        p.kill()
    sys.exit(not ok)
