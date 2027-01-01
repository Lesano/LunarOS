//! Códigos do bloqueio: PIN, toques e desenho. Servem no bloqueio e nas
//! Definições.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::{BG, FG, MUTED};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Formas de código, pela ordem em que ficam guardadas.
pub const FREE: u8 = 0;
pub const PIN4: u8 = 1;
pub const PIN6: u8 = 2;
pub const KNOCK: u8 = 3;
pub const PATTERN: u8 = 4;
/// (nome, explicação)
pub const KINDS: [(&str, &str); 5] = [
    ("PIN livre", "4 a 8 números"),
    ("PIN de 4", "Abre ao quarto número"),
    ("PIN de 6", "Abre ao sexto número"),
    ("Toques", "6 a 10 toques em quatro cantos"),
    ("Desenho", "Une pelo menos 4 pontos"),
];
/// Lado do quadro dos toques e do desenho
const BOARD: f32 = 282.0;
const ROUNDS: u32 = 60_000;
/// Nas definições, no lugar do resumo: quem confirma o código é o cofre
pub const VAULT: &str = "cofre";

pub enum Entry {
    More,
    Done(String),
}

pub struct Pad {
    pub kind: u8,
    /// Toques do código guardado, para abrir sem confirmar; 0 a escolher um novo
    pub taps: u8,
    /// Números por outra ordem de cada vez que o teclado aparece
    pub shuffle: bool,
    /// Privacidade: não mostra o que se toca nem o que já se escreveu
    pub hide: bool,
    order: [char; 10],
    /// Dedo a meio do desenho, em unidades do quadro
    finger: Option<(f32, f32)>,
    /// Último toque, para o canto ficar aceso
    lit: Option<(char, Instant)>,
    digits: String,
    pub message: String,
    wrong: u32,
    blocked: Option<Instant>,
    /// O cofre está a confirmar ou a trocar o código
    pub busy: bool,
}

/// Trabalho do cofre noutro fio: confirmar um código demora de propósito, e o
/// ecrã não pode parar por isso.
pub struct Job(Arc<Mutex<Option<std::io::Result<bool>>>>);

pub fn job(work: impl FnOnce() -> std::io::Result<bool> + Send + 'static) -> Job {
    let out = Arc::new(Mutex::new(None));
    let to = out.clone();
    std::thread::spawn(move || {
        let r = work();
        *to.lock().unwrap() = Some(r);
    });
    Job(out)
}

impl Job {
    /// A resposta, uma só vez, quando houver.
    pub fn poll(&self) -> Option<std::io::Result<bool>> {
        self.0.lock().unwrap().take()
    }
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            kind: FREE, taps: 0, shuffle: false, hide: false, order: DIGITS, finger: None, lit: None,
            digits: String::new(), message: String::new(), wrong: 0, blocked: None, busy: false,
        }
    }
}

const DIGITS: [char; 10] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '0'];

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

pub fn right(stored: &str, pin: &str) -> bool {
    if stored == VAULT {
        return lunar_vault::quick(pin).unwrap_or_else(|| lunar_vault::unlock(pin).unwrap_or(false));
    }
    matches(stored, pin)
}

impl Pad {
    pub fn clear(&mut self) {
        self.digits.clear();
        self.message.clear();
        (self.finger, self.lit) = (None, None);
        self.order = DIGITS;
        if self.shuffle {
            let mut dice = [0u8; 10];
            unsafe { libc::getrandom(dice.as_mut_ptr().cast(), 10, 0) };
            for i in (1..10).rev() {
                self.order.swap(i, dice[i] as usize % (i + 1));
            }
        }
    }

    /// Mínimo e máximo de números, toques ou pontos.
    fn limits(&self) -> (usize, usize) {
        match self.kind {
            PIN4 => (4, 4),
            PIN6 => (6, 6),
            KNOCK => (6, 10),
            PATTERN => (4, 9),
            _ => (4, 8),
        }
    }

    /// Com este tamanho o código está completo, sem ser preciso confirmar.
    fn full(&self) -> Option<usize> {
        match self.kind {
            PIN4 => Some(4),
            PIN6 => Some(6),
            KNOCK if self.taps > 0 => Some(self.taps as usize),
            _ => None,
        }
    }

    /// Tempo de espera por demasiados erros.
    pub fn wait(&self) -> Option<Duration> {
        self.blocked.map(|t| t.saturating_duration_since(Instant::now())).filter(|d| !d.is_zero())
    }

