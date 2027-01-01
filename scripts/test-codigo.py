#!/usr/bin/env python3
"""Formas de desbloquear e de código, no QEMU."""
from painel import *

locked = lambda a: not dark(a) and a(25, dock) == BG
page = lambda a: a(10, 2) == SHEET and a(30, 150) == SURFACE
MARK = lambda i: (195 if i == 12 else 16 + i % 3 * 122 + 57, 120 + i // 3 * 96 + 44)
TOP, TOP_SET = H / 2 - 170, H / 2 - 190

def relock():
    power(); expect("apaga", dark)
    power(); expect("bloqueado", locked)

def path(points, lift=True):
    pos(*points[0]); btn(True)
    for a, b in zip(points, points[1:]):
        for i in range(1, 7):
            pos(a[0] + (b[0] - a[0]) * i / 6, a[1] + (b[1] - a[1]) * i / 6); time.sleep(0.04)
    if lift:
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
    **{i: (lambda: path([(140, 620), (300, 420)])) for i in (5, 6, 7, 9, 12)},
    8: lambda: path([(80, 500), (330, 500)]),
    10: lambda: path([(195, 200), (195, 600)]),
    11: lambda: path([(140, H * 0.67), (250, H * 0.67)] * 4),
    4: lambda: (tap(195, 500, 0.05), time.sleep(0.08), tap(195, 500, 0.05)),
}
part = sys.argv[1] if len(sys.argv) > 1 else "tudo"
# "gestos5-6-11": só essas formas, para correr em partes
only = [int(c) for c in part[6:].split("-") if c] if part.startswith("gestos") else []
try:
    start()
    swipe(195, 600, 300); expect("desbloqueia", home)
    tap(238, dock + 6); time.sleep(2)
    tap(195, item("ecra")); expect("página do ecrã", page)
    if part != "codigos" and not part.startswith("animado"):
        tap(195, 486); time.sleep(1.5); shot("90-gestos")
        for i, go in gestures.items():
            if only and i not in only:
                continue
            tap(*MARK(i)); time.sleep(0.8); shot(f"9{i}-escolhido")
            relock()
            if i != 2:
                tap(195, 500); time.sleep(0.8); check("um toque só não abre", locked(shot()))
            if i in (3, 5, 6, 7, 8, 9, 10, 11, 12):
                # A meio, com o dedo ainda no ecrã; voltar ao sítio não abre
                still = shot()
                path([(195, 500), (240, 560)], lift=False)
                end = time.time() + 5
                while shot().px == still.px and time.time() < end:
                    time.sleep(0.2)
                time.sleep(0.4)
                check(f"gesto {i} segue o dedo", shot(f"9{i}-meio").px != still.px)
                pos(200, 495); btn(False); expect("arrasto curto não abre", locked)
            go(); time.sleep(0.4); shot(f"9{i}-abre"); expect(f"gesto {i} desbloqueia", page, f"9{i}-gesto")
        tap(*MARK(0)); time.sleep(0.5)
        tap(28, 88); time.sleep(1)
    if part in ("codigos", "tudo"):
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
    # Com código, a forma escolhida também tem de animar
    forms = [int(c) for c in part[7:].split("-") if c] if part.startswith("animado") else []
    if forms:
        tap(195, 402); time.sleep(1.5)
        tap(195, 120 + 66 * 4 + 33); time.sleep(1)
        draw(TOP_SET); time.sleep(1); draw(TOP_SET); expect("guarda o desenho", page)
        tap(28, 88); time.sleep(1); tap(195, 486); time.sleep(1.5)
        for i in forms:
            tap(*MARK(i)); time.sleep(0.8); relock()
            still = shot()
            if i in (1, 3, 5, 10):
                # Meio destapado: em cima o bloqueio, por baixo o teclado
                path([(195, 300), (300, 440)], lift=False); time.sleep(1)
                check(f"forma {i} descobre o teclado com o dedo", shot(f"c{i}-meio").px != still.px)
                pos(195, 300); btn(False); time.sleep(1.5)
            gestures[i](); time.sleep(0.3); shot(f"c{i}-teclado"); time.sleep(1.8)
            expect("o teclado aparece", lambda a: not page(a) and a.px != still.px)
            draw(TOP); time.sleep(0.3); shot(f"c{i}-abre"); expect(f"forma {i} com código abre", page)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"panicked" not in log)
finally:
    finish()
