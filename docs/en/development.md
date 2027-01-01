# Working on LunarOS

[Português](../pt/desenvolver.md) · [Português do Brasil](../pt-br/desenvolver.md)

## Setting up a new computer

Made on Ubuntu 22.04 inside WSL2, on Windows. The phone is reached through Windows tools.

1. **Windows**: install WSL2 with Ubuntu, and put Google's platform-tools in `C:\platform-tools` (the scripts call `fastboot.exe` there). In FASTBOOT the phone may need Google's USB driver.
2. **Ubuntu packages**:

   ```sh
   sudo apt install git make bc bison flex cpio curl e2fsprogs python3 \
     gcc gcc-aarch64-linux-gnu libssl-dev libelf-dev
   ```

3. **Rust**: install with rustup, then `rustup target add aarch64-unknown-linux-musl`. Last built with Rust 1.101.
4. **Code**:

   ```sh
   git clone https://github.com/Lesano/LunarOS && cd LunarOS
   scripts/obter-kernel.sh       # the exact kernel commit, about 300 MB
   scripts/build-kernel.sh       # applies devices/platina/patches and builds
   scripts/build-initramfs.sh    # downloads BusyBox and the Alpine base too
   scripts/build-bootimg.py      # creates build/boot.img
   ```

5. **Original boot**: put the copy back at `build/copia/boot-original.img`. Flashing is refused without it.
6. **Emulator** (optional): the scripts expect QEMU unpacked in `third_party/host/root`. Download the `.deb` files of `qemu-system-arm`, `qemu-system-data`, `qemu-system-gui` and whatever libraries are missing with `apt download`, and unpack each with `dpkg -x FILE third_party/host/root`.

## Everyday cycle

```sh
cargo test --target x86_64-unknown-linux-gnu    # quick tests
scripts/build-initramfs.sh && scripts/build-bootimg.py
scripts/run-qemu.sh --janela                     # on the computer
scripts/arrancar.sh                              # on the phone, memory only
scripts/gravar-boot.sh                           # flashes boot, after testing
```

After building, check that the hash of `build/boot.img` changed: a build that stops halfway leaves the old image in place.

Do not go back to an image from before the encrypted vault once a code is set: it does not understand the vault.

## Talking to the phone

| Command | What for |
|---|---|
| `scripts/telemovel.sh "info;input"` | LunarOS commands through the cable |
| `scripts/correr.py 'commands'` | A shell script on the phone |
| `scripts/ecra.py "tap 60 747;wait 1;shot name"` | Touches and screenshots. Cable screenshots have come out damaged; power + volume down works |

With a code set, the cable only works while the phone is unlocked.

## Tests

Each `scripts/test-*.py` starts the emulator, touches the screen and looks at the pixels. Pictures go to `build/capturas`. At most two at a time, and not while compiling: on a busy computer they fail without a real fault, so repeat a failure alone before believing it.

| Test | Needs |
|---|---|
| `test-usb.py` | A kernel with `USB_DUMMY_HCD` and `USB_ACM`, given in `LUNAR_KOUT` |
| `test-codigo.py` | A part: `codigos`, or `gestos0-1-2-3` and so on |
| `test-botoes.py`, `test-cofre.py`, `test-dados.py`, `test-inicio.py` | Accept a part as argument; see the top of each file |
| `test-rede.py` | Nothing: uses a pretend SIM whose PIN is 1234 |

## How the system fits together

- **`init`** is the first process. It mounts, opens the data and keeps the services alive: interface, USB terminal and files, modem, Wi-Fi, mobile network, Bluetooth and sound. Each is the same program with another argument.
- **Services and interface** talk in one way only: orders go to a socket (`/run/wifi.sock`, `/run/cell.sock`…) and the state is a text file (`/run/wifi.status`, `/run/cell.status`…).
- **`vault`** encrypts the user's folders with the kernel's own encryption (AES-256). The key is protected by the unlock code.
- **`ui`** draws straight to the screen, without a graphics server. Everything uses units where the screen is 390 wide.
- **Texts** are written in European Portuguese in the code and translated in `ui/src/textos.txt`, as `PT | EN | BR`. A unit test finds repeated or badly formed lines.
- **`/data`** is the `userdata` partition. `/data/alpine` is the Alpine system used by the Terminal; LunarOS itself does not depend on it.

## Changing the kernel

Edit `third_party/linux`, then refresh the patches **before** building again:

```sh
git -C third_party/linux diff -- . ':!drivers/net/ipa2-lite' ':!drivers/net/Kconfig' ':!drivers/net/Makefile' \
  > devices/platina/patches/0001-platina.patch
```

`0002-ipa2-lite.patch` holds the mobile data driver by itself, with its authors. New files need `git add -N` to appear in the diff.
