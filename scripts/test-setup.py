#!/usr/bin/env python3
"""Preparação da primeira vez e troca de idioma, no QEMU."""
import os
os.environ["LUNAR_SETUP"] = "sim"
from painel import *

NEXT = H - 84
page = lambda a: a(10, 300) == SHEET
row = lambda y: (lambda a: page(a) and a(25, y) == SURFACE)
diff = lambda a, b: sum(x != y for x, y in zip(a.px[::97], b.px[::97]))

try:
    start()
    # O céu mexe-se sempre: aqui não se pode esperar por um ecrã parado
    for i, t in enumerate((0.4, 0.8, 1.6, 1.3)):
        time.sleep(t); a = shot(f"w{i}")
        if i == 0:
            check("o início não se vê antes da lua", not home(a))
    check("a lua recebe quem chega", a(195, 330) == FG and a(10, 300) != SHEET)
    swipe(195, H - 11, H - 300)
    time.sleep(1.2); check("um deslize não passa a lua", shot()(10, 300) != SHEET)
    tap(195, 600); time.sleep(0.25); shot("w5")
    expect("um toque começa a preparação", row(400), "s0-ola")
    swipe(195, H - 11, H - 300); time.sleep(1)
    swipe(195, 10, 400); time.sleep(1)
    check("não se sai a meio", row(400)(shot()))
    before = shot()
    tap(195, 535); time.sleep(1.5)
    en = shot("s0-en")
    check("muda para inglês na hora", row(400)(en) and diff(before, en) > 200)
    tap(195, NEXT); expect("hora", lambda a: page(a) and a(210, 270) == SURFACE, "s1-hora")
    tap(100, 268); time.sleep(1)
    tap(195, NEXT); expect("Wi-Fi", row(450), "s2-wifi")
    tap(195, 450); expect("abre a lista de redes", lambda a: a(320, 88) == FG and a(25, 170) == SURFACE)
    tap(100, 142 + 64 + 28); time.sleep(2.5)
    tap(28, 88); expect("volta à preparação já com rede", row(450), "s2-ligado")
    tap(195, NEXT); expect("aspeto", row(550), "s3-aspeto")
    tap(280, 320); expect("claro", lambda a: a(10, 300) == "ece8df" and a(25, 550) == "ffffff", "s3-claro")
    tap(100, 320); expect("escuro outra vez", row(550))
    tap(195, NEXT); expect("código", row(230), "s4-codigo")
    tap(195, 302); time.sleep(1.5); shot("s4-pin")
    tap(28, 88); expect("desistir do código volta atrás", row(230))
    tap(195, NEXT); expect("pronto", row(230), "s5-pronto")
    tap(28, 66); expect("a seta volta uma página", row(230))
    tap(195, NEXT); time.sleep(1.5)
    tap(195, NEXT)
    for i, t in enumerate((0.6, 0.35, 0.5, 0.6, 0.9, 2.2)):
        time.sleep(t); shot(f"f{i}")
    tap(195, 310); time.sleep(3); shot("f6")
    swipe(195, H - 11, H - 300)
    expect("puxar a barra abre o menu", lambda a: a(10, 300) == SHEET and a(195, H - 11) == FG, "s6-menu")
    swipe(195, H - 11, H - 300); expect("e daí ao início", home, "s6-inicio")
    tap(238, dock + 6); expect("definições", lambda a: page(a) and a(25, 145) == SURFACE, "s7-definicoes")
    tap(195, 565); expect("idioma e hora", lambda a: page(a) and a(25, 730) == SURFACE, "s8-idioma")
    tap(195, 140); time.sleep(1)
    tap(195, 730); time.sleep(2.5); check("repetir começa pela lua", shot()(195, 330) == FG)
    tap(195, 600); expect("repetir a preparação", row(400), "s9-repetir")
    swipe(195, H - 11, H - 300); expect("agora já se pode sair", home)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
