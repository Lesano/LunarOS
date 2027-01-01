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
    check("a lua recebe quem chega", a(195, 300) == FG and a(10, 300) != SHEET)
    swipe(195, H - 11, H - 300)
    time.sleep(1.2); check("um deslize não passa a lua", shot()(10, 300) != SHEET)
    tap(195, 600); time.sleep(0.25); shot("w5")
    expect("um toque começa a preparação", row(400), "s0-ola")
    swipe(195, H - 11, H - 300); time.sleep(1)
    swipe(195, 10, 400); time.sleep(1)
    check("não se sai a meio", row(400)(shot()))
    for x1, x2 in ((1, 200), (389, 190)):
        pos(x1, 400); btn(True)
        for i in range(1, 9):
            pos(x1 + (x2 - x1) * i / 8, 400); time.sleep(0.03)
        btn(False); time.sleep(1.5)
    check("voltar na primeira página não abre o início", row(400)(shot("s0-voltar")))
    before = shot()
    # Sem mais nenhum toque: o ecrã tem de se redesenhar por si
    tap(195, 535); expect("muda para inglês na hora", lambda a: row(400)(a) and diff(before, a) > 200, "s0-en")
    tap(195, NEXT); expect("hora", lambda a: page(a) and a(210, 270) == SURFACE, "s1-hora")
    tap(100, 268); time.sleep(1)
    net = lambda i: 190 + 64 * i + 28
    tap(195, NEXT); expect("redes na própria página", lambda a: page(a) and a(20, net(0)) == SURFACE and a(20, net(2)) == SURFACE, "s2-wifi")
    tap(100, net(0)); expect("rede com palavra-passe pede-a", lambda a: a(20, 192) == SURFACE and a(20, net(2)) == SHEET, "s2-senha")
    tap(28, 88); expect("e volta às redes", lambda a: page(a) and a(20, net(2)) == SURFACE)
    tap(100, net(1)); expect("liga sem sair da página", lambda a: page(a) and FG in (a(20, net(0)), a(20, net(1))), "s2-ligado")
    tap(195, NEXT); expect("aspeto", row(550), "s3-aspeto")
    tap(280, 320); expect("claro", lambda a: a(10, 300) == "ece8df" and a(25, 550) == "ffffff", "s3-claro")
    tap(100, 320); expect("escuro outra vez", row(550))
    tap(195, NEXT); expect("ecrã inicial", lambda a: page(a) and a(25, 550) == SHEET and a(195, 60) != SURFACE, "s3-inicial")
    b = shot(); tap(280, 340); expect("escolhe a Órbita", lambda a: diff(b, a) > 40, "s3-orbita")
    tap(110, 340); time.sleep(1)
    tap(195, NEXT); expect("relógio", row(520), "s3-relogio")
    b = shot(); tap(158, 575); expect("muda o relógio", lambda a: row(520)(a) and diff(b, a) > 40, "s3-aneis")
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
    tap(195, item("idioma")); expect("idioma e hora", lambda a: page(a) and a(25, 170) == SURFACE, "s8-idioma")
    swipe(195, H - 11, H - 300); expect("agora já se pode sair", home)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
