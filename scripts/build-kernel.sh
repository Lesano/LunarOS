#!/usr/bin/env bash
# Compila o kernel e o device tree do platina.
set -euo pipefail
source "$(dirname "$0")/env.sh"
mkdir -p "$KOUT"
# Aplica os nossos patches que ainda não estejam no código
for p in "$LUNAR"/kernel/patches/*.patch; do
  git -C "$KSRC" apply --reverse --check "$p" 2>/dev/null || git -C "$KSRC" apply "$p"
done
mk() {
  make -C "$KSRC" O="$KOUT" ARCH=arm64 CROSS_COMPILE=aarch64-linux-gnu- \
    HOSTCFLAGS="-I$HOST/usr/include -I$HOST/usr/include/x86_64-linux-gnu" \
    HOSTLDFLAGS="-L$HOST/usr/lib/x86_64-linux-gnu" "$@"
}
mk -s sdm660_defconfig
"$KSRC/scripts/kconfig/merge_config.sh" -m -O "$KOUT" "$KOUT/.config" "$LUNAR/kernel/lunar.config" >/dev/null
mk -s olddefconfig
# Avisa se alguma opção pedida não entrou
grep -E '^CONFIG_' "$LUNAR/kernel/lunar.config" | while read -r l; do
  grep -qxF "$l" "$KOUT/.config" || echo "AVISO: não aplicado: $l"
done
mk -j"${JOBS:-6}" Image qcom/sdm660-xiaomi-platina.dtb
