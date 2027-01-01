//! Molas para as animações.

use crate::theme;
use std::cell::Cell;
use std::time::Instant;

/// Um quadro do ecrã, em segundos
const FRAME: f32 = 1.0 / 60.0;

thread_local! {
    static BEAT: Cell<(Option<Instant>, f32)> = const { Cell::new((None, FRAME)) };
}

/// Marca o princípio de um quadro. `moving`: o anterior já fazia parte de uma
/// animação. O primeiro conta sempre como um quadro normal e um atrasado conta
/// no máximo como `most`: a animação espera, em vez de saltar.
pub fn beat(moving: bool, most: f32) {
    let now = Instant::now();
    BEAT.with(|b| {
        let dt = b.get().0.filter(|_| moving).map_or(FRAME, |last| (now - last).as_secs_f32().min(most * FRAME));
        b.set((Some(now), dt));
    });
}

/// Quanto tempo avança este quadro.
pub fn dt() -> f32 {
    BEAT.with(|b| b.get().1)
}

/// Valor que o dedo arrasta e que, largado, desliza até ao destino com a
/// velocidade que levava. Nunca passa do ponto.
pub struct Glide {
    pub x: f32,
    v: f32,
    to: f32,
    /// Rapidez: a 20, chega em cerca de um terço de segundo
    pub pace: f32,
    /// Distância que já não se vê
    near: f32,
    pub moving: bool,
    /// Onde o dedo estava, e quando, para medir a velocidade
    held: Option<(f32, Instant)>,
}

impl Glide {
    pub fn new(pace: f32, near: f32) -> Self {
        Self { x: 0.0, v: 0.0, to: 0.0, pace, near, moving: false, held: None }
    }

    /// Segue o dedo.
    pub fn hold(&mut self, x: f32) {
        self.moving = false;
        self.x = x;
        match self.held {
            Some((was, at)) => {
                let dt = at.elapsed().as_secs_f32();
                // Vários toques de uma vez contam juntos no quadro seguinte
                if dt >= 0.004 {
                    let v = (x - was) / dt;
                    self.v = if dt > 0.06 { v } else { self.v * 0.4 + v * 0.6 };
                    self.held = Some((x, Instant::now()));
                }
            }
            None => (self.v, self.held) = (0.0, Some((x, Instant::now()))),
        }
    }

    /// Fica em `x`, parado.
    pub fn set(&mut self, x: f32) {
        (self.x, self.to, self.v, self.held, self.moving) = (x, x, 0.0, None, false);
    }

    /// Velocidade a que vai; o dedo que parou antes de largar não a tem.
    pub fn speed(&self) -> f32 {
        if self.held.is_some_and(|h| h.1.elapsed().as_secs_f32() > 0.06) { 0.0 } else { self.v }
    }

    pub fn go(&mut self, to: f32) {
        self.v = self.speed();
        (self.to, self.held, self.moving) = (to, None, true);
        // Mais depressa do que isto passava do ponto
        let most = self.pace * (to - self.x).abs();
        if self.v * (to - self.x) > 0.0 {
            self.v = self.v.clamp(-most, most);
        }
    }

    /// Avança um quadro; devolve se algo mudou.
    pub fn tick(&mut self, dt: f32) -> bool {
        if !self.moving {
            return false;
        }
        // Mola amortecida ao ponto crítico, pela solução exacta
        let d = self.x - self.to;
        let c = self.v + self.pace * d;
        let e = (-self.pace * dt).exp();
        self.x = self.to + (d + c * dt) * e;
        self.v = (self.v - self.pace * c * dt) * e;
        if (self.x - self.to).abs() < self.near && self.v.abs() < self.near * self.pace {
            self.set(self.to);
        }
        true
    }
}

/// Vai até `to` com inércia, e retoma do sítio e da velocidade em que estava
/// quando o destino muda a meio.
pub struct Spring {
    pub x: f32,
    pub v: f32,
    pub to: f32,
    stiff: f32,
    damp: f32,
}

impl Spring {
    /// `bounce`: 0 encosta sem passar do ponto, 1 nunca mais pára
    pub fn new(stiff: f32, bounce: f32) -> Self {
        Self { x: 0.0, v: 0.0, to: 0.0, stiff, damp: 2.0 * stiff.sqrt() * (1.0 - bounce) }
    }

    /// Já parada em `x`.
    pub fn at(mut self, x: f32) -> Self {
        (self.x, self.to) = (x, x);
        self
    }

    pub fn step(&mut self, dt: f32) {
        // Passos curtos: um quadro atrasado não a faz disparar
        let n = (dt / 0.002).ceil().max(1.0);
        let dt = dt / n;
        for _ in 0..n as i32 {
            self.v += ((self.to - self.x) * self.stiff - self.v * self.damp) * dt;
            self.x += self.v * dt;
        }
        if (self.to - self.x).abs() < 0.002 && self.v.abs() < 0.02 {
            (self.x, self.v) = (self.to, 0.0);
        }
    }

    pub fn still(&self) -> bool {
        self.x == self.to && self.v == 0.0
    }
}

/// Cor entre `a` e `b`, já no modo claro ou escuro.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let (a, b) = (theme::map(a), theme::map(b));
    let t = t.clamp(0.0, 1.0);
    [16, 8, 0].iter().fold(theme::FIXED, |c, sh| {
        let (a, b) = ((a >> sh & 255) as f32, (b >> sh & 255) as f32);
        c | ((a + (b - a) * t).round() as u32) << sh
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desliza_sem_passar_do_ponto() {
        for (from, v) in [(0.0, 0.0), (0.3, 4.0), (0.3, -6.0), (0.9, 500.0)] {
            let mut g = Glide::new(20.0, 0.001);
            (g.x, g.v) = (from, v);
            g.go(1.0);
            let (mut n, mut was) = (0, g.x);
            while g.tick(FRAME) && g.moving {
                // Nunca salta: de um quadro para o outro anda pouco
                assert!(g.x <= 1.0001 && (g.x - was).abs() < 0.25, "de {from} a {v}: {was} -> {}", g.x);
                (n, was) = (n + 1, g.x);
            }
            assert!(g.x == 1.0 && n > 3 && n < 40, "{n} quadros");
        }
        let mut g = Glide::new(20.0, 0.001);
        assert!(!g.tick(FRAME));
        g.hold(0.5);
        assert_eq!((g.x, g.speed()), (0.5, 0.0));
    }

    #[test]
    fn quadro_atrasado_nao_salta() {
        beat(false, 2.0);
        assert_eq!(dt(), FRAME);
        std::thread::sleep(std::time::Duration::from_millis(60));
        beat(true, 2.0);
        assert_eq!(dt(), 2.0 * FRAME);
    }

    #[test]
    fn mola_passa_do_ponto_e_assenta() {
        for dt in [0.004, 0.0166, 0.05] {
            let mut s = Spring::new(330.0, 0.42);
            s.to = 1.0;
            let (mut max, mut t) = (0.0f32, 0.0);
            while !s.still() && t < 3.0 {
                s.step(dt);
                t += dt;
                max = max.max(s.x);
            }
            assert!(max > 1.05 && max < 1.2 && t < 1.0, "dt {dt}: máximo {max}, {t} s");
        }
        assert_eq!((mix(0x000000, 0xffffff, 1.0), mix(0x102030, 0x102030, 0.4)), (0x1ffffff, 0x1102030));
    }
}
