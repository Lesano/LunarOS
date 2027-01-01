# Trabalhar no LunarOS

[English](../en/development.md) · [Português do Brasil](../pt-br/desenvolver.md)

## Preparar um computador novo

Feito em Ubuntu 22.04 dentro do WSL2, no Windows. Ao telemóvel chega-se pelas ferramentas do Windows.

1. **Windows**: instalar o WSL2 com Ubuntu e pôr o platform-tools da Google em `C:\platform-tools` (é lá que os scripts chamam o `fastboot.exe`). Em FASTBOOT o telemóvel pode precisar do controlador USB da Google.
2. **Pacotes do Ubuntu**:

   ```sh
   sudo apt install git make bc bison flex cpio curl e2fsprogs python3 \
     gcc gcc-aarch64-linux-gnu libssl-dev libelf-dev
   ```

3. **Rust**: instalar com o rustup e depois `rustup target add aarch64-unknown-linux-musl`. Compilado pela última vez com o Rust 1.101.
4. **Código**:

   ```sh
   git clone https://github.com/Lesano/LunarOS && cd LunarOS
   scripts/obter-kernel.sh       # o commit exato do kernel, uns 300 MB
   scripts/build-kernel.sh       # aplica devices/platina/patches e compila
   scripts/build-initramfs.sh    # descarrega também o BusyBox e a base do Alpine
   scripts/build-bootimg.py      # cria build/boot.img
   ```

5. **Boot original**: repor a cópia em `build/copia/boot-original.img`. Sem ela não se grava nada.
6. **Emulador** (opcional): os scripts esperam o QEMU desempacotado em `third_party/host/root`. Descarregar com `apt download` os `.deb` de `qemu-system-arm`, `qemu-system-data`, `qemu-system-gui` e das bibliotecas que faltarem, e abrir cada um com `dpkg -x FICHEIRO third_party/host/root`.

## O ciclo de todos os dias

```sh
cargo test --target x86_64-unknown-linux-gnu    # testes rápidos
scripts/build-initramfs.sh && scripts/build-bootimg.py
scripts/run-qemu.sh --janela                     # no computador
scripts/arrancar.sh                              # no telemóvel, só na memória
scripts/gravar-boot.sh                           # grava a boot, depois de testar
```

Depois de compilar, confirmar que o resumo (sha256) de `build/boot.img` mudou: uma compilação que pare a meio deixa lá a imagem antiga.

Com um código definido, não voltar a uma imagem anterior ao cofre cifrado: ela não o sabe abrir.

## Falar com o telemóvel

| Comando | Para quê |
|---|---|
| `scripts/telemovel.sh "info;input"` | Comandos do LunarOS pelo cabo |
| `scripts/correr.py 'comandos'` | Um script de shell no telemóvel |
| `scripts/ecra.py "tap 60 747;wait 1;shot nome"` | Toques e capturas. As capturas pelo cabo têm saído estragadas; ligar + volume para baixo funciona |

Com um código definido, o cabo só funciona com o telemóvel desbloqueado.

## Testes

Cada `scripts/test-*.py` arranca o emulador, toca no ecrã e olha para os píxeis. As imagens ficam em `build/capturas`. No máximo dois de cada vez, e nunca enquanto se compila: com o computador ocupado falham sem haver defeito, por isso repete-se uma falha sozinha antes de acreditar nela.

| Teste | Precisa de |
|---|---|
| `test-usb.py` | Um kernel com `USB_DUMMY_HCD` e `USB_ACM`, indicado em `LUNAR_KOUT` |
| `test-codigo.py` | Uma parte: `codigos`, ou `gestos0-1-2-3` e assim por diante |
| `test-botoes.py`, `test-cofre.py`, `test-dados.py`, `test-inicio.py` | Aceitam uma parte como argumento; ver o início de cada ficheiro |
| `test-rede.py` | Nada: usa um cartão SIM a fingir, com o PIN 1234 |

## Como o sistema encaixa

- **`init`** é o primeiro processo. Monta as partições, abre os dados e mantém vivos os serviços: interface, terminal e ficheiros por USB, modem, Wi-Fi, rede móvel, Bluetooth e som. Cada um é o mesmo programa com outro argumento.
- **Serviços e interface** só falam de uma maneira: as ordens vão para um socket (`/run/wifi.sock`, `/run/cell.sock`…) e o estado é um ficheiro de texto (`/run/wifi.status`, `/run/cell.status`…).
- **`vault`** cifra as pastas pessoais com a cifra do próprio kernel (AES-256). A chave está protegida pelo código de desbloqueio.
- **`ui`** desenha diretamente no ecrã, sem servidor gráfico. Tudo usa unidades em que o ecrã tem 390 de largura.
- **Os textos** escrevem-se no código em português de Portugal e traduzem-se em `ui/src/textos.txt`, na forma `PT | EN | BR`. Um teste encontra linhas repetidas ou mal feitas.
- **`/data`** é a partição `userdata`. `/data/alpine` é o sistema Alpine que o Terminal usa; o LunarOS não depende dele.

## Mexer no kernel

Editar em `third_party/linux` e renovar os patches **antes** de voltar a compilar:

```sh
git -C third_party/linux diff -- . ':!drivers/net/ipa2-lite' ':!drivers/net/Kconfig' ':!drivers/net/Makefile' \
  > devices/platina/patches/0001-platina.patch
```

O `0002-ipa2-lite.patch` tem só o controlador dos dados móveis, com os seus autores. Ficheiros novos precisam de `git add -N` para aparecerem no diff.
