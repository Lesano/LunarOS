#!/usr/bin/env bash
# Formata a partição de dados do telemóvel (userdata) para o LunarOS.
# APAGA tudo o que lá está. Não toca em mais nenhuma partição.
#   instalar-dados.sh --imagem   só cria build/dados.img
#   instalar-dados.sh --apagar   cria e grava no telemóvel (em FASTBOOT)
set -euo pipefail
cd "$(dirname "$0")"
FB=/mnt/c/platform-tools/fastboot.exe
# O kernel vê 104841183 sectores; o fastboot conta menos 16 KB, reservados no
# fim. Vale o menor, para a imagem caber sempre.
BYTES=$((104841183 * 512 - 16384))
IMG=../build/dados.img
RAW="$(mktemp -p ../build dados.XXXX)"
trap 'rm -f "$RAW"' EXIT
truncate -s $((BYTES / 4096 * 4096)) "$RAW"
/usr/sbin/mke2fs -q -F -t ext4 -b 4096 -m 0 -L lunar-dados \
  -J size=64 -E nodiscard,lazy_itable_init=1,root_owner=0:0 "$RAW"
python3 sparse.py "$RAW" "$IMG"
[ "${1:-}" = --apagar ] || exit 0
var() { timeout 10 "$FB" getvar "$1" 2>&1 | tr -d '\r' | sed -n "s/^$1: *//p"; }
[ "$(var product)" = platina ] || { echo "não é o Mi 8 Lite: parei"; exit 1; }
size="$(var partition-size:userdata)"
[ $((size)) -eq "$BYTES" ] || { echo "tamanho inesperado da userdata ($size): parei"; exit 1; }
"$FB" erase userdata 2>&1 | tr -d '\r'
"$FB" flash userdata "$(wslpath -w "$IMG")" 2>&1 | tr -d '\r'
