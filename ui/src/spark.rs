//! Luz que segue o dedo no bloqueio: raios de sol ou bolhas de cor.

use std::time::Instant;

/// Do violeta ao dourado, como a luz num prisma.
const COLORS: [u32; 6] = [0x8b5cf6, 0x3b9dff, 0x2dd4bf, 0x9be15d, 0xffc94d, 0xff6b9d];
/// Alcance dos raios, em unidades do design
const REACH: f32 = 190.0;
/// Segundos que uma bolha dura
const LIFE: f32 = 0.9;
/// Ondas: duração em segundos, velocidade, largura e força
const WAVE: f32 = 1.3;
const SPEED: f32 = 330.0;
const THICK: f32 = 30.0;
const PULL: f32 = 13.0;
/// Pontos nas tabelas de ondas e de abertura
const STEPS: usize = 128;
/// Largura da borda de luz quando o bloqueio se abre
const EDGE: f32 = 80.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Rays,
    Colors,
    Water,
}

/// Anel de água a alargar.
struct Wave {
    x: f32,
    y: f32,
    age: f32,
    /// Do lado de fora ao de dentro do anel: desvio e brilho
    shape: Vec<(f32, i32)>,
}

struct Dot {
    x: f32,
    y: f32,
    size: f32,
    color: u32,
    age: f32,
}

pub struct Spark {
    kind: Kind,
    at: (f32, f32),
    on: bool,
    level: f32,
    dots: Vec<Dot>,
    waves: Vec<Wave>,
    count: u32,
    /// Lado, em píxeis, e desenho do sol
    sun: Option<(usize, Vec<u8>)>,
    last: Instant,
}

impl Wave {
    /// Prepara o desvio e o brilho ao longo do anel, para não os calcular por píxel.
    fn bend(&mut self) {
        let force = (1.0 - self.age).max(0.0).powi(2);
        self.shape = (0..STEPS)
            .map(|i| {
                let t = i as f32 / (STEPS - 1) as f32 * 2.0 - 1.0;
                // Uma ondulação inteira, a zero nas duas pontas
                let bump = t * (1.0 - t * t) * 2.6 * force;
                (bump * PULL, (bump * 62.0) as i32)
            })
            .collect();
    }
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// Cor entre as da paleta, de 0 a 1.
fn color(t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) * (COLORS.len() - 1) as f32;
    let i = (t as usize).min(COLORS.len() - 2);
    let (a, b) = (COLORS[i].to_le_bytes(), COLORS[i + 1].to_le_bytes());
    std::array::from_fn(|c| mix(a[c] as f32, b[c] as f32, t - i as f32))
}


impl Spark {
    pub fn new() -> Self {
        Self { sun: None, kind: Kind::Rays, at: (0.0, 0.0), on: false, level: 0.0, dots: vec![], waves: vec![], count: 0, last: Instant::now() }
    }

    /// O dedo tocou ou mexeu-se.
    pub fn touch(&mut self, kind: Kind, p: (f32, f32)) {
        let moved = (p.0 - self.at.0).hypot(p.1 - self.at.1);
        if !self.on {
            self.last = Instant::now();
        }
        if kind == Kind::Rays || !self.on || moved > if kind == Kind::Water { 48.0 } else { 13.0 } {
            if kind == Kind::Colors {
                self.drop_dot(p);
            }
            if kind == Kind::Water {
                if self.waves.len() >= 3 {
                    self.waves.remove(0);
                }
                self.waves.push(Wave { x: p.0, y: p.1, age: 0.0, shape: vec![] });
            }
            self.at = p;
        }
        (self.kind, self.on) = (kind, true);
    }

    fn drop_dot(&mut self, p: (f32, f32)) {
        self.count = self.count.wrapping_add(1);
        let n = self.count.wrapping_mul(0x9e37_79b1);
        let n = (n ^ n >> 15).wrapping_mul(0x2c1b_3c6d);
        let part = |s: u32| (n >> s & 0xff) as f32 / 255.0;
        if self.dots.len() >= 26 {
            self.dots.remove(0);
        }
        self.dots.push(Dot {
            x: p.0 + (part(0) - 0.5) * 44.0,
            y: p.1 + (part(8) - 0.5) * 44.0,
            size: 20.0 + 34.0 * part(16),
            color: COLORS[self.count as usize % COLORS.len()],
            age: 0.0,
        });
    }

