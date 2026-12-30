#!/usr/bin/env python3
"""Multitarefa, botões de volume e ilha no QEMU."""
from painel import *

TOP = H * 0.17 - 8
CARD, CLOSE = TOP + 250, TOP + H * 0.66 + 44
app = lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET
# Cartão ao centro: fundo da app dentro dele, fundo do sistema por cima
recents = lambda a: a(195, CARD) == SHEET and a(20, 60) == BG and a(140, CLOSE) == "24252c"
isle = lambda a: a(102, 28) == "000000" and a(288, 28) == "000000"

def hold_up():
    """Desliza a barra para cima e pára o dedo."""
    swipe(195, H - 11, H - 300, release=False)
    time.sleep(1.2)
    btn(False)

def pull():
    """No início: puxa pouco e pára."""
    swipe(195, H - 11, H - 110, release=False)
    time.sleep(1.2)
    btn(False)

def drag_x(x1, x2, y):
    pos(x1, y); btn(True)
    for i in range(1, 7):
        pos(x1 + (x2 - x1) * i / 6, y); time.sleep(0.05)
    btn(False)

def level(a):
    """Comprimento claro da barra de volume, em unidades do design."""
    return sum(a(x / 4, 17) == FG for x in range(1000, 1160)) / 4

try:
    start()
    expect("começa bloqueado", lock)
    volume(True); expect("volume no bloqueio mostra a ilha", isle, "50-volume", limit=8)
    one = level(shot())
    volume(True)
    expect("volume sobe", lambda a: isle(a) and level(a) > one + 1, limit=8)
    volume(False, hold=1.6)
    a = shot("51-volume-baixo")  # antes de a ilha recolher
    check("segurar baixa seguido", isle(a) and level(a) < one - 5)
    expect("a ilha recolhe sozinha", lambda a: lock(a) and a(102, 28) == BG)
    swipe(195, 600, 300); expect("desbloqueia", home)
    pull()
    expect("sem apps abertas", lambda a: a(25, dock) == BG and a(195, H - 11) == FG, "52-vazia")
    tap(195, 200); expect("tocar volta ao início", home)
    for i, x in enumerate((60, 150, 240)):
        tap(x, dock); expect(f"abre a app {i + 1}", app)
        if i < 2:
            swipe(195, H - 11, H - 300); expect("início", home)
    # O meio do movimento, para ver com os olhos
    swipe(195, H - 11, H - 300, release=False); shot("60-encolhe")
    time.sleep(0.45); shot("61-vira-cartao"); time.sleep(1); btn(False)
    expect("parar o dedo mostra os cartões", recents, "53-multitarefa")
    drag_x(120, 300, CARD)
    expect("deslizar traz a app anterior", lambda a: recents(a) and a(360, CARD) != BG and a(20, CARD) != BG, "54-anterior")
    tap(195, CARD)
    expect("tocar no cartão abre-a", app, "55-aberta")
    hold_up(); expect("cartões outra vez", recents)
    both = shot()
    swipe(195, CARD, CARD - 200)
    expect("atirar para cima fecha a app", lambda a: recents(a) and a.px != both.px, "56-fechada")
    tap(195, CLOSE); expect("fechar tudo", home)
    pull(); expect("ficou vazia", lambda a: a(25, dock) == BG and a(195, CARD) == BG)
    swipe(195, H - 11, H - 200); expect("a barra leva ao início", home)
    swipe(195, 20, 200)
    qs = lambda a: a(30, 114) == FG and a(195, 405) == "6b6c75"
    expect("definições rápidas com ícones", qs, "57-definicoes")
    before = shot()
    tap(57, 220)
    expect("rede móvel não se liga", lambda a: a.px == before.px)
    tap(240, 220)
    expect("ligar um botão avisa na ilha", lambda a: isle(a) and a(212, 230) == FG, "58-ilha-botao")
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
