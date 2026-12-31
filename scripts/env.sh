# Variáveis comuns; use com "source".
LUNAR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="$LUNAR/third_party/host/root"
# Aparelho para que se compila e grava; ver devices/README.md
LUNAR_DEVICE="${LUNAR_DEVICE:-platina}"
DEVICE="$LUNAR/devices/$LUNAR_DEVICE"
[ -f "$DEVICE/build.conf" ] || { echo "não há como compilar para \"$LUNAR_DEVICE\" em devices/"; exit 1; }
source "$DEVICE/build.conf"
DEVICE_NAME="$(sed -n 's/^name="\(.*\)"$/\1/p' "$DEVICE/device.conf")"
COMPATIBLE="$(sed -n 's/^compatible="\(.*\)"$/\1/p' "$DEVICE/device.conf")"
KSRC="$LUNAR/third_party/$KERNEL_DIR"
KOUT="$LUNAR/build/$KERNEL_OUT"
HOSTLIBS="$HOST/usr/lib/x86_64-linux-gnu:$HOST/lib/x86_64-linux-gnu"
FB=/mnt/c/platform-tools/fastboot.exe
# Valor que o telemóvel, em FASTBOOT, dá a um nome
fb_var() { timeout 10 "$FB" getvar "$1" 2>&1 | tr -d '\r' | sed -n "s/^$1: *//p"; }
# Pára se o telemóvel ligado não for o aparelho escolhido
check_device() {
  local is; is="$(fb_var product)"
  [ -n "$FASTBOOT_PRODUCT" ] && [ "$is" = "$FASTBOOT_PRODUCT" ] || { echo "não é o $DEVICE_NAME em FASTBOOT (\"$is\"): parei"; exit 1; }
}
# Pára se a imagem não levar o device tree do aparelho escolhido
check_image() {
  [ -n "$COMPATIBLE" ] && grep -qaF "$COMPATIBLE" "$1" || { echo "$1 não é para o $DEVICE_NAME: parei"; exit 1; }
}
