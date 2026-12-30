#!/usr/bin/env bash
# Descarrega o kernel exacto sobre o qual o LunarOS foi feito (uns 300 MB).
# Os nossos patches são aplicados depois, por build-kernel.sh.
set -euo pipefail
source "$(dirname "$0")/env.sh"
COMMIT=98e836d94eabe266715ab594c98c3d5bab8bf7fa
[ -e "$KSRC" ] && { echo "$KSRC já existe"; exit 1; }
git init -q "$KSRC"
git -C "$KSRC" remote add origin https://github.com/sdm660-mainline/linux.git
git -C "$KSRC" fetch --depth 1 origin "$COMMIT"
git -C "$KSRC" checkout -q FETCH_HEAD
