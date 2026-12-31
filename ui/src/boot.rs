//! Animações do logótipo ao ligar. Todas acabam paradas em `FULL`, para o
//! resto do sistema se poder preparar por trás antes de aparecer.

use crate::draw::{Canvas, Weight::*};
use crate::{mix, theme};

pub const FULL: f32 = 1.5;
/// Nome e explicação
pub const STYLES: [(&str, &str); 9] = [
    ("Lua", "Cresce de nova até ficar cheia"),
    ("Pontos", "Quatro cores dançam e juntam-se na lua"),
    ("Clarão", "Uma luz passa pelo nome"),
    ("Letras", "O nome abre-se, letra a letra"),
    ("Terminal", "Linha a linha, como um computador"),
    ("Brisa", "O nome a verde, a acender devagar"),
    ("Bloco", "Um quadrado laranja com a lua dentro"),
    ("Linha", "Uma lua pequena e a linha a encher"),
    ("Aurora", "As luzes do norte sobem atrás do nome"),
];
/// Ainda não se sabe qual é: só o fundo
pub const BLANK: u8 = 255;

const BG: u32 = crate::BG | theme::FIXED;
const FG: u32 = crate::FG | theme::FIXED;
const NAME: &str = "LunarOS";

fn ramp(t: f32, from: f32, long: f32) -> f32 {
    let x = ((t - from) / long).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Letras do nome com o centro de cada uma, espaçadas `gap` a mais.
fn letters(c: &Canvas, size: f32, gap: f32) -> Vec<(char, f32)> {
    let width = c.measure(size);
    let all: f32 = NAME.chars().map(&width).sum::<f32>() + gap * (NAME.len() - 1) as f32;
    let mut x = 195.0 - all / 2.0;
    NAME.chars()
        .map(|l| {
            let w = width(l);
            let mid = x + w / 2.0;
            x += w + gap;
            (l, mid)
        })
        .collect()
}

/// Desenha o instante `t` numa faixa de 390 × 260.
pub fn draw(c: &mut Canvas, style: u8, t: f32) {
    let top = 0.0;
    let name = |c: &mut Canvas, k: f32| c.raw(NAME, 195.0, top + 200.0, 0.5, 22.0, SemiBold, 0.0, mix(BG, FG, k));
    let dark = 0x17181e | theme::FIXED;
    match style {
        BLANK => {}
        1 => {
            // Rodam, abrem e fecham-se no centro, onde nasce a lua
            let near = 1.0 - ramp(t, 0.75, 0.3);
            let r = (12.0 + 30.0 * ramp(t, 0.0, 0.35)) * near;
            let turn = 5.2 * ramp(t, 0.0, 1.05);
            for (i, color) in [0x7fa6d6, 0xe07a5f, 0xe3c078, 0x8fbf8a].into_iter().enumerate() {
                let a = turn + i as f32 * std::f32::consts::FRAC_PI_2;
                let bob = 1.0 + 0.25 * (t * 11.0 + i as f32 * 1.6).sin() * near;
                let size = 11.0 * bob * ramp(t, 0.06 * i as f32, 0.2) * (0.4 + 0.6 * near);
                if near > 0.0 && size > 0.3 {
                    c.rect(195.0 + r * a.cos() - size, top + 80.0 + r * a.sin() - size, 2.0 * size, 2.0 * size, size, color | theme::FIXED);
                }
            }
            let x = ((t - 0.98) / 0.45).clamp(0.0, 1.0);
            // Passa um pouco do tamanho e volta
            let grown = 1.0 + 2.4 * (x - 1.0).powi(3) + 1.4 * (x - 1.0).powi(2);
            if x > 0.0 && grown > 0.02 {
                c.moon(195.0, top + 80.0, 60.0 * grown, 1.0, dark, FG);
            }
            name(c, ramp(t, 1.1, 0.4));
        }
        2 => {
            let band = 80.0 + 330.0 * ramp(t, 0.1, 1.15);
            for (l, x) in letters(c, 46.0, 1.0) {
                let light = (1.0 - ((x - band) / 46.0).abs()).max(0.0);
                let after = ramp(band, x, 60.0);
                let ink = (0.16 + 0.84 * light.max(after)) * ramp(t, 0.0, 0.25);
                c.raw(&l.to_string(), x, top + 112.0, 0.5, 46.0, Regular, 0.0, mix(BG, FG, ink));
            }
            let w = 60.0 * ramp(t, 1.0, 0.45);
            if w > 2.0 {
                c.rect(195.0 - w / 2.0, top + 154.0, w, 3.0, 1.5, mix(BG, FG, 0.55));
            }
        }
        3 => {
            let open = ramp(t, 0.15, 1.2);
            // Uma linha de luz nasce ao meio e estica-se com o nome
            let w = 250.0 * open;
            if w > 2.0 {
                c.rect(195.0 - w / 2.0, top + 146.0, w, 2.0, 1.0, mix(0x7fa6d6 | theme::FIXED, BG, 0.25 + 0.55 * ramp(t, 0.9, 0.5)));
            }
            for (i, (l, x)) in letters(c, 40.0, 1.0 + 11.0 * open).into_iter().enumerate() {
                let far = (i as f32 - 3.0).abs();
                let k = ramp(t, 0.1 + 0.13 * far, 0.45);
                c.raw(&l.to_string(), x, top + 112.0 + 16.0 * (1.0 - k), 0.5, 40.0, Regular, 0.0, mix(BG, FG, k));
            }
        }
        4 => {
            const LINES: [&str; 5] = ["linux", "screen", "touch", "storage", "moon"];
            let green = 0x8fd694 | theme::FIXED;
            let size = 17.0;
            let cmd = "> lunar boot";
            // Escreve o comando e depois as linhas aparecem de repente
            let typed = (((t - 0.1) / 0.4).clamp(0.0, 1.0) * cmd.len() as f32) as usize;
            c.raw(&cmd[..typed], 84.0, top + 40.0, 0.0, size, Regular, 0.0, FG);
            let shown = (((t - 0.62) / 0.15).ceil().max(0.0) as usize).min(LINES.len());
            for (i, l) in LINES[..shown].iter().enumerate() {
                let y = top + 72.0 + i as f32 * 27.0;
                c.raw("[ ok ]", 84.0, y, 0.0, size, Regular, 0.0, green);
                c.raw(l, 140.0, y, 0.0, size, Regular, 0.0, mix(BG, FG, 0.75));
            }
            let (x, y) = match shown {
                0 => (87.0 + cmd[..typed].chars().map(c.measure(size)).sum::<f32>(), top + 40.0),
                n => (84.0, top + 72.0 + n as f32 * 27.0),
            };
            c.rect(x, y - 9.0, 9.0, 18.0, 1.0, FG);
        }
        5 => {
            let k = ramp(t, 0.1, 0.9);
            let green = 0x9bc83c | theme::FIXED;
            // Um brilho largo que fica fraco atrás das letras
            for i in 0..7 {
                let w = 270.0 - i as f32 * 30.0;
                let tall = 96.0 - i as f32 * 10.0;
                c.rect(195.0 - w / 2.0, top + 100.0 - tall / 2.0, w, tall, tall / 2.0, mix(BG, green, 0.02 * (i + 1) as f32 * k));
            }
            for (i, (l, x)) in letters(c, 54.0, 0.0).into_iter().enumerate() {
                let k = ramp(t, 0.1 + 0.08 * i as f32, 0.6);
                c.raw(&l.to_string(), x, top + 100.0, 0.5, 54.0, SemiBold, 0.0, mix(BG, green, k));
            }
            c.text("baixinho, como a lua", 195.0, top + 172.0, 0.5, 16.0, Light, 0.0, mix(BG, FG, 0.8 * ramp(t, 0.9, 0.5)));
        }
        6 => {
            let x = (t / 0.5).clamp(0.0, 1.0);
            // Salta um pouco para fora e assenta
            let grown = 1.0 + 2.4 * (x - 1.0).powi(3) + 1.4 * (x - 1.0).powi(2);
            let half = 52.0 * grown;
            let orange = 0xf07a2c | theme::FIXED;
            if half > 1.0 {
                c.rect(195.0 - half, top + 72.0 - half, 2.0 * half, 2.0 * half, 0.56 * half, orange);
                let lit = 1.0 - 0.68 * ramp(t, 0.35, 0.7);
                c.moon(195.0, top + 72.0, 0.56 * half, lit, mix(orange, BG, 0.14), 0xffffff | theme::FIXED);
            }
            name(c, ramp(t, 0.6, 0.4));
            for i in 0..3 {
                // Uma onda passa pelos três pontos; no fim ficam iguais
                let wave = (0.5 + 0.5 * (t * 9.0 - i as f32 * 1.1).sin()) * (1.0 - ramp(t, 1.2, 0.3));
                c.rect(178.0 + i as f32 * 14.0, top + 236.0, 6.0, 6.0, 3.0, mix(BG, FG, ramp(t, 0.6, 0.3) * (0.3 + 0.7 * wave)));
            }
        }
        7 => {
            let k = ramp(t, 0.0, 0.35);
            c.moon(195.0, top + 84.0, 46.0, 0.34, BG, mix(BG, FG, k));
            c.rect(115.0, top + 196.0, 160.0, 5.0, 2.5, mix(BG, FG, 0.2 * k));
            // Anda aos saltos, como se esperasse por alguma coisa
            let part = 0.35 * ramp(t, 0.25, 0.3) + 0.25 * ramp(t, 0.65, 0.25) + 0.4 * ramp(t, 1.05, 0.45);
            if part > 0.03 {
                c.rect(115.0, top + 196.0, 160.0 * part, 5.0, 2.5, mix(BG, FG, k));
            }
        }
        8 => {
            let light = crate::aurora::Aurora::rising(t.min(FULL), ramp(t, 0.0, 1.1), 190.0);
            let (row, s) = (c.pm.width() as usize * 4, c.s);
            // No ecrã a ordem é azul, verde, vermelho
            let back = [0, 8, 16].map(|b| ((BG >> b) & 0xff) as f32);
            // A luz é suave: chega calcular uma linha em cada seis
            for (n, block) in c.pm.data_mut().chunks_mut(row * 6).enumerate().take((43.0 * s) as usize) {
                let (line, rest) = block.split_at_mut(row);
                light.row(n * 6, line, s);
                // As pontas da faixa desfazem-se no fundo
                let y = n as f32 * 6.0 / s;
                let k = (y / 80.0).min((260.0 - y) / 40.0).clamp(0.0, 1.0);
                if k < 1.0 {
                    let k = (k * k * (3.0 - 2.0 * k) * 256.0) as u32;
                    let add = back.map(|b| b as u32 * (256 - k));
                    for p in line.chunks_exact_mut(4) {
                        (0..3).for_each(|i| p[i] = ((p[i] as u32 * k + add[i]) >> 8) as u8);
                    }
                }
                rest.chunks_exact_mut(row).for_each(|r| r.copy_from_slice(line));
            }
            if t > 0.4 {
                let k = ramp(t, 0.4, 0.7);
                for (l, x) in letters(c, 40.0, 3.0) {
                    c.raw(&l.to_string(), x, 140.0 + 10.0 * (1.0 - k), 0.5, 40.0, SemiBold, 0.0, mix(0x5fae8c | theme::FIXED, 0xffffff | theme::FIXED, k));
                }
            }
        }
        _ => {
            c.moon(195.0, top + 80.0, 60.0, 0.08 + 0.92 * ramp(t, 0.0, FULL), dark, FG);
            name(c, ramp(t, 0.5, 0.7));
        }
    }
}
