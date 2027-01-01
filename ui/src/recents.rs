//! Multitarefa: cartões com as apps abertas, a mais recente ao centro e as
//! outras para a esquerda.

use crate::draw::{Canvas, Fonts, Weight::*};
use crate::spring::Glide;
use crate::window::Rect;
use crate::{ease, inside, ANIM, APPS, FG, MUTED, SURFACE};
use std::time::Instant;
use tiny_skia::Pixmap;

/// Tamanho dos cartões em relação ao ecrã
const SCALE: f32 = 0.66;
const CARD_W: f32 = 390.0 * SCALE;
const STEP: f32 = CARD_W + 16.0;
const RADIUS: f32 = 26.0;
/// Altura da faixa do ícone e do nome, por cima do cartão
const LABEL: f32 = 36.0;
/// Quanto do fundo do início se vê por trás, em 256 avos
pub const HAZE: u32 = 120;

struct Card {
    app: usize,
    shot: Option<Pixmap>,
    /// Ícone e nome, já desenhados
    label: Option<Pixmap>,
}

/// Onde fica um cartão neste quadro, em pontos do ecrã. Calcula-se uma vez,
/// antes de os núcleos repartirem as linhas.
struct Spot {
    card: usize,
    x: isize,
    y: isize,
    /// Opacidade do cartão e do nome, em 256 avos
    k: u16,
    name: u16,
    hidden: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone {
    Card(usize),
    CloseAll,
    Outside,
}

pub struct Recents {
    cards: Vec<Card>,
    scroll: f32,
    /// Posição do deslize ao pousar o dedo
    grabbed: f32,
    flow: Glide,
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
    spots: Vec<Spot>,
    /// O fundo desenhado é o de quando não há apps?
    bare: bool,
}

impl Default for Recents {
    fn default() -> Self {
        Self {
            cards: vec![],
            scroll: 0.0,
            grabbed: 0.0,
            flow: Glide::new(15.0, 0.3),
            lift: None,
            lift_anim: None,
            thrown: None,
            gap: None,
            ghost: None,
            vertical: None,
            spots: vec![],
            bare: false,
        }
    }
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
    // Repartido: num núcleo só, a multitarefa começava com um soluço
    let part = h.div_ceil(4);
    let xs = &xs;
    std::thread::scope(|t| {
        for (n, rows) in out.data_mut().chunks_mut(part * w * 4).enumerate() {
            t.spawn(move || {
                for (y, row) in rows.chunks_exact_mut(w * 4).enumerate() {
                    let y = y + n * part;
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
            });
        }
    });
    Some(out)
}

impl Recents {
    /// A app passou para a frente.
    pub fn front(&mut self, app: usize) {
        let card = match self.cards.iter().position(|c| c.app == app) {
            Some(i) => self.cards.remove(i),
            None => Card { app, shot: None, label: None },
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
        self.cards.iter_mut().for_each(|c| (c.shot, c.label) = (None, None));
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
        (self.scroll, self.grabbed, self.vertical) = (0.0, 0.0, None);
        self.flow.set(0.0);
        (self.lift, self.lift_anim, self.gap) = (None, None, None);
    }

    /// Mostra ou esconde o cartão que a janela está a representar.
    pub fn set_ghost(&mut self, app: Option<usize>) {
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
        (self.vertical, self.grabbed) = (None, self.scroll);
        self.flow.set(self.scroll);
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
            (Some(false), _) => {
                let (x, last) = (self.grabbed + dx, self.last() * STEP);
                // Nas pontas o dedo faz força
                self.scroll = if x < 0.0 { x * 0.3 } else if x > last { last + (x - last) * 0.3 } else { x };
                self.flow.hold(self.scroll);
            }
            _ => {}
        }
    }

    /// Dedo levantado: o cartão puxado sai de vez ou volta ao lugar.
    pub fn release(&mut self) {
        if let (Some((_, y)), None) = (self.lift, self.lift_anim) {
            self.lift_anim = Some((y, if y < -90.0 { -900.0 } else { 0.0 }, Instant::now()));
        }
        self.settle();
    }

    /// Lugar do cartão mais antigo.
    fn last(&self) -> f32 {
        self.cards.len().saturating_sub(1) as f32
    }

    /// Encosta ao cartão mais próximo, a favor do movimento.
    fn settle(&mut self) {
        let moved = self.scroll - self.grabbed;
        let lean = if moved.abs() > 30.0 { moved.signum() * 0.35 } else { 0.0 };
        // Lançados com força, passam vários de uma vez
        let far = self.flow.speed() * 0.15 / STEP;
        let to = (self.scroll / STEP + lean + far).round().clamp(0.0, self.last()) * STEP;
        self.flow.x = self.scroll;
        self.flow.go(to);
        self.grabbed = to;
    }

