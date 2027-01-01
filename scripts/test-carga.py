#!/usr/bin/env python3
"""Ligado pelo cabo: só o ecrã de carga; o botão apaga-acende e depois liga."""
import os
os.environ["LUNAR_CMDLINE"] = "androidboot.mode=charger"
from painel import *

try:
    start("[ui] só a carregar", "")
    a_escuro = lambda a: a(10, 300) == "000000"
    charging = lambda a: a(195, H - 11) != FG and a(10, 300) == BG and a(195, H / 2 - 60 - 50) != BG
    # O aro pulsa, por isso a imagem nunca fica parada; e ao fim de 12 s apaga-se
    end, seen = time.time() + 10, 0
    while seen < 3 and time.time() < end:
        seen = seen + 1 if charging(shot("c1-carga")) else 0
    check("só o ecrã de carga", seen >= 3)
    end, dark = time.time() + 20, False
    while not dark and time.time() < end:
        dark = a_escuro(shot())
    check("apaga-se sozinho", dark)
    power()
    time.sleep(1)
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
