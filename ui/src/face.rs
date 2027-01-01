//! Relógio do ecrã de bloqueio: estilos, tamanho e lugar.

use crate::draw::{Canvas, Weight::*};
use crate::settings::Settings;
use crate::{lang, theme, Clock, FG, MUTED, SURFACE};
use std::f32::consts::TAU;

pub const STYLES: [&str; 12] = [
    "Fino", "Grosso", "Duas linhas", "Ponteiros", "Lua", "Órbita", "Anéis", "Pontos", "Palavras", "Céu", "Cartões", "Ao lado",
];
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

/// Um número por extenso, no idioma escolhido.
fn words(n: usize, hour: bool) -> String {
    const LOW: [&str; 20] = [
        "zero", "um", "dois", "três", "quatro", "cinco", "seis", "sete", "oito", "nove", "dez", "onze", "doze", "treze", "catorze",
        "quinze", "dezasseis", "dezassete", "dezoito", "dezanove",
    ];
    const TENS: [&str; 6] = ["", "", "vinte", "trinta", "quarenta", "cinquenta"];
    let low = |n: usize| lang::tr(match n {
        1 if hour => "uma",
        2 if hour => "duas",
        _ => LOW[n],
    }).into_owned();
    match (n / 10, n % 10) {
        (0 | 1, _) => low(n),
        (t, 0) => lang::tr(TENS[t % 6]).into_owned(),
        (t, u) => format!("{}{}{}", lang::tr(TENS[t % 6]), if lang::english() { "-" } else { " e " }, low(u)),
    }
}

/// As duas linhas do relógio por palavras.
fn spoken(hour: usize, minute: usize) -> [String; 2] {
    let first = match hour {
        0 => lang::tr("meia-noite").into_owned(),
        12 => lang::tr("meio-dia").into_owned(),
        h => words(h, true),
    };
    let second = match minute {
        0 => lang::tr("em ponto").into_owned(),
        // "nine oh-five", como se diz em inglês
        m if lang::english() => format!("{}{}", if m < 10 { "oh-" } else { "" }, words(m, false)),
        m => format!("e {}", words(m, false)),
    };
    [first, second]
}

/// Algarismos de 5 por 7 pontos, uma linha em cada cinco bits.
const DOTS: [[u8; 7]; 10] = [
    [14, 17, 17, 17, 17, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 2, 4, 8, 31], [14, 17, 1, 6, 1, 17, 14], [2, 6, 10, 18, 31, 2, 2],
    [31, 16, 30, 1, 1, 17, 14], [6, 8, 16, 30, 17, 17, 14], [31, 1, 2, 4, 8, 8, 8], [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 2, 12],
];

/// Meia altura de cada relógio, no tamanho médio.
const HALF: [f32; 12] = [52.0, 52.0, 112.0, 92.0, 108.0, 96.0, 96.0, 52.0, 52.0, 92.0, 66.0, 104.0];

pub fn draw(c: &mut Canvas, h: f32, s: &Settings, now: &Clock) {
    let k = [0.78, 1.0, 1.2][s.size as usize % 3];
    let half = HALF[s.face as usize % 12] * k;
    let y = match s.place {
        1 => h / 2.0 - 40.0,
        2 => h - 148.0 - half,
        _ => 178.0 + half - if matches!(s.face, 0 | 1 | 7 | 8) { 52.0 * (k - 1.0) } else { 40.0 },
    };
    paint(c, s.face, k, y, now);
}

/// O mesmo relógio no ecrã inicial, que só tem lugar até à linha do evento.
pub fn home(c: &mut Canvas, style: u8, now: &Clock) {
    let half = HALF[style as usize % 12];
    // Com a data por baixo, e na lua também a fase
    let below = if style == 4 { 58.0 } else { 34.0 };
    let k = ((ROOM.1 - ROOM.0 - below) / (2.0 * half)).min(1.0);
    paint(c, style, k, (ROOM.0 + ROOM.1 - below) / 2.0, now);
}

/// Topo e fundo do lugar do relógio no início.
const ROOM: (f32, f32) = (62.0, 304.0);

