//! Desenho em coordenadas do design (390 de largura), ampliado para a tela.

use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use kurbo::{BezPath, PathEl};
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
        if let Some(p) = Self::rounded(x, y, w, h, r) {
            let t = Transform::from_scale(self.s, self.s);
            self.pm.fill_path(&p, &Self::paint(hex), FillRule::Winding, t, None);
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
        let Some(p) = Self::svg(svg) else { return };
        let st = Stroke {
            width: 1.7,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        let k = self.s * size / 24.0;
        let t = Transform::from_row(k, 0.0, 0.0, k, x * self.s, y * self.s);
        self.pm.stroke_path(&p, &Self::paint(hex), &st, t, None);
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
        let advance = |c: char| scaled.h_advance(font.glyph_id(c)) + spacing * self.s;
        let mut pen = x * self.s - t.chars().map(advance).sum::<f32>() * align;
        // 0.727: altura das maiúsculas na Inter
        let base = (cy * self.s + px * 0.727 / 2.0).round();
        let hex = crate::theme::map(hex);
        let rgb = [hex as u8, (hex >> 8) as u8, (hex >> 16) as u8];
        let (pw, ph) = (self.pm.width() as i32, self.pm.height() as i32);
        let data = self.pm.data_mut();
        for c in t.chars() {
            let glyph = font.glyph_id(c).with_scale_and_position(scale, point(pen, base));
            pen += advance(c);
            let Some(shape) = font.outline_glyph(glyph) else { continue };
            let b = shape.px_bounds();
            let (left, top) = (b.min.x as i32, b.min.y as i32);
            shape.draw(|gx, gy, cover| {
                let (gx, gy) = (left + gx as i32, top + gy as i32);
                if gx < 0 || gy < 0 || gx >= pw || gy >= ph {
                    return;
                }
                let a = (cover.clamp(0.0, 1.0) * 255.0) as u32;
                let o = ((gy * pw + gx) * 4) as usize;
                for k in 0..3 {
                    let d = data[o + k] as u32;
                    data[o + k] = ((rgb[k] as u32 * a + d * (255 - a) + 127) / 255) as u8;
                }
                data[o + 3] = (a + data[o + 3] as u32 * (255 - a) / 255) as u8;
            });
        }
    }
}
