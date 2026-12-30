//! Definições guardadas em /data e a app que as muda.

use crate::apps::{title, Act, View};
use crate::draw::Weight::*;
use crate::pin::{Entry, Pad};
use crate::{theme, BG, FG, MUTED, SURFACE};
use std::fs;
use std::io::Write;

const PATH: &str = "/data/definicoes";
const READY: &str = "/run/dados";

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    pub light: bool,
    pub icon: u8,
    pub clock: u8,
    pub shape: u8,
    pub bright: f32,
    pub slots: [usize; 4],
    /// Sal e resumo do PIN, nunca o próprio PIN
    pub pin: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { light: false, icon: 0, clock: 0, shape: 0, bright: 0.7, slots: [5, 6, 10, 9], pin: None }
    }
}

/// O serviço de dados já terminou de abrir a partição?
pub fn ready() -> bool {
    fs::exists(READY).unwrap_or(false)
}

/// A partição está aberta e aceita ficheiros.
pub fn storage() -> bool {
    fs::read_to_string(READY).is_ok_and(|t| t.trim() == "ok")
}

/// Grava de uma vez: um corte de energia deixa o ficheiro antigo ou o novo.
pub fn write(path: &str, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = format!("{path}.novo");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    fs::rename(tmp, path)
}

impl Settings {
    fn parse(t: &str) -> Self {
        let mut s = Self::default();
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "claro" => s.light = v == "1",
                "icones" => s.icon = v.parse().unwrap_or(0),
                "relogio" => s.clock = v.parse().unwrap_or(0),
                "forma" => s.shape = v.parse().unwrap_or(0),
                "brilho" => s.bright = v.parse().unwrap_or(0.7f32).clamp(0.0, 1.0),
                "atalhos" => {
                    let apps: Vec<usize> = v.split(',').filter_map(|n| n.parse().ok()).filter(|&n| n < crate::APPS.len()).collect();
                    if let Ok(a) = apps.try_into() {
                        s.slots = a;
                    }
                }
                "pin" => s.pin = Some(v.to_string()),
                _ => {}
            }
        }
        s
    }

    fn text(&self) -> String {
        let [a, b, c, d] = self.slots;
        let mut t = format!(
            "claro={}\nicones={}\nrelogio={}\nforma={}\nbrilho={}\natalhos={a},{b},{c},{d}\n",
            self.light as u8, self.icon, self.clock, self.shape, self.bright
        );
        if let Some(p) = &self.pin {
            t += &format!("pin={p}\n");
        }
        t
    }

    pub fn load() -> Self {
        if storage() { Self::parse(&fs::read_to_string(PATH).unwrap_or_default()) } else { Self::default() }
    }

    pub fn save(&self) {
        if storage() {
            if let Err(e) = write(PATH, &self.text()) {
                eprintln!("[ui] definições: {e}");
            }
        }
    }

    pub fn apply(&self) {
        theme::set(self.light, self.icon, self.clock, self.shape);
    }
}

#[derive(Clone, PartialEq, Default)]
enum Step {
    #[default]
    None,
    /// Confirma o PIN actual antes de o mudar (true) ou tirar (false)
    Check(bool),
    New,
    Repeat(String),
}

#[derive(Default)]
pub struct App {
    step: Step,
    pad: Pad,
}

impl App {
    pub fn open(&mut self) {
        self.step = Step::None;
    }

    fn go(&mut self, step: Step) {
        self.pad.clear();
        self.step = step;
    }

    /// Devolve se as definições mudaram.
    pub fn act(&mut self, a: Act, s: &mut Settings) -> bool {
        match a {
            Act::Light => s.light = !s.light,
            Act::Icon(i) => s.icon = i,
            Act::Clock(i) => s.clock = i,
            Act::Shape(i) => s.shape = i,
            Act::Back => self.go(Step::None),
            Act::PinSet => self.go(if s.pin.is_some() { Step::Check(true) } else { Step::New }),
            Act::PinRemove => self.go(Step::Check(false)),
            Act::Digit(d) => {
                let Entry::Done(pin) = self.pad.press(d) else { return false };
                match self.step.clone() {
                    Step::Check(change) => {
                        if !s.pin.as_deref().is_some_and(|h| self.pad.check(h, &pin)) {
                            return false;
                        }
                        if change {
                            self.go(Step::New);
                            return false;
                        }
                        s.pin = None;
                        self.go(Step::None);
                    }
                    Step::New => {
                        self.go(Step::Repeat(pin));
                        return false;
                    }
                    Step::Repeat(first) => {
                        if first != pin {
                            self.go(Step::New);
                            self.pad.message = "Não são iguais. Começa outra vez".into();
                            return false;
                        }
                        s.pin = Some(crate::pin::hash(&pin));
                        self.go(Step::None);
                    }
                    Step::None => return false,
                }
            }
            _ => return false,
        }
        true
    }

