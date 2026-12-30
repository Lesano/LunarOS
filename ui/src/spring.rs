//! Molas para as animações.

use crate::theme;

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
