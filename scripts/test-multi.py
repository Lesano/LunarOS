#!/usr/bin/env python3
"""Multitarefa, botões de volume e ilha no QEMU."""
from painel import *

TOP = H * 0.17 - 8
CARD, CLOSE = TOP + 250, TOP + H * 0.66 + 44
app = lambda a: a(10, 2) == SHEET and a(6, 200) == SHEET
# Cartão ao centro: fundo da app na margem dele, fundo do sistema por cima
recents = lambda a: a(71, CARD) == SHEET and a(20, 60) == BG and a(140, CLOSE) == "24252c"
# No rebordo de cima, fora do recorte e longe do que a ilha mostra
isle = lambda a: a(130, 4) == "000000" and a(262, 4) == "000000"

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
    return sum(int(a(x / 4, 17)[:2], 16) > 0xc0 for x in range(1000, 1160)) / 4

def peak(up, hold=0.1):
    """Carrega no volume e devolve a barra já cheia; -1 se a ilha não abrir."""
    volume(up, hold=hold)
    best, end = -1, time.time() + 6
    while time.time() < end:
        a = shot()
        if isle(a):
            best = max(best, level(a))
        elif best >= 0:
            break  # já recolheu
        time.sleep(0.05)
    return best

def rise():
    """Sobe o volume e lê a barra. Zero é uma captura feita com a ilha ainda a
    abrir, que nada diz do volume: repete."""
    for _ in range(4):
        if (n := peak(True)) > 0:
            return n
    return n

def seen(name, cond, save=None, limit=6):
    """A ilha só fica um segundo: basta apanhá-la aberta uma vez."""
    end = time.time() + limit
    while not (good := cond(a := shot())) and time.time() < end:
        time.sleep(0.03)
    if save:
        shot(save)
    check(name, good)
    return a

try:
    start()
    expect("começa bloqueado", lock)
    one = rise()
    check("volume no bloqueio mostra a ilha", one > 5)
    two = rise()
    check("volume sobe", two > one + 1)
    low = peak(False, hold=2.4)
    if low < 0:  # a ilha fechou antes da primeira captura
        low = peak(False, hold=2.4)
    print(f"      volume: {one:.0f}, {two:.0f}, {low:.0f}")
    check("segurar baixa seguido", 0 <= low < one - 5)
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
    tap(240, 209)
    seen("ligar um botão avisa na ilha", isle, "58-ilha-botao")
    expect("o botão fica ligado", lambda a: a(240, 190) == FG)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
