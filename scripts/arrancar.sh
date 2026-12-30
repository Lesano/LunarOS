#!/usr/bin/env bash
# Arranca o build/boot.img no Mi 8 Lite, só na memória: não grava nada.
# Serve com o telemóvel em FASTBOOT ou já a correr o LunarOS.
set -euo pipefail
cd "$(dirname "$0")"
FB=/mnt/c/platform-tools/fastboot.exe
ready() { [ -n "$(timeout 6 "$FB" devices | tr -d '\r')" ]; }
if ! ready; then
  echo "a pedir ao LunarOS que volte ao FASTBOOT..."
  timeout 25 ./telemovel.sh fastboot >/dev/null 2>&1 || true
  for _ in $(seq 15); do ready && break; sleep 1; done
fi
ready || { echo "telemóvel não está em FASTBOOT"; exit 1; }
# Sem "grep -q" direto: fecharia o cano cedo e o pipefail daria erro
model="$(timeout 10 "$FB" getvar product 2>&1 | tr -d '\r' | sed -n 's/^product: *//p')"
[ "$model" = platina ] || { echo "modelo inesperado ($model): parei"; exit 1; }
"$FB" boot "$(wslpath -w ../build/boot.img)" 2>&1 | tr -d '\r'
for _ in $(seq 10); do
  sleep 2
  timeout 25 ./telemovel.sh "time $(date +%s);info" 2>/dev/null && exit 0
done
echo "arrancou, mas o terminal USB não respondeu"; exit 1
