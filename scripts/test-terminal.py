#!/usr/bin/env python3
"""App Terminal no QEMU: escreve com o teclado do ecrã e confirma pelos ficheiros."""
from painel import *

BOARD = H - 46 - 275
ROWS = ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"]
SYMS = ["!@#$%&*()_", "-+=/\\|<>[]", "{}'\":;?~`", "^,.€£ç§"]
LAST = BOARD + 4 * 55 + 24
extra = lambda i: (4 + 55 * i + 25, BOARD - 45 + 19)
ESC, TAB, CTRL, LEFT, DOWN, UP, RIGHT = map(extra, range(7))
ENTER, SYM = (340, LAST), (35, LAST)
quick = lambda at: (tap(*at, 0.02), time.sleep(0.02))

def write(text):
    for c in text:
        if c == "\n": quick(ENTER); continue
        if c in " .-": quick(({" ": 180, ".": 88, "-": 273}[c], LAST)); continue
        rows = ROWS if any(c in r for r in ROWS) else SYMS
        if rows is SYMS: quick(SYM); time.sleep(0.25)
        r = next(i for i, x in enumerate(rows) if c in x)
        quick(((390 - len(rows[r]) * 38.6 + 5) / 2 + rows[r].index(c) * 38.6 + 16.8, BOARD + r * 55 + 24))
        if rows is SYMS: quick(SYM); time.sleep(0.25)

def lunar(cmd, wait=0.8):
    """Pergunta à shell da consola, à parte da interface."""
    n = len(log_file.read_bytes())
    p.stdin.write(cmd.encode() + b"\n"); p.stdin.flush(); time.sleep(wait)
    return log_file.read_bytes()[n:].decode(errors="replace")

def file_is(name, path, want, limit=15):
    end = time.time() + limit
    while (got := lunar(f"cat {path}")).find(want) < 0 and time.time() < end:
        pass
    check(name, want in got)
    if want not in got: print(got)

try:
    start()
    expect("começa bloqueado", lock)
    swipe(195, 600, 300); expect("desbloqueia", home)
    swipe(195, H - 11, H - 200); time.sleep(1.5); shot("40-lista")
    tap(75, 269)
    typing = lambda a: a(300, LAST - 18) == FG and a(10, 60) == BG
    expect("abre com o teclado", typing, "41-terminal")
    write("echo um > a1\n")
    file_is("corre um comando", "/tmp/a1", "um")
    write("cp a"); quick(TAB); time.sleep(0.6); write("b2\n")
    file_is("Tab completa o nome", "/tmp/b2", "um")
    write("sleep 99\n"); time.sleep(1); quick(CTRL); write("c"); time.sleep(0.5); write("echo solto > c3\n")
    file_is("Ctrl+C interrompe", "/tmp/c3", "solto")
    quick(UP); time.sleep(0.3)
    for _ in "c3": quick((360, BOARD + 3 * 55 + 24))
    write("d4\n")
    file_is("seta traz o comando anterior", "/tmp/d4", "solto")
    write("stty size > t\n"); file_is("tamanho com teclado", "/tmp/t", " 48")
    small = int(lunar("cat /tmp/t").split("cat /tmp/t")[-1].split()[0])
    write("vi v\n"); time.sleep(1.5); write("iola"); quick(ENTER); write("mundo"); time.sleep(0.5)
    shot("42-vi")
    tap(195, 200); time.sleep(1); tap(195, H - 60); time.sleep(1)
    quick(ESC); time.sleep(1.2); write(":wq\n")
    file_is("vi escreve e grava", "/tmp/v", "mundo")
    time.sleep(1); write("clear; ls --color /bin; lunar storage\n"); time.sleep(2)
    expect("mostra cores", typing, "43-ls")
    a = shot(); swipe(195, 150, 400)
    expect("arrastar mostra o histórico", lambda b: typing(b) and b.px != a.px, "44-historico")
    write("sleep 2; stty size > t\n"); time.sleep(0.4); tap(195, 200)
    expect("tocar no texto esconde o teclado", lambda a: a(300, LAST - 18) == BG, "45-sem-teclado")
    time.sleep(2)
    big = int(lunar("cat /tmp/t").split("cat /tmp/t")[-1].split()[0])
    check(f"os programas sabem do espaço novo ({small} → {big} linhas)", big > small + 10)
    tap(195, 200); expect("tocar mostra-o outra vez", typing)
    t = time.time(); write("seq 20000; echo fim > f\n"); file_is("aguenta muito texto", "/tmp/f", "fim", 30)
    shot("47-muito-texto")
    print(f"      20 mil linhas em {time.time() - t:.1f}s")
    swipe(195, H - 11, H - 300); expect("gesto volta ao início", home)
    tap(60, dock); time.sleep(1); swipe(195, H - 11, H - 300); expect("início", home)
    write_n = lunar("cat /tmp/f")
    swipe(195, H - 11, H - 200); time.sleep(1.5); tap(75, 269); expect("a sessão continua", typing, "46-retoma")
    write("exit\n"); expect("exit volta à lista de apps", lambda a: a(10, 2) == SHEET and a(30, 200) == SURFACE)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
