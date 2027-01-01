//! Avisos curtos: o recorte da câmara alarga para os lados, sem tapar a app.
//! Só os que precisam de ser lidos descem, com uma linha de texto.

use crate::draw::{Canvas, Fonts, Weight::*};
use crate::spring::Spring;
use crate::{over, theme::FIXED};

// A ilha é sempre preta, como o recorte de onde sai
const FG: u32 = crate::FG | FIXED;
const MUTED: u32 = crate::MUTED | FIXED;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// Altura da camada; sobra espaço para a ilha passar do ponto ao abrir
const LAYER_H: f32 = 72.0;
/// Por onde a ilha começa: um nada mais pequena do que o recorte da câmara
fn notch() -> (f32, f32) {
    let (w, h) = crate::hw::cutout();
    ((w - 4.0).max(0.0), (h - 2.0).max(0.0))
}
/// Tamanho da ilha e da ilha com texto
const SLIM: (f32, f32) = (204.0, 33.0);
const TEXT: (f32, f32) = (236.0, 62.0);
const STAY: Duration = Duration::from_millis(1100);
const STAY_TEXT: Duration = Duration::from_millis(2200);
/// Meio do conteúdo, ao lado e por baixo do recorte
const SIDE_Y: f32 = 17.0;
const TEXT_Y: f32 = 46.0;

#[derive(Clone, PartialEq)]
pub enum Kind {
    /// Barra, de 0 a 1
    Level(f32),
    Switch(bool),
    /// Poucas letras, e se é uma boa notícia
    Short(String, bool),
    /// Precisa de ser lido
    Text(String),
}

pub struct Notice {
    pub icon: &'static str,
    pub name: String,
    pub kind: Kind,
}

impl Notice {
    fn level(&self) -> Option<f32> {
        if let Kind::Level(l) = self.kind { Some(l) } else { None }
    }

