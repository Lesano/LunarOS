#!/usr/bin/env python3
"""Botões rápidos novos, widgets, relógio do início e captura de ecrã."""
from painel import *

part = sys.argv[1] if len(sys.argv) > 1 else "tudo"
cell = lambda i, n, top: (25 + (i % n + 0.5) * 340 / n, top + i // n * 42 + 18)

def wait_change(name, was, save=None):
    end, now = time.time() + 12, shot()
    while now.px == was.px and time.time() < end:
        time.sleep(0.2); now = shot()
    time.sleep(1.2)
    check(name, shot(save).px != was.px)

def edit():
    """Segura o fundo do início até aparecerem os botões da edição."""
    tap(195, 340, hold=0.9); time.sleep(1)

try:
    start(); swipe(195, 600, 300); expect("início", home, "b0")
    if part in ("tudo", "inicio"):
        for page in range(3):
            edit()
            page and (tap(*cell(5, 3, H - 118)), time.sleep(0.6))
            if page < 2:
                shot(f"b1-edicao-{page}")
            for i in range(4 if page < 2 else 3):
                was = shot(); tap(*cell(i, 3, H - 118)); wait_change(f"widget {page * 5 + i} entra", was)
            tap(195, 340); time.sleep(0.8); shot(f"b2-widgets-{page}")
        edit(); tap(*cell(1, 3, H - 160)); time.sleep(2); shot("b3-relogio")
        was = shot(); tap(270, 118 + 150 / 390 * H + 16 + 33); wait_change("relógio igual ao do bloqueio", was, "b4-igual")
        was = shot(); tap(330, 118 + 150 / 390 * H + 94 + 33); wait_change("relógio de ponteiros", was, "b5-ponteiros")
    if part in ("tudo", "painel"):
        swipe(195, 4, 500); time.sleep(1.5); tap(70, 190, hold=0.9); time.sleep(2); shot("b6-arrumar")
        pos(5, 5); time.sleep(0.5)
        y = 134 + 3 * 80 + 22
        was = shot(); tap(16 + 305 + 26, y); time.sleep(1); wait_change("mostra mais botões", was, "b7-mais")
        # Junta dois dos que só aparecem com o «Mais»
        was = shot(); tap(16 + 26, y); wait_change("junta um", was, "b8-junto")
        was = shot(); tap(16 + 61 + 26, y); wait_change("e outro", was, "b9-dois")
        swipe(195, H - 11, H - 300); time.sleep(1.5)
        swipe(195, 4, 500); time.sleep(1.5); shot("b10-painel")
        was = shot(); tap(310, 104 + 2 * 80 + 30); wait_change("um botão dos novos faz alguma coisa", was, "b11-toque")
    if part in ("tudo", "captura"):
        def ask(cmd):
            n = len(log_file.read_bytes())
            p.stdin.write(cmd.encode() + b"\n"); p.stdin.flush(); time.sleep(0.8)
            return log_file.read_bytes()[n:].decode(errors="replace")
        key = lambda name, down: send({"type": "key", "data": {"key": {"type": "qcode", "data": name}, "down": down}})
        def both(first, second, hold):
            key(first, True); time.sleep(0.15); key(second, True); time.sleep(hold)
            key(first, False); key(second, False)
        pictures = lambda: ask("ls /run/ficheiros/Pictures").count(".png")
        def more(name, n):
            end = time.time() + 15
            while pictures() != n and time.time() < end: time.sleep(0.4)
            check(name, pictures() == n)
        both("power", "volumedown", 0.3); time.sleep(0.5); shot("b12-captura")
        more("ligar e volume para baixo captura", 1)
        expect("e não apaga o ecrã nem abre o menu", home)
        both("volumedown", "power", 1.5)
        more("também com o volume primeiro, e a segurar", 2)
        expect("continua no início", home)
        both("power", "volumeup", 0.2); time.sleep(3)
        check("com o volume para cima não", pictures() == 2)
        expect("o botão sozinho apaga o ecrã", dark); time.sleep(1)
        power(); expect("bloqueado", lock)
        both("power", "volumedown", 0.3); more("no bloqueio também captura", 3)
        expect("e continua bloqueado", lock)
    check("interface viva", b"panicked" not in log_file.read_bytes())
finally:
    finish()
