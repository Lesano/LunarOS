#!/usr/bin/env python3
"""O cofre: cifra dos dados, com e sem código.
  test-cofre.py passar   ficheiros de uma versão sem cifra passam para o cofre
  test-cofre.py codigo   põe um código, corta a energia e volta a abrir
  test-cofre.py antigo   um código de antes do cofre passa a fechá-lo"""
import hashlib, os, subprocess, sys
mode = sys.argv[1]
TEXT, NAME = "segredo-da-lua-4417", "nome-secreto-8823"
# O shell do init separa por espaços: ${IFS} faz deles um só argumento
sh = lambda t: "/bin/sh -c " + t.replace(" ", "${IFS}")

if mode in ("passar", "codigo", "antigo"):
    from disco import *
    ok = True
    def check(name, r):
        global ok
        ok &= bool(r)
        print(("ok    " if r else "FALHA ") + name, flush=True)
    def raw(d, *words):
        """Quais destas palavras estão nos bytes em bruto do disco?"""
        found = set()
        with open(d, "rb") as f:
            at, size = 0, os.fstat(f.fileno()).st_size
            while at < size:
                # O disco é quase todo vazio: lê só o que foi escrito
                try: at = os.lseek(f.fileno(), at, os.SEEK_DATA)
                except OSError: break
                end, tail = os.lseek(f.fileno(), at, os.SEEK_HOLE), b""
                f.seek(at)
                while at < end and (b := f.read(min(1 << 24, end - at))):
                    found |= {w for w in words if w.encode() in tail + b}
                    at, tail = at + len(b), b[-64:]
        return found
    def healthy(d):
        e = subprocess.run(["/usr/sbin/e2fsck", "-fn", f"{d}?offset={START}"], capture_output=True, text=True)
        if e.returncode: print(e.stdout[-1500:], e.stderr)
        return e.returncode == 0

    d = disk(f"teste-cofre-{mode}.img")
    if mode == "passar":
        t = boot(d, ["cat /run/cofre", sh("mkdir -p /data/notas/sub /data/home; echo antiga-77 >/data/notas/sub/a.txt; printf 'Casa\\tabc12345\\n' >/data/wifi; ln -s a.txt /data/notas/sub/b; sync"), "poweroff"], until=("cat /run/alpine", "ok"))
        check("a partição antiga ganha a cifra sem formatar", "cifra ligada na partição" in t and "aberto" in t)
        check("sistema de ficheiros sem erros", healthy(d))
        # Corta a energia logo a seguir à passagem
        t = boot(d, ["cat /run/cofre", "ls /data", "cat /data/cofre/notas/sub/b", "cat /data/cofre/wifi", sh(f"echo {TEXT} >/data/cofre/notas/{NAME}.txt; sync")])
        names = t[t.index("ls /data"):t.index("cat /data/cofre/notas")]
        check("os ficheiros passaram e leem-se", "antiga-77" in t and "Casa\tabc12345" in t)
        check("e já não estão cá fora", "cofre" in names and "notas" not in names and "wifi" not in names.replace("wifi.mac", ""))
        t = boot(d, ["cat /run/cofre", "ls /data/cofre/notas", "poweroff"])
        check("sem código abre sozinho", "aberto" in t and NAME in t)
        check("nem o texto nem o nome se leem no disco", not raw(d, TEXT, NAME))
        check("sistema de ficheiros sem erros no fim", healthy(d))
    else:
        if mode == "antigo":
            # O desenho 1-5-6-9, como as versões anteriores o guardavam
            salt = "00112233445566778899aabbccddeeff"
            old = hashlib.pbkdf2_hmac("sha1", b"1569", salt.encode(), 60000, 20).hex()
            boot(d, [sh(f"printf 'codigo=4\\npin={salt}:{old}\\n' >/data/definicoes; sync"), "poweroff"], until=("cat /run/alpine", "ok"))
        for part in ("por", "abrir") if mode == "codigo" else ("passa", "abrir"):
            r = subprocess.run([sys.executable, __file__, part, mode], env={**os.environ, "LUNAR_DISK": str(d)}, capture_output=True, text=True)
            print(r.stdout + r.stderr[-800:], end="", flush=True)
            ok &= r.returncode == 0
        check("nem o texto nem o nome se leem no disco", not raw(d, TEXT, NAME))
        check("o disco continua são", healthy(d))
    d.unlink()
    sys.exit(not ok)

from painel import *
page = lambda a: a(10, 2) == SHEET and a(30, 150) == SURFACE
def ask(cmd, wait=1.2):
    """Escreve no terminal e devolve o que ele respondeu."""
    n = len(log_file.read_bytes())
    p.stdin.write(cmd.encode() + b"\n"); p.stdin.flush(); time.sleep(wait)
    # Com o computador ocupado a resposta atrasa-se: acaba quando volta o "lunar> "
    end = time.time() + 8
    while True:
        t = log_file.read_bytes()[n:].decode(errors="replace")
        if t.rstrip().endswith("lunar>") or time.time() > end:
            return t
        time.sleep(0.1)
