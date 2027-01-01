//! Teclado no ecrã, comum às apps que recebem texto.

use crate::draw::{Canvas, Fonts, Weight::*};
use crate::{inside, BG, FG, MUTED, SHEET};
use std::time::Duration;
use tiny_skia::Pixmap;

const KEY: u32 = 0x24252c;
const KEY_DARK: u32 = 0x1a1b20;
const KEY_H: f32 = 48.0;
const EXTRA_H: f32 = 38.0;
const GAP: f32 = 7.0;
const DOUBLE_TAP: Duration = Duration::from_millis(400);

const LETTERS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl", "zxcvbnm"];
const SYMBOLS: [&str; 4] = ["!@#$%&*()_", "-+=/\\|<>[]", "{}'\":;?~`", "^,.€£ç§"];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Char(char),
    Delete,
    Enter,
    Shift,
    Symbols,
    // Fila extra, para o terminal
    Esc,
    Tab,
    Ctrl,
    Left,
    Down,
    Up,
    Right,
    /// Acento a pôr na letra anterior, ou ç
    Accent(char),
}

/// Fila de cima, que só algumas apps têm.
#[derive(Clone, Copy, PartialEq, Default)]
pub enum Extras {
    #[default]
    None,
    Terminal,
    Accents,
}

const ACCENTS: [char; 5] = ['´', '~', '^', '`', 'ç'];
const EXTRAS: [Key; 7] = [Key::Esc, Key::Tab, Key::Ctrl, Key::Left, Key::Down, Key::Up, Key::Right];

impl Key {
    /// Teclas que se repetem enquanto o dedo não levanta.
    pub fn repeats(self) -> bool {
        matches!(self, Key::Delete | Key::Left | Key::Down | Key::Up | Key::Right)
    }
}

/// Maiúsculas: um toque vale para uma letra, dois seguidos ficam presos.
#[derive(Clone, Copy, PartialEq, Default)]
enum Shift {
    #[default]
    Off,
    Once,
    Lock,
}

#[derive(Default)]
pub struct Keyboard {
    /// Texto da tecla de confirmar; vazio desenha a seta de mudar de linha
    enter: &'static str,
    extras: Extras,
    shift: Shift,
    symbols: bool,
    /// Ctrl fica à espera da tecla seguinte
    ctrl: bool,
    /// Último toque nas maiúsculas, para reconhecer o duplo
    shifted: Option<Duration>,
    /// Já desenhado, em cada modo por onde passou
    boards: Vec<((Shift, bool, bool, u32), Pixmap)>,
}

impl Keyboard {
    pub fn new(enter: &'static str, extras: Extras) -> Self {
        Self { enter, extras, ..Self::default() }
    }

    pub fn reset(&mut self) {
        (self.shift, self.symbols, self.ctrl) = (Shift::Off, false, false);
    }

    fn letters_y(&self) -> f32 {
        if self.extras != Extras::None { EXTRA_H + GAP } else { 0.0 }
    }

    /// Onde começa, num ecrã de altura `h`; acaba acima da barra de gestos.
    pub fn top(&self, h: f32) -> f32 {
        h - 46.0 - 5.0 * (KEY_H + GAP) - self.letters_y()
    }

    /// Todas as teclas: (tecla, x, y a partir do topo, largura, altura).
    fn keys(&self) -> Vec<(Key, f32, f32, f32, f32)> {
        const W: f32 = 33.6;
        const STEP: f32 = 38.6;
        let mut v = Vec::new();
        match self.extras {
            Extras::None => {}
            Extras::Terminal => {
                for (i, k) in EXTRAS.into_iter().enumerate() {
                    v.push((k, 4.0 + i as f32 * 55.0, 0.0, 50.0, EXTRA_H));
                }
            }
            Extras::Accents => {
                for (i, k) in ACCENTS.into_iter().enumerate() {
                    v.push((Key::Accent(k), 4.0 + i as f32 * 77.0, 0.0, 74.0, EXTRA_H));
                }
            }
        }
        let mut add = |k, x, y, w| v.push((k, x, y, w, KEY_H));
        for (r, chars) in if self.symbols { SYMBOLS } else { LETTERS }.iter().enumerate() {
            let y = self.letters_y() + r as f32 * (KEY_H + GAP);
            let n = chars.chars().count() as f32;
            let left = (390.0 - n * STEP + 5.0) / 2.0;
            for (i, c) in chars.chars().enumerate() {
                let c = if self.shift != Shift::Off && !self.symbols { c.to_ascii_uppercase() } else { c };
                add(Key::Char(c), left + i as f32 * STEP, y, W);
            }
            if r == 3 {
                if !self.symbols {
                    add(Key::Shift, 4.0, y, 49.0);
                }
                add(Key::Delete, 337.0, y, 49.0);
            }
        }
        let y = self.letters_y() + 4.0 * (KEY_H + GAP);
        add(Key::Symbols, 4.0, y, 62.0);
        add(Key::Char('.'), 71.0, y, W);
        add(Key::Char(' '), 109.6, y, 141.8);
        add(Key::Char('-'), 256.4, y, W);
        add(Key::Enter, 295.0, y, 91.0);
        v
    }

    /// Zonas de toque de todas as teclas, no ecrã.
    pub fn zones(&self, h: f32) -> impl Iterator<Item = (Key, [f32; 4])> {
        let top = self.top(h);
        self.keys().into_iter().map(move |k| (k.0, [k.1 - 2.5, top + k.2 - GAP / 2.0, k.3 + 5.0, k.4 + GAP]))
    }

