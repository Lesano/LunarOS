#!/usr/bin/env python3
"""App Ficheiros: pastas, nome, copiar, mover, lixo, deslizar e voltar."""
from painel import *

def still(name=None):
    prev = shot()
    for _ in range(40):
        time.sleep(0.2)
        a = shot()
        if a.px == prev.px:
            return shot(name) if name else a
        prev = a
    return prev

# Sem a barra de status nem a de gestos, que mudam sozinhas
def body(a):
    w, h = a.size
    return a.px[w * 3 * 200:w * 3 * (h - 120)]

def changed(name, was, save=None):
    """Espera por uma imagem diferente de `was` e já parada; devolve-a."""
    end = time.time() + 10
    while body(shot()) == body(was) and time.time() < end:
        time.sleep(0.1)
    a = still(save)
    check(name, body(a) != body(was))
    return a

def same(name, a, b):
    check(name, body(a) == body(b))

def write(t):
    """Escreve no teclado do ecrã; `t` só com letras da primeira fila."""
    for c in t:
        x = (390 - 10 * 38.6 + 5) / 2 + "qwertyuiop".index(c) * 38.6 + 17
        tap(x, H - 242, 0.06); time.sleep(0.15)

row = lambda i: 124 + 66 * i + 30
try:
    start()
    swipe(195, 600, 300); expect("início", home)
    swipe(195, H - 60, 250); time.sleep(1.5)
    tap(65, 117 + 2 * 104 + 40)
    expect("abre", lambda a: a(10, 2) == SHEET and a(200, row(0) + 20) == SURFACE)
    root = still("f0-raiz")
    tap(150, row(0)); docs = changed("entra numa pasta", root, "f1-pasta")
    tap(348, 88); new = changed("pede o nome da pasta nova", docs, "f2-nome")
    write("tre"); tap(340, H - 77)
    made = changed("cria a pasta", new, "f3-criada")
    check("e volta à lista", made(200, row(0) + 20) == SURFACE)
    # Copiar pelos três pontos e colar ali mesmo
    tap(350, row(0)); info = changed("detalhes", made, "f4-detalhes")
    tap(150, 124 + 166 + 62 + 28); held = changed("fica à espera de ser colado", info, "f5-colar")
    tap(120, H - 40 - 36); two = changed("cola uma segunda", held, "f6-duas")
    expect("as duas à vista", lambda a: a(200, row(1) + 20) == SURFACE); two = still("f6-duas")
    # Seleção com o toque longo
    tap(150, row(1), 0.9); sel = changed("escolhe com o toque longo", two, "f7-escolhida")
    tap(325, H - 40 - 36); one = changed("vai para o lixo", sel)
    same("só ficou a primeira", one, made)
    # Voltar com o gesto até à raiz
    swipe(4, 500, 500, release=False)
    for k in range(1, 13):
        pos(4 + 200 * k / 12, 500); time.sleep(0.03)
    time.sleep(0.3); btn(False)
    back = changed("o gesto volta à raiz", one, "f8-raiz")
    swipe(195, 560, 250); time.sleep(0.4)
    low = still("f9-fundo")
    tap(150, 124 + 5 * 66 + 8 + 30); bin_ = changed("abre o lixo", low, "f10-lixo")
    tap(150, row(0)); lost = changed("vê o que lá está", bin_)
    tap(150, 124 + 166 + 28); empty = changed("recupera", lost, "f11-vazio")
    check("o lixo ficou vazio", empty(200, row(0) + 20) == SHEET)
except Exception as e:
    check(f"sem erros: {e!r}", False)
finally:
    finish()
