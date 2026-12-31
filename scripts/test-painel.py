#!/usr/bin/env python3
"""Arrumar as definições rápidas e os três modos de som."""
from painel import *

try:
    start()
    swipe(195, 600, 300); expect("início", home)
    qs = lambda a: a(30, 114) == FG and a(195, 405) == "6b6c75"
    tile = lambda x, on: (lambda a: (a(x, 190) == FG) == on)
    swipe(195, 20, 200); expect("painel aberto", lambda a: qs(a) and tile(240, False)(a), "a0-painel")
    # Som, vibração, silêncio e outra vez som
    tap(240, 209); time.sleep(3); expect("vibração", lambda a: tile(240, True)(a), "a1-vibracao")
    one = shot()
    tap(240, 209); time.sleep(3); expect("silêncio tem outro desenho", lambda a: tile(240, True)(a) and a.px != one.px, "a2-silencio")
    tap(240, 209); expect("volta ao som", tile(240, False))
    # O lápis abre a página
    tap(253, 69); expect("página dos botões", lambda a: a(195, 5) == SHEET and a(30, 150) == "24252c" and a(195, 700) == "141519" or a(30, 150) == "24252c", "a3-arrumar")
    time.sleep(1)
    tap(100, 178); expect("escolher o Wi-Fi", lambda a: a(30, 152) == FG, "a4-escolhido")
    tap(290, 178); time.sleep(.8); shot("a5-trocado")
    before = shot()
    tap(57, 247); time.sleep(.6); tap(280, 408); expect("tirar a lanterna", lambda a: a.px != before.px, "a6-tirada")
    tap(238, 505); time.sleep(.8); shot("a7-barras")
    tap(195, 603); time.sleep(.6); shot("a8-forma")
    swipe(195, H - 11, H - 400); expect("sair", home)
    swipe(195, 20, 200); time.sleep(1.5); a = shot("a9-novo")
    check("há uma barra só", a(195, 405) != "6b6c75" and a(195, 343) == "6b6c75")
    # Barras por cima: o volume fica no topo e os botões descem
    tap(253, 69); time.sleep(1.5); tap(330, 670); time.sleep(.8); shot("b1-em-cima")
    swipe(195, H - 11, H - 400); expect("sair com as barras em cima", home)
    swipe(195, 20, 200); expect("a barra subiu e os botões desceram", lambda a: a(150, 130) == FG and a(212, 186) == FG, "b2-em-cima")
    # Toque longo num botão volta à página; repor desfaz tudo
    tap(300, 202, hold=1.0); time.sleep(1.5); tap(345, 82); time.sleep(.8)
    swipe(195, H - 11, H - 400); expect("sair outra vez", home)
    swipe(195, 20, 200); expect("tudo reposto", qs, "b0-reposto")
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
