#!/usr/bin/env python3
"""Formas de desbloquear e de código, no QEMU."""
from painel import *

dark = lambda a: max(a.px) < 9
locked = lambda a: not dark(a) and a(25, dock) == BG
page = lambda a: a(10, 2) == SHEET and a(30, 150) == SURFACE
MARK = lambda i: 120 + 70 * i + 35
TOP, TOP_SET = H / 2 - 170, H / 2 - 190

def relock():
    power(); expect("apaga", dark)
    power(); expect("bloqueado", locked)

def path(points):
    pos(*points[0]); btn(True)
    for a, b in zip(points, points[1:]):
        for i in range(1, 7):
            pos(a[0] + (b[0] - a[0]) * i / 6, a[1] + (b[1] - a[1]) * i / 6); time.sleep(0.04)
    btn(False)

corner = lambda i, top: (195 + (-70 if i % 2 == 0 else 70), top + 58 + (70 if i < 2 else 211))
dot = lambda i, top: (195 + (i % 3 - 1) * 94, top + 58 + (i // 3 + 0.5) * 94)
def knock(top, code="012301"):
    for c in code:
        tap(*corner(int(c), top)); time.sleep(0.25)
def draw(top):
    path([dot(i, top) for i in (0, 4, 5, 8)])

gestures = {
    1: lambda: path([(80, 500), (300, 500)]),
    2: lambda: tap(195, 500, hold=1.6),
    3: lambda: path([(195, 500), (290, 590)]),
    4: lambda: (tap(195, 500, 0.05), time.sleep(0.08), tap(195, 500, 0.05)),
}
part = sys.argv[1] if len(sys.argv) > 1 else "tudo"
try:
    start()
    swipe(195, 600, 300); expect("desbloqueia", home)
    tap(238, dock + 6); time.sleep(2)
    tap(195, 518); expect("página do ecrã", page)
    if part != "codigos":
        tap(195, 486); time.sleep(1.5)
        for i, go in gestures.items():
            tap(195, MARK(i)); time.sleep(0.8)
            relock()
            if i != 2:
                tap(195, 500); time.sleep(0.8); check("um toque só não abre", locked(shot()))
            go(); expect(f"gesto {i} desbloqueia", page, f"9{i}-gesto")
        tap(195, MARK(0)); time.sleep(0.5)
        tap(28, 88); time.sleep(1)
    if part != "gestos":
        tap(195, 402); time.sleep(1.5); shot("95-codigo")
        tap(195, 120 + 66 * 3 + 33); time.sleep(1)
        knock(TOP_SET); tap(291, TOP_SET + 58 + 282 + 40); time.sleep(1)
        knock(TOP_SET); tap(291, TOP_SET + 58 + 282 + 40); expect("guarda os toques", page)
        relock(); swipe(195, 700, 350); time.sleep(1.5); shot("96-toques")
        knock(TOP, "000000"); time.sleep(1); check("toques errados não abrem", not page(shot()))
        knock(TOP); expect("toques certos abrem", page)
        tap(195, 120 + 66 * 4 + 33); time.sleep(1)
        knock(TOP_SET); time.sleep(1)
        draw(TOP_SET); time.sleep(1); draw(TOP_SET); expect("guarda o desenho", page)
        relock(); swipe(195, 700, 350); time.sleep(1.5); shot("97-desenho")
        draw(TOP); expect("desenho certo abre", page)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
