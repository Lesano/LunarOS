//! Janela da app: cresce do ícone ou do cartão até encher o ecrã, e encolhe
//! para eles de volta.

use crate::spring::{dt, Glide};
use crate::spare;
use tiny_skia::Pixmap;

const RADIUS: f32 = 26.0;
/// Abre e fecha em perto de um quarto de segundo
const PACE: f32 = 25.0;

/// Sítio da janela no ecrã: x, y, largura, altura visível e opacidade.
pub type Rect = [f32; 5];

pub struct Window {
    /// 0 fechada, 1 aberta
    pub pos: f32,
    pub open: bool,
    rect: Rect,
    full: Rect,
    /// A caminho de outro sítio: `pos` e opacidade de onde partiu, e opacidade
    /// a que vai chegar
    pub anim: Option<(f32, f32, f32)>,
    /// Um para cada lado: largada pelo dedo, a janela segue com o embalo
    sides: [Glide; 4],
    /// Quanto do caminho está feito
    done: Glide,
}

impl Window {
    pub fn new(h: f32) -> Self {
        let full = [0.0, 0.0, 390.0, h, 1.0];
        Self { pos: 0.0, open: false, rect: full, full, anim: None, sides: std::array::from_fn(|_| Glide::new(PACE, 0.25)), done: Glide::new(PACE, 0.002) }
    }

    fn travel(&mut self, to: Rect) {
        for (i, g) in self.sides.iter_mut().enumerate() {
            g.x = self.rect[i];
            g.go(to[i]);
        }
        self.done.set(0.0);
        self.done.go(1.0);
        self.anim = Some((self.pos, self.rect[4], to[4]));
    }

    pub fn open(&mut self, from: Rect) {
        self.open = true;
        if self.pos <= 0.0 {
            self.rect = from;
            self.sides.iter_mut().for_each(|g| g.set(0.0));
        }
        if self.rect != self.full {
            self.pos = self.pos.max(0.01);
            self.travel(self.full);
        }
    }

    /// Aberta de imediato, sem crescer de lado nenhum.
    pub fn show(&mut self) {
        (self.open, self.pos, self.rect, self.anim) = (true, 1.0, self.full, None);
        self.sides.iter_mut().for_each(|g| g.set(0.0));
    }

    pub fn close(&mut self, to: Rect) {
        self.open = false;
        if self.pos > 0.0 {
            self.travel(to);
        }
    }

    /// Gesto de início: a janela encolhe com o dedo a caminho de `card`.
    pub fn drag(&mut self, dx: f32, dy: f32, card: Rect) {
        let t = (-dy / 330.0).clamp(0.0, 1.3);
        self.anim = None;
        self.pos = 1.0;
        for i in 0..4 {
            self.rect[i] = self.full[i] + (card[i] - self.full[i]) * t;
        }
        self.rect[0] += dx * 0.6 * t.min(1.0);
        self.rect[4] = 1.0;
        for (g, x) in self.sides.iter_mut().zip(self.rect) {
            g.hold(x);
        }
    }

    /// Gesto de voltar: a janela encolhe um pouco, para o lado do dedo.
    pub fn lean(&mut self, t: f32, left: bool) {
        // Depressa ao princípio e cada vez com mais força
        let t = 1.0 - (1.0 - t) * (1.0 - t);
        let (w, h) = (self.full[2] * (1.0 - 0.12 * t), self.full[3] * (1.0 - 0.12 * t));
        let side = if left { 14.0 } else { -14.0 } * t;
        self.rect = [(self.full[2] - w) / 2.0 + side, (self.full[3] - h) / 2.0, w, h, 1.0];
        (self.anim, self.pos) = (None, 1.0);
        for (g, x) in self.sides.iter_mut().zip(self.rect) {
            g.hold(x);
        }
    }

    pub fn tick(&mut self) -> bool {
        let Some((from, alpha, to)) = self.anim else { return false };
        let dt = dt();
        self.done.tick(dt);
        for (g, x) in self.sides.iter_mut().zip(&mut self.rect) {
            g.tick(dt);
            *x = g.x;
        }
        let end = self.open as u8 as f32;
        if !self.done.moving && self.sides.iter().all(|g| !g.moving) {
            (self.anim, self.pos, self.rect[4]) = (None, end, to);
            return true;
        }
        let k = self.done.x;
        // Aparece logo no começo e só se desfaz perto do fim
        let fade = if self.open { (k * 4.0).min(1.0) } else { ((k - 0.45) / 0.55).max(0.0) };
        self.rect[4] = alpha + (to - alpha) * fade;
        self.pos = (from + (end - from) * k).max(0.01);
        true
    }

