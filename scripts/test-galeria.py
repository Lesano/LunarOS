#!/usr/bin/env python3
"""Galeria: tirar capturas, vê-las, passar, aproximar, pôr de fundo e apagar."""
from painel import *

def wait_change(name, was, save=None, rest=1.0):
    end, now = time.time() + 15, shot()
    while now.px == was.px and time.time() < end:
        time.sleep(0.2); now = shot()
    time.sleep(rest)
    now = shot(save)
    check(name, now.px != was.px)
    return now

def wait_still(name, was, save):
    """Diferente de `was` em duas imagens seguidas, com um segundo entre elas."""
    end = time.time() + 20
    while time.time() < end:
        a = shot(); time.sleep(1); b = shot(save)
        if a.px == b.px != was.px:
            break
    check(name, a.px == b.px != was.px)
    return b

def there(a, col):
    """Há uma miniatura na coluna `col` da primeira fila?"""
    return any(a(x, y) != SHEET for x in range(int(col * 131) + 6, int(col * 131) + 124, 3) for y in range(130, 246, 3))

def side(x1, x2, y=400):
    pos(x1, y); btn(True)
    for i in range(1, 7):
        pos(x1 + (x2 - x1) * i / 6, y); time.sleep(0.04)
    btn(False)

def panel():
    swipe(195, 4, 500); time.sleep(1.3)

try:
    start(); swipe(195, 600, 300); expect("início", home)
    # Junta o botão da captura ao painel: é o quinto dos que se podem juntar
    panel(); tap(70, 190, hold=0.9); time.sleep(2)
    was = shot(); tap(16 + 4 * 61 + 26, 134 + 240 + 22); wait_change("junta o botão da captura", was)
    swipe(195, H - 11, H - 300); expect("volta ao início", home)
    for n in range(2):
        if n:
            tap(160, dock); time.sleep(1.5)
        panel(); tap(100, 104 + 2 * 80 + 30); time.sleep(4)
        shot(f"g0-captura-{n}")
    swipe(195, H - 11, H - 300); expect("início outra vez", home)
    swipe(195, H - 60, 250); time.sleep(1.5); shot("g1-lista")
    tap(160, 117 + 2 * 104 + 40); time.sleep(3)
    grid = shot("g2-grelha")
    check("há duas fotografias", there(grid, 0) and there(grid, 1) and not there(grid, 2))
    tap(60, 190); first = wait_change("abre a fotografia", grid, "g3-aberta", 2)
    # Com o dedo ainda no ecrã: as duas têm de se ver, cada uma do seu lado
    pos(300, 400); btn(True)
    for x in range(300, 99, -20):
        pos(x, 400); time.sleep(0.04)
    time.sleep(1); mid = shot("g3b-a-meio")
    row = lambda a, y: a.px[int(y * a.size[1] / H) * a.size[0] * 3:][:a.size[0] * 3]
    check("segue o dedo", any(row(mid, y) != row(first, y) for y in range(130, 560, 5)))
    for x in range(100, 301, 20):
        pos(x, 400); time.sleep(0.04)
    time.sleep(0.3); btn(False)
    expect("arrependido, volta à mesma", lambda a: a.px == first.px)
    side(330, 80); second = wait_change("passa à seguinte", first, "g4-seguinte")
    side(330, 80); time.sleep(1); check("não há terceira", shot().px == second.px)
    tap(195, 400); bare = wait_change("um toque esconde os botões", second, "g5-sem-botoes")
    tap(195, 400, 0.05); time.sleep(0.05); tap(195, 400, 0.05); big = wait_still("dois toques aproximam", bare, "g6-perto")
    side(300, 120); wait_change("e o dedo leva-a", big, "g7-levada")
    tap(195, 400, 0.05); time.sleep(0.05); tap(195, 400, 0.05); time.sleep(1.5)
    back = shot("g7b-de-volta"); check("e voltam atrás", all(row(back, y) == row(bare, y) for y in range(60, 780, 5)))
    tap(195, 400); time.sleep(1)
    was = shot(); tap(100, H - 76); wait_change("escolher o fundo", was, "g8-escolha")
    was = shot(); tap(316, H - 84); wait_change("fica como fundo", was, "g9-posto", 5)
    was = shot(); tap(290, H - 76); wait_change("apagar pergunta", was, "g10-apagar")
    tap(290, H - 84); time.sleep(2)
    tap(40, 88); time.sleep(1.5); left = shot("g11-uma")
    check("sobra uma", there(left, 0) and not there(left, 1))
    swipe(195, H - 11, H - 300); time.sleep(2); check("o início tem a fotografia", shot("g12-inicio")(10, 300) != BG)
    power(); time.sleep(2); power(); time.sleep(2); shot("g13-bloqueio")
    check("interface viva", b"panicked" not in log_file.read_bytes())
finally:
    finish()
