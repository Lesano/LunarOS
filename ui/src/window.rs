//! Janela da app: cresce do ícone ou do cartão até encher o ecrã, e encolhe
//! para eles de volta.

use crate::ease;
use std::time::Instant;
use tiny_skia::Pixmap;

const ANIM: f32 = 0.38;
const RADIUS: f32 = 26.0;

/// Sítio da janela no ecrã: x, y, largura, altura visível e opacidade.
pub type Rect = [f32; 5];

pub struct Window {
    /// 0 fechada, 1 aberta
    pub pos: f32,
    pub open: bool,
    rect: Rect,
    full: Rect,
    pub anim: Option<(Rect, Rect, Instant)>,
}

impl Window {
    pub fn new(h: f32) -> Self {
        let full = [0.0, 0.0, 390.0, h, 1.0];
        Self { pos: 0.0, open: false, rect: full, full, anim: None }
    }

    pub fn open(&mut self, from: Rect) {
        self.open = true;
        if self.pos <= 0.0 {
            self.rect = from;
        }
        if self.rect != self.full {
            self.anim = Some((self.rect, self.full, Instant::now()));
            self.pos = self.pos.max(0.01);
        }
    }

    /// Aberta de imediato, sem crescer de lado nenhum.
    pub fn show(&mut self) {
        (self.open, self.pos, self.rect, self.anim) = (true, 1.0, self.full, None);
    }

    pub fn close(&mut self, to: Rect) {
        self.open = false;
        if self.pos > 0.0 {
            self.anim = Some((self.rect, to, Instant::now()));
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
    }

    pub fn tick(&mut self) -> bool {
        let Some((from, to, start)) = self.anim else { return false };
        let t = start.elapsed().as_secs_f32() / ANIM;
        if t >= 1.0 {
            self.anim = None;
            self.rect = to;
            self.pos = if self.open { 1.0 } else { 0.0 };
            return true;
        }
        let k = ease(t);
        for i in 0..4 {
            self.rect[i] = from[i] + (to[i] - from[i]) * k;
        }
        // Aparece logo no começo e só se desfaz perto do fim
        let fade = if self.open { (t * 5.0).min(1.0) } else { ((k - 0.45) / 0.55).max(0.0) };
        self.rect[4] = from[4] + (to[4] - from[4]) * fade;
        self.pos = if self.open { k.max(0.01) } else { 1.0 - k }.max(0.01);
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
        let sy = ((fy * k) as usize).min(layer.height() as usize - 1);
        let src = &layer.data()[sy * cols * 4..(sy + 1) * cols * 4];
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
        let mut at = ((a as f32 + 0.5 - x) * k * 65536.0) as u64;
        let step = (k * 65536.0) as u64;
        let last = cols - 1;
        let alpha = (alpha * 256.0) as u32;
        for d in dst[a * 4..b * 4].chunks_exact_mut(4) {
            let sx = ((at >> 16) as usize).min(last) * 4;
            at += step;
            let p = &src[sx..sx + 4];
            if alpha >= 256 {
                d.copy_from_slice(p);
            } else {
                for c in 0..3 {
                    d[c] = ((p[c] as u32 * alpha + d[c] as u32 * (256 - alpha)) >> 8) as u8;
                }
            }
        }
    }
}