def until(cmd, text, limit=30):
    end = time.time() + limit
    while text not in (t := ask(cmd)) and time.time() < end:
        pass
    return text in t
def draw(top, dots=(0, 4, 5, 8)):
    pts = [(195 + (i % 3 - 1) * 94, top + 58 + (i // 3 + 0.5) * 94) for i in dots]
    pos(*pts[0]); btn(True)
    for a, b in zip(pts, pts[1:]):
        for i in range(1, 7):
            pos(a[0] + (b[0] - a[0]) * i / 6, a[1] + (b[1] - a[1]) * i / 6); time.sleep(0.04)
    btn(False)
TOP, TOP_SET = H / 2 - 170, H / 2 - 190
safe = lambda: (tap(238, dock + 6), time.sleep(2), tap(195, item("ecra")), expect("página do ecrã", page))
try:
    start(); expect("aparece o bloqueio", lock)
    if mode == "por":
        ask(sh(f"mkdir -p /data/cofre/notas; echo {TEXT} >/data/cofre/notas/{NAME}.txt"))
        swipe(195, 600, 300); expect("desbloqueia", home, "k0")
        safe(); tap(195, 402); time.sleep(1.5)
        tap(195, 120 + 66 * 4 + 33); time.sleep(1)
        draw(TOP_SET); time.sleep(1); draw(TOP_SET); time.sleep(0.2); shot("k1-a-guardar")
        check("o código fecha a chave", until("cat /data/cofre.chave", "codigo"))
        expect("volta à página dos códigos", page, "k2-posto")
        check("nas definições não fica nenhum resumo", "pin=cofre" in ask("cat /data/definicoes"))
        power(); time.sleep(3); power(); expect("bloqueado", lambda a: a(25, dock) == BG)
        swipe(195, 700, 350); time.sleep(1.5); draw(TOP); expect("nesta sessão abre logo", page)
    elif mode == "passa":
        ask(sh(f"mkdir -p /data/cofre/notas; echo {TEXT} >/data/cofre/notas/{NAME}.txt"))
        check("antes do código a chave está livre", "livre" in ask("cat /data/cofre.chave"))
        swipe(195, 700, 350); time.sleep(1.5); draw(TOP); expect("o código antigo abre", home)
        check("e passa a fechar a chave", until("cat /data/cofre.chave", "codigo"))
        t = ask("cat /data/definicoes")
        check("o resumo antigo sai das definições", "pin=cofre" in t and "00112233" not in t)
        ask(sh("sync"))
        # Bloqueado, o menu de desligar pede o código
        power(); time.sleep(3); power(); expect("bloqueado", lambda a: a(25, dock) == BG)
        power(1.0); time.sleep(1); shot("k8-menu")
        tap(270, H / 2); time.sleep(0.6); tap(270, H / 2); time.sleep(1.5); shot("k9-pede")
        time.sleep(4); check("reiniciar espera pelo código", p.poll() is None)
        draw(TOP, (0, 1, 2, 5)); time.sleep(3); check("o errado não reinicia", p.poll() is None)
        draw(TOP)
        try: p.wait(20)
        except subprocess.TimeoutExpired: pass
        check("o certo reinicia", p.poll() is not None)
    else:
        check("ao ligar está fechado", "fechado" in ask("cat /run/cofre"))
        t = ask("ls /data/cofre")
        check("e nem os nomes se veem", "notas" not in t and len(t.split()) > 2)
        check("escrever lá dentro não dá", "required key not available" in ask(sh("echo x >/data/cofre/x")).lower())
        swipe(195, 700, 350); time.sleep(1.5); draw(TOP, (0, 1, 2, 5)); time.sleep(0.5)
        # Enquanto confere um código não aceita outro
        busy, end = shot(), time.time() + 40
        while shot().px == busy.px and time.time() < end: time.sleep(0.3)
        time.sleep(0.5); shot("k3-errado")
        check("o desenho errado não abre", "fechado" in ask("cat /run/cofre"))
        draw(TOP); time.sleep(0.5); shot("k4-a-abrir")
        expect("o certo abre", home, "k5-aberto")
        check("e os ficheiros voltam", TEXT in ask(f"cat /data/cofre/notas/{NAME}.txt"))
        safe(); tap(195, 402); time.sleep(1.5); shot("k6-codigos")
        # "Tirar o código" fica por baixo das cinco formas e dos dois botões
        tap(195, 652); time.sleep(1); shot("k7-confirma"); draw(TOP_SET)
        check("tirar o código deixa a chave livre", until("cat /data/cofre.chave", "livre"))
        check("e os ficheiros ficam", TEXT in ask(f"cat /data/cofre/notas/{NAME}.txt"))
        p.stdin.write(b"poweroff\n"); p.stdin.flush()
        try: p.wait(20)
        except subprocess.TimeoutExpired: check("desliga", False)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
except Exception as e:
    check(f"sem erros: {e!r}", False)
finally:
    finish()
