#!/usr/bin/env bash
# Formata a partição de dados do telemóvel (userdata) para o LunarOS.
# APAGA tudo o que lá está. Não toca em mais nenhuma partição.
#   instalar-dados.sh --imagem   só cria build/dados.img
#   instalar-dados.sh --apagar   cria e grava no telemóvel (em FASTBOOT)
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$LUNAR/scripts"
BYTES="$USERDATA_BYTES"
IMG=../build/dados.img
RAW="$(mktemp -p ../build dados.XXXX)"
trap 'rm -f "$RAW"' EXIT
truncate -s $((BYTES / 4096 * 4096)) "$RAW"
/usr/sbin/mke2fs -q -F -t ext4 -b 4096 -m 0 -L lunar-dados \
  -J size=64 -E nodiscard,lazy_itable_init=1,root_owner=0:0 "$RAW"
python3 sparse.py "$RAW" "$IMG"
[ "${1:-}" = --apagar ] || exit 0
check_device
size="$(fb_var partition-size:userdata)"
[ $((size)) -eq "$BYTES" ] || { echo "tamanho inesperado da userdata ($size): parei"; exit 1; }
"$FB" erase userdata 2>&1 | tr -d '\r'
"$FB" flash userdata "$(wslpath -w "$IMG")" 2>&1 | tr -d '\r'
