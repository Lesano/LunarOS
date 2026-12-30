//! Bateria da barra de status, nos estilos que se escolhem na Personalização.

use crate::draw::{Canvas, Weight::*};
use crate::{mix, BG, FG};

pub const STYLES: [&str; 8] = ["Horizontal", "Vertical", "Bola", "Texto", "Pílula", "Barra", "Pixel", "Nenhuma"];
pub const TEXT: u8 = 3;
/// Uma linha a toda a largura, por baixo da barra de estado
pub const BAR: u8 = 5;
pub const NONE: u8 = 7;

/// Desenha encostado a `x` pela direita e centrado em `cy`; devolve onde
/// começa, à esquerda. `k` vai de 0 a 1 quando começa a carregar; `ink` é a cor
/// da barra.
#[allow(clippy::too_many_arguments)]
pub fn draw(c: &mut Canvas, x: f32, cy: f32, level: u8, k: f32, style: u8, percent: bool, ink: u32) -> f32 {
    let calm = if ink == FG { 0x8f8c82 } else { ink };
    let (line, fill) = if level <= 15 { (0xf0876a, 0x8a3a26) } else { (calm, 0x57554e) };
    let (line, fill) = (mix(line, 0x7fc08a, k), mix(fill, 0x2f6b41, k));
    let part = level.min(100) as f32 / 100.0;
    let number = level.to_string();
    // Raio centrado em `bx`, que cresce ao ligar o carregador
    let bolt = |c: &mut Canvas, bx: f32| {
        if k > 0.1 {
            let h = 9.0 * k;
            c.bolt(bx - 0.35 * h, cy - h / 2.0, h, ink);
        }
    };
    match style {
        1 => {
            let left = x - 11.0;
            c.rect(left + 3.0, cy - 8.5, 5.0, 1.5, 0.7, line);
            c.outline(left, cy - 6.5, 11.0, 15.0, 3.2, 1.1, line);
            let h = 11.0 * part;
            c.rect(left + 2.0, cy + 6.5 - h, 7.0, h.max(0.5), 1.6, fill);
            bolt(c, left + 5.5);
            if !percent {
                return left;
            }
            c.text(&number, left - 4.0, cy, 1.0, 12.0, SemiBold, 0.0, ink);
            left - 4.0 - number.len() as f32 * 7.6
        }
        2 => {
            let left = x - 18.0;
            c.ring(left + 9.0, cy, 7.9, 2.0, 1.0, mix(fill, crate::BG, 0.45));
            c.ring(left + 9.0, cy, 7.9, 2.0, part, line);
            if !percent {
                bolt(c, left + 9.0);
                return left;
            }
            c.text(&number, left + 9.0, cy, 0.5, if level > 99 { 6.5 } else { 8.5 }, Bold, 0.0, ink);
            bolt(c, left - 6.0);
            left - 10.0 * k
        }
        TEXT => {
            c.text(&format!("{number}%"), x, cy, 1.0, 12.5, SemiBold, 0.0, if level <= 15 || k > 0.5 { line } else { ink });
            let left = x - number.len() as f32 * 8.0 - 11.5;
            bolt(c, left - 5.0);
            left - 9.0 * k
        }
        // Cheia, com o número recortado a escuro
        4 => {
            let w = if percent { 25.0 + 8.0 * k } else { 25.0 };
            let left = x - 2.5 - w;
            let full = if level <= 15 || k > 0.0 { mix(if level <= 15 { line } else { ink }, 0x7fc08a, k) } else { ink };
            let empty = mix(BG, full, 0.5);
            c.rect(x - 1.8, cy - 2.2, 1.8, 4.4, 0.9, empty);
            c.rect(left, cy - 6.8, w, 13.6, 6.0, empty);
            c.rect_clip(left, cy - 6.8, w, 13.6, 6.0, w * part, full);
            let dark = |c: &mut Canvas, bx: f32| {
                let h = 9.0 * k;
                c.bolt(bx - 0.35 * h, cy - h / 2.0, h, BG);
            };
            if percent {
                c.text(&number, left + w / 2.0 - 4.0 * k, cy, 0.5, 10.0, Bold, 0.0, BG);
            }
            if k > 0.1 {
                dark(c, if percent { left + w - 8.0 } else { left + w / 2.0 });
            }
            left
        }
        BAR => {
            // Só a linha enche; a barra fica livre para o resto
            let color = if level <= 15 || k > 0.0 { mix(if level <= 15 { line } else { ink }, 0x7fc08a, k) } else { ink };
            c.rect(0.0, cy + 17.0, 390.0, 2.0, 0.0, mix(BG, ink, 0.16));
            c.rect(0.0, cy + 17.0, 390.0 * part, 2.0, 1.0, color);
            if !percent {
                return x + 7.0;
            }
            c.text(&number, x, cy, 1.0, 12.0, SemiBold, 0.0, ink);
            x - number.len() as f32 * 7.6
        }
        // Em pé e cheia, com a percentagem à direita
        6 => {
            let wide = if percent { number.len() as f32 * 7.6 + 13.5 } else { 0.0 };
            if percent {
                c.text(&format!("{number}%"), x, cy, 1.0, 12.0, SemiBold, 0.0, ink);
            }
            let left = x - wide - 9.5;
            let full = if level <= 15 && k < 0.5 { line } else { ink };
            c.rect(left + 2.8, cy - 8.0, 3.9, 2.5, 0.8, mix(BG, full, if part >= 1.0 { 1.0 } else { 0.4 }));
            c.rect(left, cy - 6.5, 9.5, 14.0, 1.8, mix(BG, full, 0.4));
            let h = (14.0 * part).max(1.0);
            c.rect(left, cy + 7.5 - h, 9.5, h, 1.8, full);
            if k > 0.1 {
                let h = 9.0 * k;
                c.bolt(left + 4.75 - 0.35 * h, cy + 0.5 - h / 2.0, h, BG);
            }
            left
        }
        NONE => x + 7.0,
        _ => {
            // O número vai lá dentro: ao carregar alarga para caber o raio
            let w = if percent { 26.0 + 8.0 * k } else { 26.0 };
            let left = x - 2.5 - w;
            c.rect(x - 1.5, cy - 2.5, 1.5, 5.0, 0.7, line);
            c.outline(left, cy - 7.5, w, 15.0, 5.0, 1.1, line);
            let inner = w - 4.0;
            c.rect_clip(left + 2.0, cy - 5.5, inner, 11.0, 3.2, inner * part, fill);
            if percent {
                c.text(&number, left + w / 2.0 - 4.0 * k, cy, 0.5, 9.5, Bold, 0.0, ink);
                bolt(c, left + w - 8.2);
            } else {
                bolt(c, left + w / 2.0);
            }
            left
        }
    }
}
