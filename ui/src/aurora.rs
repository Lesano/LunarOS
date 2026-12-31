//! Aurora boreal no bloqueio: cortinas de luz que seguem o dedo e, ao abrir,
//! correm o ecrã para cima e para baixo.

use std::time::Instant;

/// Colunas em que a luz se calcula: num ecrã de 1080, uma por cada 4 píxeis
const COLS: usize = 270;
/// Pontos na tabela de cor, de baixo para cima da cortina
const STEPS: usize = 128;
/// Parte da tabela que fica abaixo da linha da cortina, a suavizar a borda
const SOFT: f32 = 0.07;
/// Altura da luz nas bordas quando o ecrã abre, e largura da transição
const TALL: f32 = 210.0;
const FADE: f32 = 14.0;
/// O que as ondas podem subir ou descer
const SWING: f32 = 46.0;

struct Curtain {
    /// Por coluna: linha de baixo e força, de 0 a 256
    base: Vec<f32>,
    force: Vec<u32>,
    tall: f32,
    span: (f32, f32),
}

pub struct Aurora {
    at: (f32, f32),
    from: (f32, f32),
    on: bool,
    level: f32,
    /// Quanto o dedo já andou, de 0 a 1
    lift: f32,
    time: f32,
    last: Instant,
    curtains: Vec<Curtain>,
    /// Borda ondulada e raios da abertura
    wave: Vec<f32>,
    rays: Vec<u32>,
    colors: Vec<[u32; 3]>,
}

/// Raios verticais finos, que passeiam devagar.
fn ray(x: f32, t: f32) -> f32 {
    let a = (x * 0.055 + t * 0.9).sin() * 0.5 + (x * 0.131 - t * 1.3).sin() * 0.3 + (x * 0.37 + t * 2.1).sin() * 0.2;
    (0.62 + 0.5 * a).clamp(0.12, 1.0)
}

fn sway(x: f32, t: f32, n: f32) -> f32 {
    (x * 0.013 + t * 0.7 + n * 2.1).sin() * 26.0 + (x * 0.031 - t * 1.1 + n).sin() * 12.0
}

impl Aurora {
    pub fn new() -> Self {
        // De baixo para cima, em azul, verde e vermelho: verde vivo, turquesa e violeta
        const TINTS: [(f32, [f32; 3]); 5] =
            [(0.0, [190.0, 255.0, 170.0]), (0.12, [140.0, 240.0, 60.0]), (0.42, [200.0, 190.0, 40.0]), (0.75, [235.0, 80.0, 130.0]), (1.0, [200.0, 50.0, 150.0])];
        let colors = (0..STEPS)
            .map(|i| {
                let u = i as f32 / (STEPS - 1) as f32 * (1.0 + SOFT) - SOFT;
                let k = if u < 0.0 { 1.0 + u / SOFT } else { (1.0 - u).powf(1.7) };
                let v = u.max(0.0);
                let j = TINTS.iter().rposition(|t| t.0 <= v).unwrap_or(0).min(TINTS.len() - 2);
                let ((a, ca), (b, cb)) = (TINTS[j], TINTS[j + 1]);
                let t = (v - a) / (b - a);
                std::array::from_fn(|c| ((ca[c] + (cb[c] - ca[c]) * t) * k) as u32)
            })
            .collect();
        let mut a = Self {
            at: (195.0, 400.0), from: (0.0, 0.0), on: false, level: 0.0, lift: 0.0, time: 0.0, last: Instant::now(),
            curtains: vec![], wave: vec![], rays: vec![], colors,
        };
        a.shape();
        a
    }

    /// A luz do arranque, no instante `t`, com a linha de baixo em `y`.
    pub fn rising(t: f32, level: f32, y: f32) -> Self {
        let mut a = Self::new();
        (a.at, a.level, a.lift, a.time) = ((195.0, y + 30.0 * (1.0 - level)), level, level, 2.0 + t * 1.4);
        a.shape();
        a
    }

    pub fn touch(&mut self, p: (f32, f32)) {
        if !self.on {
            self.from = p;
            if !self.moving() {
                (self.last, self.lift) = (Instant::now(), 0.0);
            }
        }
        (self.at, self.on) = (p, true);
    }

    pub fn leave(&mut self) {
        self.on = false;
    }

    pub fn moving(&self) -> bool {
        self.on || self.level > 0.0
    }

    /// `open`: o ecrã está a abrir e as ondas têm de continuar.
    pub fn tick(&mut self, open: bool) -> bool {
        if !self.moving() && !open {
            return false;
        }
        let dt = self.last.elapsed().as_secs_f32().min(0.05);
        self.last = Instant::now();
        self.time += dt;
        let to = if self.on { 1.0 } else { 0.0 };
        self.level += (to - self.level) * (1.0 - (-dt * 6.0).exp());
        if !self.on && self.level < 0.01 {
            self.level = 0.0;
        }
        if self.on {
            let far = (self.at.0 - self.from.0).hypot(self.at.1 - self.from.1);
            self.lift += ((far / 90.0).min(1.0) - self.lift) * (1.0 - (-dt * 9.0).exp());
        }
        self.shape();
        true
    }

