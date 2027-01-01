#!/usr/bin/env python3
"""Cabo USB no QEMU: tem de voltar sempre que se desliga, com terminal e ficheiros.

Precisa de um kernel com USB_DUMMY_HCD e USB_ACM (o computador e o telemóvel são
a mesma máquina), dado em LUNAR_KOUT."""
import pathlib, subprocess, sys, time

root = pathlib.Path(__file__).resolve().parent.parent
p = subprocess.Popen([root / "scripts/run-qemu.sh"], stdin=subprocess.PIPE, stdout=open(root / "build/qemu-usb.log", "wb"), stderr=subprocess.STDOUT)
log = lambda: (root / "build/qemu-usb.log").read_bytes().decode(errors="replace")
G, good, count = "/sys/kernel/config/usb_gadget/lunar", True, 0

def check(name, ok):
    global good
    good &= bool(ok)
    print(("ok    " if ok else "FALHA ") + name, flush=True)

def sh(cmd, wait=8):
    """Corre na consola e devolve o que saiu."""
    global count
    count += 1
    n, end = len(log()), f"fim{count}fim"
    p.stdin.write(f"{cmd}; echo fim{count}''fim\n".encode()); p.stdin.flush()
    t = time.time() + wait
    while end not in log()[n:] and time.time() < t:
        time.sleep(0.1)
    return log()[n:]

def until(name, cmd, want, limit=10):
    end = time.time() + limit
    while want not in (got := sh(cmd)) and time.time() < end:
        time.sleep(0.4)
    check(name, want in got)
    if want not in got:
        print(got[-900:])
    return want in got

def works(when):
    ok = until(f"{when}: o computador vê-o", "[ -c /dev/ttyACM0 ] && echo E=$(cat /sys/class/udc/*/state)", "E=configured", 15)
    until(f"{when}: canais dos ficheiros", "echo N=$(ls /dev/usb-mtp | wc -l)", "N=4")
    if ok:
        sh(f"rm -f /tmp/u; stty -F /dev/ttyACM0 raw -echo; (timeout 4 cat /dev/ttyACM0 > /tmp/u &) ; sleep 1; printf '\\r\\n' > /dev/ttyACM0; sleep 1; printf 'help\\r\\n' > /dev/ttyACM0; sleep 1", 10)
        until(f"{when}: o terminal responde", "grep -q poweroff /tmp/u && echo R=$((0+1))", "R=1", 8)

try:
    end = time.time() + 60
    while "lunar" not in log() and time.time() < end:
        time.sleep(0.5)
    time.sleep(4)
    p.stdin.write(b"/bin/sh\n"); p.stdin.flush(); time.sleep(1)
    works("ao ligar")
    for i in range(2):
        sh(f"echo > {G}/UDC; sleep 1")
        works(f"desligado {i + 1}")
    # O computador deixa de o usar e volta, sem o telemóvel dar por um cabo tirado
    sh("echo 0 > /sys/bus/usb/devices/1-1/authorized; sleep 1; echo 1 > /sys/bus/usb/devices/1-1/authorized")
    works("largado pelo computador")
    sh("kill $(ps | grep 'exe usb' | grep -v grep | while read a b; do echo $a; done)"); time.sleep(3)
    works("serviço morto")
    check("sem recusas do kernel", "failed to start" not in sh("dmesg | grep udc"))
    check("sem erros", "panicked" not in log())
finally:
    p.kill()
sys.exit(not good)