    pub fn leave(&mut self) {
        self.on = false;
    }

    pub fn moving(&self) -> bool {
        self.on || self.level > 0.0 || !self.dots.is_empty() || !self.waves.is_empty()
    }

    pub fn tick(&mut self) -> bool {
        if !self.moving() {
            return false;
        }
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        let to = if self.on { 1.0 } else { 0.0 };
        self.level += (to - self.level) * (1.0 - (-dt * 11.0).exp());
        if !self.on && self.level < 0.01 {
            self.level = 0.0;
        }
        self.dots.iter_mut().for_each(|d| d.age += dt / LIFE);
        self.dots.retain(|d| d.age < 1.0);
        self.waves.iter_mut().for_each(|w| {
            w.age += dt / WAVE;
            w.bend();
        });
        self.waves.retain(|w| w.age < 1.0);
        true
    }

    /// Ondula uma linha: cada ponto vai buscar a imagem `src`, do ecrã
    /// inteiro, um pouco ao lado, como através da água.
    pub fn water_row(&self, y: usize, dst: &mut [u8], src: &[u8], s: f32) {
        let (n, py) = (dst.len(), (y as f32 + 0.5) / s);
        let (w, h, back) = (n / 4, src.len() / n, 1.0 / s);
        for v in &self.waves {
            let (r, dy) = (v.age * WAVE * SPEED, py - v.y);
            if dy.abs() >= r + THICK {
                continue;
            }
            let half = ((r + THICK).powi(2) - dy * dy).sqrt();
            let hole = ((r - THICK).max(0.0).powi(2) - dy * dy).max(0.0).sqrt();
            let px = |x: f32| ((x * s).max(0.0) as usize).min(w);
            for (a, b) in [(px(v.x - half), px(v.x - hole)), (px(v.x + hole), px(v.x + half))] {
                for i in (a..b).step_by(2) {
                    let dx = (i as f32 + 1.0) * back - v.x;
                    let d = (dx * dx + dy * dy).sqrt().max(0.5);
                    let at = (d - r + THICK) * (STEPS - 1) as f32 / (2.0 * THICK);
                    let Some(&(push, shine)) = v.shape.get(at.max(0.0) as usize) else { continue };
                    let push = push * s / d;
                    let sx = (i as f32 + dx * push).clamp(0.0, w as f32 - 2.0) as usize;
                    let sy = (y as f32 + dy * push).clamp(0.0, h as f32 - 1.0) as usize;
                    let from = (sy * w + sx) * 4;
                    let m = (b - i).min(2) * 4;
                    let to = &mut dst[i * 4..i * 4 + m];
                    to.copy_from_slice(&src[from..from + m]);
                    let (glow, k) = if shine > 0 { ([255, 236, 214], shine) } else { ([90, 60, 30], -shine) };
                    for p in to.chunks_exact_mut(4) {
                        for c in 0..3 {
                            p[c] = (p[c] as i32 + ((glow[c] - p[c] as i32) * k >> 8)) as u8;
                        }
                    }
                }
            }
        }
    }