    /// '<' apaga, 'k' confirma.
    pub fn press(&mut self, key: char) -> Entry {
        if self.wait().is_some() || self.busy {
            return Entry::More;
        }
        self.message.clear();
        let (min, max) = self.limits();
        match key {
            '<' => {
                self.digits.pop();
            }
            'k' if self.digits.len() >= min => return Entry::Done(std::mem::take(&mut self.digits)),
            'k' if self.kind == KNOCK => self.message = format!("Pelo menos {min} toques"),
            'k' => self.message = format!("Pelo menos {min} números"),
            d if self.digits.len() < max => {
                self.digits.push(d);
                self.lit = Some((d, Instant::now()));
            }
            _ => {}
        }
        if self.full() == Some(self.digits.len()) {
            return Entry::Done(std::mem::take(&mut self.digits));
        }
        Entry::More
    }

    /// Dedo no desenho, em unidades do ecrã; `top` é o cimo do código.
    pub fn trace(&mut self, p: (f32, f32), top: f32) {
        if self.wait().is_some() || self.busy {
            return;
        }
        if self.finger.is_none() {
            self.digits.clear();
            self.message.clear();
        }
        self.finger = Some(p);
        let hit = (0..9).find(|&i| {
            let c = dot(i, top);
            (p.0 - c.0).hypot(p.1 - c.1) < 32.0
        });
        let Some(new) = hit else { return };
        let last = self.digits.chars().last().and_then(|c| c.to_digit(10)).map(|d| d as usize - 1);
        // Passar por cima de um ponto a meio também o liga
        let mid = last.filter(|&l| (l % 3 + new % 3) % 2 == 0 && (l / 3 + new / 3) % 2 == 0).map(|l| (l + new) / 2);
        for i in mid.into_iter().chain([new]) {
            let c = char::from(b'1' + i as u8);
            if !self.digits.contains(c) {
                self.digits.push(c);
            }
        }
    }

    /// O dedo levantou-se: o desenho está feito.
    pub fn lift(&mut self) -> Entry {
        if self.finger.take().is_none() {
            return Entry::More;
        }
        let code = std::mem::take(&mut self.digits);
        if code.len() >= self.limits().0 {
            return Entry::Done(code);
        }
        if code.len() > 1 {
            self.message = "Une pelo menos 4 pontos".into();
        }
        Entry::More
    }

    /// Quando o canto tocado deixa de estar aceso.
    pub fn fade(&self) -> Option<Duration> {
        self.lit.map(|(_, t)| GLOW.saturating_sub(t.elapsed())).filter(|_| self.kind == KNOCK)
    }

    pub fn faded(&mut self) {
        self.lit = None;
    }

    /// Confirma o código. Com o cofre só demora se ele ainda não se abriu desde
    /// que a interface começou.
    pub fn check(&mut self, stored: &str, pin: &str) -> bool {
        self.verdict(right(stored, pin))
    }

    /// Conta os erros: a cada 5 faz esperar, cada vez mais.
    pub fn verdict(&mut self, good: bool) -> bool {
        if good {
            (self.wrong, self.blocked) = (0, None);
            return true;
        }
        self.wrong += 1;
        self.message = "Código errado".into();
        if self.wrong % 5 == 0 {
            let secs = 30u64 << (self.wrong / 5 - 1).min(6);
            self.blocked = Some(Instant::now() + Duration::from_secs(secs));
        }
        false
    }

    pub fn draw(&self, v: &mut View, y: f32) {
        let n = self.digits.len();
        let (min, _) = self.limits();
        // No PIN livre e nos toques não há conta certa: só os que já lá estão. O
        // desenho vê-se por si
        let shown = match self.kind {
            FREE | KNOCK => n,
            PATTERN => 0,
            _ => n.max(min),
        };
        let shown = if self.hide { 0 } else { shown };
        for i in 0..shown {
            let x = 195.0 + (i as f32 - (shown - 1) as f32 / 2.0) * 24.0;
            v.c.rect(x - 6.0, y - 6.0, 12.0, 12.0, 6.0, if i < n { FG } else { 0x3a3b44 });
        }
        let text = match self.wait() {
            Some(d) => format!("Muitas tentativas. Espera {} s", d.as_secs() + 1),
            None => self.message.clone(),
        };
        v.c.text(&text, 195.0, y + 32.0, 0.5, 14.0, Regular, 0.0, 0xf0876a);
        match self.kind {
            KNOCK => self.draw_knock(v, y),
            PATTERN => self.draw_pattern(v, y),
            _ => self.draw_keys(v, y),
        }
    }

    fn draw_keys(&self, v: &mut View, y: f32) {
        let o = self.order;
        for (i, k) in o[..9].iter().copied().chain(['<', o[9], 'k']).enumerate() {
            if k == 'k' && self.full().is_some() {
                continue;
            }
            let (cx, cy) = (195.0 + ((i % 3) as f32 - 1.0) * 96.0, y + 98.0 + (i / 3) as f32 * 88.0);
            let (bg, fg) = if k == 'k' { (FG, BG) } else { (0x24252c, FG) };
            if k != '<' {
                v.c.rect(cx - 37.0, cy - 37.0, 74.0, 74.0, 37.0, bg);
            }
            match k {
                '<' => erase(v, cx, cy),
                'k' => v.c.icon("M5 12.5l5 5L19 7.5", cx - 14.0, cy - 14.0, 28.0, fg),
                d => v.c.text(&d.to_string(), cx, cy, 0.5, 30.0, Regular, 0.0, fg),
            }
            v.zone([cx - 48.0, cy - 44.0, 96.0, 88.0], Act::Digit(k));
        }
    }

