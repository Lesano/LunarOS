//! Multitarefa: cartões com as apps abertas, a mais recente ao centro e as
//! outras para a esquerda.

use crate::draw::{Canvas, Fonts, Weight::*};
use crate::window::Rect;
use crate::{ease, inside, ANIM, APPS, FG, MUTED, SURFACE};
use std::time::Instant;
use tiny_skia::Pixmap;

/// Tamanho dos cartões em relação ao ecrã
const SCALE: f32 = 0.66;
const CARD_W: f32 = 390.0 * SCALE;
const STEP: f32 = CARD_W + 16.0;
const RADIUS: f32 = 26.0;
/// Quanto do fundo do início se vê por trás, em 256 avos
pub const HAZE: u32 = 120;

struct Card {
    app: usize,
    shot: Option<Pixmap>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone {
    Card(usize),
    CloseAll,
    Outside,
}

#[derive(Default)]
pub struct Recents {
    cards: Vec<Card>,
    scroll: f32,
    /// Posição do deslize ao pousar o dedo
    grabbed: f32,
    anim: Option<(f32, f32, Instant)>,
    /// Cartão a ser puxado para cima, e quanto
    lift: Option<(usize, f32)>,
    /// Cartão largado: sai por cima ou volta ao lugar
    lift_anim: Option<(f32, f32, Instant)>,
    /// App atirada para fora, à espera de ser fechada
    thrown: Option<usize>,
    /// Lugar que ficou vazio, para os outros o irem ocupar
    gap: Option<(usize, Instant)>,
    /// App representada pela janela em movimento: o cartão dela não se desenha
    pub ghost: Option<usize>,
    /// O gesto em curso é vertical?
    vertical: Option<bool>,
    dirty: bool,
}

/// Reduz a imagem de uma app, com os cantos já redondos e transparentes.
fn shrink(src: &Pixmap, s: f32) -> Option<Pixmap> {
    let (sw, sh) = (src.width() as usize, src.height() as usize);
    let (w, h) = ((sw as f32 * SCALE) as usize, (sh as f32 * SCALE) as usize);
    let mut out = Pixmap::new(w as u32, h as u32)?;
    let from = src.data();
    let r = RADIUS * s;
    // Média ponderada dos 4 pontos vizinhos, em 1/256
    let at = |i: usize, max: usize| {
        let v = ((i as f32 + 0.5) / SCALE - 0.5).max(0.0);
        ((v as usize).min(max - 2), (v.fract() * 256.0) as u32)
    };
    let xs: Vec<_> = (0..w).map(|x| at(x, sw)).collect();
    for (y, row) in out.data_mut().chunks_exact_mut(w * 4).enumerate() {
        let (sy, fy) = at(y, sh);
        let (a, b) = (&from[sy * sw * 4..][..sw * 4], &from[(sy + 1) * sw * 4..][..sw * 4]);
        let dy = (r - y as f32 - 0.5).max(r - (h - y) as f32 + 0.5).max(0.0);
        for (x, d) in row.chunks_exact_mut(4).enumerate() {
            let (sx, fx) = xs[x];
            let dx = (r - x as f32 - 0.5).max(r - (w - x) as f32 + 0.5).max(0.0);
            let cover = if dx > 0.0 && dy > 0.0 { (r - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) } else { 1.0 };
            let k = (cover * 256.0) as u32;
            for c in 0..3 {
                let mix = |l: &[u8]| l[sx * 4 + c] as u32 * (256 - fx) + l[sx * 4 + 4 + c] as u32 * fx;
                let v = (mix(a) * (256 - fy) + mix(b) * fy) >> 16;
                d[c] = ((v * k) >> 8) as u8;
            }
            d[3] = (k * 255 >> 8) as u8;
        }
    }
    Some(out)
}

impl Recents {
    /// A app passou para a frente.
    pub fn front(&mut self, app: usize) {
        let card = match self.cards.iter().position(|c| c.app == app) {
            Some(i) => self.cards.remove(i),
            None => Card { app, shot: None },
        };
        self.cards.insert(0, card);
    }

    /// Guarda o aspecto da app que está aberta.
    pub fn shoot(&mut self, app: usize, pm: &Pixmap, s: f32) {
        if let Some(c) = self.cards.iter_mut().find(|c| c.app == app) {
            c.shot = shrink(pm, s);
        }
    }

