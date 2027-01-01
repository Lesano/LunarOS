#!/usr/bin/env python3
"""O gesto de voltar: a página de trás segue o dedo, e largar a meio desiste."""
from painel import *

def still():
    """Espera que a imagem pare e devolve-a."""
    prev = shot()
    for _ in range(40):
        time.sleep(0.2)
        a = shot()
        if a.px == prev.px:
            return a
        prev = a
    return prev

# A barra de gestos esconde-se e a hora muda: compara só o miolo
def body(a):
    w, h = a.size
    return a.px[w * 3 * 200:w * 3 * (h - 120)]

def edge(x, name=None):
    """Puxa do lado esquerdo até `x` sem largar e devolve a imagem."""
    swipe(4, 400, 400, release=False)
    for i in range(1, 13):
        pos(4 + (x - 4) * i / 12, 400); time.sleep(0.03)
    time.sleep(0.4)
    return shot(name)

try:
    start()
    swipe(195, 600, 300); expect("desbloqueia", home)
    tap(240, dock)
    expect("abre as definições", lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET or a(30, 200) == SURFACE)
    top = still()
    tap(150, 275)
    end = time.time() + 8
    while body(shot()) == body(top) and time.time() < end:
        time.sleep(0.1)
    page = still()
    check("entra numa página", body(page) != body(top))
    half = edge(200, "v1-meio")
    check("a página segue o dedo", body(half) not in (body(page), body(top)))
    pos(20, 400); time.sleep(0.2); btn(False)
    time.sleep(1)
    check("largar a meio desiste", body(still()) == body(page))
    edge(200); btn(False); time.sleep(1)
    check("largar para lá volta atrás", body(still()) == body(top))
    lean = edge(120, "v2-janela")
    check("sem página de trás encolhe a janela", lean(3, 300) != SHEET and body(lean) != body(top))
    pos(10, 400); time.sleep(0.2); btn(False)
    check("e volta a encher o ecrã", body(still()) == body(top))
    edge(200); btn(False)
    expect("ou fecha a app", home)
except Exception as e:
    check(f"sem erros: {e!r}", False)
finally:
    finish()
