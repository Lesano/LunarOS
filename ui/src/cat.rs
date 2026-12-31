//! Segredo da página "Sobre": sete toques no cartão chamam o gatinho-lua.

use crate::apps::{Act, View};
use crate::draw::{Canvas, Weight::*};
use crate::{mix, BG, FG, MUTED};
use std::time::Instant;

pub const PINK: u32 = 0xe59ab5;
pub const HEART: &str = "M12 20C5 15 3 11.5 3 8.5A4.5 4.5 0 0 1 12 6.5 4.5 4.5 0 0 1 21 8.5C21 11.5 19 15 12 20z";
pub const FISH: &str = "M3 7l4 4c3-4 10-5 14 1-4 6-11 5-14 1l-4 4c1-3 1-7 0-10z";
const SAYS: [&str; 7] = ["miau?", "prrr…", ":3", "mais uma festinha!", "mrrp", "prrr prrr prrr", "gosto de ti"];

pub struct Cat {
    born: Instant,
    /// Quando foi cada festinha
    pets: Vec<Instant>,
}

impl Cat {
    pub fn new() -> Self {
        Self { born: Instant::now(), pets: vec![] }
    }

    pub fn pet(&mut self) {
        self.pets.push(Instant::now());
    }

    pub fn draw(&self, v: &mut View) {
        let t = self.born.elapsed().as_secs_f32();
        let n = self.pets.len();
        let since = self.pets.last().unwrap_or(&self.born).elapsed().as_secs_f32();
        let h = v.h;
        v.c.fill(BG);

        stars(v.c, h, t, 1.0);
        // Salta a cada festinha e flutua devagar no resto do tempo
        let hop = if n > 0 { (since * 14.0).sin() * (-since * 4.0).exp() } else { 0.0 };
        let (cx, cy) = (195.0, h * 0.44 + 7.0 * (t * 1.3).sin() - 16.0 * hop);
        let asleep = since > 12.0;
        kitten(v.c, cx, cy, &Pose { t, hop, since, happy: n > 0, asleep, grown: 1.0 });

        if asleep {
            for i in 0..3 {
                let k = (t * 0.45 + i as f32 / 3.0) % 1.0;
                let ink = mix(BG, FG, (k * std::f32::consts::PI).sin());
                v.c.text("z", cx + 78.0 + 34.0 * k, cy - 84.0 - 60.0 * k, 0.5, 14.0 + 12.0 * k, SemiBold, 0.0, ink);
            }
        }
        for (i, p) in self.pets.iter().enumerate().rev().take(12) {
            let k = p.elapsed().as_secs_f32() / 1.5;
            if k < 1.0 {
                let x = cx + ((i * 73 + 20) % 160) as f32 - 80.0 + 12.0 * (k * 7.0 + i as f32).sin();
                let size = 18.0 + (i % 3) as f32 * 7.0;
                v.c.shape(HEART, x - size / 2.0, cy - 60.0 - 170.0 * k, size, mix(PINK, BG, k * k));
            }
        }
        // A cada dez festinhas chovem peixinhos
        let feast = if n >= 10 { self.pets[n / 10 * 10 - 1].elapsed().as_secs_f32() } else { 99.0 };
        if feast < 5.0 {
            for i in 0..16 {
                let y = 40.0 + (feast - (i % 8) as f32 * 0.25) * 260.0;
                if y > 40.0 && y < h {
                    let color = [0x7fa6d6, 0x7cc0bd, 0xe3c078, 0xe07a5f][i % 4];
                    v.c.shape(FISH, ((i * 97 + 13) % 350) as f32, y, 28.0, color);
                }
            }
        }

        let says = match n {
            _ if asleep => "zzz…",
            0 => "Faz-lhe uma festinha",
            _ if feast < 5.0 => "Peixinhos!",
            _ => SAYS[(n - 1) % SAYS.len()],
        };
        v.c.text(says, 195.0, h * 0.44 + 165.0, 0.5, 20.0, SemiBold, 0.0, FG);
        if n > 0 {
            let count = if n == 1 { "1 festinha".into() } else { format!("{n} festinhas") };
            v.c.text(&count, 195.0, h * 0.44 + 194.0, 0.5, 14.0, Regular, 0.0, MUTED);
        }
        v.zone([20.0, 130.0, 350.0, h - 260.0], Act::Pet);
        v.back("");
    }
}

/// Como está o gatinho neste instante.
pub struct Pose {
    pub t: f32,
    pub hop: f32,
    /// Segundos desde a última festinha
    pub since: f32,
    pub happy: bool,
    pub asleep: bool,
    /// De lua (0) a gatinho (1)
    pub grown: f32,
}

