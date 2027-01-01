#!/usr/bin/env python3
"""Toca na interface dentro do QEMU e guarda capturas em build/capturas."""
from painel import *

try:
    start(also="")
    lit = lambda a: a(195, H / 2 - 50) == FG and a(10, 300) == BG and a(195, H - 11) == BG
    end = time.time() + 12
    seen = False
    while not seen and time.time() < end:
        seen = lit(shot())
    shot("13-arranque")
    check("lua no arranque", seen)
    wait_data()
    expect("começa bloqueado", lock, "0-bloqueio")
    swipe(195, 600, 560)
    expect("gesto curto não desbloqueia", lock)
    swipe(195, 600, 300)
    expect("deslizar desbloqueia", home, "1-inicio")
    swipe(195, H - 11, H - 200)
    drawer = lambda a: a(10, 2) == SHEET and a(30, 200) == SURFACE
    expect("abre todas as apps", drawer, "2-todas-as-apps")
    swipe(195, 80, 300, release=False)
    expect("barras ficam fixas", lambda a: a(10, 300) == SHEET and a(30, 200) != SURFACE and a(195, H - 11) == FG
           and FG in {a(x / 4, 22) for x in range(1200, 1470)}, "11-menu-a-abrir")
    pos(195, 80); btn(False)
    expect("lista volta", drawer)
    tap(195, 165)
    expect("abre app", lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET, "3-app")
    # O dedo não pode parar 230 ms, senão abre a multitarefa, e bem. Se foi o
    # emulador que parou esse tempo, o gesto não vale: volta-se à app e repete-se
    for attempt in range(4):
        swipe(195, H - 11, H - 300, release=False)
        follows, pause, last = False, 0, time.time()
        for i in range(12):
            pos(195, H - 300 + (30 if i % 2 else 0))
            pause, last = max(pause, time.time() - last), time.time()
            time.sleep(0.03)
            a = shot()
            follows |= a(195, 400) == SHEET and a(8, 400) == BG and a(195, H - 11) == FG
        btn(False)
        pause = max(pause, time.time() - last)
        if pause < 0.15:
            break
        print(f"      o emulador parou {pause * 1000:.0f} ms: outra vez")
        time.sleep(2)
        if not home(shot()):
            swipe(195, H - 11, H - 300); expect("de volta ao início", home)
        swipe(195, H - 11, H - 200); expect("lista para repetir", drawer)
        tap(195, 165); expect("app para repetir", lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET)
        time.sleep(0.5)
    check("app segue o dedo", follows)
    expect("deslizar para cima volta ao início", home)
    swipe(195, H - 11, H - 200)
    expect("lista de novo", drawer)
    swipe(195, 80, 250)
    expect("arrastar o título fecha a lista", home)
    swipe(195, H - 11, H - 200)
    expect("lista outra vez", drawer)
    swipe(195, H - 11, H - 200)
    expect("lista: deslizar volta ao início", home)
    swipe(195, 20, 200)
    qs = lambda a: a(30, 114) == FG and a(195, 405) == "6b6c75"
    expect("deslizar abre definições", lambda a: qs(a) and a(240, 190) == "24252c", "4-definicoes-rapidas")
    tap(240, 209)
    expect("botão liga", lambda a: qs(a) and a(240, 190) == FG)
    # Avisos à esquerda, depois da hora: conta pontos claros em x=67..139
    def notices(a):
        w = a.size[0]
        return sum(a.px[(y * w + x) * 3] > 150 for y in range(36, 84) for x in range(186, 386))
    time.sleep(3)  # a ilha tapa os avisos por um momento
    one = notices(shot())
    tap(225, 140)
    expect("Bluetooth aparece à esquerda", lambda a: qs(a) and notices(a) > one + 50 > 50, "16-avisos")
    tap(225, 140)
    expect("Bluetooth sai", lambda a: qs(a) and notices(a) == one)
    tap(280, 292)
    expect("brilho", lambda a: a(290, 292) == FG and a(330, 292) == "24252c", "5-brilho")
    swipe(195, 405, 290)
    expect("deslizar fecha definições", home)
    swipe(195, 20, 300, release=False)
    expect("painel segue o dedo", lambda a: a(195, 5) == SURFACE and a(195, 270) == SURFACE and a(195, 290) != SURFACE
           and a(10, 600) != BG, "6-a-meio-do-gesto")
    btn(False)
    expect("soltar completa", qs)
    tap(195, 700)
    expect("tocar fora fecha", home)
    tap(60, dock)
    expect("abre uma app da doca", lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET, "9-app-da-doca")
    power()
    expect("botão de ligar apaga", lambda a: a(195, H - 11) == "000000" and a(10, 300) == "000000")
    tap(195, 400); power()
    expect("acende bloqueado", lock)
    swipe(195, 600, 300)
    expect("volta à app aberta", lambda a: a(10, 2) == SHEET and a(30, 200) == SHEET)
    power(1.0)
    menu = lambda a: a(70, H / 2 - 50 + 70) == "24252c" and a(320, H / 2 + 20) == "24252c"
    expect("segurar o botão abre o menu", menu, "12-menu-ligar")
    tap(195, 100)
    expect("tocar fora fecha o menu", lambda a: a(10, 2) == SHEET)
    power(1.0)
    expect("menu outra vez", menu)
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"erro" not in log)
    small = lambda a, x: a(x, H / 2 + 160)
    check("recovery, fastboot e interface por baixo", all(small(shot("12b-menu"), x) == "24252c" for x in (97, 195, 292)))
    tap(195, H / 2 + 120)
    expect("fastboot pede confirmação", lambda a: small(a, 195) == FG and small(a, 97) == "24252c", "15-fastboot")
    tap(120, H / 2)
    expect("desligar pede confirmação", lambda a: a(70, H / 2 - 50 + 70) == FG and a(320, H / 2 + 20) == "24252c", "15-confirmar")
    tap(120, H / 2)
    time.sleep(1.5); shot("14-desligar")
    try:
        check("Desligar desliga", p.wait(40) == 0)
    except subprocess.TimeoutExpired:
        check("Desligar desliga", False)
finally:
    finish()
