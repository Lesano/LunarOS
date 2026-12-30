//! Relógio do ecrã de bloqueio: estilos, tamanho e lugar.

use crate::draw::{Canvas, Weight::*};
use crate::settings::Settings;
use crate::{theme, Clock, FG, MUTED};
use std::f32::consts::TAU;

pub const STYLES: [&str; 5] = ["Fino", "Grosso", "Duas linhas", "Ponteiros", "Lua"];
pub const SIZES: [&str; 3] = ["Pequeno", "Médio", "Grande"];
pub const PLACES: [&str; 3] = ["Em cima", "Ao meio", "Em baixo"];

/// Ponto do ciclo da lua: 0 nova, 0.5 cheia.
pub fn phase(unix: i64) -> f32 {
    // Lua nova de 6 de janeiro de 2000 e duração média do ciclo
    ((unix - 947_182_440) as f64 / 86_400.0 / 29.530_588_853).rem_euclid(1.0) as f32
}

pub fn phase_name(p: f32) -> &'static str {
    const NAMES: [&str; 8] = [
        "Lua nova", "Lua crescente", "Quarto crescente", "Quase cheia", "Lua cheia", "Lua minguante", "Quarto minguante", "Quase nova",
    ];
    NAMES[(p * 8.0 + 0.5) as usize % 8]
}

/// Lua com a fase dada, vista do hemisfério norte.
pub fn moon(c: &mut Canvas, x: f32, y: f32, r: f32, p: f32, dark: u32, light: u32) {
    let lit = (1.0 - (TAU * p).cos()) / 2.0;
    if p < 0.5 {
        c.moon(x, y, r, lit, dark, light);
    } else {
        // A minguar, a sombra entra pela direita
        c.moon(x, y, r, 1.0 - lit, light, dark);
    }
}

pub fn draw(c: &mut Canvas, h: f32, s: &Settings, now: &Clock) {
    let k = [0.78, 1.0, 1.2][s.size as usize % 3];
    let ink = theme::clock();
    // Meia altura do relógio e espaço até à data
    let half = [52.0, 52.0, 112.0, 92.0, 108.0][s.face as usize % 5] * k;
    let y = match s.place {
        1 => h / 2.0 - 40.0,
        2 => h - 148.0 - half,
        _ => 178.0 + half - if s.face < 2 { 52.0 * (k - 1.0) } else { 40.0 },
    };
    let (hour, minute) = now.time.split_once(':').unwrap_or(("0", "0"));
    match s.face {
        1 => c.text(&now.time, 193.0, y, 0.5, 104.0 * k, Bold, -4.0, ink),
        2 => {
            c.text(hour, 193.0, y - 54.0 * k, 0.5, 136.0 * k, Bold, -4.0, ink);
            c.text(minute, 193.0, y + 54.0 * k, 0.5, 136.0 * k, Light, -4.0, ink);
        }
        3 => {
            let r = 88.0 * k;
            for i in 0..12 {
                let (sin, cos) = (TAU * i as f32 / 12.0).sin_cos();
                let inner = if i % 3 == 0 { r - 13.0 * k } else { r - 6.0 * k };
                c.line(195.0 + inner * sin, y - inner * cos, 195.0 + r * sin, y - r * cos, if i % 3 == 0 { 3.0 } else { 1.8 }, if i % 3 == 0 { FG } else { MUTED });
            }
            let m: f32 = minute.parse().unwrap_or(0.0);
            let hours: f32 = hour.parse().unwrap_or(0.0) + m / 60.0;
            for (turn, len, width) in [(hours / 12.0, 48.0, 6.0), (m / 60.0, 70.0, 3.5)] {
                let (sin, cos) = (TAU * turn).sin_cos();
                c.line(195.0, y, 195.0 + len * k * sin, y - len * k * cos, width * k, ink);
            }
            c.rect(195.0 - 5.0 * k, y - 5.0 * k, 10.0 * k, 10.0 * k, 5.0 * k, ink);
        }
        4 => {
            // A parte iluminada é sempre a mais clara
            let (dark, lit) = if theme::light() { (0x4b4c55 | theme::FIXED, 0xffffff) } else { (0x24252c, ink) };
            moon(c, 195.0, y - 44.0 * k, 60.0 * k, now.moon, dark, lit);
            c.text(&now.time, 194.0, y + 72.0 * k, 0.5, 64.0 * k, Light, -2.0, ink);
        }
        _ => c.text(&now.time, 193.0, y, 0.5, 104.0 * k, Light, -4.0, ink),
    }
    let mut below = y + half + 22.0;
    c.text(&now.date, 195.0, below, 0.5, 17.0, Regular, 0.0, MUTED);
    if s.face == 4 {
        below += 24.0;
        c.text(phase_name(now.moon), 195.0, below, 0.5, 14.0, Regular, 0.0, MUTED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fases_conhecidas() {
        // Lua cheia de 24 de dezembro de 2026, às 01:28 UTC
        assert!((phase(1_798_075_680) - 0.5).abs() < 0.03);
        assert_eq!(phase_name(phase(1_798_075_680)), "Lua cheia");
        // Quarto minguante de 30 de dezembro de 2026
        assert_eq!(phase_name(phase(1_798_075_680 + 86_400 * 13 / 2)), "Quarto minguante");
        assert_eq!(phase_name(0.99), "Lua nova");
    }
}
