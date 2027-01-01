#!/usr/bin/env bash
# Inicia o LunarOS no QEMU.
#   run-qemu.sh            só o terminal
#   run-qemu.sh --janela [altura]   abre também a tela; a altura padrão, 920,
#                          enche um monitor de 1080p. Arrastar a borda amplia.
# Para sair: "poweroff", ou Ctrl-A e depois X.
set -euo pipefail
source "$(dirname "$0")/env.sh"
# LUNAR_KOUT: outro kernel, por exemplo com um cabo USB a fingir
KOUT="${LUNAR_KOUT:-$KOUT}"
export LD_LIBRARY_PATH="$HOSTLIBS:$HOST/usr/lib/x86_64-linux-gnu/pulseaudio"
export QEMU_MODULE_DIR="$HOST/usr/lib/x86_64-linux-gnu/qemu"
SIZE=xres=1080,yres=2280
VIEW=(-display none)
if [ "${1:-}" = --janela ]; then
  shift
  ALT=920
  if [[ "${1:-}" =~ ^[0-9]+$ ]]; then ALT=$1; shift; fi
  # Mesma proporção do Mi 8 Lite; a largura precisa ser múltipla de 8
  SIZE="xres=$((ALT * 1080 / 2280 / 8 * 8)),yres=$ALT"
  VIEW=(-display sdl)
fi
# LUNAR_DISK: disco com a partição "userdata", para testar os dados
DISK=()
[ -n "${LUNAR_DISK:-}" ] && DISK=(-drive "file=$LUNAR_DISK,format=raw,if=virtio")
exec "$HOST/usr/bin/qemu-system-aarch64" -L "$HOST/usr/share/qemu" -L "$HOST/usr/share/seabios" \
  -M virt -cpu cortex-a72 -smp 4 -m 1G -nic none \
  "${VIEW[@]}" "${DISK[@]}" -serial mon:stdio \
  -device "virtio-gpu-pci,$SIZE" -device virtio-tablet-pci -device virtio-keyboard-pci \
  -kernel "$KOUT/arch/arm64/boot/Image" -initrd "$LUNAR/build/initramfs.cpio.gz" \
  -append "console=ttyAMA0 loglevel=4 panic=5 lunar.wifi=demo lunar.setup=${LUNAR_SETUP:-auto} ${LUNAR_CMDLINE:-}" -no-reboot "$@"
