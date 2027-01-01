# Xiaomi Mi 8 Lite: what is known

[Português](../pt/platina.md) · [Português do Brasil](../pt-br/platina.md)

State on 1 January 2027. "Confirmed" means seen on the real phone.

## Parts

| Part | State | Notes |
|---|---|---|
| Display | Confirmed | Tianma NT36672A, 1080×2280. Display driver `msm` as a module. Other units have a BOE panel and Synaptics touch: not supported |
| Touch | Confirmed | Novatek, in the same chip as the panel: resetting one turns off the other |
| Battery and charging | Confirmed | Limited to 1 A. Stops outside 5–45 °C and above 4.43 V. No fast charging |
| Wi-Fi | Confirmed | WCN3990, 2.4 and 5 GHz. Runs inside the modem: if the modem restarts, Wi-Fi drops |
| Bluetooth | Partly | A keyboard was tested. Restarting it from the Hardware page was not |
| Speaker | Confirmed, kept quiet | TFA9894 without speaker protection or boost: software limit of −24 dBFS |
| Vibration, flashlight | Confirmed | |
| USB | Confirmed | Terminal and files (MTP), only while unlocked |
| Deep sleep | Confirmed before the mobile data driver | About 34 mA. **To be measured again** with the IPA driver on |
| SIM, PIN, signal, 2G and 4G | Confirmed, in testing | Registers on 2G first and on 4G after 30–45 s |
| Messages, data, calls | Not done | The `rmnet_ipa0` interface already exists |
| Graphics chip | Experiment | See below |
| Cameras, microphone, USB-C headphones, sensors, GPS | Not done | |
| Fingerprint reader | Not done | Left for last: its lines are shared with the secure world. Do not touch its bus carelessly |

## Processor speed

It runs near 600 MHz, the speed the bootloader leaves it at. Going faster needs a driver that also commands voltages. Nothing was changed: it is a risk to be taken knowingly, with the values Qualcomm wrote in each chip and one small step at a time. It is the main brake on a browser.

## Graphics chip

An Adreno 512 worked in a test image, up to 266 MHz and without voltage changes: set `&adreno_gpu` and `&gpucc` to `"okay"`, remove the faster speeds from `gpu_sdm660_opp_table`, and load `a530_pm4.fw`, `a530_pfp.fw` and `a512_zap.*` from the phone's own `vendor` partition into `/lib/firmware/qcom`. There is no driver for its power supply yet.

## Browser

WebKitGTK from Alpine opened pages on the phone. A simple page ran at 61 frames per second with the graphics chip and 44 without. Wikipedia stayed near 10 either way, with the graphics chip almost idle, so the processor is the likely limit. One heavy news site did not finish in 25 seconds.

## Modem

- It asks for its files and storage over QRTR. `init/src/modem.rs` serves them: partitions are read-only, and what the modem writes stays in RAM.
- Three diagnostic channels must be read, or the modem restarts itself.
- The data block (IPA 2.6L) needs a driver, or the modem restarts when it leaves 4G. `0002-ipa2-lite.patch` solved it here: turning the network off while on 4G no longer restarts it.
- The radio starts off. After a card is found, a session has to be activated (UIM message `0x38`) before the PIN can be given.
- **The PIN is tried once for each time the person types it.** After the radio is turned off the card locks again, so the service keeps the accepted PIN in memory only, for the same card, and uses it again only with all three tries left.

## Useful projects

- [sdm660-mainline](https://github.com/sdm660-mainline/linux): the kernel used here.
- [pmos_platina](https://github.com/Lesano/pmos_platina): postmarketOS for this phone, with patches for the panel, graphics, rear camera, microphone and sensors.
- [cheip-os](https://github.com/cheipstudio-cmyk/cheip-os), folder `devices/xiaomi-wayne/kernel`: patches for the Mi 6X, with the same processor: mobile data, processor speed, cameras, sensors and fast charging. Several say they were not tried on a phone.

## Next, in order

1. Measure sleep with the mobile data driver, then flash.
2. Messages (QMI service WMS), mobile data, calls.
3. Decide on processor speed; only then the browser.
4. Updates without a computer; microphone, headphones, cameras; fingerprint last.
5. The whole repository in English, with both Portuguese versions.
