#!/usr/bin/env bash
# Descarrega a base do Alpine Linux onde corre o Terminal.
set -euo pipefail
source "$(dirname "$0")/env.sh"
V=3.25.1
SUM=ec3045bc27d4fdb0a6f4405f7f8a71058477832225c03f853f062e949d442964
mkdir -p "$LUNAR/third_party/alpine"
O="$LUNAR/third_party/alpine/base.tar.gz"
curl -sf -o "$O.novo" "https://dl-cdn.alpinelinux.org/alpine/v${V%.*}/releases/aarch64/alpine-minirootfs-$V-aarch64.tar.gz"
echo "$SUM  $O.novo" | sha256sum -c --quiet
mv "$O.novo" "$O"
