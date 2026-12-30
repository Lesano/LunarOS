#!/usr/bin/env bash
# Fala com o LunarOS no telemóvel pelo cabo USB: telemovel.sh "info;input"
set -euo pipefail
cd "$(dirname "$0")"
PORT="${PORT:-$(powershell.exe -NoProfile -Command '(Get-PnpDevice -PresentOnly -Class Ports | ? { $_.InstanceId -match "VID_1D6B&PID_0104" } | select -First 1).FriendlyName -replace ".*\((COM\d+)\).*","`$1"' | tr -d '\r')}"
[ -n "$PORT" ] || { echo "telemóvel não encontrado"; exit 1; }
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "$(wslpath -w telemovel.ps1)" "$PORT" "$1" | tr -d '\r'
