#!/usr/bin/env bash
# Arranca o build/boot.img no telemóvel, só na memória: não grava nada.
# Serve com o telemóvel em FASTBOOT ou já a correr o LunarOS.
set -euo pipefail
source "$(dirname "$0")/env.sh"
cd "$LUNAR/scripts"
check_image ../build/boot.img
ready() { [ -n "$(timeout 6 "$FB" devices | tr -d '\r')" ]; }
if ! ready; then
  echo "a pedir ao LunarOS que volte ao FASTBOOT..."
  timeout 25 ./telemovel.sh fastboot >/dev/null 2>&1 || true
  for _ in $(seq 15); do ready && break; sleep 1; done
fi
ready || { echo "telemóvel não está em FASTBOOT"; exit 1; }
check_device
"$FB" boot "$(wslpath -w ../build/boot.img)" 2>&1 | tr -d '\r'
for _ in $(seq 10); do
  sleep 2
  timeout 25 ./telemovel.sh "time $(date +%s);info" 2>/dev/null && exit 0
done
echo "arrancou, mas o terminal USB não respondeu"; exit 1
