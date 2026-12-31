//! O princípio e o fim da preparação: a lua que cumprimenta quem chega, e o
//! gatinho que mostra onde está o menu.

use crate::apps::{Act, View};
use crate::cat::{self, Pose, FISH, HEART, PINK};
use crate::draw::Weight::*;
use crate::{mix, BG, FG, GRIP, MUTED, SHEET};
use std::time::Instant;

/// Segundos que a lua leva a ir para a página dos idiomas
const LEAVE: f32 = 0.55;
/// Quando o gatinho passa a falar do menu, e quando desiste de esperar
const TEACH: f32 = 4.6;
const GIVE_UP: f32 = 30.0;
const HELLO: [&str; 3] = ["Olá", "Oi", "Hello"];

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

fn ramp(t: f32, from: f32, long: f32) -> f32 {
    smooth((t - from) / long)
}

pub struct Welcome {
    born: Instant,
    left: Option<Instant>,
}

impl Welcome {
    pub fn new() -> Self {
        Self { born: Instant::now(), left: None }
    }

    /// O logótipo ainda está no ecrã: a história espera por ele.
    pub fn hold(&mut self) {
        self.born = Instant::now();
    }

    pub fn leave(&mut self) {
        self.left.get_or_insert_with(Instant::now);
    }

    pub fn over(&self) -> bool {
        self.left.is_some_and(|t| t.elapsed().as_secs_f32() >= LEAVE)
    }

    pub fn draw(&self, v: &mut View) {
        self.frame(v, self.born.elapsed().as_secs_f32(), self.left.map_or(0.0, |t| smooth(t.elapsed().as_secs_f32() / LEAVE)));
    }

    fn frame(&self, v: &mut View, t: f32, out: f32) {
        let night = mix(BG, SHEET, out);
        v.c.fill(night);
        let sky = ramp(t, 0.3, 1.4) * (1.0 - out);
        cat::stars(v.c, v.h, t, sky);
        // Começa onde o logótipo a deixou e acaba onde a página seguinte a tem
        let up = ramp(t, 0.2, 1.3);
        let at = |a: f32, b: f32, c: f32| { let m = a + (b - a) * up; m + (c - m) * out };
        let float = 6.0 * (t * 1.2).sin() * up * (1.0 - out);
        let (cy, r) = (at(v.h / 2.0 - 50.0, v.h * 0.38, 270.0) + float, at(60.0, 92.0, 58.0));
        // A cara e as crateras desfazem-se antes de a sombra lhes chegar
        let calm = 1.0 - ramp(out, 0.0, 0.3);
        v.c.moon(195.0, cy, r, 1.0 - 0.38 * ramp(out, 0.3, 0.7), 0x24252c, FG);
        let k = r / 92.0;
        if up * calm > 0.0 {
            cat::craters(v.c, 195.0, cy, k, mix(FG, BG, 0.1 * up * calm));
        }
        // Acorda, fica a olhar para quem chegou e de vez em quando pisca um olho
        let face = ramp(t, 1.9, 0.5) * calm;
        if face > 0.0 {
            let (ink, wink) = (mix(FG, BG, face), (t - 3.6).rem_euclid(5.2));
            // Fecha e abre sem saltos; fora do piscar, `shut` é 0
            let shut = |from: f32, long: f32| ramp(wink, from, 0.12) * (1.0 - ramp(wink, from + long, 0.16));
            for side in [-1.0, 1.0] {
                let ex = 195.0 + side * 34.0 * k;
                let closed = if side > 0.0 { shut(0.0, 0.6) } else { 0.0 }.max(shut(2.6, 0.12));
                let tall = 20.0 * (1.0 - closed) * ramp(t, 1.9, 0.35);
                if tall > 5.0 {
                    v.c.rect(ex - 8.0 * k, cy - (8.0 + tall / 2.0) * k, 16.0 * k, tall * k, 8.0f32.min(tall / 2.0) * k, ink);
                } else {
                    v.c.icon("M5 11c2 5 12 5 14 0", ex - 17.0 * k, cy - 25.0 * k, 34.0 * k, ink);
                }
                let cheek = mix(FG, PINK, 0.6 * face);
                v.c.rect(ex + (side * 22.0 - 11.0) * k, cy + 14.0 * k, 22.0 * k, 11.0 * k, 5.5 * k, cheek);
            }
            v.c.icon("M6 10c2 5 10 5 12 0", 195.0 - 17.0 * k, cy + 4.0 * k, 34.0 * k, ink);
        }
        // O cumprimento em cada idioma, um a seguir ao outro
        let turn = (t - 1.3).max(0.0) / 2.2;
        let part = turn.fract();
        let show = if t < 1.3 { 0.0 } else { ramp(part, 0.0, 0.2) * (1.0 - ramp(part, 0.82, 0.18)) } * (1.0 - out);
        let y = v.h * 0.63 + 14.0 * (1.0 - ramp(part, 0.0, 0.25));
        v.c.raw(HELLO[turn as usize % HELLO.len()], 195.0, y, 0.5, 44.0, Light, 0.0, mix(night, FG, show));
        let call = ramp(t, 2.4, 0.8) * (0.7 + 0.3 * (t * 2.4).sin()) * (1.0 - out);
        v.c.raw("Toca para começar · Tap to start", 195.0, v.h - 84.0, 0.5, 15.0, Regular, 0.0, mix(night, FG, call));
        v.zone([0.0, 0.0, 390.0, v.h], Act::Next);
    }
}