    /// Rectângulo da tecla debaixo do ponto.
    pub fn spot(&self, p: (f32, f32), h: f32) -> Option<[f32; 4]> {
        self.zones(h).map(|z| z.1).find(|z| inside(p, z[0], z[1], z[2], z[3]))
    }

    /// Tecla debaixo do ponto; os intervalos contam para a mais próxima.
    pub fn hit(&self, p: (f32, f32), h: f32) -> Option<Key> {
        let y = p.1 - self.top(h);
        self.keys()
            .into_iter()
            .find(|k| inside((p.0, y), k.1 - 2.5, k.2 - GAP / 2.0, k.3 + 5.0, k.4 + GAP))
            .map(|k| k.0)
    }

    /// Trata as teclas do próprio teclado; devolve as que são para a app, e se
    /// o Ctrl estava activo. `time` é a hora do toque segundo o kernel.
    pub fn press(&mut self, key: Key, time: Duration) -> Option<(Key, bool)> {
        match key {
            Key::Shift => {
                let double = self.shifted.replace(time).is_some_and(|t| time.saturating_sub(t) < DOUBLE_TAP);
                self.shift = match self.shift {
                    Shift::Off => Shift::Once,
                    Shift::Once if double => Shift::Lock,
                    _ => Shift::Off,
                };
                None
            }
            Key::Symbols => {
                self.symbols = !self.symbols;
                None
            }
            Key::Ctrl => {
                self.ctrl = !self.ctrl;
                None
            }
            _ => {
                if self.shift == Shift::Once && matches!(key, Key::Char(_)) {
                    self.shift = Shift::Off;
                }
                Some((key, std::mem::take(&mut self.ctrl)))
            }
        }
    }

    fn draw(&self, w: usize, s: f32, h: f32, fonts: &Fonts) -> Pixmap {
        let mut c = Canvas::new(w, ((h - 46.0 - self.top(h)) * s) as usize, s, fonts);
        c.fill(SHEET);
        for (key, x, y, w, kh) in self.keys() {
            let (bg, fg) = match key {
                Key::Enter => (FG, BG),
                Key::Shift if self.shift != Shift::Off => (FG, BG),
                Key::Ctrl if self.ctrl => (FG, BG),
                Key::Char(_) => (KEY, FG),
                _ => (KEY_DARK, FG),
            };
            c.rect(x, y, w, kh, 10.0, bg);
            let (mx, my) = (x + w / 2.0, y + kh / 2.0);
            let icon = |c: &mut Canvas, svg| c.icon(svg, mx - 11.0, my - 11.0, 22.0, fg);
            let word = |c: &mut Canvas, t: &str, size| c.text(t, mx, my, 0.5, size, SemiBold, 0.0, fg);
            match key {
                Key::Accent(a) => word(&mut c, &a.to_string(), 19.0),
                Key::Char(' ') => c.text("espaço", mx, my, 0.5, 13.0, Regular, 0.0, MUTED),
                Key::Char(ch) => c.text(&ch.to_string(), mx, my, 0.5, 20.0, Regular, 0.0, fg),
                // Presas: a seta ganha um traço por baixo
                Key::Shift if self.shift == Shift::Lock => icon(&mut c, "M12 3l8 8h-4v5H8v-5H4zM8 20h8"),
                Key::Shift => icon(&mut c, "M12 4l8 9h-4v6H8v-6H4z"),
                Key::Delete => icon(&mut c, "M9 5h12v14H9l-6-7zM12 9.5l5 5M17 9.5l-5 5"),
                Key::Symbols => word(&mut c, if self.symbols { "abc" } else { "#+=" }, 15.0),
                Key::Enter if self.enter.is_empty() => icon(&mut c, "M20 5v7a3 3 0 0 1-3 3H5M9 11l-4 4 4 4"),
                Key::Enter => word(&mut c, self.enter, 15.0),
                Key::Esc => word(&mut c, "Esc", 13.0),
                Key::Tab => word(&mut c, "Tab", 13.0),
                Key::Ctrl => word(&mut c, "Ctrl", 13.0),
                Key::Left => icon(&mut c, "M14 7l-5 5 5 5"),
                Key::Down => icon(&mut c, "M7 10l5 5 5-5"),
                Key::Up => icon(&mut c, "M7 14l5-5 5 5"),
                Key::Right => icon(&mut c, "M10 7l5 5-5 5"),
            }
        }
        c.pm
    }

    /// Copia o teclado para a camada da app.
    pub fn paint(&mut self, pm: &mut Pixmap, s: f32, fonts: &Fonts) {
        let (w, h) = (pm.width() as usize, pm.height() as f32 / s);
        let mode = (self.shift, self.symbols, self.ctrl, crate::theme::epoch());
        self.boards.retain(|b| b.0 .3 == mode.3);
        let i = self.boards.iter().position(|b| b.0 == mode).unwrap_or_else(|| {
            self.boards.push((mode, self.draw(w, s, h, fonts)));
            self.boards.len() - 1
        });
        let board = self.boards[i].1.data();
        let at = (self.top(h) * s) as usize * w * 4;
        pm.data_mut()[at..at + board.len()].copy_from_slice(board);
    }
}
