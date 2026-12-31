#!/usr/bin/env python3
"""Ligado pelo cabo: só o ecrã de carga; o botão apaga-acende e depois liga."""
import os
os.environ["LUNAR_CMDLINE"] = "androidboot.mode=charger"
from painel import *

try:
    start("[ui] só a carregar", "")
    charging = lambda a: a(195, H - 11) != FG and a(10, 300) == BG and a(195, H / 2 - 60 - 50) != BG
    expect("só o ecrã de carga", charging, "c1-carga")
    power()
    end = time.time() + 25
    on = False
    again = time.time() + 6
    while not on and time.time() < end:
        # Ao fim de 12 s o ecrã apaga-se, e então o primeiro toque só o acende
        if again and time.time() > again and charging(shot()):
            power(); again = 0
        on = lock(shot("c2-ligado"))
    check("o botão liga o sistema", on)
except Exception as e:
    check(f"sem erros: {e!r}", False)
finally:
    finish()
