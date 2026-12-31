#!/usr/bin/env bash
# Descarrega o kernel exacto sobre o qual o LunarOS foi feito (uns 300 MB).
# Os nossos patches são aplicados depois, por build-kernel.sh.
set -euo pipefail
source "$(dirname "$0")/env.sh"
[ -e "$KSRC" ] && { echo "$KSRC já existe"; exit 1; }
git init -q "$KSRC"
git -C "$KSRC" remote add origin "$KERNEL_REPO"
git -C "$KSRC" fetch --depth 1 origin "$KERNEL_COMMIT"
git -C "$KSRC" checkout -q FETCH_HEAD
