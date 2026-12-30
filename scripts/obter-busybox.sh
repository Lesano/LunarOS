#!/usr/bin/env bash
# Descarrega a shell e os comandos (BusyBox estático do Alpine, licença GPL-2.0).
set -euo pipefail
source "$(dirname "$0")/env.sh"
APK=busybox-static-1.38.0-r13.apk
SUM=7b67f19e3bda637873475a1e7073c6f5e380ec34e12065865c58b9e308afdbcb
T="$(mktemp -d)"; trap 'rm -rf "$T"' EXIT
curl -sf -o "$T/$APK" "https://dl-cdn.alpinelinux.org/alpine/v3.25/main/aarch64/$APK"
echo "$SUM  $T/$APK" | sha256sum -c --quiet
mkdir -p "$LUNAR/third_party/busybox"
tar -xzf "$T/$APK" -C "$T" bin/busybox.static 2>/dev/null
install -m755 "$T/bin/busybox.static" "$LUNAR/third_party/busybox/busybox"
