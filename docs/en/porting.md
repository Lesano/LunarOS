# Porting LunarOS to another phone

[Português](../pt/portar.md) · [Português do Brasil](../pt-br/portar.md)

LunarOS is a Linux kernel plus three Rust programs: `init`, `ui` and the `vault`. Only the kernel and one folder in `devices/` change from phone to phone. Most of a port is kernel work.

So far only the Xiaomi Mi 8 Lite runs it. This guide is what that port taught; expect surprises on other hardware.

## 1. Is the phone a good candidate?

| Needed | Why |
|---|---|
| Unlocked bootloader | Nothing starts without it |
| 64-bit ARM processor | The scripts only build `aarch64` |
| A close-to-mainline Linux kernel with a device tree for the phone | By far the largest part of the work. Look in postmarketOS and in the `*-mainline` projects |
| `fastboot boot`, or another way to start an image from memory | Lets you test without writing anything |
| Around 1 GB of RAM | The emulator runs with that |

The phones considered so far:

| Phone | Assessment |
|---|---|
| Redmi 9T (Snapdragon 662) | Best candidate: 64-bit and fastboot. Check the state of its mainline kernel first |
| Lumia 950 XL (Snapdragon 810) | 64-bit, but it has no Android bootloader: another way of starting Linux is needed first |
| Lumia 735 (Snapdragon 400) | 32-bit: the build scripts and the kernel setup would have to change too |

## 2. Rules that avoid losing a phone

1. **Back up before anything else**: the original `boot`, and the partitions that are unique to each phone (`modemst1`, `modemst2`, `fsg`, `fsc`, `persist`). Without them the IMEI and the calibration are gone for good. Never share or publish them.
2. **Start from memory** (`scripts/arrancar.sh`). Flash only an image that has already run that way.
3. **Never write to** modem, EFS, `persist` or bootloader partitions. LunarOS opens the modem partitions read-only and keeps what the modem writes in RAM.
4. **Never guess battery, charging, voltage or speaker values.** Take them from the phone's own original device tree. Wrong ones can destroy parts.
5. Change one thing at a time and keep every image that worked.

## 3. Read the original device tree

The original `boot` holds the manufacturer's device trees. Search the file for the bytes `d0 0d fe ed`, cut each tree out (its size is in the next four bytes, big-endian) and decompile it:

```sh
build/kernel/scripts/dtc/dtc -I dtb -O dts original.dtb > original.dts
```

Use it to confirm addresses, interrupts, GPIOs, panel, touch, battery and amplifier. Another phone with the same processor is a good model, but only the values of this one count.

## 4. Create the device folder

```sh
cp -r devices/platina devices/NAME
```

- **`build.conf`** — kernel repository and exact commit, `defconfig`, device tree, boot image addresses, the name given by `fastboot getvar product`, the path of the original `boot` copy, and the size of `userdata`. The scripts refuse to flash when the product name or the copy is missing.
- **`device.conf`** — read by the system at start, chosen by `compatible`. **Delete every line that has not been confirmed on this phone.** Anything missing is simply not used: no `amp` means no sound; no `battery_max_uv` means charging stops earlier, at 4.2 V.
- **`kernel.config`** — options for this phone only, on top of `kernel/lunar.config`.
- **`patches/`** — kernel changes, applied in order by `build-kernel.sh`.

Build for it with `LUNAR_DEVICE=NAME` before each script.

## 5. The order that works

Move on only when the step before is solid.

| # | Step | Done when |
|---|---|---|
| 1 | Kernel starts, text on screen | You can read the kernel messages. In `CMDLINE`, replace `lunar.silencio` with `loglevel=7` |
| 2 | Picture through the bootloader's framebuffer (`simpledrm`) | The LunarOS lock screen appears |
| 3 | USB terminal | `scripts/telemovel.sh info` answers. Everything after this gets much easier |
| 4 | Touch and buttons | You can unlock. `input` in the terminal shows what arrives |
| 5 | `userdata` formatted (`instalar-dados.sh --apagar` **erases it**) | Settings survive a restart |
| 6 | Battery level, then charging at a low current | Temperature and voltage match a real meter or the original system |
| 7 | Real display driver | The panel switches off and on many times in a row |
| 8 | Modem firmware, Wi-Fi, Bluetooth | Connects by itself after unlocking |
| 9 | Sleep | Wakes up every time, and the current drops |
| 10 | Sound, **very quiet first** | Clean sound at the lowest level |
| 11 | SIM, signal, messages, data, calls | See below |

## 6. What in the code is still tied to the Mi 8 Lite

- `init/src/modem.rs`: Qualcomm modem, `ath10k` Wi-Fi with a WCN3990, and its firmware paths. Other radios need their own path.
- `init/src/bt.rs`: loads the WCN3990 firmware from the `bluetooth` partition.
- `init/src/cell.rs`: mobile network over QMI/QRTR, for Qualcomm modems.
- `init/src/sound.rs`: one playback path and the TFA9894 amplifier.
- `ui/`: portrait, designed 390 units wide; the height follows `screen`. Very short screens need a check, above all the main Settings page.
- `ui/src/hardware.rs`: flash and vibration paths.

Firmware belongs to its manufacturers: read it from the phone's own partitions and never commit it.

## 7. Problems already solved once

| Symptom | Cause on the Mi 8 Lite |
|---|---|
| Black screen right after the kernel starts | Resetting the touch controller also resets the panel: they are one chip |
| Blue or frozen screen after some seconds, and USB drops | The whole chip slept with the screen on. Set `awake_latency_us` from the start |
| The kernel stops when the display driver starts | The display driver was built in and started too early. It is a module, loaded in order |
| The modem restarts after two minutes with "Task starvation: diag" | Nobody was reading its diagnostic channel |
| The modem restarts when leaving 4G with "IPA Assert … init_done", taking Wi-Fi with it | The data block (IPA) had no driver: `0002-ipa2-lite.patch` |
| USB never comes back after unplugging | The service had taken `/dev/ttyGS0` as its controlling terminal and was killed on unplug. Open it with `O_NOCTTY` |
| The SIM is there but "broken" or never ready | The radio starts off, and the modem uses no card until a session is activated |
| The audio processor crashes at start | Start it only after the modem is running |

Logs: `dmesg`, `lunar modem`, `lunar cell`, `lunar wifi`, and `/data/sistema.log`, which survives restarts.

## 8. Before calling it done

- [ ] 20 restarts in a row, and one night asleep
- [ ] The screen off and on 50 times
- [ ] Charging from empty to full with the temperature watched
- [ ] Wi-Fi returns after sleep; USB returns after unplugging
- [ ] A way back to the original `boot` has been tried for real
- [ ] `README.md` says what does **not** work
