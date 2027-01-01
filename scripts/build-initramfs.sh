#!/usr/bin/env bash
# Compila o init e a interface, e empacota o initramfs.
set -euo pipefail
source "$(dirname "$0")/env.sh"
(cd "$LUNAR" && cargo build --release -j${JOBS:-6})
R="$LUNAR/build/rootfs"
mkdir -p "$R"/bin
install -m755 "$LUNAR/target/aarch64-unknown-linux-musl/release/lunar-init" "$R/init"
install -m755 "$LUNAR/target/aarch64-unknown-linux-musl/release/lunar-ui" "$R/bin/lunar-ui"
BB="$LUNAR/third_party/busybox/busybox"
[ -f "$BB" ] || "$LUNAR/scripts/obter-busybox.sh"
ALPINE="$LUNAR/third_party/alpine/base.tar.gz"
[ -f "$ALPINE" ] || "$LUNAR/scripts/obter-alpine.sh"
# /dev/console precisa existir antes do devtmpfs; gen_init_cpio cria sem root
{
  for d in bin proc sys dev run tmp devices; do echo "dir /$d 755 0 0"; done
  echo "nod /dev/console 600 0 0 c 5 1"
  echo "file /init $R/init 755 0 0"
  for d in "$LUNAR"/devices/*/device.conf; do
    echo "file /devices/$(basename "$(dirname "$d")").conf $d 644 0 0"
  done
  echo "file /bin/busybox $BB 755 0 0"
  # Módulos do kernel, numerados pela ordem em que o init os carrega
  if [ -n "${MODULES:-}" ]; then
    echo "dir /modules 755 0 0"
    n=10
    for m in $MODULES; do
      echo "file /modules/$n-$(basename "$m") $KOUT/$m 644 0 0"
      n=$((n + 1))
    done
  fi
  echo "file /alpine.tar.gz $ALPINE 644 0 0"
  echo "file /bin/lunar-ui $R/bin/lunar-ui 755 0 0"
} > "$LUNAR/build/initramfs.list"
cc -O1 -o "$LUNAR/build/gen_init_cpio" "$KSRC/usr/gen_init_cpio.c"
"$LUNAR/build/gen_init_cpio" "$LUNAR/build/initramfs.list" | gzip -9 > "$LUNAR/build/initramfs.cpio.gz"
ls -lh "$LUNAR/build/initramfs.cpio.gz"