    /// Pinta a luz por cima de uma linha; `s` é a escala do ecrã.
    pub fn row(&self, y: usize, dst: &mut [u8], s: f32) {
        let yy = y;
        let py = (y as f32 + 0.5) / s;
        let w = dst.len() / 4;
        let span = |x: f32, half: f32| (((x - half) * s).max(0.0) as usize, (((x + half) * s).max(0.0) as usize).min(w));
        // Um disco com a borda mais viva do que o meio
        let mut disc = |x: f32, y: f32, r: f32, c: u32, k: f32| {
            let dy = py - y;
            if dy.abs() >= r || k <= 0.0 {
                return;
            }
            let c = c.to_le_bytes().map(i32::from);
            let (a, b) = span(x, (r * r - dy * dy).sqrt());
            let (step, dy2) = (1.0 / s, dy * dy);
            let small = 1.0 / (r * r);
            for (i, p) in dst[a * 4..b.max(a) * 4].chunks_exact_mut(4).enumerate() {
                let dx = ((a + i) as f32 + 0.5) * step - x;
                let d = (dx * dx + dy2) * small;
                let soft = ((1.0 - d) * r * 0.5).min(1.0);
                let k = (k * 256.0 * (0.62 + 0.38 * d * d) * soft).max(0.0) as i32;
                for i in 0..3 {
                    p[i] = (p[i] as i32 + ((c[i] - p[i] as i32) * k >> 8)) as u8;
                }
            }
        };
        for d in &self.dots {
            let grow = 1.0 - (1.0 - d.age).powi(3);
            disc(d.x, d.y, d.size * (0.45 + 0.75 * grow), d.color, 0.6 * (1.0 - d.age).powf(1.3));
        }
        if self.kind != Kind::Rays || self.level <= 0.0 {
            return;
        }
        let (x, y) = self.at;
        // Reflexos da lente, na linha que passa pelo meio do ecrã
        let mid = (195.0, 411.0);
        for (i, (t, r)) in [(0.45, 13.0), (0.8, 26.0), (1.25, 17.0), (1.6, 40.0)].into_iter().enumerate() {
            disc(x + (mid.0 - x) * t, y + (mid.1 - y) * t, r, COLORS[(i * 2 + 1) % 6], 0.2 * self.level);
        }
        let Some((side, sun)) = &self.sun else { return };
        let (left, top) = (((x - REACH) * s) as isize, ((y - REACH) * s) as isize);
        let r = yy as isize - top;
        if r < 0 || r >= *side as isize {
            return;
        }
        let (a, b) = (left.max(0), (left + *side as isize).min(w as isize));
        if a < b {
            let from = (r as usize * side + (a - left) as usize) * 4;
            let n = (b - a) as usize * 4;
            crate::lay(&mut dst[a as usize * 4..b as usize * 4], &sun[from..from + n], (self.level * 256.0) as u16);
        }
    }

    pub fn ready(&self) -> bool {
        self.sun.is_some()
    }

    /// Desenha o sol uma vez; depois só se pousa debaixo do dedo.
    pub fn prepare(&mut self, s: f32) {
        let ray = |t: f32| ((t * 6.0).cos() * 0.5 + (t * 11.0 + 1.3).cos() * 0.3 + (t * 17.0 + 4.0).cos() * 0.2).max(0.0);
        let side = (2.0 * REACH * s) as usize;
        let mut sun = vec![0; side * side * 4];
        let mid = side as f32 / 2.0;
        for (i, p) in sun.chunks_exact_mut(4).enumerate() {
            let (dx, dy) = ((i % side) as f32 + 0.5 - mid, (i / side) as f32 + 0.5 - mid);
            let d = dx.hypot(dy) / mid;
            if d >= 1.0 {
                continue;
            }
            let (near, ray) = (1.0 - d, ray(dy.atan2(dx)));
            let warm = (d * 2.4).min(1.0);
            let light = [mix(255.0, 150.0, warm), mix(255.0, 214.0, warm), 255.0];
            let k = (near.powi(6) * 0.95 + near * near * (0.16 + 0.6 * ray)).min(1.0);
            // Anel de arco-íris à volta
            let halo = (1.0 - ((d - 0.66) / 0.09).abs()).max(0.0) * (0.12 + 0.2 * ray);
            let ring = color((d - 0.57) / 0.18);
            for c in 0..3 {
                p[c] = (light[c] * k * (1.0 - halo) + ring[c] * halo) as u8;
            }
            p[3] = ((1.0 - (1.0 - k) * (1.0 - halo)) * 255.0).ceil() as u8;
        }
        self.sun = Some((side, sun));
    }
}

/// Raios, em unidades, entre os quais o bloqueio se desfaz em luz.
pub fn edge(eye: (f32, f32), q: f32, w: f32, h: f32) -> (f32, f32) {
    let far = eye.0.max(w - eye.0).hypot(eye.1.max(h - eye.1));
    let r = q * (far + EDGE);
    (r - EDGE, r)
}