/// Com o meio em `y` e `k` vezes o tamanho médio.
fn paint(c: &mut Canvas, style: u8, k: f32, y: f32, now: &Clock) {
    let ink = theme::clock();
    let half = HALF[style as usize % 12] * k;
    let (hour, minute) = now.time.split_once(':').unwrap_or(("0", "0"));
    let (hh, mm): (usize, usize) = (hour.parse().unwrap_or(0), minute.parse().unwrap_or(0));
    match style {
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
        5 => {
            // A hora anda por dentro e os minutos por fora, à volta do planeta
            for (r, turn, ball) in [(60.0, (hh as f32 + mm as f32 / 60.0) / 12.0, 9.0), (90.0, mm as f32 / 60.0, 6.0)] {
                c.ring(195.0, y, r * k, 1.4, 1.0, 0x4a4b54);
                let (sin, cos) = (TAU * turn).sin_cos();
                let (x, y, b) = (195.0 + r * k * sin, y - r * k * cos, ball * k);
                c.rect(x - b, y - b, 2.0 * b, 2.0 * b, b, ink);
            }
            c.text(&now.time, 194.0, y, 0.5, 34.0 * k, Light, -1.0, ink);
        }
        6 => {
            for (r, part, hex) in [(90.0, mm as f32 / 60.0, ink), (72.0, (hh as f32 + mm as f32 / 60.0) % 12.0 / 12.0, MUTED)] {
                c.ring(195.0, y, r * k, 9.0 * k, 1.0, 0x24252c);
                c.ring(195.0, y, r * k, 9.0 * k, part, hex);
            }
            c.text(&now.time, 194.0, y, 0.5, 42.0 * k, SemiBold, -1.0, ink);
        }
        7 => {
            // Quatro algarismos e os dois pontos: 25 colunas
            let step = 11.0 * k;
            let mut dot = |col: f32, row: f32| c.rect(195.0 + (col - 12.5) * step, y + (row - 3.5) * step, step * 0.76, step * 0.76, step * 0.38, ink);
            for (n, at) in [(hh / 10, 0), (hh % 10, 6), (mm / 10, 14), (mm % 10, 20)] {
                for (row, bits) in DOTS[n % 10].iter().enumerate() {
                    (0..5).filter(|b| bits >> (4 - b) & 1 == 1).for_each(|b| dot((at + b) as f32, row as f32));
                }
            }
            [2.0, 4.0].into_iter().for_each(|row| dot(12.0, row));
        }
        8 => {
            let [first, second] = spoken(hh, mm);
            c.raw(&first, 195.0, y - 24.0 * k, 0.5, 46.0 * k, Bold, -1.0, ink);
            c.raw(&second, 195.0, y + 26.0 * k, 0.5, 32.0 * k, Light, 0.0, ink);
        }
        9 => {
            // De dia passa o sol, das seis às seis; de noite, a lua
            let (r, base) = (130.0 * k, y + 50.0 * k);
            let part = ((hh as f32 + mm as f32 / 60.0) - 6.0).rem_euclid(24.0);
            let (day, along) = (part < 12.0, part % 12.0 / 12.0);
            let spot = |a: f32| { let (sin, cos) = (std::f32::consts::PI * a).sin_cos(); (195.0 - r * cos, base - r * sin) };
            for i in 0..=36 {
                let (a, (x, y)) = (i as f32 / 36.0, spot(i as f32 / 36.0));
                // O astro tem de caber no meio dos pontos
                if (a - along).abs() * r * 3.14 > 20.0 * k {
                    c.rect(x - 1.5, y - 1.5, 3.0, 3.0, 1.5, if a < along { ink } else { 0x5a5b64 });
                }
            }
            let (x, b) = (spot(along), 13.0 * k);
            if day {
                c.rect(x.0 - b, x.1 - b, 2.0 * b, 2.0 * b, b, 0xf0b95a | theme::FIXED);
            } else {
                moon(c, x.0, x.1, b, now.moon, 0x4b4c55 | theme::FIXED, 0xf4f1e6 | theme::FIXED);
            }
            c.text(&now.time, 194.0, y + 14.0 * k, 0.5, 68.0 * k, Light, -2.0, ink);
            c.line(195.0 - r - 14.0, base + 16.0 * k, 195.0 + r + 14.0, base + 16.0 * k, 1.4, 0x5a5b64);
        }
        10 => {
            for (t, x) in [(hour, 195.0 - 67.0 * k), (minute, 195.0 + 67.0 * k)] {
                let (w, h) = (122.0 * k, 126.0 * k);
                c.rect(x - w / 2.0, y - h / 2.0, w, h, 24.0 * k, SURFACE);
                c.rect(x - w / 2.0, y - h / 2.0, w, h / 2.0, 24.0 * k, 0x24252c);
                c.rect(x - w / 2.0, y - 26.0 * k, w, 26.0 * k, 0.0, 0x24252c);
                c.text(t, x - 1.0, y, 0.5, 84.0 * k, Bold, -2.0, ink);
                c.rect(x - w / 2.0, y - 1.0, w, 2.0, 0.0, 0x08090c);
            }
        }
        11 => {
            c.text(hour, 28.0, y - 48.0 * k, 0.0, 118.0 * k, Bold, -4.0, ink);
            c.text(minute, 28.0, y + 48.0 * k, 0.0, 118.0 * k, Light, -4.0, ink);
            c.text(&now.date, 32.0, y + half + 22.0, 0.0, 17.0, Regular, 0.0, MUTED);
            return;
        }
        _ => c.text(&now.time, 193.0, y, 0.5, 104.0 * k, Light, -4.0, ink),
    }
    let mut below = y + half + 22.0;
    c.text(&now.date, 195.0, below, 0.5, 17.0, Regular, 0.0, MUTED);
    if style == 4 {
        below += 24.0;
        c.text(phase_name(now.moon), 195.0, below, 0.5, 14.0, Regular, 0.0, MUTED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn por_extenso() {
        assert_eq!(spoken(21, 45), ["vinte e uma", "e quarenta e cinco"]);
        assert_eq!(spoken(0, 0), ["meia-noite", "em ponto"]);
        assert_eq!(spoken(2, 2), ["duas", "e dois"]);
    }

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
