#!/usr/bin/env bash
# Compila o kernel e o device tree do aparelho.
set -euo pipefail
source "$(dirname "$0")/env.sh"
mkdir -p "$KOUT"
# Aplica os nossos patches que ainda não estejam no código
for p in "$DEVICE"/patches/*.patch; do
  [ -f "$p" ] || continue
  git -C "$KSRC" apply --reverse --check "$p" 2>/dev/null || git -C "$KSRC" apply "$p"
done
mk() {
  make -C "$KSRC" O="$KOUT" ARCH=arm64 CROSS_COMPILE=aarch64-linux-gnu- \
    HOSTCFLAGS="-I$HOST/usr/include -I$HOST/usr/include/x86_64-linux-gnu" \
    HOSTLDFLAGS="-L$HOST/usr/lib/x86_64-linux-gnu" "$@"
}
mk -s "$DEFCONFIG"
"$KSRC/scripts/kconfig/merge_config.sh" -m -O "$KOUT" "$KOUT/.config" "$LUNAR/kernel/lunar.config" "$DEVICE/kernel.config" >/dev/null
mk -s olddefconfig
# Avisa se alguma opção pedida não entrou
grep -hE '^CONFIG_' "$LUNAR/kernel/lunar.config" "$DEVICE/kernel.config" | while read -r l; do
  grep -qxF "$l" "$KOUT/.config" || echo "AVISO: não aplicado: $l"
done
mk -j"${JOBS:-6}" Image "$DTB"
# Compilados um a um, sem os milhares que não usamos: por isso não se vêem uns
# aos outros, e os avisos de símbolos em falta não contam. Carregam-se por ordem.
if [ -n "${MODULES:-}" ]; then
  mk -s -j"${JOBS:-6}" KBUILD_MODPOST_WARN=1 $MODULES 2>&1 | grep -v 'modpost: .*undefined!\|suppressed' || true
  for m in $MODULES; do [ -f "$KOUT/$m" ] || { echo "falta o módulo $m"; exit 1; }; done
fi