/// O bloqueio (`lock`) abre-se em luz a partir de `eye` e mostra `dst`.
/// `q` vai de 0, fechado, a 1.
pub fn open_row(kind: Kind, y: usize, dst: &mut [u8], lock: &[u8], eye: (f32, f32), q: f32, h: f32, s: f32) {
    let (dy, w) = ((y as f32 + 0.5) / s - eye.1, dst.len() / 4);
    let (_, r) = edge(eye, q, w as f32 / s, h);
    let strong = (1.0 - q).max(0.0).sqrt();
    // Mistura já feita para cada ponto da borda: bloqueio, fundo e luz
    let table: [[u32; 5]; STEPS] = std::array::from_fn(|i| {
        let k = i as f32 / (STEPS - 1) as f32;
        let c = match kind {
            Kind::Colors => color(k),
            Kind::Rays => [mix(170.0, 245.0, k), mix(222.0, 252.0, k), 255.0],
            Kind::Water => [255.0, mix(170.0, 240.0, k), mix(70.0, 220.0, k)],
        };
        let t = 4.0 * k * (1.0 - k) * 0.85 * strong;
        let f = |v: f32| (v * 256.0) as u32;
        [f((1.0 - k) * (1.0 - t)), f(k * (1.0 - t)), f(c[0] * t), f(c[1] * t), f(c[2] * t)]
    });
    let half = |r: f32| if r > dy.abs() { (r * r - dy * dy).sqrt() } else { 0.0 };
    let px = |x: f32| ((x * s).max(0.0) as usize).min(w);
    let (out, clear) = (half(r), half(r - EDGE));
    let (a, b) = (px(eye.0 - out), px(eye.0 + out));
    dst[..a * 4].copy_from_slice(&lock[..a * 4]);
    dst[b * 4..].copy_from_slice(&lock[b * 4..]);
    let (c, d) = if clear > 0.0 { (px(eye.0 - clear), px(eye.0 + clear)) } else { (b, b) };
    let back = 1.0 / s;
    for (a, b) in [(a, c), (d, b)] {
        // A luz é suave: uma conta serve dois píxeis
        for i in (a..b).step_by(2) {
            let dx = (i as f32 + 1.0) * back - eye.0;
            let k = (r - (dx * dx + dy * dy).sqrt()) * ((STEPS - 1) as f32 / EDGE);
            let m = table[(k.max(0.0) as usize).min(STEPS - 1)];
            let to = (i + 2).min(b) * 4;
            for (d, l) in dst[i * 4..to].chunks_exact_mut(4).zip(lock[i * 4..to].chunks_exact(4)) {
                for c in 0..3 {
                    d[c] = ((l[c] as u32 * m[0] + d[c] as u32 * m[1] + m[2 + c]) >> 8) as u8;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agua_mexe_e_para() {
        let src: Vec<u8> = (0..390 * 823).flat_map(|i| [(i % 251) as u8, (i / 390 % 256) as u8, 9, 255]).collect();
        let mut s = Spark::new();
        s.touch(Kind::Water, (3.0, 3.0));
        s.touch(Kind::Water, (380.0, 815.0));
        s.waves.iter_mut().for_each(|w| {
            w.age = 0.4;
            w.bend();
        });
        let mut moved = false;
        for y in 0..823 {
            let from = &src[y * 1560..(y + 1) * 1560];
            let mut d = from.to_vec();
            s.water_row(y, &mut d, &src, 1.0);
            moved |= d != from;
        }
        assert!(moved);
        s.waves.iter_mut().for_each(|w| w.age = 1.0);
        s.leave();
        s.level = 0.0;
        s.tick();
        assert!(!s.moving());
    }

    #[test]
    fn abre_por_inteiro() {
        let lock = vec![200u8; 390 * 4];
        for kind in [Kind::Rays, Kind::Colors, Kind::Water] {
            for y in [0, 400, 822] {
                let mut d = vec![10u8; 390 * 4];
                open_row(kind, y, &mut d, &lock, (300.0, 700.0), 0.0, 823.0, 1.0);
                assert!(d.chunks(4).all(|p| p[..3] == [200; 3]));
                let mut d = vec![10u8; 390 * 4];
                open_row(kind, y, &mut d, &lock, (300.0, 700.0), 1.0, 823.0, 1.0);
                assert!(d.iter().all(|&v| v == 10));
            }
        }
    }

    #[test]
    fn luz_apaga_se() {
        let mut s = Spark::new();
        s.prepare(1.0);
        for kind in [Kind::Rays, Kind::Colors] {
            s.touch(kind, (100.0, 100.0));
            s.level = 1.0;
            // A bolha nasce um pouco ao lado do dedo
            assert!((60..140).any(|y| {
                let mut d = vec![0u8; 390 * 4];
                s.row(y, &mut d, 1.0);
                d.iter().any(|&v| v > 20)
            }));
            s.leave();
            s.level = 0.005;
            s.dots.iter_mut().for_each(|d| d.age = 1.0);
            s.tick();
            assert!(!s.moving());
        }
    }
}