/// Céu a piscar, com uma estrela cadente de seis em seis segundos. `show` vai
/// de 0 a 1.
pub fn stars(c: &mut Canvas, h: f32, t: f32, show: f32) {
    // Estrelas a piscar, sempre nos mesmos sítios
    for i in 0..34 {
        let x = (i * i * 83 + i * 137 + 29) % 390;
        let y = 60 + (i * 211 + 71) % (h as usize - 160);
        let glow = 0.5 + 0.5 * (t * (0.8 + (i % 5) as f32 * 0.35) + i as f32).sin();
        let size = 1.4 + (i % 3) as f32 * 0.8;
        c.rect(x as f32, y as f32, size, size, size / 2.0, mix(BG, FG, (0.12 + 0.5 * glow) * show));
    }
    // Estrela cadente de seis em seis segundos
    let fall = t % 6.0 / 0.8;
    if t > 3.0 && fall < 1.0 {
        for i in 0..14 {
            let k = fall - i as f32 * 0.018;
            if k > 0.0 {
                let part = 1.0 - i as f32 / 14.0;
                c.rect(60.0 + 290.0 * k, 90.0 + 130.0 * k, 3.0 * part, 3.0 * part, 1.5, mix(BG, FG, part * (1.0 - fall) * show));
            }
        }
    }
}

pub fn craters(c: &mut Canvas, cx: f32, cy: f32, k: f32, hex: u32) {
    for (x, y, s) in [(-58.0, -38.0, 22.0), (44.0, -62.0, 15.0), (52.0, 44.0, 26.0), (-34.0, 60.0, 14.0)] {
        c.rect(cx + (x - s / 2.0) * k, cy + (y - s / 2.0) * k, s * k, s * k, s * k / 2.0, hex);
    }
}

pub fn kitten(c: &mut Canvas, cx: f32, cy: f32, p: &Pose) {
    let &Pose { t, hop, since, happy, asleep, grown } = p;
    let r = 92.0 + 5.0 * hop;
    let wag = (t * if happy && since < 2.0 { 7.0 } else { 1.8 }).sin();
    let tail = format!("M14 17C19 18 21 15 {} 10C{} 8 {} 6.5 {} 7", 20.0 + wag, 19.5 + wag, 20.0 + 1.6 * wag, 21.0 + 1.8 * wag);
    c.icon(&tail, cx - 118.0, cy - 118.0, 264.0, mix(BG, mix(FG, BG, 0.16), grown));
    for side in [-1.0, 1.0] {
        let ear = |k: f32| {
            let p = |x: f32, y: f32| format!("{} {}", 12.0 + side * x * k, 12.0 + y * k);
            format!("M{}L{}L{}z", p(-3.6, 4.5), p(1.6, -5.2), p(3.8, 4.5))
        };
        let twitch = if side > 0.0 && t % 5.0 < 0.25 { 4.0 } else { 0.0 };
        let (ex, ey) = (cx + side * 54.0, cy - 80.0 + twitch + 62.0 * (1.0 - grown));
        c.shape(&ear(1.0), ex - 60.0, ey - 60.0, 120.0, FG);
        c.shape(&ear(0.55), ex - 60.0, ey - 56.0, 120.0, PINK);
    }
    c.rect(cx - r, cy - r, 2.0 * r, 2.0 * r, r, FG);
    craters(c, cx, cy, 1.0, mix(FG, BG, 0.1));
    // A cara só aparece quando a lua se revela
    if grown <= 0.0 {
        return;
    }
    let face = grown.min(1.0);
    let ink = mix(FG, BG, face);
    let pink = mix(FG, PINK, face);
    for side in [-1.0, 1.0] {
        let (ex, ey) = (cx + side * 34.0, cy - 8.0);
        let closed = |c: &mut Canvas, path| c.icon(path, ex - 17.0, ey - 17.0, 34.0, ink);
        if happy && since < 1.4 {
            closed(c, "M5 15c2-6 12-6 14 0");
        } else if asleep || t % 4.2 < 0.14 {
            closed(c, "M5 11c2 5 12 5 14 0");
        } else {
            c.rect(ex - 8.0, ey - 10.0, 16.0, 20.0, 8.0, ink);
            c.rect(ex - 1.0, ey - 7.0, 6.0, 6.0, 3.0, FG);
        }
        c.rect(cx + side * 56.0 - 11.0, cy + 14.0, 22.0, 11.0, 5.5, mix(FG, PINK, 0.6 * face));
        for k in [0.0, 1.0] {
            let (a, b) = (12.0 + side * 1.0, 12.0 + side * 9.0);
            let line = format!("M{a} {}L{b} {}", 12.0 + k * 2.0, 11.0 + k * 4.0);
            c.icon(&line, cx + side * 82.0 - 22.0, cy - 6.0, 44.0, mix(FG, BG, 0.55 * face));
        }
    }
    // O nariz e a boca :3
    c.shape("M9 9h6l-3 3.5z", cx - 16.0, cy + 1.0, 32.0, pink);
    c.icon("M5 12c0 5 7 5 7 0 0 5 7 5 7 0", cx - 21.0, cy + 1.0, 42.0, ink);
}
