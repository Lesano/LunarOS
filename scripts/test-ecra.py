#!/usr/bin/env python3
"""PIN, ecrã a apagar-se sozinho e tempo até bloquear, no QEMU."""
from painel import *

dark = lambda a: max(a.px) < 9
locked = lambda a: not dark(a) and a(25, dock) == BG
page = lambda a: a(10, 2) == SHEET and a(30, 150) == SURFACE

def code(top):
    y = H / 2 - top + 98
    for i in (0, 1, 2, 3):
        tap(195 + (i % 3 - 1) * 96, y + i // 3 * 88); time.sleep(0.4)
    tap(195 + 96, y + 3 * 88)

try:
    start()
    swipe(195, 600, 300)
    expect("desbloqueia", home)
    tap(238, dock + 6); time.sleep(2)
    tap(195, 425); expect("página do ecrã e bloqueio", page, "90-ecra")
    tap(195, 402); time.sleep(1.5)
    tap(195, 153); time.sleep(1.5)  # PIN livre
    code(190); time.sleep(1.5); code(190); time.sleep(1.5)
    tap(28, 88); time.sleep(1)
    tap(65, 189); time.sleep(0.5)
    tap(195, 289); expect("guarda o PIN", page)
    expect("apaga-se sozinho", dark, limit=40)
    power(); expect("dentro do tempo volta sem bloquear", page)
    tap(130, 289)
    expect("apaga-se outra vez", dark, limit=40)
    time.sleep(6); power(); expect("passado o tempo bloqueia", locked, "91-bloqueado")
    swipe(195, 700, 350); time.sleep(1.5); shot("92-pin")
    code(170); expect("PIN certo desbloqueia", page)
    power(); expect("o botão apaga", dark)
    power(); expect("e bloqueia logo", locked)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