pub struct Party {
    born: Instant,
    pets: Vec<Instant>,
}

impl Party {
    pub fn new() -> Self {
        Self { born: Instant::now(), pets: vec![] }
    }

    pub fn pet(&mut self) {
        self.pets.push(Instant::now());
    }

    /// Já se pode puxar a barra?
    pub fn teaching(&self) -> bool {
        self.born.elapsed().as_secs_f32() > TEACH
    }

    pub fn over(&self) -> bool {
        self.born.elapsed().as_secs_f32() > GIVE_UP
    }

    pub fn draw(&self, v: &mut View) {
        self.frame(v, self.born.elapsed().as_secs_f32());
    }

    fn frame(&self, v: &mut View, t: f32) {
        v.c.fill(BG);
        cat::stars(v.c, v.h, t, ramp(t, 0.0, 0.8));
        // A lua sobe, treme, e afinal é um gatinho
        let grown = {
            let x = ((t - 1.25) / 0.45).clamp(0.0, 1.0);
            // Passa um pouco do sítio e volta
            1.0 + 2.2 * (x - 1.0).powi(3) + 1.2 * (x - 1.0).powi(2)
        };
        let shake = if (0.95..1.3).contains(&t) { 4.0 * (t * 70.0).sin() } else { 0.0 };
        let last = self.pets.last().map(|p| p.elapsed().as_secs_f32());
        let since = last.unwrap_or(99.0).min((t - 1.7).max(0.0));
        let jumping = t > 1.7;
        let hop = if jumping { (since * 14.0).sin() * (-since * 4.0).exp() } else { 0.0 };
        let rise = ramp(t, 0.0, 0.95);
        let home = v.h * 0.38;
        let cy = v.h + 110.0 + (home - v.h - 110.0) * rise + 7.0 * (t * 1.3).sin() * rise - 22.0 * hop;
        cat::kitten(v.c, 195.0 + shake, cy, &Pose { t, hop, since, happy: jumping, asleep: false, grown });

        // Confetes: estrelas, corações e peixinhos que saltam e caem
        let fly = t - 1.7;
        if (0.0..3.4).contains(&fly) {
            for i in 0..36 {
                let a = i as f32 * 2.399;
                let speed = 190.0 + (i * 53 % 170) as f32;
                let x = 195.0 + a.cos() * speed * fly * 0.75;
                let y = home - 40.0 + (a.sin() * 0.6 - 0.9) * speed * fly + 210.0 * fly * fly;
                if !(-20.0..410.0).contains(&x) || !(0.0..v.h).contains(&y) {
                    continue;
                }
                let color = mix([PINK, 0x7fa6d6, 0x7cc0bd, 0xe3c078, 0xe07a5f, 0x8fbf8a][i % 6], BG, ramp(fly, 2.4, 1.0));
                let size = 10.0 + (i % 4) as f32 * 4.0;
                match i % 3 {
                    0 => v.c.shape(HEART, x - size / 2.0, y, size, color),
                    1 => v.c.shape(FISH, x - size / 2.0, y, size * 1.3, color),
                    // Papelinhos que rodopiam
                    _ => v.c.rect(x, y, 3.0 + 7.0 * (fly * 9.0 + i as f32).sin().abs(), 9.0, 2.0, color),
                }
            }
        }
        for (i, p) in self.pets.iter().enumerate().rev().take(8) {
            let k = p.elapsed().as_secs_f32() / 1.5;
            if k < 1.0 {
                let x = 195.0 + ((i * 73 + 20) % 160) as f32 - 80.0;
                v.c.shape(HEART, x - 11.0, cy - 60.0 - 170.0 * k, 22.0, mix(PINK, BG, k * k));
            }
        }

        let first = ramp(t, 1.8, 0.4) * (1.0 - ramp(t, TEACH - 0.4, 0.4));
        let then = ramp(t, TEACH, 0.5);
        let y = home + 178.0;
        if first > 0.0 {
            v.c.text("Boas-vindas à Lua!", 195.0, y, 0.5, 26.0, Bold, 0.0, mix(BG, FG, first));
            v.c.text("Está tudo pronto", 195.0, y + 32.0, 0.5, 15.0, Regular, 0.0, mix(BG, MUTED, first));
        }
        if then > 0.0 {
            v.c.text("As tuas apps moram aqui em baixo", 195.0, y, 0.5, 20.0, SemiBold, 0.0, mix(BG, FG, then));
            v.c.text("Puxa a barra para cima", 195.0, y + 30.0, 0.5, 15.0, Regular, 0.0, mix(BG, MUTED, then));
            // A barra a sério, com um dedo a mostrar o caminho
            let k = (t - TEACH).rem_euclid(1.9) / 1.9;
            let go = ramp(k, 0.15, 0.5);
            let ink = then * ramp(k, 0.0, 0.12) * (1.0 - ramp(k, 0.68, 0.25));
            let end = v.h - 11.0;
            for i in 0..3 {
                let glow = then * (0.25 + 0.75 * (t * 5.0 - i as f32 * 0.9).sin().max(0.0));
                v.c.icon("M5 15l7-7 7 7", 183.0, end - 62.0 - i as f32 * 20.0, 24.0, mix(BG, GRIP, glow));
            }
            v.c.rect(177.0, end - 18.0 - 120.0 * go, 36.0, 36.0, 18.0, mix(BG, FG, 0.55 * ink));
            v.c.rect(135.0, end - 2.0, 120.0, 4.0, 2.0, mix(BG, FG, then));
        }
        v.zone([20.0, 130.0, 350.0, v.h - 260.0], Act::Pet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Canvas, Fonts};

    /// Para ver com os olhos: cargo test fotogramas -- --ignored
    #[test]
    #[ignore]
    fn fotogramas() {
        let fonts = Fonts::load();
        let (w, h, s) = (195, 411, 0.5);
        let mut all = Vec::new();
        let mut shot = |f: &dyn Fn(&mut View)| {
            let mut c = Canvas::new(w, h, s, &fonts);
            f(&mut View { c: &mut c, zones: &mut Vec::new(), h: 823.0 });
            all.push(c.pm);
        };
        let hello = Welcome::new();
        for (t, out) in [(0.1, 0.0), (1.2, 0.0), (2.0, 0.0), (3.0, 0.0), (3.66, 0.0), (3.9, 0.0), (5.0, 0.1), (5.0, 0.2), (5.0, 0.4), (5.0, 0.6), (5.0, 0.8), (5.0, 1.0)] {
            shot(&|v| hello.frame(v, t, out));
        }
        let end = Party::new();
        for t in [0.3, 0.9, 1.2, 1.3, 1.35, 1.4, 1.5, 1.6, 1.7, 1.8, 2.4, 3.4] {
            shot(&|v| end.frame(v, t));
        }
        crate::look::sheet("/tmp/lunar-historias.ppm", &all, 12);
    }
}