    pub fn draw(&self, v: &mut View, s: &Settings) {
        if self.step != Step::None {
            let t = match self.step {
                Step::Check(_) => "PIN actual",
                Step::New => "Novo PIN",
                _ => "Repete o PIN",
            };
            v.back(t);
            let y = v.h / 2.0 - 190.0;
            self.pad.draw(v, y);
            return;
        }
        title(v, "Definições");
        let mut y = 128.0;
        let card = |v: &mut View, y: f32, h: f32| v.c.rect(16.0, y, 358.0, h, 22.0, SURFACE);

        card(v, y, 60.0);
        v.c.text("Modo claro", 34.0, y + 30.0, 0.0, 16.0, SemiBold, 0.0, FG);
        v.c.rect(304.0, y + 15.0, 52.0, 30.0, 15.0, if s.light { FG } else { 0x3a3b44 });
        v.c.rect(if s.light { 329.0 } else { 307.0 }, y + 18.0, 24.0, 24.0, 12.0, if s.light { BG } else { FG });
        v.zone([16.0, y, 358.0, 60.0], Act::Light);
        y += 72.0;

        let rows: [(&str, u8, fn(u8) -> Act); 2] =
            [("Cor dos ícones", s.icon, Act::Icon), ("Cor do relógio", s.clock, Act::Clock)];
        for (name, now, act) in rows {
            card(v, y, 96.0);
            v.c.text(name, 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
            for i in 0..theme::COLORS.len() {
                let x = 34.0 + i as f32 * 41.4;
                v.c.rect(x, y + 48.0, 32.0, 32.0, 16.0, theme::color(i));
                if i == now as usize {
                    v.c.outline(x - 4.0, y + 44.0, 40.0, 40.0, 20.0, 2.0, FG);
                }
                v.zone([x - 4.7, y + 38.0, 41.4, 52.0], act(i as u8));
            }
            y += 108.0;
        }

        card(v, y, 96.0);
        v.c.text("Forma dos ícones", 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
        for (i, (name, r)) in theme::SHAPES.iter().enumerate() {
            let x = 30.0 + i as f32 * 112.0;
            let on = i == s.shape as usize;
            v.c.rect(x, y + 45.0, 106.0, 38.0, r / 2.2, if on { FG } else { 0x24252c });
            v.c.text(name, x + 53.0, y + 64.0, 0.5, 14.0, SemiBold, 0.0, if on { BG } else { FG });
            v.zone([x - 3.0, y + 40.0, 112.0, 50.0], Act::Shape(i as u8));
        }
        y += 108.0;

        let set = s.pin.is_some();
        card(v, y, if set { 112.0 } else { 60.0 });
        v.c.text(if set { "Mudar PIN" } else { "Definir PIN" }, 34.0, y + 30.0, 0.0, 16.0, SemiBold, 0.0, FG);
        v.c.text(if set { "Ligado" } else { "Desligado" }, 356.0, y + 30.0, 1.0, 14.0, Regular, 0.0, MUTED);
        v.zone([16.0, y, 358.0, 58.0], Act::PinSet);
        if set {
            v.c.text("Tirar o PIN", 34.0, y + 82.0, 0.0, 16.0, SemiBold, 0.0, 0xf0876a);
            v.zone([16.0, y + 58.0, 358.0, 54.0], Act::PinRemove);
        }
        y += if set { 124.0 } else { 72.0 };

        card(v, y, 60.0);
        v.c.text("Wi-Fi", 34.0, y + 30.0, 0.0, 16.0, SemiBold, 0.0, FG);
        v.c.icon("M9 5l7 7-7 7", 336.0, y + 20.0, 20.0, MUTED);
        v.zone([16.0, y, 358.0, 60.0], Act::Wifi);
        y += 84.0;
        let space = if storage() { free("/data") } else { "Sem armazenamento: nada fica guardado".into() };
        v.c.text(&space, 195.0, y, 0.5, 13.0, Regular, 0.0, MUTED);
    }
}

fn free(path: &str) -> String {
    let Ok(p) = std::ffi::CString::new(path) else { return String::new() };
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(p.as_ptr(), &mut s) != 0 {
            return String::new();
        }
        let gb = |n: u64| n as f64 * s.f_frsize as f64 / 1e9;
        format!("LunarOS · {:.0} GB livres de {:.0} GB", gb(s.f_bavail as u64), gb(s.f_blocks as u64))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guarda_e_le() {
        let s = Settings { light: true, icon: 3, clock: 5, shape: 1, bright: 0.25, slots: [9, 8, 2, 11], pin: Some("aa:bb".into()) };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("lixo\nforma=x\natalhos=1,2\natalhos=99,1,2,3\n"), Settings::default());
    }
}
