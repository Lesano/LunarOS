#!/usr/bin/env python3
"""Rede móvel no QEMU, com um cartão a fingir (lunar.cell=demo) cujo PIN é 1234."""
import os
os.environ["LUNAR_CMDLINE"] = "lunar.cell=demo"
from painel import *

TOP = H / 2 - 140
def count(a, x1, y1, x2, y2, cond):
    k, w = W / a.size[0], a.size[0]
    return sum(cond(a.px[(y * w + x) * 3:(y * w + x) * 3 + 3])
               for y in range(int(y1 / k), int(y2 / k)) for x in range(int(x1 / k), int(x2 / k)))
bright = lambda c: min(c) > 200
red = lambda c: c[0] > 200 and c[2] < 130
def key(c):
    i = "123456789<0k".index(c)
    tap(195 + (i % 3 - 1) * 96, TOP + 98 + i // 3 * 88, 0.05); time.sleep(0.15)
def write(t):
    for c in t:
        key(c)
# A tecla 5 só existe com o teclado à vista; o cartão do estado fica por baixo do interruptor
asks = lambda a: a(168, TOP + 98 + 88) == "24252c" and a(25, 145) == SURFACE
net = lambda a: a(25, 230) == SURFACE and a(168, TOP + 98 + 88) == SHEET and a(25, 145) == SURFACE

try:
    start()
    expect("começa bloqueado", lock)
    swipe(195, 600, 300); expect("desbloqueia", home); time.sleep(4)
    tap(238, dock + 6); expect("definições", lambda a: a(10, 2) == SHEET and a(25, item("rede")) == SURFACE, "m0-definicoes")
    tap(195, item("rede")); expect("o cartão pede o PIN", asks, "m1-pin")
    write("111k"); expect("menos de 4 números não chega ao cartão", lambda a: asks(a) and count(a, 60, TOP + 20, 330, TOP + 44, red) > 20, "m2-curto")
    write("1k"); expect("PIN errado avisa e deixa repetir", lambda a: asks(a) and count(a, 60, TOP + 20, 330, TOP + 44, red) > 20, "m3-errado")
    write("1111k"); expect("avisa que é a última tentativa", lambda a: asks(a) and count(a, 40, 226, 350, 244, red) > 40, "m4-ultima")
    write("1234k"); expect("PIN certo mostra a operadora", net, "m5-ligado"); time.sleep(3)
    a = shot("m6-barra")
    check("sinal com três barras cheias", 0 < count(a, 54, 214, 64, 244, lambda c: 0x30 < c[0] < 0x60) and count(a, 34, 214, 54, 244, bright) > 100)
    icon = lambda a: count(a, 280, 12, 345, 32, bright)
    was = icon(a)
    tap(195, 146); expect("desligar tira as barras da barra de estado", lambda a: icon(a) < was - 20, "m7-desligada")
    tap(195, 146); expect("e voltam", lambda a: icon(a) >= was - 5)
    tap(28, 88); expect("a seta volta às Definições", lambda a: a(25, item("sobre")) == SURFACE and a(25, item("rede")) == SURFACE, "m8-volta")
    log = log_file.read_bytes()
    check("sem reinícios nem erros", b"encerrado" not in log and b"erro" not in log)
finally:
    finish()