    pub fn remove(&mut self, app: usize) {
        if let Some(i) = self.cards.iter().position(|c| c.app == app) {
            self.cards.remove(i);
            self.gap = Some((i, Instant::now()));
        }
        self.settle();
    }

    pub fn has(&self, app: usize) -> bool {
        self.cards.iter().any(|c| c.app == app)
    }

    /// As cores mudaram: as imagens antigas já não servem.
    pub fn forget_shots(&mut self) {
        self.cards.iter_mut().for_each(|c| c.shot = None);
        self.dirty = true;
    }

    pub fn clear(&mut self) {
        self.cards.clear();
        self.settle();
    }

    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    pub fn app(&self, i: usize) -> Option<usize> {
        self.cards.get(i).map(|c| c.app)
    }

    pub fn open(&mut self) {
        (self.scroll, self.grabbed, self.anim, self.vertical, self.dirty) = (0.0, 0.0, None, None, true);
        (self.lift, self.lift_anim, self.gap) = (None, None, None);
    }

    /// Mostra ou esconde o cartão que a janela está a representar.
    pub fn set_ghost(&mut self, app: Option<usize>) {
        self.dirty |= self.ghost != app;
        self.ghost = app;
    }

    /// Sítio do cartão no ecrã; o mais recente se `app` não tiver um.
    pub fn rect(&self, app: usize, h: f32) -> Rect {
        let x = self.cards.iter().position(|c| c.app == app).map_or((390.0 - CARD_W) / 2.0, |i| self.x(i));
        [x, Self::top(h), CARD_W, h * SCALE, 1.0]
    }

    pub fn take_thrown(&mut self) -> Option<usize> {
        self.thrown.take()
    }

    // --- Posições ---------------------------------------------------------

    fn top(h: f32) -> f32 {
        h * (1.0 - SCALE) / 2.0 - 8.0
    }

    fn x(&self, i: usize) -> f32 {
        // Depois de fechar um, os mais antigos deslizam para o lugar dele
        let behind = self.gap.map_or(0.0, |(g, t)| if i >= g { 1.0 - ease((t.elapsed().as_secs_f32() / ANIM).min(1.0)) } else { 0.0 });
        (390.0 - CARD_W) / 2.0 - (i as f32 + behind) * STEP + self.scroll
    }

    pub fn hit(&self, p: (f32, f32), h: f32) -> Zone {
        let y = Self::top(h);
        if !self.is_empty() && inside(p, 125.0, y + h * SCALE + 18.0, 140.0, 52.0) {
            return Zone::CloseAll;
        }
        (0..self.cards.len())
            .find(|&i| inside(p, self.x(i), y - 44.0, CARD_W, h * SCALE + 44.0))
            .map_or(Zone::Outside, Zone::Card)
    }

    // --- Gestos -----------------------------------------------------------

    pub fn grab(&mut self) {
        (self.anim, self.vertical, self.grabbed) = (None, None, self.scroll);
        if self.thrown.is_none() && self.lift_anim.is_none_or(|a| a.1 == 0.0) {
            (self.lift, self.lift_anim) = (None, None);
        }
    }

    pub fn drag(&mut self, zone: Zone, dx: f32, dy: f32) {
        if self.vertical.is_none() && dx.abs().max(dy.abs()) > 8.0 {
            self.vertical = Some(dy.abs() > dx.abs());
        }
        match (self.vertical, zone) {
            (Some(true), Zone::Card(i)) if self.lift_anim.is_none() => self.lift = Some((i, dy.min(0.0))),
            (Some(false), _) => self.scroll = self.grabbed + dx,
            _ => return,
        }
        self.dirty = true;
    }

    /// Dedo levantado: o cartão puxado sai de vez ou volta ao lugar.
    pub fn release(&mut self) {
        if let (Some((_, y)), None) = (self.lift, self.lift_anim) {
            self.lift_anim = Some((y, if y < -90.0 { -900.0 } else { 0.0 }, Instant::now()));
        }
        self.settle();
    }

    /// Encosta ao cartão mais próximo, a favor do movimento.
    fn settle(&mut self) {
        let moved = self.scroll - self.grabbed;
        let lean = if moved.abs() > 30.0 { moved.signum() * 0.35 } else { 0.0 };
        let last = self.cards.len().saturating_sub(1) as f32;
        let to = (self.scroll / STEP + lean).round().clamp(0.0, last) * STEP;
        self.anim = (to != self.scroll).then(|| (self.scroll, to, Instant::now()));
        self.grabbed = to;
        self.dirty = true;
    }