    fn draw_knock(&self, v: &mut View, y: f32) {
        let (x0, y0, w) = (195.0 - BOARD / 2.0, y + 58.0, BOARD / 2.0);
        for i in 0..4 {
            let (x, y) = (x0 + (i % 2) as f32 * w, y0 + (i / 2) as f32 * w);
            let key = char::from(b'1' + i);
            let lit = !self.hide && self.lit.is_some_and(|l| l.0 == key);
            v.c.rect(x + 3.0, y + 3.0, w - 6.0, w - 6.0, 26.0, if lit { 0x4a4b55 } else { 0x24252c });
            v.zone([x, y, w, w], Act::Digit(key));
        }
        let cy = y0 + BOARD + 40.0;
        erase(v, 99.0, cy);
        v.zone([51.0, cy - 38.0, 96.0, 76.0], Act::Digit('<'));
        if self.full().is_none() {
            v.c.rect(262.0, cy - 29.0, 58.0, 58.0, 29.0, FG);
            v.c.icon("M5 12.5l5 5L19 7.5", 278.0, cy - 13.0, 26.0, BG);
            v.zone([243.0, cy - 38.0, 96.0, 76.0], Act::Digit('k'));
        }
    }

    fn draw_pattern(&self, v: &mut View, y: f32) {
        let seen = if self.hide { "" } else { &self.digits };
        let on: Vec<(f32, f32)> = seen.bytes().map(|b| dot((b - b'1') as usize, y)).collect();
        for (a, b) in on.iter().zip(on.iter().skip(1).chain(&self.finger)) {
            v.c.line(a.0, a.1, b.0, b.1, 5.0, 0x8b8980);
        }
        for i in 0..9 {
            let (cx, cy) = dot(i, y);
            let used = on.contains(&(cx, cy));
            if used {
                v.c.rect(cx - 21.0, cy - 21.0, 42.0, 42.0, 21.0, 0x3a3b44);
            }
            let r = if used { 9.0 } else { 7.0 };
            v.c.rect(cx - r, cy - r, r * 2.0, r * 2.0, r, if used { FG } else { MUTED });
        }
        v.zone([195.0 - BOARD / 2.0, y + 58.0, BOARD, BOARD], Act::Trace);
    }
}

/// Tempo que um canto fica aceso
const GLOW: Duration = Duration::from_millis(140);

/// Centro do ponto `i` do desenho.
fn dot(i: usize, top: f32) -> (f32, f32) {
    let step = BOARD / 3.0;
    (195.0 + ((i % 3) as f32 - 1.0) * step, top + 58.0 + ((i / 3) as f32 + 0.5) * step)
}

fn erase(v: &mut View, cx: f32, cy: f32) {
    v.c.icon("M9 5h12v14H9l-6-7zM12 9.5l5 5M17 9.5l-5 5", cx - 13.0, cy - 13.0, 26.0, MUTED);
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

    #[test]
    fn tamanhos_e_baralhar() {
        let mut p = Pad { kind: PIN6, shuffle: true, ..Pad::default() };
        p.clear();
        let mut all = p.order;
        all.sort();
        assert_eq!(all.iter().collect::<String>(), "0123456789");
        assert!("12345".chars().all(|k| matches!(p.press(k), Entry::More)));
        assert!(matches!(p.press('6'), Entry::Done(c) if c == "123456"));
        // Toques: a escolher confirma-se; depois abre ao último
        let mut p = Pad { kind: KNOCK, ..Pad::default() };
        assert!("1234k".chars().all(|k| matches!(p.press(k), Entry::More)));
        assert!("12".chars().all(|k| matches!(p.press(k), Entry::More)));
        assert!(matches!(p.press('k'), Entry::Done(c) if c == "123412"));
        p.taps = 6;
        assert!("12341".chars().all(|k| matches!(p.press(k), Entry::More)));
        assert!(matches!(p.press('2'), Entry::Done(_)));
    }

    #[test]
    fn desenho_apanha_o_ponto_do_meio() {
        let mut p = Pad { kind: PATTERN, ..Pad::default() };
        for i in [0, 2, 8] {
            p.trace(dot(i, 200.0), 200.0);
        }
        assert!(matches!(p.lift(), Entry::Done(c) if c == "12369"));
        p.trace(dot(4, 200.0), 200.0);
        p.trace(dot(0, 200.0), 200.0);
        assert!(matches!(p.lift(), Entry::More) && !p.message.is_empty());
    }
}
