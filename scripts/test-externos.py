#!/usr/bin/env python3
"""Teclado, rato e Bluetooth (a fingir) no QEMU, sem tocar no ecrã."""
import os
os.environ["LUNAR_QEMU"] = "-device virtio-mouse-pci"
from painel import *

def key(*names):
    for down in (True, False):
        for n in names if down else reversed(names):
            send({"type": "key", "data": {"key": {"type": "qcode", "data": n}, "down": down}})
            time.sleep(0.03)

at = [195, H / 2]
def move(x, y):
    """Leva o cursor até lá com passos pequenos, que valem 0,45*(1+n/14) cada."""
    step = 10
    unit = 0.45 * (1 + step / 14) * step
    for i, (goal, axis) in enumerate(((x, "x"), (y, "y"))):
        n = round((goal - at[i]) / unit)
        for _ in range(abs(n)):
            send({"type": "rel", "data": {"axis": axis, "value": step if n > 0 else -step}})
            time.sleep(0.01)
        at[i] += n * unit

def click():
    btn(True); time.sleep(0.1); btn(False)

page = lambda a: a(10, 2) == SHEET
inside = lambda a, x1, y1, x2, y2, cond: sum(cond(bytes.fromhex(a(x, y))) for y in range(int(y1), int(y2)) for x in range(int(x1), int(x2)))
try:
    start()
    expect("começa bloqueado", lock)
    key("ret"); expect("Enter desbloqueia", home)
    log = lambda: log_file.read_bytes().decode(errors="replace")
    check("vê teclado e rato", "teclado externo" in log() and "rato externo" in log())
    # O cursor nasce ao centro, e desaparece ao parar
    before = shot()
    move(200, H / 2 + 8); time.sleep(0.5)
    after = shot("a0-cursor")
    check("o rato mostra o cursor", inside(after, 195, H / 2, 225, H / 2 + 40, lambda c: c[0] > 235) > 20)
    time.sleep(5); check("o cursor desaparece", shot().px == before.px)
    # Atalho das definições na doca
    move(238, dock + 6); click(); expect("um clique abre a app", page, "a1-definicoes")
    key("esc"); expect("Esc volta ao início", home)
    move(152, dock + 6); time.sleep(0.2); click(); time.sleep(2); shot("a2-app")
    key("meta_l"); expect("a tecla Windows volta ao início", home)
    log_ok = log()
    check("sem reinícios nem erros", "encerrado" not in log_ok and "panicked" not in log_ok)
finally:
    finish()
