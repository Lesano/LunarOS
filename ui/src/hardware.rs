//! Página "Hardware": o que cada peça está a fazer, e o que ainda não funciona.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::{short, theme, BG, FG, MUTED, SURFACE};
use std::fs;
use std::os::fd::AsRawFd;

/// O que se pode experimentar com um toque.
pub const SPEAKER: u8 = 0;
pub const BUZZ: u8 = 1;
pub const LAMP: u8 = 2;

fn read(path: &str) -> Option<String> {
    Some(fs::read_to_string(path).ok()?.trim().to_string())
}

/// Procura um dispositivo de entrada pelo nome.
fn input(part: &str) -> Option<String> {
    fs::read_dir("/sys/class/input").ok()?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).find(|n| {
        n.starts_with("event") && read(&format!("/sys/class/input/{n}/device/name")).is_some_and(|t| t.contains(part))
    })
}

/// Interruptores ligados num dispositivo (EVIOCGSW), um por bit.
fn switches(part: &str) -> Option<u64> {
    let f = fs::File::open(format!("/dev/input/{}", input(part)?)).ok()?;
    let mut bits = 0u64;
    (unsafe { libc::ioctl(f.as_raw_fd(), 0x8008_451bu32 as _, &mut bits) } >= 0).then_some(bits)
}

fn running(name: &str) -> bool {
    fs::read_dir("/sys/class/remoteproc").into_iter().flatten().flatten().any(|e| {
        let of = |f: &str| fs::read_to_string(e.path().join(f)).unwrap_or_default();
        of("name").contains(name) && of("state").trim() == "running"
    })
}

struct Row {
    name: &'static str,
    /// O que está a fazer; `None` se a peça não responde
    state: Option<String>,
    test: Option<u8>,
}

fn rows(lamp: bool) -> Vec<Row> {
    let row = |name, state: Option<String>| Row { name, state, test: None };
    let test = |name, state: Option<String>, t| Row { name, state, test: Some(t) };
    let text = |s: &str| Some(s.to_string());
    let there = |path: &str, s: &str| fs::exists(path).unwrap_or(false).then(|| s.to_string());
    let battery = "/sys/class/power_supply/qcom-battery";
    let heat = read(&format!("{battery}/temp")).and_then(|t| t.parse::<f32>().ok());
    vec![
        test("Altifalante", there("/dev/snd", "Toca para ouvir"), SPEAKER),
        test("Vibração", input("haptics").and(text("Toca para sentir")), BUZZ),
        test("Lanterna", there("/sys/class/leds/white:flash-0", if lamp { "Acesa" } else { "Toca para acender" }), LAMP),
        row("Ecrã", there("/dev/dri/card0", "1080 × 2280")),
        row("Toque", input("-ts").and(text("Novatek NT36672A"))),
        row("Wi-Fi", there("/sys/class/net/wlan0", "WCN3990 · 2,4 e 5 GHz")),
        row("Bluetooth", there("/sys/class/bluetooth", "WCN3990")),
        row("Bateria", heat.map(|t| format!("{:.1} °C", t / 10.0).replace('.', ","))),
        row("Sensor magnético", switches("Hall").map(|b| if b != 0 { "Íman por perto" } else { "Sem íman" }.into())),
        row("Tomada de auscultadores", switches("Headset").map(|b| if b != 0 { "Algo ligado, ainda sem som" } else { "Vazia" }.into())),
    ]
}

const SOON: [&str; 6] = ["Impressão digital", "Câmaras", "Microfone", "Rede móvel", "GPS", "Rotação e proximidade"];

pub fn draw(v: &mut View, lamp: bool) {
    v.back("Hardware");
    const ROW: f32 = 40.0;
    let rows = rows(lamp);
    let mut y = 116.0;
    v.c.rect(16.0, y, 358.0, rows.len() as f32 * ROW + 8.0, 22.0, SURFACE);
    for (i, r) in rows.iter().enumerate() {
        let mid = y + 4.0 + ROW * (i as f32 + 0.5);
        v.c.rect(34.0, mid - 4.0, 8.0, 8.0, 4.0, if r.state.is_some() { 0x7fc08a } else { 0x5c5b57 });
        v.c.text(r.name, 54.0, mid, 0.0, 14.0, SemiBold, 0.0, FG);
        let state = r.state.as_deref().unwrap_or("Não responde");
        match r.test.filter(|_| r.state.is_some()) {
            Some(t) => {
                let on = t == LAMP && lamp;
                v.c.rect(222.0, mid - 15.0, 138.0, 30.0, 12.0, if on { theme::accent() } else { 0x24252c });
                v.c.text(state, 291.0, mid, 0.5, 12.5, SemiBold, 0.0, if on { BG } else { FG });
                v.zone([16.0, mid - ROW / 2.0, 358.0, ROW], Act::Try(t));
            }
            None => v.c.text(&short(state, 27), 356.0, mid, 1.0, 13.0, Regular, 0.0, MUTED),
        }
    }
    y += rows.len() as f32 * ROW + 30.0;
    v.c.text("Ainda não funcionam", 34.0, y, 0.0, 14.0, SemiBold, 0.0, MUTED);
    y += 18.0;
    for (i, name) in SOON.iter().enumerate() {
        let (x, y) = (16.0 + (i % 2) as f32 * 183.0, y + (i / 2) as f32 * 48.0);
        v.c.rect(x, y, 175.0, 40.0, 16.0, SURFACE);
        // O modem já arranca; falta o resto
        let half = *name == "Rede móvel" && running("remoteproc");
        v.c.text(if half { "Rede móvel (a arrancar)" } else { name }, x + 87.5, y + 20.0, 0.5, 12.5, Regular, 0.0, MUTED);
    }
}
