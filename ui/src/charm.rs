//! O que se desenha no bloqueio para as formas da lua e do gatinho.

use crate::draw::{Canvas, Fonts};
use crate::{mix, over, BG, FG};
use std::time::Instant;
use tiny_skia::Pixmap;

const SIDE: f32 = 240.0;
const PINK: u32 = 0xe59ab5;
const HEART: &str = "M12 20C5 15 3 11.5 3 8.5A4.5 4.5 0 0 1 12 6.5 4.5 4.5 0 0 1 21 8.5C21 11.5 19 15 12 20z";
/// Quanto se arrasta para a lua encher, e quanto se afaga o gatinho
const FILL: f32 = 230.0;
const PURR: f32 = 460.0;

pub struct Charm {
    pub cat: bool,
    /// Até onde já se chegou, de 0 a 1
    pub k: f32,
    held: bool,
    at: (f32, f32),
    /// Caminho desde o último ronrom
    since: f32,
    hearts: Vec<(f32, f32)>,
    last: Instant,
    layer: Option<Pixmap>,
}

impl Charm {
    pub fn new() -> Self {
        Self { cat: false, k: 0.0, held: false, at: (0.0, 0.0), since: 0.0, hearts: vec![], last: Instant::now(), layer: None }
    }

    /// Meio do desenho; com o relógio em baixo, passa para cima.
    pub fn center(h: f32, low: bool) -> (f32, f32) {
        (195.0, h * if low { 0.33 } else { 0.67 })
    }

    pub fn forget(&mut self) {
        self.layer = None;
    }

    pub fn press(&mut self, p: (f32, f32)) {
        (self.held, self.at, self.since, self.last) = (true, p, 0.0, Instant::now());
    }

    pub fn leave(&mut self) {
        self.held = false;
    }

    pub fn clear(&mut self) {
        (self.k, self.held, self.layer) = (0.0, false, None);
        self.hearts.clear();
    }

    /// Dedo a mexer-se: devolve se o gatinho ronrona agora.
    pub fn stroke(&mut self, start: (f32, f32), p: (f32, f32), center: (f32, f32)) -> bool {
        self.layer = None;
        if !self.cat {
            self.k = ((p.0 - start.0).hypot(p.1 - start.1) / FILL).min(1.0);
            return false;
        }
        // Só conta em cima do gatinho, e um salto do toque não vale por festa
        let step = (p.0 - self.at.0).hypot(p.1 - self.at.1).min(40.0);
        self.at = p;
        if (p.0 - center.0).hypot(p.1 - center.1) > 105.0 {
            return false;
        }
        self.k = (self.k + step / PURR).min(1.0);
        self.since += step;
        let purr = self.since > 55.0;
        if purr {
            self.since = 0.0;
            let x = p.0 - center.0;
            self.hearts.push((x, 0.0));
        }
        purr
    }

    pub fn moving(&self) -> bool {
        self.held || self.k > 0.0 || !self.hearts.is_empty()
    }

    pub fn tick(&mut self) -> bool {
        if !self.moving() {
            return false;
        }
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        if !self.held {
            self.k = (self.k - dt * if self.cat { 0.5 } else { 3.0 }).max(0.0);
        }
        self.hearts.iter_mut().for_each(|h| h.1 += dt / 1.1);
        self.hearts.retain(|h| h.1 < 1.0);
        self.layer = None;
        true
    }

    pub fn render(&mut self, s: f32, fonts: &Fonts) {
        if self.layer.is_some() {
            return;
        }
        let px = (SIDE * s) as usize;
        let mut c = Canvas::new(px, px, s, fonts);
        let mid = SIDE / 2.0;
        if self.cat {
            self.draw_cat(&mut c, mid);
        } else {
            for i in 0..5 {
                let r = 62.0 + 12.0 * i as f32 * self.k;
                c.ring(mid, mid, r, 1.0, 1.0, mix(BG, FG, 0.2 * self.k * (1.0 - i as f32 / 5.0)));
            }
            c.moon(mid, mid, 58.0, self.k, 0x23242c, FG);
        }
        self.layer = Some(c.pm);
    }