    /// Calcula as cortinas uma vez por quadro; pintar uma linha fica barato.
    fn shape(&mut self) {
        let (t, level) = (self.time, self.level);
        let x = |c: usize| (c as f32 + 0.5) * 390.0 / COLS as f32;
        self.wave = (0..COLS).map(|c| sway(x(c), t * 1.6, 0.0)).collect();
        self.rays = (0..COLS).map(|c| (ray(x(c), t * 1.6) * 256.0) as u32).collect();
        self.curtains.clear();
        if level <= 0.0 {
            return;
        }
        for i in 0..3 {
            let n = i as f32;
            let tall = [250.0, 200.0, 310.0][i] * (0.45 + 0.55 * self.lift);
            let up = [0.0, 58.0, -44.0][i] * (0.3 + 0.7 * self.lift);
            let power = [1.0, 0.6, 0.5][i] * level * (0.35 + 0.65 * self.lift);
            let base: Vec<f32> = (0..COLS)
                .map(|c| {
                    // A cortina dobra-se um pouco debaixo do dedo
                    let d = (x(c) - self.at.0) / 70.0;
                    self.at.1 + 24.0 - up + sway(x(c), t, n * 1.7) + 26.0 / (1.0 + d * d)
                })
                .collect();
            let force = (0..COLS)
                .map(|c| {
                    let d = (x(c) - self.at.0) / (150.0 + 160.0 * self.lift);
                    (ray(x(c) + n * 83.0, t) * power / (1.0 + d * d) * 256.0) as u32
                })
                .collect();
            let span = base.iter().fold((f32::MAX, f32::MIN), |s, &b| (s.0.min(b), s.1.max(b)));
            self.curtains.push(Curtain { base, force, tall, span: (span.0 - tall, span.1 + tall * SOFT) });
        }
    }

    /// Junta a uma coluna a luz de uma cortina com a linha em `base`.
    fn light(&self, sum: &mut [u32; 3], base: f32, py: f32, tall: f32, force: u32) {
        let u = ((base - py) / tall + SOFT) * ((STEPS - 1) as f32 / (1.0 + SOFT));
        if u >= 0.0 {
            if let Some(c) = self.colors.get(u as usize) {
                (0..3).for_each(|i| sum[i] += c[i] * force >> 8);
            }
        }
    }

    /// Passa a luz das colunas para os píxeis, por cima do que lá está.
    fn put(dst: &mut [u8], cols: &[[u32; 3]; COLS]) {
        let n = (dst.len() / 4).div_ceil(COLS) * 4;
        for (d, c) in dst.chunks_mut(n).zip(cols) {
            let k = c[0].max(c[1]).max(c[2]).min(255);
            if k == 0 {
                continue;
            }
            let (c, inv) = (c.map(|v| v.min(255) as u16), 256 - k as u16);
            for p in d.chunks_exact_mut(4) {
                for i in 0..3 {
                    p[i] = (c[i] + (p[i] as u16 * inv >> 8)).min(255) as u8;
                }
            }
        }
    }

    /// Cortinas por cima de uma linha do bloqueio.
    pub fn row(&self, y: usize, dst: &mut [u8], s: f32) {
        let py = (y as f32 + 0.5) / s;
        let mut cols = [[0; 3]; COLS];
        let mut any = false;
        for c in self.curtains.iter().filter(|c| py >= c.span.0 && py <= c.span.1) {
            any = true;
            for (i, sum) in cols.iter_mut().enumerate() {
                self.light(sum, c.base[i], py, c.tall, c.force[i]);
            }
        }
        if any {
            Self::put(dst, &cols);
        }
    }

    /// O bloqueio abre-se na altura do dedo. Devolve as linhas do meio das
    /// duas bordas, a de cima e a de baixo.
    fn edges(eye: f32, q: f32, h: f32) -> (f32, f32) {
        // Fechado, as bordas cruzam-se; aberto, saíram as duas com as ondas
        let out = SWING + FADE;
        (eye + out - q * (eye + 2.0 * out), eye - out + q * (h - eye + 2.0 * out + TALL * SOFT))
    }

    /// A linha está toda tapada (`Some(true)`), toda aberta (`Some(false)`),
    /// ou tem de se misturar?
    pub fn plain(y: f32, eye: f32, q: f32, h: f32) -> Option<bool> {
        let (up, down) = Self::edges(eye, q, h);
        if q <= 0.0 || y < up - SWING - TALL || y > down + SWING + FADE + TALL * SOFT {
            return Some(true);
        }
        (q >= 1.0 || y > up + SWING + FADE + TALL * SOFT && y < down - SWING - FADE - TALL).then_some(false)
    }