    pub fn moving(&self) -> bool {
        self.flow.moving || self.lift_anim.is_some() || self.gap.is_some()
    }

    pub fn tick(&mut self) -> bool {
        let moving = self.moving();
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
        if self.flow.tick(crate::spring::dt()) {
            self.scroll = self.flow.x;
        }
        moving
    }

    // --- Desenho ----------------------------------------------------------

    /// Prepara o quadro: o fundo, que só se desenha quando muda, e o sítio de
    /// cada cartão. Os cartões juntam-se em `paint`, repartidos pelos núcleos.
    pub fn render(&mut self, layer: &mut Option<Pixmap>, w: usize, hpx: usize, s: f32, fonts: &Fonts, wall: u8) {
        let h = hpx as f32 / s;
        let top = Self::top(h);
        if layer.is_none() || self.bare != self.is_empty() {
            self.bare = self.is_empty();
            let mut c = match layer.take() {
                Some(pm) => Canvas::reuse(pm, s, fonts),
                None => Canvas::new(w, hpx, s, fonts),
            };
            c.haze(wall, HAZE);
            if self.bare {
                c.text("Nenhuma app aberta", 195.0, h / 2.0, 0.5, 17.0, Regular, 0.0, MUTED);
            } else {
                let y = top + h * SCALE + 24.0;
                c.rect(135.0, y, 120.0, 40.0, 20.0, 0x24252c);
                c.text("Fechar tudo", 195.0, y + 20.0, 0.5, 14.0, SemiBold, 0.0, FG);
            }
            *layer = Some(c.pm);
        }
        self.spots.clear();
        for i in 0..self.cards.len() {
            let x = self.x(i);
            if x <= -CARD_W || x >= 390.0 {
                continue;
            }
            let up = self.lift.filter(|l| l.0 == i).map_or(0.0, |l| l.1);
            // Os do lado ficam mais apagados; o que se atira desfaz-se a subir
            let far = ((x - (390.0 - CARD_W) / 2.0).abs() / STEP).min(1.0);
            let k = ((1.0 - 0.5 * far) * (1.0 + up / 700.0).clamp(0.0, 1.0) * 256.0) as u16;
            let name = if up > -60.0 { ((1.0 - 0.6 * far) * 256.0) as u16 } else { 0 };
            let card = &mut self.cards[i];
            let hidden = self.ghost == Some(card.app);
            if card.label.is_none() {
                let mut c = Canvas::new((CARD_W * s) as usize, (LABEL * s) as usize, s, fonts);
                let (name, icon) = APPS[card.app];
                c.icon(icon, 10.0, 3.0, 20.0, FG);
                c.text(name, 39.0, 13.0, 0.0, 15.0, SemiBold, 0.0, FG);
                card.label = Some(c.pm);
            }
            if card.shot.is_none() && !hidden {
                let mut c = Canvas::new((w as f32 * SCALE) as usize, (hpx as f32 * SCALE) as usize, s, fonts);
                c.rect(0.0, 0.0, CARD_W, h * SCALE, RADIUS, SURFACE);
                card.shot = Some(c.pm);
            }
            self.spots.push(Spot { card: i, x: (x * s) as isize, y: ((top + up) * s) as isize, k, name, hidden });
        }
    }

    /// Põe os cartões numa linha do ecrã, por cima do fundo.
    pub fn paint(&self, y: usize, dst: &mut [u8], s: f32) {
        let (y, w) = (y as isize, (dst.len() / 4) as isize);
        // Parte de uma imagem que calha nesta linha e cabe no ecrã
        let cut = |pm: &Pixmap, x: isize, top: isize| {
            let (r, n) = (y - top, pm.width() as isize);
            let (from, to) = ((-x).max(0), n.min(w - x));
            (r >= 0 && r < pm.height() as isize && from < to)
                .then(|| (((x + from) * 4) as usize..((x + to) * 4) as usize, ((r * n + from) * 4) as usize..((r * n + to) * 4) as usize))
        };
        for p in &self.spots {
            let Some(card) = self.cards.get(p.card) else { continue };
            if let Some(l) = card.label.as_ref().filter(|_| p.name > 0) {
                if let Some((d, o)) = cut(l, p.x, p.y - (LABEL * s) as isize) {
                    crate::lay(&mut dst[d], &l.data()[o], p.name);
                }
            }
            let Some(shot) = card.shot.as_ref().filter(|_| !p.hidden) else { continue };
            if let Some((d, o)) = cut(shot, p.x, p.y) {
                let (r, corner) = (y - p.y, (RADIUS * s) as isize + 1);
                if p.k >= 256 && r >= corner && r < shot.height() as isize - corner {
                    dst[d].copy_from_slice(&shot.data()[o]);
                } else {
                    crate::lay(&mut dst[d], &shot.data()[o], p.k);
                }
            }
        }
    }
}