    fn draw_cat(&self, c: &mut Canvas, mid: f32) {
        let happy = self.held && self.k > 0.02;
        let (cx, cy, r) = (mid, mid + 12.0, 58.0);
        if self.k > 0.0 {
            c.ring(cx, cy, 82.0, 3.0, self.k, PINK);
        }
        for side in [-1.0, 1.0] {
            let ear = |k: f32| {
                let p = |x: f32, y: f32| format!("{} {}", 12.0 + side * x * k, 12.0 + y * k);
                format!("M{}L{}L{}z", p(-3.6, 4.5), p(1.6, -5.2), p(3.8, 4.5))
            };
            let (ex, ey) = (cx + side * 34.0, cy - 50.0 + if happy { 4.0 } else { 0.0 });
            c.shape(&ear(1.0), ex - 38.0, ey - 38.0, 76.0, FG);
            c.shape(&ear(0.55), ex - 38.0, ey - 35.0, 76.0, PINK);
        }
        c.rect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, FG);
        for (x, y, s) in [(-37.0, -24.0, 14.0), (28.0, -39.0, 10.0), (33.0, 28.0, 16.0)] {
            c.rect(cx + x - s / 2.0, cy + y - s / 2.0, s, s, s / 2.0, mix(FG, BG, 0.1));
        }
        for side in [-1.0, 1.0] {
            let (ex, ey) = (cx + side * 21.0, cy - 5.0);
            if happy {
                c.icon("M5 15c2-6 12-6 14 0", ex - 11.0, ey - 11.0, 22.0, BG);
            } else {
                c.rect(ex - 5.0, ey - 6.5, 10.0, 13.0, 5.0, BG);
                c.rect(ex - 0.5, ey - 4.5, 4.0, 4.0, 2.0, FG);
            }
            c.rect(cx + side * 35.0 - 7.0, cy + 9.0, 14.0, 7.0, 3.5, mix(FG, PINK, 0.6 + 0.4 * self.k));
            for k in [0.0, 1.0] {
                let line = format!("M{} {}L{} {}", 12.0 + side, 12.0 + k * 2.0, 12.0 + side * 9.0, 11.0 + k * 4.0);
                c.icon(&line, cx + side * 52.0 - 14.0, cy - 4.0, 28.0, mix(FG, BG, 0.55));
            }
        }
        c.shape("M9 9h6l-3 3.5z", cx - 10.0, cy + 1.0, 20.0, PINK);
        c.icon("M5 12c0 5 7 5 7 0 0 5 7 5 7 0", cx - 13.0, cy + 1.0, 26.0, BG);
        for (i, &(x, k)) in self.hearts.iter().enumerate() {
            let size = 15.0 + (i % 3) as f32 * 4.0;
            c.shape(HEART, cx + x * 0.8 - size / 2.0, cy - 55.0 - 48.0 * k, size, mix(PINK, BG, k * k));
        }
    }

    pub fn row(&self, y: usize, dst: &mut [u8], center: (f32, f32), s: f32) {
        let Some(l) = &self.layer else { return };
        let (n, top) = (l.width() as usize, ((center.1 - SIDE / 2.0) * s) as usize);
        let Some(r) = y.checked_sub(top).filter(|&r| r < l.height() as usize) else { return };
        let x = ((center.0 - SIDE / 2.0) * s) as usize * 4;
        over(&mut dst[x..x + n * 4], &l.data()[r * n * 4..(r + 1) * n * 4], 256);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn festas_e_lua() {
        let mid = (195.0, 550.0);
        let mut c = Charm::new();
        c.press((100.0, 300.0));
        c.stroke((100.0, 300.0), (100.0, 415.0), mid);
        assert!((c.k - 0.5).abs() < 0.01);
        c = Charm { cat: true, ..Charm::new() };
        c.press((20.0, 100.0));
        for i in 0..40 {
            c.stroke((20.0, 100.0), (20.0 + (i % 2) as f32 * 30.0, 100.0), mid);
        }
        assert_eq!(c.k, 0.0, "fora do gatinho não conta");
        c.press((180.0, 550.0));
        let purrs = (0..40).filter(|i| c.stroke(mid, (180.0 + (i % 2) as f32 * 30.0, 550.0), mid)).count();
        assert!(c.k >= 1.0 && purrs > 10);
    }
}
