#!/usr/bin/env python3
"""Ecrã inicial no QEMU: arrumar, pastas, páginas, pesquisa e Órbita."""
from painel import *

part = sys.argv[1] if len(sys.argv) > 1 else "tudo"
drawer = lambda a: a(10, 2) == SHEET and a(30, 200) == SURFACE
app = lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET
X = lambda col: 16 + col * 91.5 + 41
mark = lambda a, x, y: a(x - 30, y) == SURFACE

def carry(a, b, wait=0, last=None):
    """Segura em `a`, leva até `b` e larga."""
    pos(*a); btn(True); time.sleep(0.8)
    for i in range(1, 9):
        pos(a[0] + (b[0] - a[0]) * i / 8, a[1] + (b[1] - a[1]) * i / 8); time.sleep(0.05)
    time.sleep(wait)
    if last:
        pos(*last); time.sleep(0.3)
    shot("i-a-levar")
    btn(False); time.sleep(0.6)

def side(x1, x2, y=560):
    pos(x1, y); btn(True)
    for i in range(1, 7):
        pos(x1 + (x2 - x1) * i / 6, y); time.sleep(0.04)
    btn(False)

try:
    start(); swipe(195, 600, 300); expect("início", home, "i0")
    if part in ("tudo", "arrumar"):
        # Puxar para cima longe da barra, no fundo ou por cima de um ícone
        for name, x, y in (("do fundo", 195, 620), ("de um ícone", X(0), dock)):
            swipe(x, y, y - 220); expect(f"puxar {name} abre a lista", drawer)
            swipe(195, H - 11, H - 300); expect("e fecha", home)
        swipe(195, 620, 600); expect("um puxão curto não abre", home)
        G = 407 + 48
        carry((X(3), dock), (X(1), G))
        expect("a app fica onde se larga", lambda a: home(a) and mark(a, X(1), G) and not mark(a, X(3), dock), "i1-mudou")
        carry((X(1), G), (X(0), dock))
        expect("em cima de outra faz uma pasta", lambda a: home(a) and not mark(a, X(1), G) and mark(a, X(0), dock), "i2-pasta")
        tap(X(0), dock); expect("a pasta abre", lambda a: a(40, H / 2) == SHEET, "i3-aberta")
        tap(195, H / 2 - 60); time.sleep(1); shot("i4-nome")
        tap(195, 120); expect("tocar fora fecha", home)
        carry((X(1), dock), (384, 500), wait=0.9, last=(X(0), 100))
        two = lambda a: a(25, dock) == SURFACE and a(25, 250) == BG
        expect("na ponta passa à página seguinte", lambda a: two(a) and mark(a, X(0), 100), "i5-pagina-2")
        side(100, 330); expect("volta à primeira", lambda a: home(a) and not mark(a, X(0), 455))
        side(330, 100); expect("e à segunda", lambda a: two(a) and mark(a, X(0), 100))
        side(330, 100); expect("não há terceira", lambda a: two(a) and mark(a, X(0), 100))
        carry((X(0), 100), (195, H - 12)); expect("tirar: a página vazia sai", home, "i6-tirada")
        tap(195, 560, hold=0.9); expect("toque longo no fundo edita", lambda a: a(30, H - 142) == FG, "i7-editar")
        tap(80, H - 100); expect("põe um widget", lambda a: a(30, G) == SURFACE and a(30, H - 142) == FG)
        tap(195, 340); expect("tocar fora acaba", lambda a: home(a) and a(30, G) == SURFACE, "i8-widget")
    if part in ("tudo", "orbita"):
        swipe(195, H - 11, H - 200); expect("lista só com as que funcionam", lambda a: drawer(a) and a(115, 390) == SURFACE and a(290, 390) == SHEET, "i9-lista")
        tap(352, 79); expect("a lupa abre o teclado", lambda a: a(352, 57 + 8) == SURFACE and a(30, 79) != SHEET and a(195, H - 60) != SHEET, "i10-procurar")
        T = H - 46 - 5 * 55
        tap(28 + 38.6 * 2 + 35, T + 3 * 55 + 24)
        expect("escrever procura", lambda a: a(30, 200) == SURFACE and a(150, 280) == SHEET, "i12-letras")
        tap(352, 79); expect("a cruz fecha a pesquisa", drawer)
        swipe(195, H - 11, H - 300); expect("início outra vez", home)
        tap(195, 560, hold=0.9); expect("editar", lambda a: a(30, H - 142) == FG)
        tap(100, H - 142); expect("abre os estilos", lambda a: a(10, 300) == SHEET, "i13-estilos")
        tap(280, 280); time.sleep(1.2); shot("i14-escolhida")
        swipe(195, H - 11, H - 300)
        orbit = lambda a: a(10, 300) == BG and a(25, dock) == BG and a(195, H / 2 - 35) != BG and a(195, H - 11) == FG
        expect("Órbita", orbit, "i15-orbita")
        top = shot()
        pos(195, H / 2 - 128); btn(True)
        for i in range(1, 9):
            pos(195 + 17 * i, H / 2 - 128 + 3 * i * i / 2); time.sleep(0.03)
        btn(False)
        expect("roda com o dedo", lambda a: orbit(a) and a.px != top.px, "i16-rodou")
        tap(195, H / 2 + 8); expect("a lua abre as apps", drawer)
        swipe(195, H - 11, H - 300); expect("e volta", orbit)
        tap(195, 640, hold=0.9); expect("segurar leva aos estilos", lambda a: a(10, 300) == SHEET)
        tap(110, 280); time.sleep(1); tap(28, 88); expect("Personalização", lambda a: a(30, 678) == SURFACE and a(10, 300) == SHEET and a(120, 200) != SHEET, "i17-personalizacao")
        tap(195, 668); time.sleep(1.2)
        for i in range(9):
            tap(73 + 122 * (i % 3), 436 + 68 * (i // 3)); time.sleep(0.75); shot(f"i18-arranque{i}"); time.sleep(1.1); shot(f"i19-cheia{i}")
        swipe(195, H - 11, H - 300); expect("páginas de novo", home)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
