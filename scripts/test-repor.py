#!/usr/bin/env python3
"""Repor o telemóvel, no QEMU e com um disco de teste: pede o código, só apaga
ao segundo toque, e o arranque seguinte é o de um telemóvel novo."""
import os, pathlib, subprocess, sys
here = pathlib.Path(__file__).resolve().parent
if len(sys.argv) < 2:
    # O disco e o verificador são os de test-dados.py
    src = (here / "test-dados.py").read_text().split("mode = sys.argv[1]")[0]
    exec(compile(src, str(here / "test-dados.py"), "exec"))
    d = disk("teste-repor.img")
    codes = [subprocess.run([sys.executable, __file__, part],
                            env={**os.environ, "LUNAR_DISK": str(d), "LUNAR_SETUP": setup}).returncode
             for part, setup in (("apagar", "nao"), ("novo", "auto"))]
    e = subprocess.run(["/usr/sbin/e2fsck", "-fn", f"{d}?offset={START}"], capture_output=True, text=True)
    d.unlink()
    sys.exit(any(codes))

from painel import *
row = lambda y: (lambda a: a(10, 300) == SHEET and a(25, y) == SURFACE)
about = lambda a: row(740)(a) and a(25, 170) == SURFACE
reset = lambda a: row(200)(a) and a(100, H - 86) == SURFACE and a(195, 480) == SHEET
pad = lambda a: a(10, 300) == SHEET and all(a(25, y) == SHEET for y in (150, 200, 400, 740))
TOP = H / 2 - 190
def draw(points):
    at = [(195 + (i % 3 - 1) * 94, TOP + 58 + (i // 3 + 0.5) * 94) for i in points]
    pos(*at[0]); btn(True)
    for a, b in zip(at, at[1:]):
        for i in range(1, 7):
            pos(a[0] + (b[0] - a[0]) * i / 6, a[1] + (b[1] - a[1]) * i / 6); time.sleep(0.04)
    btn(False); time.sleep(1.2)

def go(x, y, cond):
    """Toca e espera pela página; no primeiro arranque há toques que se perdem."""
    for _ in range(4):
        tap(x, y)
        for _ in range(8):
            time.sleep(0.4)
            if cond(shot()):
                time.sleep(0.4)
                return True
    return False

try:
    start()
    if sys.argv[1] == "apagar":
        expect("bloqueio", lock); time.sleep(2)
        swipe(195, 600, 300); expect("desbloqueia", home)
        tap(238, dock + 6); time.sleep(1.5)
        go(195, item("ecra"), lambda a: row(150)(a) and a(25, 330) != SURFACE and a(25, 400) == SURFACE)
        go(195, 400, lambda a: row(400)(a) and a(25, 330) == SURFACE)
        go(195, 417, pad); shot("r0-codigo")
        draw((0, 4, 5, 8)); draw((0, 4, 5, 8))
        check("código posto", go(28, 88, lambda a: row(400)(a) and a(25, 330) != SURFACE))
        go(28, 88, lambda a: row(705)(a) and a(25, 145) == SURFACE and a(25, 175) == SHEET)
        check("sobre", go(195, item("sobre"), about)); shot("r1-sobre")
        check("diz o que apaga", go(195, 740, reset)); shot("r2-repor")
        tap(195, H - 86); time.sleep(1.2)
        check("pede o código", pad(shot("r3-codigo")))
        draw((0, 1, 2, 5)); check("código errado não passa", pad(shot()))
        draw((0, 4, 5, 8)); expect("código certo volta à página", reset)
        tap(195, H - 86); time.sleep(1.2)
        check("o primeiro toque só avisa", shot("r4-aviso")(100, H - 86) == "c0453a" and p.poll() is None)
        time.sleep(6); check("e passa ao fim de uns segundos", reset(shot()))
        tap(195, H - 86); time.sleep(1); tap(195, H - 86)
        try:
            p.wait(20)
        except subprocess.TimeoutExpired:
            pass
        check("o segundo reinicia", p.poll() is not None)
    else:
        time.sleep(4); shot("r5-novo")
        check("arranca como novo", go(195, 600, row(400)))
        check("a limpeza correu", "telemóvel reposto".encode() in log_file.read_bytes())
finally:
    finish()
