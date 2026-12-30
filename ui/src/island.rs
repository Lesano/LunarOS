//! Avisos curtos que crescem a partir do recorte da câmara e voltam a ele.

use crate::draw::{Canvas, Fonts, Weight::*};
use crate::spring::Spring;
use crate::{over, theme::FIXED};

// A ilha é sempre preta, como o recorte de onde sai
const FG: u32 = crate::FG | FIXED;
const MUTED: u32 = crate::MUTED | FIXED;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// Altura da camada; sobra espaço para a ilha passar do ponto ao abrir
const LAYER_H: f32 = 96.0;
/// Tamanho do recorte do Mi 8 Lite e da ilha aberta
const NOTCH: (f32, f32) = (104.0, 30.0);
const OPEN: (f32, f32) = (286.0, 78.0);
const STAY: Duration = Duration::from_millis(1600);
/// Meio da linha de conteúdo, abaixo do recorte
const LINE_Y: f32 = 55.0;

pub struct Notice {
    pub icon: &'static str,
    pub name: String,
    pub state: String,
    /// Mostra uma barra (0 a 1) em vez do nome
    pub level: Option<f32>,
}

pub struct Island {
    notice: Option<Notice>,
    /// Largura e altura separadas: primeiro alarga, a altura vem atrás
    wide: Spring,
    tall: Spring,
    /// Entrada do conteúdo, salto do ícone e barra de nível
    text: Spring,
    pop: Spring,
    level: Spring,
    last: Instant,
    until: Option<Instant>,
    pub layer: Option<Pixmap>,
    dirty: bool,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            notice: None,
            wide: Spring::new(330.0, 0.42),
            tall: Spring::new(230.0, 0.38),
            text: Spring::new(260.0, 0.15),
            pop: Spring::new(420.0, 0.62),
            level: Spring::new(480.0, 0.15),
            last: Instant::now(),
            until: None,
            layer: None,
            dirty: false,
        }
    }
}

impl Island {
    fn springs(&mut self) -> [&mut Spring; 5] {
        [&mut self.wide, &mut self.tall, &mut self.text, &mut self.pop, &mut self.level]
    }

    pub fn show(&mut self, n: Notice) {
        let open = self.wide.to == 1.0;
        let slider = |n: &Notice| n.level.is_some();
        let same = open && self.notice.as_ref().is_some_and(|o| if slider(&n) { slider(o) } else { o.name == n.name });
        if !self.moving() {
            self.last = Instant::now();
        }
        if !same {
            // Conteúdo novo entra outra vez, vindo de cima
            (self.text.x, self.text.v) = (0.0, 0.0);
            (self.pop.x, self.pop.v) = (0.3, 0.0);
            self.level.x = n.level.unwrap_or(0.0);
        } else {
            self.pop.v += 5.0;
        }
        if open {
            // Já aberta: um toque de vida; no fim da barra, estica mais
            let end = n.level.is_some_and(|l| l == self.level.to && (l == 0.0 || l == 1.0));
            self.wide.v += if end { 2.2 } else { 0.5 };
        }
        self.level.to = n.level.unwrap_or(0.0);
        (self.wide.to, self.tall.to, self.text.to, self.pop.to) = (1.0, 1.0, 1.0, 1.0);
        self.notice = Some(n);
        self.until = Some(Instant::now() + STAY);
        self.dirty = true;
    }

    /// Fica mais tempo à vista (fim do temporizador).
    pub fn hold(&mut self, d: Duration) {
        self.until = Some(Instant::now() + d);
    }

    pub fn moving(&self) -> bool {
        ![&self.wide, &self.tall, &self.text, &self.pop, &self.level].iter().all(|s| s.still())
    }

    /// Tempo até recolher.
    pub fn left(&self) -> Option<Duration> {
        self.until.map(|t| t.saturating_duration_since(Instant::now()))
    }

    pub fn tick(&mut self) -> bool {
        if self.left() == Some(Duration::ZERO) {
            self.until = None;
            self.last = Instant::now();
            (self.wide.to, self.tall.to, self.text.to) = (0.0, 0.0, 0.0);
        }
        // A contagem só começa com a ilha já aberta
        if let Some(t) = self.until.as_mut().filter(|_| self.wide.x < 0.95) {
            *t = (*t).max(Instant::now() + STAY);
        }
        if self.moving() {
            let dt = self.last.elapsed().as_secs_f32().min(0.05);
            self.last = Instant::now();
            // Ao abrir, o conteúdo espera pelo espaço; ao fechar sai primeiro
            let wait = self.text.to == 1.0 && self.tall.x < 0.55;
            for (i, s) in self.springs().into_iter().enumerate() {
                if !(wait && (i == 2 || i == 3)) {
                    s.step(dt);
                }
            }
            self.dirty = true;
        }
        self.dirty
    }

    pub fn render(&mut self, w: usize, s: f32, fonts: &Fonts) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let Some(n) = self.notice.as_ref().filter(|_| self.wide.to == 1.0 || self.moving()) else {
            self.layer = None;
            return;
        };
        let rows = (LAYER_H * s) as usize;
        let mut c = Canvas::new(w, rows, s, fonts);
        let size = |a: f32, b: f32, t: f32| a + (b - a) * t.max(-0.1);
        let (iw, ih) = (size(NOTCH.0, OPEN.0, self.wide.x), size(NOTCH.1, OPEN.1, self.tall.x).min(LAYER_H - 2.0));
        let t = self.tall.x.clamp(0.0, 1.0);
        c.drop(195.0 - iw / 2.0, iw, ih, size(13.0, 30.0, t), size(4.0, 9.0, t), FIXED, 0x24252c | FIXED);

        let show = self.text.x.clamp(0.0, 1.0);
        if show > 0.01 {
            // À parte, para poder aparecer e deslizar como um todo
            let mut t = Canvas::new(w, rows, s, fonts);
            let y = LINE_Y - 12.0 * (1.0 - self.text.x);
            let left = 195.0 - iw / 2.0;
            let right = 195.0 + iw / 2.0 - 22.0;
            let icon = 22.0 * self.pop.x.clamp(0.1, 1.4);
            t.icon(n.icon, left + 33.0 - icon / 2.0, y - icon / 2.0, icon, FG);
            match n.level {
                Some(_) => {
                    let len = (right - 40.0 - (left + 58.0)).max(1.0);
                    t.rect(left + 58.0, y - 3.5, len, 7.0, 3.5, 0x3a3b44 | FIXED);
                    t.rect(left + 58.0, y - 3.5, (len * self.level.x.clamp(0.0, 1.0)).max(0.1), 7.0, 3.5, crate::theme::accent_dark());
                    t.text(&n.state, right, y, 1.0, 14.0, SemiBold, 0.0, FG);
                }
                None => {
                    t.text(&n.name, left + 56.0, y, 0.0, 14.0, SemiBold, 0.0, FG);
                    t.text(&n.state, right, y, 1.0, 14.0, Regular, 0.0, MUTED);
                }
            }
            over(c.pm.data_mut(), t.pm.data(), (show * 256.0) as u32);
        }
        self.layer = Some(c.pm);
    }
}