    pub fn moving(&self) -> bool {
        self.anim.is_some() || self.lift_anim.is_some() || self.gap.is_some()
    }

    pub fn tick(&mut self) -> bool {
        let moving = self.moving();
        self.dirty |= moving;
        self.gap = self.gap.filter(|(_, t)| t.elapsed().as_secs_f32() < ANIM);
        if let (Some((from, to, start)), Some((i, _))) = (self.lift_anim, self.lift) {
            let t = start.elapsed().as_secs_f32() / 0.26;
            // Para fora acelera; de volta ao lugar abranda
            let k = if to < 0.0 { t.min(1.0).powi(2) } else { ease(t.min(1.0)) };
            self.lift = Some((i, from + (to - from) * k));
            if t >= 1.0 {
                (self.lift, self.lift_anim) = (None, None);
                if to < 0.0 {
                    self.thrown = self.app(i);
                }
            }
        }
        let Some((from, to, start)) = self.anim else { return moving };
        let t = start.elapsed().as_secs_f32() / ANIM;
        self.scroll = if t >= 1.0 { to } else { from + (to - from) * ease(t) };
        if t >= 1.0 {
            self.anim = None;
        }
        self.dirty = true;
        true
    }

    // --- Desenho ----------------------------------------------------------

    pub fn render(&mut self, layer: &mut Option<Pixmap>, w: usize, hpx: usize, s: f32, fonts: &Fonts, wall: u8) {
        if layer.is_some() && !self.dirty {
            return;
        }
        self.dirty = false;
        let h = hpx as f32 / s;
        let mut c = match layer.take() {
            Some(pm) => Canvas::reuse(pm, s, fonts),
            None => Canvas::new(w, hpx, s, fonts),
        };
        c.haze(wall, HAZE);
        if self.is_empty() {
            c.text("Nenhuma app aberta", 195.0, h / 2.0, 0.5, 17.0, Regular, 0.0, MUTED);
            *layer = Some(c.pm);
            return;
        }
        let y = Self::top(h);
        for (i, card) in self.cards.iter().enumerate() {
            let x = self.x(i);
            if x <= -CARD_W || x >= 390.0 {
                continue;
            }
            let up = self.lift.filter(|l| l.0 == i).map_or(0.0, |l| l.1);
            let (name, icon) = APPS[card.app];
            // Os do lado ficam mais apagados; o que se atira desfaz-se a subir
            let far = ((x - (390.0 - CARD_W) / 2.0).abs() / STEP).min(1.0);
            let k = ((1.0 - 0.5 * far) * (1.0 + up / 700.0).clamp(0.0, 1.0) * 256.0) as u16;
            if up > -60.0 {
                let ink = crate::mix(FG, 0x5c5b57, far);
                c.icon(icon, x + 10.0, y - 33.0 + up, 20.0, ink);
                c.text(name, x + 39.0, y - 23.0 + up, 0.0, 15.0, SemiBold, 0.0, ink);
            }
            if self.ghost == Some(card.app) {
                continue;
            }
            let Some(shot) = &card.shot else {
                c.rect(x, y + up, CARD_W, h * SCALE, RADIUS, SURFACE);
                continue;
            };
            // Copia só a parte que cabe no ecrã
            let (px, py) = ((x * s) as isize, ((y + up) * s) as isize);
            let sw = shot.width() as isize;
            let (from, to) = ((-px).max(0), sw.min(w as isize - px));
            for r in (-py).max(0)..(shot.height() as isize).min(hpx as isize - py) {
                let d = (((py + r) * w as isize + px + from) * 4) as usize;
                let o = ((r * sw + from) * 4) as usize;
                let n = ((to - from) * 4) as usize;
                let (dst, src) = (&mut c.pm.data_mut()[d..d + n], &shot.data()[o..o + n]);
                let corner = (RADIUS * s) as isize + 1;
                if k >= 256 && r >= corner && r < shot.height() as isize - corner {
                    dst.copy_from_slice(src);
                } else {
                    crate::lay(dst, src, k);
                }
            }
        }
        let y = y + h * SCALE + 24.0;
        c.rect(135.0, y, 120.0, 40.0, 20.0, 0x24252c);
        c.text("Fechar tudo", 195.0, y + 20.0, 0.5, 14.0, SemiBold, 0.0, FG);
        *layer = Some(c.pm);
    }
}
