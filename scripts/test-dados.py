#!/usr/bin/env python3
"""Espaço de dados: usa a mesma imagem que vai para o telemóvel (build/dados.img)."""
import os, pathlib, subprocess, sys
root = pathlib.Path(__file__).resolve().parent.parent
ok = True
def check(name, r):
    global ok
    ok &= bool(r)
    print(("ok    " if r else "FALHA ") + name, flush=True)

from disco import *

mode = sys.argv[1]
if mode == "guardar":
    d = disk("teste-dados.img")
    r = subprocess.run([root / "scripts/test-wifi.py"], env={**os.environ, "LUNAR_DISK": str(d)},
                       capture_output=True, text=True)
    check("ecrã do Wi-Fi com disco (" + str(r.stdout.count("ok  ")) + " verificações)", r.returncode == 0)
    if r.returncode: print(r.stdout)
    t = boot(d, ["storage", "cat /data/cofre/wifi", "poweroff"])
    check("51 GB à vista", " MB em /data" in t and "livres de 5" in t)
    check("rede e palavra-passe sobrevivem ao corte de energia", "Vizinho\tLunar123" in t)
    # A partição sozinha, para o verificador
    e = subprocess.run(["/usr/sbin/e2fsck", "-fn", f"{d}?offset={START}"], capture_output=True, text=True)
    check("sistema de ficheiros sem erros depois de desligar", e.returncode == 0 and "recover" not in e.stdout)
    if e.returncode: print(e.stdout[-1500:], e.stderr)
else:
    d = disk("teste-alheio.img", b"data")
    before = subprocess.run(["sha256sum", d], capture_output=True).stdout if False else open(d, "rb").read(8 << 20)
    t = boot(d, ["storage", "poweroff"])
    check("recusa uma partição que não é nossa", "não é do LunarOS" in t)
    check("e não lhe escreve nada", open(d, "rb").read(8 << 20) == before)
d.unlink()
sys.exit(not ok)
