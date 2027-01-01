//! Telemóvel desligado e ligado ao cabo: só o ecrã da carga, com a lua a encher.
//! Carregar no botão liga o sistema; tirar o cabo volta a desligar.

use crate::draw::{Canvas, Weight::*};
use crate::{display::Display, hw, input, theme, Ui, BG, CAPTURE, FG, MUTED};
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// Existe enquanto só se carrega; o init espera por ela para ligar o resto.
const FLAG: &str = "/run/so-carga";
/// Tempo aceso depois de cada toque no botão
const LIT: Duration = Duration::from_secs(12);
/// Sem cabo durante este tempo, desliga
const GONE: Duration = Duration::from_secs(4);

pub fn wanted() -> bool {
    std::fs::exists(FLAG).unwrap_or(false)
}

fn draw(ui: &Ui, pulse: f32) -> Pixmap {
    let mut c = Canvas::new(ui.w, ui.hpx, ui.s, &ui.fonts);
    // Sempre escuro, também no modo claro
    let fixed = |c: u32| c | theme::FIXED;
    c.fill(fixed(BG));
    let mid = ui.h / 2.0 - 60.0;
    let (level, _) = ui.battery.unwrap_or((0, true));
    c.moon(195.0, mid, 74.0, level as f32 / 100.0, fixed(0x17181e), fixed(FG));
    c.ring(195.0, mid, 90.0, 2.0, 1.0, crate::mix(fixed(BG), fixed(0x7fc08a), 0.25 + 0.5 * pulse));
    c.text(&format!("{level}%"), 195.0, mid + 146.0, 0.5, 44.0, Light, 0.0, fixed(FG));
    let (state, left) = hw::state(Some((level, true)));
    let line = left.map_or(state.to_string(), |l| format!("{state} · {l}"));
    c.text(&line, 195.0, mid + 188.0, 0.5, 15.0, Regular, 0.0, fixed(MUTED));
    c.text("Carrega no botão para ligar", 195.0, ui.h - 60.0, 0.5, 14.0, Regular, 0.0, fixed(MUTED));
    c.pm
}

pub fn run(ui: &mut Ui, screen: &mut Display, input: &mut input::Input) {
    let born = Instant::now();
    let mut lit = Some(Instant::now());
    let mut plugged = Instant::now();
    // O botão com que se acorda não pode contar também para ligar
    let mut armed = false;
    ui.light.set(Some(0.35));
    println!("[ui] só a carregar");
    // Sem o chip de energia (emulador) não há como saber do cabo
    let known = hw::plugged().is_some();
    loop {
        ui.battery = ui.meter.read();
        if !known || ui.battery.is_none_or(|b| b.1) {
            plugged = Instant::now();
        } else if plugged.elapsed() > GONE {
            ui.halt(crate::Exit::Off);
            plugged = Instant::now();
        }
        if lit.is_some_and(|t| t.elapsed() > LIT) {
            lit = None;
            ui.light.set(None);
        }
        screen.power(lit.is_some());
        if lit.is_some() {
            let pulse = 0.5 + 0.5 * (born.elapsed().as_secs_f32() * 2.0).sin();
            let pm = draw(ui, pulse);
            let row = ui.w * 4;
            let paint = |y: usize, dst: &mut [u8]| dst.copy_from_slice(&pm.data()[y * row..(y + 1) * row]);
            if let Err(e) = screen.present(paint) {
                eprintln!("[ui] carga: {e}");
            }
            if CAPTURE.swap(false, Relaxed) {
                let _ = crate::save_shot(ui.w, ui.hpx, paint);
            }
        }
        let wait = if lit.is_some() { 60 } else { 1000 };
        let mut fds = input.fds();
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, wait) };
        let mut start = false;
        for e in input.read() {
            match e {
                input::Event::Power(true, _) => {
                    armed = lit.is_some();
                    if !armed {
                        lit = Some(Instant::now());
                        ui.light.set(Some(0.35));
                    }
                }
                input::Event::Power(false, _) => start |= std::mem::take(&mut armed),
                _ => {}
            }
        }
        if start {
            let _ = std::fs::remove_file(FLAG);
            return;
        }
        if born.elapsed().as_secs() % 3 == 0 {
            input.scan();
        }
    }
}
