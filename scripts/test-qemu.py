#!/usr/bin/env python3
"""Inicia o LunarOS no QEMU, digita comandos e confere as respostas."""
import os, pathlib, select, subprocess, sys, time

root = pathlib.Path(__file__).resolve().parent.parent
p = subprocess.Popen([root / "scripts/run-qemu.sh"], stdin=subprocess.PIPE,
                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
log = b""

pending = b""

def wait(text, limit=15):
    """Espera o texto e guarda o que vier depois dele para a próxima espera."""
    global log, pending
    end, text = time.time() + limit, text.encode()
    while text not in pending:
        if time.time() > end:
            return False
        if select.select([p.stdout], [], [], 0.2)[0]:
            d = os.read(p.stdout.fileno(), 65536)
            if not d:
                return False
            pending += d
            log += d
    pending = pending.split(text, 1)[1]
    return True

def cmd(line, expect):
    p.stdin.write(line.encode() + b"\n")
    p.stdin.flush()
    return wait(expect) and wait("lunar> ")

ok = True
def check(name, r):
    global ok
    ok &= bool(r)
    print(("ok    " if r else "FALHA ") + name, flush=True)

try:
    t = time.time()
    booted = wait("lunar> ", 45)
    check(f"boot ({time.time() - t:.1f}s)", booted)
    if booted:
        check("help", cmd("help", "desliga o aparelho"))
        check("info", cmd("info", "MemTotal"))
        check("ls", cmd("ls /", "proc/"))
        check("cat", cmd("cat /proc/sys/kernel/hostname", "\nlunar\r"))
        check("input", cmd("input", "Virtio Tablet"))
        check("display", cmd("display", "card0-Virtual-1"))
        check("log", cmd("log linux version", "Linux version 7"))
        check("erro tratado", cmd("cat /nada", "erro: "))
        check("comando desconhecido", cmd("xyz", "comando desconhecido: xyz"))
        p.stdin.write(b"\x04"); p.stdin.flush()  # Ctrl-D encerra o shell
        check("shell reinicia", wait("reiniciando") and wait("lunar> "))
        p.stdin.write(b"poweroff\n"); p.stdin.flush()
        try:
            check("poweroff", p.wait(10) == 0)
        except subprocess.TimeoutExpired:
            check("poweroff", False)
finally:
    if p.poll() is None:
        p.kill()
    (root / "build/qemu.log").write_bytes(log)
sys.exit(not ok)