    /// Que ecrã se vê nesta linha, por baixo da luz: só o bloqueio
    /// (`Some(true)`), só o que ele tapava, ou os dois misturados.
    pub fn side(y: f32, eye: f32, q: f32, h: f32) -> Option<bool> {
        let (up, down) = Self::edges(eye, q, h);
        if y < up - SWING || y > down + SWING {
            return Some(true);
        }
        (y > up + SWING + FADE && y < down - SWING - FADE).then_some(false)
    }

    /// Só a luz das bordas, por cima de uma linha já pintada.
    pub fn glow_row(&self, y: usize, dst: &mut [u8], eye: f32, q: f32, h: f32, s: f32) {
        let py = (y as f32 + 0.5) / s;
        let (up, down) = Self::edges(eye, q, h);
        let glow = ((q * 7.0).min(1.0) * (1.0 - q).max(0.0).powf(0.6) * 256.0) as u32;
        let near = |e: f32| py > e - SWING - TALL && py < e + SWING + TALL * SOFT;
        let mut cols = [[0; 3]; COLS];
        if near(up) {
            for (i, c) in cols.iter_mut().enumerate() {
                self.light(c, up + self.wave[i], py, TALL, self.rays[i] * glow >> 8);
            }
        }
        if near(down) {
            for (i, c) in cols.iter_mut().enumerate() {
                self.light(c, down + self.wave[COLS - 1 - i], py, TALL, self.rays[i] * glow >> 8);
            }
        }
        Self::put(dst, &cols);
    }

    /// Abre o bloqueio (`lock`) sobre `dst`, que já tem o que está por baixo.
    pub fn open_row(&self, y: usize, dst: &mut [u8], lock: &[u8], eye: f32, q: f32, h: f32, s: f32) {
        let py = (y as f32 + 0.5) / s;
        let (up, down) = Self::edges(eye, q, h);
        let n = (dst.len() / 4).div_ceil(COLS) * 4;
        for (i, (d, l)) in dst.chunks_mut(n).zip(lock.chunks(n)).enumerate() {
            let (a, b) = (up + self.wave[i], down + self.wave[COLS - 1 - i]);
            let k = ((py - a) / FADE).min((b - py) / FADE).clamp(0.0, 1.0);
            if k <= 0.0 {
                d.copy_from_slice(l);
            } else if k < 1.0 {
                let k = (k * 256.0) as u16;
                for (d, l) in d.iter_mut().zip(l) {
                    *d = ((*d as u16 * k + *l as u16 * (256 - k)) >> 8) as u8;
                }
            }
        }
        self.glow_row(y, dst, eye, q, h, s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segue_o_dedo_e_apaga_se() {
        let mut a = Aurora::new();
        let light = |a: &Aurora| -> u64 {
            (0..823).map(|y| { let mut d = vec![0u8; 1560]; a.row(y, &mut d, 1.0); d.iter().map(|&v| v as u64).sum::<u64>() }).sum()
        };
        assert_eq!(light(&a), 0);
        a.touch((100.0, 500.0));
        a.level = 1.0;
        a.shape();
        let little = light(&a);
        a.lift = 1.0;
        a.shape();
        assert!(little > 0 && light(&a) > little * 2);
        a.leave();
        a.level = 0.005;
        a.tick(false);
        assert!(!a.moving() && light(&a) == 0);
    }

    #[test]
    fn ondas_dentro_do_previsto() {
        assert!((0..4000).all(|i| sway((i % 390) as f32, i as f32 * 0.07, 0.0).abs() < SWING - 6.0));
    }

    #[test]
    fn abre_por_inteiro() {
        let a = Aurora::new();
        let lock = vec![200u8; 390 * 4];
        for eye in [20.0, 411.0, 800.0] {
            for y in 0..823 {
                for (q, want) in [(0.0, 200), (1.0, 10)] {
                    let mut d = vec![10u8; 390 * 4];
                    a.open_row(y, &mut d, &lock, eye, q, 823.0, 1.0);
                    assert!(d.chunks(4).all(|p| p[..3] == [want; 3]), "{eye} {y} {q}");
                }
                // O atalho tem de dar o mesmo que a conta toda
                for q in [0.2, 0.5, 0.8] {
                    if let Some(shut) = Aurora::side(y as f32 + 0.5, eye, q, 823.0) {
                        let mut d = vec![10u8; 390 * 4];
                        a.open_row(y, &mut d, &lock, eye, q, 823.0, 1.0);
                        let mut e = vec![if shut { 200u8 } else { 10 }; 390 * 4];
                        a.glow_row(y, &mut e, eye, q, 823.0, 1.0);
                        assert!(d == e, "{eye} {y} {q}");
                    }
                    if let Some(shut) = Aurora::plain(y as f32 + 0.5, eye, q, 823.0) {
                        let mut d = vec![10u8; 390 * 4];
                        a.open_row(y, &mut d, &lock, eye, q, 823.0, 1.0);
                        let want = if shut { 200 } else { 10 };
                        assert!(d.chunks(4).all(|p| p[..3].iter().all(|&v| (v as i32 - want).abs() < 4)), "{eye} {y} {q}");
                    }
                }
            }
        }
    }
}