    fn tall(&self) -> bool {
        matches!(self.kind, Kind::Text(_))
    }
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
    stay: Duration,
    pub layer: Option<Pixmap>,
    dirty: bool,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            notice: None,
            wide: Spring::new(360.0, 0.16),
            tall: Spring::new(300.0, 0.12),
            text: Spring::new(260.0, 0.15),
            pop: Spring::new(420.0, 0.35),
            level: Spring::new(480.0, 0.15),
            last: Instant::now(),
            until: None,
            stay: STAY,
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
        let same = open && self.notice.as_ref().is_some_and(|o| o.name == n.name && o.tall() == n.tall());
        if !self.moving() {
            self.last = Instant::now();
        }
        if !same {
            // Conteúdo novo entra outra vez, vindo de cima
            (self.text.x, self.text.v) = (0.0, 0.0);
            (self.pop.x, self.pop.v) = (0.3, 0.0);
            self.level.x = n.level().unwrap_or(0.0);
        } else {
            self.pop.v += 2.5;
        }
        if open {
            // Já aberta: um toque de vida; no fim da barra, estica mais
            let end = n.level().is_some_and(|l| l == self.level.to && (l == 0.0 || l == 1.0));
            self.wide.v += if end { 1.2 } else { 0.0 };
        }
        self.level.to = n.level().unwrap_or(0.0);
        (self.wide.to, self.text.to, self.pop.to) = (1.0, 1.0, 1.0);
        self.tall.to = n.tall() as u8 as f32;
        self.stay = if n.tall() { STAY_TEXT } else { STAY };
        self.notice = Some(n);
        self.until = Some(Instant::now() + self.stay);
        self.dirty = true;
    }

    /// Desaparece já, sem animação.
    pub fn drop(&mut self) {
        *self = Self::default();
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
            *t = (*t).max(Instant::now() + self.stay);
        }
        if self.moving() {
            let dt = self.last.elapsed().as_secs_f32().min(0.05);
            self.last = Instant::now();
            // Ao abrir, o conteúdo espera pelo espaço; ao fechar sai primeiro
            let wait = self.text.to == 1.0 && (self.wide.x < 0.5 || self.tall.x < self.tall.to * 0.5);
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
        // A largura vai do recorte à ilha, e daí à que leva texto
        let t = self.tall.x.clamp(0.0, 1.1);
        let notch = notch();
        let iw = size(notch.0, size(SLIM.0, TEXT.0, t), self.wide.x);
        let ih = size(size(notch.1, SLIM.1, self.wide.x.clamp(0.0, 1.0)), TEXT.1, t).min(LAYER_H - 2.0);
        c.drop(195.0 - iw / 2.0, iw, ih, size(14.0, 24.0, t), size(4.0, 6.0, t), FIXED, FIXED);

        let show = self.text.x.clamp(0.0, 1.0);
        if show > 0.01 {
            // À parte, para poder aparecer e deslizar como um todo
            let mut t = Canvas::new(w, rows, s, fonts);
            let accent = crate::theme::accent_dark();
            let off = 0x6b6c75 | FIXED;
            // O conteúdo sai de trás da câmara
            let slide = 14.0 * (1.0 - self.text.x);
            let (left, right) = (195.0 - iw / 2.0, 195.0 + iw / 2.0);
            let color = match n.kind {
                Kind::Switch(on) => if on { accent } else { off },
                Kind::Short(_, good) => if good { 0x7fc08a | FIXED } else { MUTED },
                _ => FG,
            };
            if let Kind::Text(state) = &n.kind {
                let y = TEXT_Y - slide / 2.0;
                let icon = 17.0 * self.pop.x.clamp(0.1, 1.3);
                t.icon(n.icon, left + 26.0 - icon / 2.0, y - icon / 2.0, icon, accent);
                t.text(&n.name, left + 42.0, y, 0.0, 13.0, SemiBold, 0.0, FG);
                t.text(state, right - 18.0, y, 1.0, 12.5, Regular, 0.0, MUTED);
            } else {
                let icon = 17.0 * self.pop.x.clamp(0.1, 1.3);
                t.icon(n.icon, left + 26.0 + slide - icon / 2.0, SIDE_Y - icon / 2.0, icon, color);
            }
            let mid = right - 26.0 - slide;
            match &n.kind {
                Kind::Level(_) => {
                    let (x, len) = (mid - 17.0, 32.0);
                    t.rect(x, SIDE_Y - 2.0, len, 4.0, 2.0, 0x3a3b44 | FIXED);
                    t.rect(x, SIDE_Y - 2.0, (len * self.level.x.clamp(0.0, 1.0)).max(0.1), 4.0, 2.0, accent);
                }
                Kind::Switch(true) => t.rect(mid - 3.5, SIDE_Y - 3.5, 7.0, 7.0, 3.5, accent),
                Kind::Switch(false) => t.outline(mid - 3.5, SIDE_Y - 3.5, 7.0, 7.0, 3.5, 1.3, off),
                Kind::Short(text, _) => t.text(text, mid, SIDE_Y, 0.5, 12.5, SemiBold, 0.0, FG),
                Kind::Text(_) => {}
            }
            over(c.pm.data_mut(), t.pm.data(), (show * 256.0) as u32);
        }
        self.layer = Some(c.pm);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Para ver com os olhos, em /tmp/lunar-ilha.ppm
    #[test]
    #[ignore]
    fn amostras_ilha() {
        let fonts = Fonts::load();
        let icon = crate::WIFI_ICON;
        let bolt = "M13 3L5 13.5h6L10 21l8-10.5h-6z";
        let text = |s: &str| Kind::Text(s.into());
        let all = [
            (icon, "Volume", Kind::Level(0.6)), (icon, "Wi-Fi", Kind::Switch(true)), (icon, "Wi-Fi", Kind::Switch(false)),
            (bolt, "Carregador", Kind::Short("38%".into(), true)), (bolt, "Carregador", Kind::Short("100%".into(), false)),
            (bolt, "Bateria fraca", text("15%")), (bolt, "Temporizador", text("Terminou")), (icon, "Bluetooth", text("Não disponível")),
        ];
        let (w, h) = (780, 160);
        let mut out = format!("P6\n{w} {}\n255\n", h * all.len()).into_bytes();
        for (icon, name, kind) in all {
            let mut i = Island::default();
            i.show(Notice { icon, name: name.into(), kind });
            i.springs().into_iter().for_each(|s| s.x = s.to);
            i.render(w, 2.0, &fonts);
            let mut c = Canvas::new(w, h, 2.0, &fonts);
            c.fill(0x2c2d33);
            let l = i.layer.unwrap();
            let n = l.data().len();
            over(&mut c.pm.data_mut()[..n], l.data(), 256);
            c.rect(141.0, 0.0, 108.0, 32.0, 10.0, 0x7a2a2a | FIXED);
            out.extend(c.pm.data().chunks(4).flat_map(|p| [p[2], p[1], p[0]]));
        }
        std::fs::write("/tmp/lunar-ilha.ppm", out).unwrap();
    }
}