    /// Tapa a linha toda?
    pub fn covers(&self) -> bool {
        self.pos > 0.0 && self.rect == self.full
    }

    /// Pinta a linha `y` do ecrã, com a app à escala da janela.
    pub fn paint(&self, y: usize, dst: &mut [u8], layer: &Pixmap, s: f32) {
        let [x, top, w, h, alpha] = self.rect;
        let (x, top, w, h) = (x * s, top * s, w * s, h * s);
        let fy = y as f32 + 0.5 - top;
        if self.pos <= 0.0 || fy < 0.0 || fy >= h || w < 2.0 {
            return;
        }
        let cols = layer.width() as usize;
        let k = cols as f32 / w;
        // Entre duas linhas e, mais abaixo, entre duas colunas: escolher só o
        // ponto mais próximo fazia as letras tremer
        let v = (fy * k - 0.5).max(0.0);
        let last = layer.height() as usize - 1;
        let sy = (v as usize).min(last);
        let line = |r: usize| &layer.data()[r * cols * 4..(r + 1) * cols * 4];
        let mut both = spare(cols * 4);
        both.copy_from_slice(line(sy));
        crate::blend(&mut both, line((sy + 1).min(last)), (v.fract() * 256.0) as u16);
        let src = &both[..];
        // Cantos redondos assim que a janela deixa de encher o ecrã
        let r = (RADIUS * s * ((390.0 * s - w) / (30.0 * s)).clamp(0.0, 1.0)).min(h / 2.0);
        let d = (r - fy).max(r - (h - fy)).max(0.0);
        let inset = r - (r * r - d * d).max(0.0).sqrt();
        let (x0, x1) = (x + inset, x + w - inset);
        let mut put = |px: isize, a: f32| {
            if px < 0 || px as usize >= cols {
                return;
            }
            let sx = (((px as f32 + 0.5 - x) * k).max(0.0) as usize).min(cols - 1) * 4;
            let d = &mut dst[px as usize * 4..][..4];
            let a = (a * 256.0) as u32;
            if a >= 256 {
                d.copy_from_slice(&src[sx..sx + 4]);
            } else {
                for c in 0..3 {
                    d[c] = ((src[sx + c] as u32 * a + d[c] as u32 * (256 - a)) >> 8) as u8;
                }
            }
        };
        let (a, b) = (x0.ceil(), x1.floor());
        if a > b {
            return;
        }
        put(a as isize - 1, (a - x0) * alpha);
        put(b as isize, (x1 - b) * alpha);
        // Miolo em vírgula fixa, sem contas por pixel
        let (a, b) = (a.max(0.0) as usize, (b.max(0.0) as usize).min(cols));
        if a >= b {
            return;
        }
        let mut at = (((a as f32 + 0.5 - x) * k - 0.5).max(0.0) * 65536.0) as u64;
        let step = (k * 65536.0) as u64;
        let last = cols - 1;
        let alpha = (alpha * 256.0) as u32;
        let px = |i: usize| u32::from_le_bytes(src[i * 4..i * 4 + 4].try_into().unwrap());
        // Dois canais de cada vez na mesma conta
        const M: u32 = 0x00ff_00ff;
        let mix = |p: u32, q: u32, f: u32| {
            let g = 256 - f;
            (((p & M) * g + (q & M) * f) >> 8 & M) | (((p >> 8 & M) * g + (q >> 8 & M) * f) & !M)
        };
        for d in dst[a * 4..b * 4].chunks_exact_mut(4) {
            let sx = ((at >> 16) as usize).min(last);
            let mut p = mix(px(sx), px((sx + 1).min(last)), (at >> 8) as u32 & 255);
            at += step;
            if alpha < 256 {
                p = mix(u32::from_le_bytes((&*d).try_into().unwrap()), p, alpha);
            }
            d.copy_from_slice(&p.to_le_bytes());
        }
    }
}
