//! Desenho em coordenadas do design (390 de largura), ampliado para a tela.

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use kurbo::{BezPath, PathEl};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::*;

#[derive(Clone, Copy)]
pub enum Weight {
    Light,
    Regular,
    SemiBold,
    Bold,
}

pub struct Fonts([FontRef<'static>; 4]);

impl Fonts {
    pub fn load() -> Self {
        let f = |b: &'static [u8]| FontRef::try_from_slice(b).expect("fonte inválida");
        Self([
            f(include_bytes!("../fonts/Inter-Light.otf")),
            f(include_bytes!("../fonts/Inter-Regular.otf")),
            f(include_bytes!("../fonts/Inter-SemiBold.otf")),
            f(include_bytes!("../fonts/Inter-Bold.otf")),
        ])
    }
}

impl Fonts {
    pub fn width(&self, c: char, size: f32) -> f32 {
        let f = &self.0[Weight::Regular as usize];
        f.h_advance_unscaled(f.glyph_id(c)) / f.units_per_em().unwrap_or(1000.0) * size
    }
}

/// Cor 0xRRGGBB. Vermelho e azul vão trocados porque a tela usa BGRX; assim
/// o quadro pronto é copiado sem conversão.
fn color(hex: u32) -> Color {
    let hex = crate::theme::map(hex);
    Color::from_rgba8(hex as u8, (hex >> 8) as u8, (hex >> 16) as u8, 255)
}

/// Forma já rasterizada: só quanto cada ponto está coberto.
struct Stamp {
    left: i32,
    top: i32,
    w: usize,
    cover: Vec<u8>,
}

/// O que distingue uma letra (peso, letra) ou um ícone (o desenho), o tamanho
/// e a fracção de ponto em que calha, em quartos.
#[derive(PartialEq, Eq, Hash)]
enum Shape {
    Glyph(u8, u16, u32, u8),
    Icon(String, u32, u8, u8),
}

/// Bytes guardados; ao passar daqui esquece-se tudo e começa-se de novo
const STAMPS: usize = 8 << 20;

thread_local! {
    /// Calcular uma letra ou um ícone custa muito mais do que colá-lo, e são
    /// quase sempre os mesmos
    static CACHE: RefCell<(HashMap<Shape, Rc<Stamp>>, usize)> = RefCell::default();
}

fn cached(key: Shape, make: impl FnOnce() -> Stamp) -> Rc<Stamp> {
    if let Some(s) = CACHE.with_borrow(|c| c.0.get(&key).cloned()) {
        return s;
    }
    let made = Rc::new(make());
    CACHE.with_borrow_mut(|(all, size)| {
        *size += made.cover.len() + 100;
        if *size > STAMPS {
            all.clear();
            *size = made.cover.len();
        }
        all.insert(key, made.clone());
    });
    made
}

/// Parte inteira e fracção, em quartos.
fn quarter(v: f32) -> (i32, u8) {
    let q = (v * 4.0).round() as i32;
    (q.div_euclid(4), q.rem_euclid(4) as u8)
}

pub struct Canvas<'a> {
    pub pm: Pixmap,
    pub s: f32,
    fonts: &'a Fonts,
}

impl<'a> Canvas<'a> {
    /// Recebe o tamanho em pixels reais.
    pub fn new(w: usize, h: usize, s: f32, fonts: &'a Fonts) -> Self {
        Self { pm: Pixmap::new(w as u32, h as u32).expect("tamanho inválido"), s, fonts }
    }

    /// Volta a usar uma camada já criada, sem pedir memória nova.
    pub fn reuse(pm: Pixmap, s: f32, fonts: &'a Fonts) -> Self {
        Self { pm, s, fonts }
    }

    /// Largura de cada letra (peso normal), em unidades do design.
    pub fn measure(&self, size: f32) -> impl Fn(char) -> f32 + 'a {
        let fonts = self.fonts;
        move |c| fonts.width(c, size)
    }

    pub fn fill(&mut self, hex: u32) {
        self.pm.fill(color(hex));
    }

    /// Folha pequena que representa o ecrã inteiro, com `w` por `h` de tamanho.
    pub fn sub(&self, w: f32, h: f32) -> Canvas<'a> {
        let px = |v: f32| (v * self.s).round().max(1.0);
        Self::new(px(w) as usize, px(h) as usize, px(w) / 390.0, self.fonts)
    }

    /// Enche tudo com um fundo de ecrã.
    pub fn wall(&mut self, id: u8) {
        let light = crate::theme::light();
        match id {
            crate::wall::PLAIN => self.fill(crate::BG),
            crate::wall::PURE => self.fill(crate::theme::FIXED | if light { 0xff_ffff } else { 0 }),
            _ => {
                let pm = crate::wall::get(id, self.pm.width() as usize, self.pm.height() as usize, light);
                self.pm.data_mut().copy_from_slice(pm.data());
            }
        }
    }

    /// Fundo desfocado e escuro, para o que se põe por cima do início ou do
    /// bloqueio. O fundo liso não tem o que desfocar.
    pub fn haze(&mut self, id: u8, keep: u32) {
        if id == crate::wall::PLAIN {
            return self.fill(crate::BG);
        }
        let (w, h) = (self.pm.width(), self.pm.height());
        let glass = crate::wall::glass(id, w, h, crate::theme::map(crate::BG), keep, crate::theme::light());
        self.pm.data_mut().copy_from_slice(glass.data());
    }

    /// Fundo dos menus: a cor da folha ou, se for translúcido, o do início
    /// desfocado. `round` é o raio dos cantos de baixo.
    pub fn menu(&mut self, h: f32, round: f32) {
        let Some((id, keep)) = crate::theme::menu() else {
            return self.rect(0.0, -40.0, 390.0, self.pm.height() as f32 / self.s + 40.0, round, if round > 0.0 { crate::SURFACE } else { crate::SHEET });
        };
        let (w, all) = (self.pm.width(), (h * self.s).round() as u32);
        let glass = crate::wall::glass(id, w, all, crate::theme::map(crate::SHEET), keep, crate::theme::light());
        let n = self.pm.data().len().min(glass.data().len());
        self.pm.data_mut()[..n].copy_from_slice(&glass.data()[..n]);
        let (r, rows) = (round * self.s, self.pm.height() as usize);
        for y in rows - (r as usize).min(rows)..rows {
            let dy = (y as f32 + 0.5 - (rows as f32 - r)).max(0.0);
            for x in 0..r as usize {
                let dx = r - x as f32 - 0.5;
                let k = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
                if k < 1.0 {
                    for x in [x, w as usize - 1 - x] {
                        let o = (y * w as usize + x) * 4;
                        self.pm.data_mut()[o..o + 4].iter_mut().for_each(|v| *v = (*v as f32 * k) as u8);
                    }
                }
            }
        }
    }

    /// Cartão de um ícone ou widget, com a transparência escolhida.
    pub fn tile(&mut self, x: f32, y: f32, w: f32, h: f32) {
        let alpha = crate::theme::tile();
        let Some(p) = Self::rounded(x, y, w, h, crate::theme::radius()).filter(|_| alpha > 0.0) else { return };
        let mut c = color(crate::SURFACE);
        c.set_alpha(alpha);
        let mut paint = Paint { anti_alias: true, ..Default::default() };
        paint.set_color(c);
        self.pm.fill_path(&p, &paint, FillRule::Winding, Transform::from_scale(self.s, self.s), None);
    }

    /// Cola uma imagem com cantos redondos, sem a ampliar.
    pub fn image(&mut self, src: &Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32) {
        let s = self.s;
        let (x, y) = ((x * s).round(), (y * s).round());
        let shader = Pattern::new(src.as_ref(), SpreadMode::Pad, FilterQuality::Nearest, 1.0, Transform::from_translate(x, y));
        let paint = Paint { shader, anti_alias: true, ..Default::default() };
        if let Some(p) = Self::rounded(x, y, w * s, h * s, r * s) {
            self.pm.fill_path(&p, &paint, FillRule::Winding, Transform::identity(), None);
        }
    }

    /// Traço direito de pontas redondas.
    #[allow(clippy::too_many_arguments)]
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, hex: u32) {
        let mut p = PathBuilder::new();
        p.move_to(x1, y1);
        p.line_to(x2, y2);
        if let Some(p) = p.finish() {
            let t = Transform::from_scale(self.s, self.s);
            let st = Stroke { width, line_cap: LineCap::Round, ..Default::default() };
            self.pm.stroke_path(&p, &Self::paint(hex), &st, t, None);
        }
    }

    fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
        let r = r.min(w / 2.0).min(h / 2.0);
        let k = r * 0.5523;
        let (x2, y2) = (x + w, y + h);
        let mut p = PathBuilder::new();
        p.move_to(x + r, y);
        p.line_to(x2 - r, y);
        p.cubic_to(x2 - r + k, y, x2, y + r - k, x2, y + r);
        p.line_to(x2, y2 - r);
        p.cubic_to(x2, y2 - r + k, x2 - r + k, y2, x2 - r, y2);
        p.line_to(x + r, y2);
        p.cubic_to(x + r - k, y2, x, y2 - r + k, x, y2 - r);
        p.line_to(x, y + r);
        p.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        p.close();
        p.finish()
    }

    /// Forma presa ao topo do ecrã, com os cantos de cima abertos para fora,
    /// como se escorresse do recorte. `line` é o contorno.
    #[allow(clippy::too_many_arguments)]
    pub fn drop(&mut self, x: f32, w: f32, h: f32, r: f32, flare: f32, hex: u32, line: u32) {
        let r = r.min(w / 2.0).min(h - flare);
        let (k, f) = (r * 0.5523, flare * 0.5523);
        let x2 = x + w;
        let mut p = PathBuilder::new();
        p.move_to(x - flare, 0.0);
        p.cubic_to(x - flare + f, 0.0, x, flare - f, x, flare);
        p.line_to(x, h - r);
        p.cubic_to(x, h - r + k, x + r - k, h, x + r, h);
        p.line_to(x2 - r, h);
        p.cubic_to(x2 - r + k, h, x2, h - r + k, x2, h - r);
        p.line_to(x2, flare);
        p.cubic_to(x2, flare - f, x2 + flare - f, 0.0, x2 + flare, 0.0);
        let Some(p) = p.finish() else { return };
        let t = Transform::from_scale(self.s, self.s);
        self.pm.fill_path(&p, &Self::paint(hex), FillRule::Winding, t, None);
        self.pm.stroke_path(&p, &Self::paint(line), &Stroke { width: 1.0, ..Default::default() }, t, None);
    }

    fn paint(hex: u32) -> Paint<'static> {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(color(hex));
        p
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hex: u32) {
        // Mais fino do que isto, a conta dos cantos já não serve
        if w.min(h) * self.s >= 4.0 {
            return self.slab(x, y, w, h, r, hex);
        }
        if let Some(p) = Self::rounded(x, y, w, h, r) {
            let t = Transform::from_scale(self.s, self.s);
            self.pm.fill_path(&p, &Self::paint(hex), FillRule::Winding, t, None);
        }
    }

    /// Rectângulo cheio de cantos redondos. Só a borda precisa de contas; o
    /// miolo, que é quase tudo, é encher.
    fn slab(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, hex: u32) {
        let s = self.s;
        let (hw, hh) = (w * s / 2.0, h * s / 2.0);
        let (cx, cy) = (x * s + hw, y * s + hh);
        let r = (r * s).min(hw).min(hh);
        let (pw, ph) = (self.pm.width() as usize, self.pm.height() as usize);
        let hex = crate::theme::map(hex);
        let px = [hex as u8, (hex >> 8) as u8, (hex >> 16) as u8, 255];
        let data = self.pm.data_mut();
        // Quanto de um ponto fica dentro, pela distância à borda
        let cover = |px: usize, dy: f32| {
            let qx = (px as f32 + 0.5 - cx).abs() - hw + r;
            let d = qx.max(0.0).hypot(dy.max(0.0)) + qx.max(dy).min(0.0) - r;
            (0.5 - d).clamp(0.0, 1.0)
        };
        let clip = |v: f32, max: usize| v.clamp(0.0, max as f32) as usize;
        let (left, right) = (clip((cx - hw).floor(), pw), clip((cx + hw).ceil(), pw));
        for gy in clip((cy - hh).floor(), ph)..clip((cy + hh).ceil(), ph) {
            let dy = (gy as f32 + 0.5 - cy).abs() - hh + r;
            let row = &mut data[gy * pw * 4..(gy + 1) * pw * 4];
            // Parte da linha que está toda dentro
            let inset = if dy > 0.0 { r - ((r - 0.5) * (r - 0.5) - dy * dy).max(0.0).sqrt() } else { 0.5 };
            let solid = dy <= r - 0.5;
            let (a, b) = match solid {
                true => (clip((cx - hw + inset).ceil(), pw).max(left), clip((cx + hw - inset).floor(), pw).min(right)),
                false => (right, right),
            };
            let (a, b) = if a < b { (a, b) } else { (right, right) };
            for gx in (left..a).chain(b..right) {
                let k = (cover(gx, dy) * 255.0 + 0.5) as u32;
                if k == 0 {
                    continue;
                }
                for (d, c) in row[gx * 4..gx * 4 + 4].iter_mut().zip(px) {
                    *d = ((c as u32 * k + *d as u32 * (255 - k) + 127) / 255) as u8;
                }
            }
            for d in row[a * 4..b * 4].chunks_exact_mut(4) {
                d.copy_from_slice(&px);
            }
        }
    }

    /// Como `rect`, mas só pinta até `cut` a partir da esquerda.
    #[allow(clippy::too_many_arguments)]
    pub fn rect_clip(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, cut: f32, hex: u32) {
        let t = Transform::from_scale(self.s, self.s);
        let Some(mut mask) = Mask::new(self.pm.width(), self.pm.height()) else { return };
        let Some(clip) = Rect::from_xywh(x, y, cut.max(0.1), h) else { return };
        mask.fill_path(&PathBuilder::from_rect(clip), FillRule::Winding, true, t);
        if let Some(p) = Self::rounded(x, y, w, h, r) {
            self.pm.fill_path(&p, &Self::paint(hex), FillRule::Winding, t, Some(&mask));
        }
    }

    /// Lua de raio `r`. `lit` vai de 0 (nova) a 1 (cheia), a crescer pela direita.
    pub fn moon(&mut self, cx: f32, cy: f32, r: f32, lit: f32, dark: u32, light: u32) {
        self.rect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, dark);
        let k = 0.5523;
        // Sombra: meia elipse que passa do bordo direito ao esquerdo
        let e = r * (1.0 - 2.0 * lit.clamp(0.0, 1.0));
        let mut p = PathBuilder::new();
        p.move_to(cx, cy - r);
        p.cubic_to(cx + r * k, cy - r, cx + r, cy - r * k, cx + r, cy);
        p.cubic_to(cx + r, cy + r * k, cx + r * k, cy + r, cx, cy + r);
        p.cubic_to(cx + e * k, cy + r, cx + e, cy + r * k, cx + e, cy);
        p.cubic_to(cx + e, cy - r * k, cx + e * k, cy - r, cx, cy - r);
        p.close();
        if let Some(p) = p.finish().filter(|_| lit > 0.01) {
            let t = Transform::from_scale(self.s, self.s);
            self.pm.fill_path(&p, &Self::paint(light), FillRule::Winding, t, None);
        }
    }

    /// Arco que começa em cima e roda como os ponteiros; `part` 1 é a volta toda.
    pub fn ring(&mut self, cx: f32, cy: f32, r: f32, width: f32, part: f32, hex: u32) {
        let n = (part.clamp(0.0, 1.0) * (r * 2.0).max(48.0)).ceil() as usize;
        if n == 0 {
            return;
        }
        let mut p = PathBuilder::new();
        p.move_to(cx, cy - r);
        for i in 1..=n {
            let (sin, cos) = (part.min(1.0) * i as f32 / n as f32 * std::f32::consts::TAU).sin_cos();
            p.line_to(cx + r * sin, cy - r * cos);
        }
        if let Some(p) = p.finish() {
            let t = Transform::from_scale(self.s, self.s);
            self.pm.stroke_path(&p, &Self::paint(hex), &Stroke { width, ..Default::default() }, t, None);
        }
    }

    /// Raio cheio, de altura `h`.
    pub fn bolt(&mut self, x: f32, y: f32, h: f32, hex: u32) {
        let mut p = PathBuilder::new();
        let k = h / 10.0;
        p.move_to(x + 4.4 * k, y);
        for (px, py) in [(0.4, 5.7), (3.0, 5.7), (2.3, 10.0), (6.6, 4.1), (3.9, 4.1)] {
            p.line_to(x + px * k, y + py * k);
        }
        p.close();
        if let Some(p) = p.finish() {
            let t = Transform::from_scale(self.s, self.s);
            self.pm.fill_path(&p, &Self::paint(hex), FillRule::Winding, t, None);
        }
    }

    /// Contorno por dentro do retângulo, como no CSS.
    pub fn outline(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, hex: u32) {
        let i = width / 2.0;
        if let Some(p) = Self::rounded(x + i, y + i, w - width, h - width, r - i) {
            let st = Stroke { width, ..Default::default() };
            let t = Transform::from_scale(self.s, self.s);
            self.pm.stroke_path(&p, &Self::paint(hex), &st, t, None);
        }
    }

    /// Caminho SVG numa grelha de 24x24.
    fn svg(svg: &str) -> Option<Path> {
        let bez = BezPath::from_svg(svg).ok()?;
        let mut p = PathBuilder::new();
        for el in bez.elements() {
            match *el {
                PathEl::MoveTo(a) => p.move_to(a.x as f32, a.y as f32),
                PathEl::LineTo(a) => p.line_to(a.x as f32, a.y as f32),
                PathEl::QuadTo(a, b) => p.quad_to(a.x as f32, a.y as f32, b.x as f32, b.y as f32),
                PathEl::CurveTo(a, b, c) => p.cubic_to(
                    a.x as f32, a.y as f32, b.x as f32, b.y as f32, c.x as f32, c.y as f32,
                ),
                PathEl::ClosePath => p.close(),
            }
        }
        p.finish()
    }

    /// Como `icon`, mas cheio.
    pub fn shape(&mut self, svg: &str, x: f32, y: f32, size: f32, hex: u32) {
        let Some(p) = Self::svg(svg) else { return };
        let k = self.s * size / 24.0;
        let t = Transform::from_row(k, 0.0, 0.0, k, x * self.s, y * self.s);
        self.pm.fill_path(&p, &Self::paint(hex), FillRule::Winding, t, None);
    }

    /// Ícone 24x24 em traço, a partir de um caminho SVG.
    pub fn icon(&mut self, svg: &str, x: f32, y: f32, size: f32, hex: u32) {
        let k = self.s * size / 24.0;
        let ((left, fx), (top, fy)) = (quarter(x * self.s), quarter(y * self.s));
        let stamp = cached(Shape::Icon(svg.into(), k.to_bits(), fx, fy), || {
            // Folga à volta para a grossura do traço
            let edge = (k * 2.0).ceil() + 1.0;
            let side = (k * 24.0 + edge * 2.0).ceil() as u32 + 1;
            let mut pm = Pixmap::new(side, side).expect("tamanho inválido");
            if let Some(p) = Self::svg(svg) {
                let st = Stroke { width: 1.7, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
                let t = Transform::from_row(k, 0.0, 0.0, k, edge + fx as f32 / 4.0, edge + fy as f32 / 4.0);
                pm.stroke_path(&p, &Self::paint(0xff_ffff | crate::theme::FIXED), &st, t, None);
            }
            Stamp { left: -edge as i32, top: -edge as i32, w: side as usize, cover: pm.data().chunks_exact(4).map(|p| p[3]).collect() }
        });
        self.stamp(&stamp, left, top, hex);
    }

    /// Cola uma forma com a cor `hex`.
    fn stamp(&mut self, f: &Stamp, x: i32, y: i32, hex: u32) {
        let hex = crate::theme::map(hex);
        let rgb = [hex as u8, (hex >> 8) as u8, (hex >> 16) as u8];
        let (pw, ph) = (self.pm.width() as i32, self.pm.height() as i32);
        let (x, y) = (x + f.left, y + f.top);
        let (from, to) = ((-x).max(0), (f.w as i32).min(pw - x));
        if from >= to {
            return;
        }
        let data = self.pm.data_mut();
        for (r, row) in f.cover.chunks_exact(f.w).enumerate() {
            let gy = y + r as i32;
            if gy < 0 || gy >= ph {
                continue;
            }
            let o = ((gy * pw + x + from) * 4) as usize;
            for (d, &a) in data[o..].chunks_exact_mut(4).zip(&row[from as usize..to as usize]) {
                if a == 0 {
                    continue;
                }
                let a = a as u32;
                for k in 0..3 {
                    d[k] = ((rgb[k] as u32 * a + d[k] as u32 * (255 - a) + 127) / 255) as u8;
                }
                d[3] = (a + d[3] as u32 * (255 - a) / 255) as u8;
            }
        }
    }

    /// Texto centrado na vertical em `cy`. `align`: 0 esquerda, 0.5 centro, 1 direita.
    #[allow(clippy::too_many_arguments)]
    /// Texto da interface, no idioma escolhido.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, t: &str, x: f32, cy: f32, align: f32, size: f32, w: Weight, spacing: f32, hex: u32) {
        self.raw(&crate::lang::tr(t), x, cy, align, size, w, spacing, hex);
    }

    /// Texto de quem usa: notas, nomes de redes. Nunca se traduz.
    #[allow(clippy::too_many_arguments)]
    pub fn raw(&mut self, t: &str, x: f32, cy: f32, align: f32, size: f32, w: Weight, spacing: f32, hex: u32) {
        let fonts = self.fonts;
        let font = &fonts.0[w as usize];
        let px = size * self.s;
        // PxScale mede a altura da linha; o CSS mede o "em"
        let scale = PxScale::from(px * font.height_unscaled() / font.units_per_em().unwrap_or(1000.0));
        let scaled = font.as_scaled(scale);
        let space = spacing * self.s;
        let advance = |c: char| scaled.h_advance(font.glyph_id(c)) + space;
        let mut pen = x * self.s - t.chars().map(advance).sum::<f32>() * align;
        // 0.727: altura das maiúsculas na Inter
        let base = (cy * self.s + px * 0.727 / 2.0).round();
        for c in t.chars() {
            let id = font.glyph_id(c);
            let (left, frac) = quarter(pen);
            pen += advance(c);
            let stamp = cached(Shape::Glyph(w as u8, id.0, px.to_bits(), frac), || {
                let Some(shape) = font.outline_glyph(id.with_scale_and_position(scale, point(frac as f32 / 4.0, 0.0))) else {
                    return Stamp { left: 0, top: 0, w: 1, cover: vec![] };
                };
                let b = shape.px_bounds();
                let w = b.width() as usize;
                let mut cover = vec![0; w * b.height() as usize];
                shape.draw(|x, y, k| {
                    if let Some(c) = cover.get_mut(y as usize * w + x as usize) {
                        *c = (k.clamp(0.0, 1.0) * 255.0) as u8;
                    }
                });
                Stamp { left: b.min.x as i32, top: b.min.y as i32, w: w.max(1), cover }
            });
            self.stamp(&stamp, left, base as i32, hex);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cartao_direto_igual_ao_geral() {
        let fonts = Fonts::load();
        for (x, y, w, h, r) in [(16.0, 20.3, 200.0, 60.0, 22.0), (-30.0, -8.0, 90.0, 70.0, 26.0), (100.2, 40.7, 40.0, 40.0, 20.0), (5.0, 90.0, 20.0, 4.0, 2.0), (50.0, 10.0, 90.0, 50.0, 0.0)] {
            let mut a = Canvas::new(620, 340, 2.77, &fonts);
            a.fill(0x101116 | crate::theme::FIXED);
            let mut b = Canvas::new(620, 340, 2.77, &fonts);
            b.fill(0x101116 | crate::theme::FIXED);
            let hex = 0xe8e4d8 | crate::theme::FIXED;
            a.slab(x, y, w, h, r, hex);
            let p = Canvas::rounded(x, y, w, h, r).unwrap();
            b.pm.fill_path(&p, &Canvas::paint(hex), FillRule::Winding, Transform::from_scale(2.77, 2.77), None);
            let worst = a.pm.data().iter().zip(b.pm.data()).map(|(p, q)| p.abs_diff(*q)).max().unwrap();
            // O geral suaviza a borda em poucos degraus: aí diferem um pouco
            assert!(worst < 56, "{x} {y} {w} {h} {r}: pior {worst}");
        }
    }
}
