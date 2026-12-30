#!/usr/bin/env python3
"""Corre um script de shell no telemóvel: correr.py 'comandos'  ou  correr.py < ficheiro"""
import base64, pathlib, subprocess, sys
code = sys.argv[1] if len(sys.argv) > 1 else sys.stdin.read()
b = base64.b64encode(code.encode()).decode()
# O shell do LunarOS separa por espaços e o do cabo por ";"
cmd = '/bin/sh -c eval${IFS}"$(echo${IFS}' + b + '|base64${IFS}-d)"'
r = subprocess.run([pathlib.Path(__file__).parent / "telemovel.sh", cmd], capture_output=True, text=True, timeout=110)
print(r.stdout.partition("\n")[2].removesuffix("lunar> \n").rstrip(), r.stderr[-300:])
