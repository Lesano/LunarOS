# Variáveis comuns; use com "source".
LUNAR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
HOST="$LUNAR/third_party/host/root"
KSRC="$LUNAR/third_party/linux"
KOUT="$LUNAR/build/kernel"
HOSTLIBS="$HOST/usr/lib/x86_64-linux-gnu:$HOST/lib/x86_64-linux-gnu"
