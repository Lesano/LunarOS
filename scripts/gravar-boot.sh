#!/usr/bin/env bash
# Grava o LunarOS na partição "boot", para arrancar sozinho ao ligar.
# Não toca em mais nenhuma partição. Com o telemóvel em FASTBOOT:
#   gravar-boot.sh           grava build/boot.img
#   gravar-boot.sh --repor   volta a pôr a boot original
# Só avança se houver uma cópia da boot original em build/copia/boot-original.img.
set -euo pipefail
cd "$(dirname "$0")"
FB=/mnt/c/platform-tools/fastboot.exe
OLD=../build/copia/boot-original.img
IMG=../build/boot.img
[ "${1:-}" = --repor ] && IMG="$OLD"
magic() { [ "$(head -c 8 "$1" 2>/dev/null)" = 'ANDROID!' ]; }
magic "$OLD" || { echo "falta a cópia da boot original ($OLD): parei"; exit 1; }
magic "$IMG" || { echo "$IMG não é uma imagem de arranque: parei"; exit 1; }
var() { timeout 10 "$FB" getvar "$1" 2>&1 | tr -d '\r' | sed -n "s/^$1: *//p"; }
[ "$(var product)" = platina ] || { echo "não é o Mi 8 Lite em FASTBOOT: parei"; exit 1; }
size="$(var partition-size:boot)"
[ $((size)) -ge "$(stat -c %s "$IMG")" ] || { echo "a imagem não cabe na boot ($size): parei"; exit 1; }
"$FB" flash boot "$(wslpath -w "$IMG")" 2>&1 | tr -d '\r'
"$FB" reboot 2>&1 | tr -d '\r'
