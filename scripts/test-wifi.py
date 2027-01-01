#!/usr/bin/env python3
"""Ecrã do Wi-Fi no QEMU, com redes a fingir (lunar.wifi=demo)."""
from painel import *

ROW = lambda i: 142 + 64 * i + 28
BOARD = H - 46 - 275
ROWS = ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"]

def key(c):
    for r, chars in enumerate(ROWS):
        if c in chars:
            left = (390 - len(chars) * 38.6 + 5) / 2
            return left + chars.index(c) * 38.6 + 16.8, BOARD + r * 55 + 24

def write(text):
    for c in text:
        if c.isupper():
            tap(28, BOARD + 3 * 55 + 24, 0.03)
        tap(*key(c.lower()), 0.03)

join = lambda: tap(340, BOARD + 4 * 55 + 24)
def count(a, x1, y1, x2, y2, cond):
    k, w = W / a.size[0], a.size[0]
    return sum(cond(a.px[(y * w + x) * 3:(y * w + x) * 3 + 3])
               for y in range(int(y1 / k), int(y2 / k)) for x in range(int(x1 / k), int(x2 / k)))
bright = lambda c: c[0] > 200
red = lambda c: c[0] > 200 and c[2] < 130
wifi_icon = lambda a: count(a, 316, 12, 335, 32, bright)

def back(y, x=220):
    """Gesto de voltar, a começar na margem esquerda."""
    pos(4, y); btn(True)
    for i in range(1, 9):
        pos(4 + (x - 4) * i / 8, y); time.sleep(0.03)
    btn(False)

try:
    start()
    expect("começa bloqueado", lock)
    swipe(195, 600, 300)
    expect("desbloqueia", home, "20-so-dados")
    swipe(195, 20, 200)
    expect("definições rápidas", lambda a: a(30, 114) == FG and a(195, 405) == "6b6c75", "21-botao-wifi")
    tap(100, 140)
    listed = lambda a: a(320, 88) == FG and a(25, ROW(0)) == SURFACE and a(25, ROW(2)) == SURFACE and a(25, ROW(3)) == SHEET
    expect("Wi-Fi abre a lista", listed, "22-redes")
    tap(100, ROW(2))
    asks = lambda a: a(30, 192) == SURFACE and a(300, BOARD + 4 * 55 + 6) == FG
    expect("rede protegida pede palavra-passe", asks, "23-teclado")
    back(BOARD + 79)
    expect("voltar por cima do teclado", listed)
    tap(100, ROW(2))
    expect("e a palavra-passe abre outra vez", asks)
    x, y = key("g")
    pos(x, y); btn(True)
    expect("a letra aparece por cima do dedo", lambda a: a(x - 20, y - 24 - 33) == "3a3b44", "23b-letra")
    btn(False)
    expect("e some ao largar", lambda a: asks(a) and a(x - 20, y - 24 - 33) != "3a3b44")
    tap(360, BOARD + 3 * 55 + 24, 0.03)
    write("abc"); join(); time.sleep(0.5)
    expect("curta demais não liga", asks, "24-a-escrever")
    write("defgh"); join()
    expect("palavra-passe errada avisa", lambda a: listed(a) and count(a, 34, ROW(0), 200, ROW(0) + 24, red) > 100, "25-errada")
    tap(100, ROW(0))
    expect("volta a perguntar", asks)
    caps = lambda: tap(28, BOARD + 3 * 55 + 24, 0.03)
    caps_on = lambda a: a(8, BOARD + 3 * 55 + 24) == FG
    caps(); caps()
    write("ab")
    expect("duplo toque prende as maiúsculas", caps_on, "30-maiusculas-presas")
    caps()
    expect("outro toque solta-as", lambda a: asks(a) and not caps_on(a))
    for _ in "ab":
        tap(360, BOARD + 3 * 55 + 24, 0.03)
    write("Lunar123")
    tap(346, 192)
    expect("mostra o que se escreve", asks, "26-mostrar")
    join()
    joined = lambda a: a(25, ROW(0)) == FG and a(25, ROW(1)) == SURFACE
    expect("liga", joined, "27-ligado")
    tap(100, ROW(2))
    time.sleep(1.5)
    expect("rede aberta liga sem perguntar", joined, "28-aberta")
    # A rede em uso fica em primeiro: "Café aberto", com 10 linhas de informação
    below = 116 + 10 * 38 + 20
    info = lambda a: a(25, 130) == SURFACE and a(25, below + 27) == SURFACE and a(25, below + 58) == SHEET
    tap(350, ROW(0))
    expect("a seta abre as informações", info, "31-informacoes")
    back(400)
    expect("voltar das informações", joined)
    tap(350, ROW(0))
    expect("e abrem outra vez", info)
    tap(195, below + 27)
    expect("endereço automático", lambda a: a(30, 124) == FG and a(25, 450) == SHEET, "32-automatico")
    back(600)
    expect("voltar do endereço às informações", info)
    tap(195, below + 27)
    expect("e o endereço abre outra vez", lambda a: a(30, 124) == FG and a(25, 450) == SHEET)
    tap(290, 139)
    hand = lambda a: a(30, 124) == SURFACE and a(25, 707) == FG
    expect("manual mostra os campos", hand, "33-manual")
    pad = lambda k: tap(74 + 121 * ("123456789.0<".index(k) % 3), 454 + 62 * ("123456789.0<".index(k) // 3), 0.03)
    for k in "<<.": pad(k)
    tap(195, 707)
    expect("endereço errado não se guarda", lambda a: hand(a) and count(a, 40, 397, 350, 413, red) > 100, "34-errado")
    for k in "<77": pad(k)
    tap(195, 707)
    expect("guarda e volta às informações", info, "35-guardado")
    tap(195, below + 27)
    expect("ficou manual", hand, "36-ficou")
    tap(100, 139)
    expect("voltar a automático", info)
    tap(195, below + 91)
    expect("esquecer pede confirmação", lambda a: red(tuple(a.px[(int((below + 91) / 390 * a.size[0]) * a.size[0] + int(25 / 390 * a.size[0])) * 3:][:3])), "37-esquecer")
    tap(195, below + 91)
    expect("esquece e fica a lista", lambda a: listed(a), "38-esquecida")
    tap(340, 88)
    expect("desligar esconde a lista", lambda a: a(320, 88) != FG and a(25, ROW(0)) == SHEET, "29-desligado")
    swipe(195, H - 11, H - 250)
    expect("volta ao início", home)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"erro" not in log)
finally:
    finish()
