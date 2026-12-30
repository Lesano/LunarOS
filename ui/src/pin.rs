//! Teclado do PIN, no bloqueio e nas Definições.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::{BG, FG, MUTED};
use std::time::{Duration, Instant};

const MIN: usize = 4;
const MAX: usize = 8;
const ROUNDS: u32 = 60_000;

pub enum Entry {
    More,
    Done(String),
}

#[derive(Default)]
pub struct Pad {
    digits: String,
    pub message: String,
    wrong: u32,
    blocked: Option<Instant>,
}

fn digest(pin: &str, salt: &[u8]) -> [u8; 20] {
    let mut out = [0; 20];
    let _ = pbkdf2::pbkdf2::<hmac::Hmac<sha1::Sha1>>(pin.as_bytes(), salt, ROUNDS, &mut out);
    out
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn hash(pin: &str) -> String {
    let mut salt = [0u8; 16];
    unsafe { libc::getrandom(salt.as_mut_ptr().cast(), 16, 0) };
    let salt = hex(&salt);
    format!("{salt}:{}", hex(&digest(pin, salt.as_bytes())))
}

fn matches(stored: &str, pin: &str) -> bool {
    stored.split_once(':').is_some_and(|(salt, sum)| hex(&digest(pin, salt.as_bytes())) == sum)
}

impl Pad {
    pub fn clear(&mut self) {
        self.digits.clear();
        self.message.clear();
    }

    /// Tempo de espera por demasiados erros.
    pub fn wait(&self) -> Option<Duration> {
        self.blocked.map(|t| t.saturating_duration_since(Instant::now())).filter(|d| !d.is_zero())
    }

    /// '<' apaga, 'k' confirma.
    pub fn press(&mut self, key: char) -> Entry {
        if self.wait().is_some() {
            return Entry::More;
        }
        self.message.clear();
        match key {
            '<' => {
                self.digits.pop();
            }
            'k' if self.digits.len() >= MIN => return Entry::Done(std::mem::take(&mut self.digits)),
            'k' => self.message = format!("Pelo menos {MIN} números"),
            d if self.digits.len() < MAX => self.digits.push(d),
            _ => {}
        }
        Entry::More
    }

    /// Confirma o PIN; a cada 5 erros faz esperar, cada vez mais.
    pub fn check(&mut self, stored: &str, pin: &str) -> bool {
        if matches(stored, pin) {
            (self.wrong, self.blocked) = (0, None);
            return true;
        }
        self.wrong += 1;
        self.message = "PIN errado".into();
        if self.wrong % 5 == 0 {
            let secs = 30u64 << (self.wrong / 5 - 1).min(6);
            self.blocked = Some(Instant::now() + Duration::from_secs(secs));
        }
        false
    }

    pub fn draw(&self, v: &mut View, y: f32) {
        let n = self.digits.len();
        let shown = n.max(MIN);
        for i in 0..shown {
            let x = 195.0 + (i as f32 - (shown - 1) as f32 / 2.0) * 24.0;
            v.c.rect(x - 6.0, y - 6.0, 12.0, 12.0, 6.0, if i < n { FG } else { 0x3a3b44 });
        }
        let text = match self.wait() {
            Some(d) => format!("Muitas tentativas. Espera {} s", d.as_secs() + 1),
            None => self.message.clone(),
        };
        v.c.text(&text, 195.0, y + 32.0, 0.5, 14.0, Regular, 0.0, 0xf0876a);
        for (i, k) in "123456789<0k".chars().enumerate() {
            let (cx, cy) = (195.0 + ((i % 3) as f32 - 1.0) * 96.0, y + 98.0 + (i / 3) as f32 * 88.0);
            let (bg, fg) = if k == 'k' { (FG, BG) } else { (0x24252c, FG) };
            if k != '<' {
                v.c.rect(cx - 37.0, cy - 37.0, 74.0, 74.0, 37.0, bg);
            }
            match k {
                '<' => v.c.icon("M9 5h12v14H9l-6-7zM12 9.5l5 5M17 9.5l-5 5", cx - 13.0, cy - 13.0, 26.0, MUTED),
                'k' => v.c.icon("M5 12.5l5 5L19 7.5", cx - 14.0, cy - 14.0, 28.0, fg),
                d => v.c.text(&d.to_string(), cx, cy, 0.5, 30.0, Regular, 0.0, fg),
            }
            v.zone([cx - 48.0, cy - 44.0, 96.0, 88.0], Act::Digit(k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_confere_e_bloqueia() {
        let h = hash("2468");
        assert!(!h.contains("2468") && hash("2468") != h);
        let mut p = Pad::default();
        for k in "24689".chars() {
            p.press(k);
        }
        p.press('<');
        let Entry::Done(pin) = p.press('k') else { panic!() };
        assert!(p.check(&h, &pin));
        assert!((0..5).all(|_| !p.check(&h, "1111")));
        assert!(p.wait().is_some());
    }
}
