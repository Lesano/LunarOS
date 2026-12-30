//! Ecrã do Wi-Fi: lista de redes e teclado para a palavra-passe.
//!
//! Fala com o serviço do init: ordens por socket, estado num ficheiro.

use crate::draw::{Canvas, Fonts, Weight::*};
use crate::spring::mix;
use crate::keyboard::{self, Keyboard};
use crate::{inside, BG, FG, GRIP, MUTED, SHEET, SURFACE};
use std::os::unix::net::UnixDatagram;
use std::time::Duration;
use tiny_skia::Pixmap;

const ERROR: u32 = 0xf0876a;
const LIST_Y: f32 = 142.0;
const ROW_H: f32 = 64.0;
fn level(dbm: i32) -> i32 {
    if dbm > -60 { 3 } else if dbm > -75 { 2 } else { 1 }
}

/// Símbolo do Wi-Fi com os arcos cheios até `level`, que pode ir a meio.
pub fn draw_icon(c: &mut Canvas, x: f32, y: f32, size: f32, level: f32, fg: u32, dim: u32) {
    let arcs = ["M10 18a3 3 0 0 1 4 0", "M6 13.5a9 9 0 0 1 12 0", "M2 9a15 15 0 0 1 20 0"];
    for (k, arc) in arcs.iter().enumerate() {
        c.icon(arc, x, y, size, mix(dim, fg, level - k as f32));
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Net {
    pub ssid: String,
    dbm: i32,
    secure: bool,
    saved: bool,
    /// Wi-Fi 4, 5…; 0 quando não se sabe
    era: u8,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Status {
    pub on: bool,
    phase: String,
    ssid: String,
    note: String,
    nets: Vec<Net>,
}

impl Status {
    fn parse(t: &str) -> Option<Self> {
        let mut lines = t.lines();
        let f: Vec<&str> = lines.next()?.split('\t').collect();
        let &[on, phase, ssid, note] = f.as_slice() else { return None };
        let mut nets: Vec<Net> = lines
            .filter_map(|l| {
                let mut f = l.splitn(5, '\t');
                Some(Net {
                    dbm: f.next()?.parse().ok()?,
                    secure: f.next()? == "1",
                    saved: f.next()? == "1",
                    era: f.next()?.parse().ok()?,
                    ssid: f.next()?.to_string(),
                })
            })
            .collect();
        // A rede em uso fica em primeiro; as outras já vêm por força do sinal
        nets.sort_by_key(|n| n.ssid != ssid);
        Some(Self { on: on == "on", phase: phase.into(), ssid: ssid.into(), note: note.into(), nets })
    }

    pub fn joining(&self) -> bool {
        self.on && self.phase == "a-ligar"
    }

    /// Arcos (1 a 3) da rede em uso. `now` é o que já se mostra: só muda com
    /// alguma folga, para não andar a saltar na fronteira.
    pub fn bars(&self, now: i32) -> Option<i32> {
        let name = self.connected()?;
        let d = self.nets.iter().find(|n| n.ssid == name)?.dbm;
        let (low, high) = (level(d - 2), level(d + 2));
        Some(if (low..=high).contains(&now) { now } else { level(d) })
    }

    /// Geração da ligação em uso: 4, 5…
    pub fn era(&self) -> Option<u8> {
        let name = self.connected()?;
        self.nets.iter().find(|n| n.ssid == name).map(|n| n.era).filter(|&e| e > 0)
    }

    /// Nome da rede, se houver ligação.
    pub fn connected(&self) -> Option<&str> {
        (self.on && self.phase == "ligado").then_some(self.ssid.as_str())
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Key {
    Switch,
    Net(usize),
    Back,
    Show,
    Board(keyboard::Key),
}

impl Key {
    /// Teclas que agem ao pousar o dedo, para se escrever depressa.
    pub fn instant(self) -> bool {
        matches!(self, Key::Board(k) if k != keyboard::Key::Enter)
    }
}

pub struct Page {
    pub status: Status,
    /// Rede para a qual se pede a palavra-passe
    asking: Option<String>,
    pass: String,
    show: bool,
    keyboard: Keyboard,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            status: Status::default(),
            asking: None,
            pass: String::new(),
            show: false,
            keyboard: Keyboard::new("Ligar", keyboard::Extras::None),
        }
    }
}

pub fn send(msg: &str) {
    let r = UnixDatagram::unbound().and_then(|s| s.send_to(msg.as_bytes(), "/run/wifi.sock"));
    if let Err(e) = r {
        eprintln!("[ui] Wi-Fi: {e}");
    }
}

/// Corta nomes compridos demais para a linha.
fn short(t: &str, max: usize) -> String {
    if t.chars().count() <= max {
        return t.to_string();
    }
    t.chars().take(max - 1).collect::<String>() + "…"
}

impl Page {
    /// Lê o estado publicado; devolve se mudou.
    pub fn refresh(&mut self, visible: bool) -> bool {
        if visible && self.asking.is_none() && self.status.on && self.status.phase != "a-ligar" {
            use std::time::{SystemTime, UNIX_EPOCH};
            // Com a lista à vista, pede procuras de 10 em 10 segundos
            let t = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis());
            if t % 10_000 < 500 {
                send("scan");
            }
        }
        let t = std::fs::read_to_string("/run/wifi.status").unwrap_or_default();
        match Status::parse(&t) {
            Some(s) if s != self.status => {
                self.status = s;
                true
            }
            _ => false,
        }
    }

    /// Ao abrir o ecrã, começa sempre pela lista.
    /// Está na lista de redes, e não a pedir a palavra-passe?
    pub fn top(&self) -> bool {
        self.asking.is_none()
    }

    pub fn open(&mut self) {
        self.close();
        if self.status.on {
            send("scan");
        }
    }

    fn close(&mut self) {
        self.asking = None;
        self.pass.clear();
        self.show = false;
        self.keyboard.reset();
    }

    // --- Desenho ----------------------------------------------------------

    pub fn draw(&mut self, w: usize, hpx: usize, s: f32, fonts: &Fonts) -> Pixmap {
        let mut c = Canvas::new(w, hpx, s, fonts);
        c.fill(SHEET);
        match self.asking.clone() {
            Some(ssid) => {
                self.draw_password(&mut c, &ssid);
                self.keyboard.paint(&mut c.pm, s, fonts);
            }
            None => self.draw_list(&mut c, hpx as f32 / s),
        }
        c.pm
    }

    fn draw_password(&self, c: &mut Canvas, ssid: &str) {
        c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
        c.text(&short(ssid, 20), 52.0, 88.0, 0.0, 24.0, Bold, 0.0, FG);
        c.text("Palavra-passe", 24.0, 146.0, 0.0, 14.0, Regular, 0.0, MUTED);
        c.rect(16.0, 164.0, 358.0, 56.0, 18.0, SURFACE);
        // A última letra vê-se sempre, para confirmar a tecla
        let n = self.pass.chars().count();
        let shown: String = self
            .pass
            .chars()
            .enumerate()
            .map(|(i, ch)| if self.show || i + 1 == n { ch } else { '•' })
            .skip(n.saturating_sub(22))
            .collect();
        if n == 0 {
            c.text("Pelo menos 8 caracteres", 34.0, 192.0, 0.0, 16.0, Regular, 0.0, GRIP);
        } else {
            c.text(&shown, 34.0, 192.0, 0.0, 18.0, Regular, 0.0, FG);
        }
        let eye = "M2 12s3.5-6.5 10-6.5S22 12 22 12s-3.5 6.5-10 6.5S2 12 2 12zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z";
        c.icon(eye, 334.0, 180.0, 24.0, if self.show { FG } else { GRIP });
    }

    fn draw_list(&self, c: &mut Canvas, h: f32) {
        let st = &self.status;
        c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
        c.text("Wi-Fi", 52.0, 88.0, 0.0, 22.0, Bold, 0.0, FG);
        c.rect(314.0, 73.0, 52.0, 30.0, 15.0, if st.on { FG } else { 0x3a3b44 });
        c.rect(if st.on { 340.0 } else { 318.0 }, 77.0, 22.0, 22.0, 11.0, if st.on { BG } else { MUTED });
        let note = match () {
            _ if !st.on => "Desligado",
            _ if st.phase == "a-iniciar" => "A ligar o rádio…",
            _ if st.nets.is_empty() => "A procurar redes…",
            _ => "Toca numa rede para ligar",
        };
        c.text(note, 24.0, 123.0, 0.0, 14.0, Regular, 0.0, MUTED);
        for (i, n) in st.nets.iter().take(if st.on { Self::rows(h) } else { 0 }).enumerate() {
            let y = LIST_Y + i as f32 * ROW_H;
            let mine = n.ssid == st.ssid;
            let active = mine && st.phase == "ligado";
            let (fg, sub) = if active { (BG, 0x4a4840) } else { (FG, MUTED) };
            c.rect(16.0, y, 358.0, ROW_H - 8.0, 20.0, if active { FG } else { SURFACE });
            let state = if mine && !st.note.is_empty() {
                st.note.as_str()
            } else if n.saved {
                "Guardada"
            } else {
                ""
            };
            let line = match (state, n.era) {
                ("", 0) => None,
                (t, 0) => Some(t.to_string()),
                ("", e) => Some(format!("Wi-Fi {e}")),
                (t, _) if mine && !active => Some(t.to_string()),
                (t, e) => Some(format!("{t} · Wi-Fi {e}")),
            };
            let color = if mine && st.phase == "falhou" { ERROR } else { sub };
            let mid = y + (ROW_H - 8.0) / 2.0;
            c.text(&short(&n.ssid, 26), 34.0, if line.is_some() { mid - 9.0 } else { mid }, 0.0, 16.0, SemiBold, 0.0, fg);
            if let Some(l) = &line {
                c.text(&short(l, 40), 34.0, mid + 11.0, 0.0, 12.0, Regular, 0.0, color);
            }
            // Arcos cheios conforme o sinal, os outros esbatidos
            draw_icon(c, 332.0, mid - 12.0, 24.0, level(n.dbm) as f32, fg, if active { 0xb5b1a6 } else { 0x3a3b44 });
            if n.secure {
                c.icon("M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3", 306.0, mid - 9.0, 18.0, sub);
            }
        }
    }

    fn rows(h: f32) -> usize {
        ((h - 44.0 - LIST_Y) / ROW_H) as usize
    }

    // --- Toque ------------------------------------------------------------

    pub fn hit(&self, p: (f32, f32), h: f32) -> Option<Key> {
        if self.asking.is_none() {
            if inside(p, 300.0, 60.0, 90.0, 56.0) {
                return Some(Key::Switch);
            }
            if inside(p, 0.0, 60.0, 200.0, 56.0) {
                return Some(Key::Back);
            }
            let i = ((p.1 - LIST_Y) / ROW_H).floor();
            let n = self.status.nets.len().min(Self::rows(h));
            return (i >= 0.0 && (i as usize) < n && self.status.on).then_some(Key::Net(i as usize));
        }
        if inside(p, 0.0, 60.0, 56.0, 56.0) {
            return Some(Key::Back);
        }
        if inside(p, 318.0, 164.0, 56.0, 56.0) {
            return Some(Key::Show);
        }
        self.keyboard.hit(p, h).map(Key::Board)
    }

    /// `time` é a hora do toque segundo o kernel: não depende de atrasos.
    pub fn act(&mut self, key: Key, time: Duration) {
        match key {
            Key::Switch => {
                self.status.on = !self.status.on;
                self.status.nets.clear();
                send(if self.status.on { "on" } else { "off" });
            }
            Key::Net(i) => {
                let Some(n) = self.status.nets.get(i).cloned() else { return };
                if self.status.connected() == Some(&n.ssid) {
                    return;
                }
                // Se a guardada falhou, volta a perguntar
                let failed = self.status.ssid == n.ssid && self.status.phase == "falhou";
                if n.secure && (!n.saved || failed) {
                    self.close();
                    self.asking = Some(n.ssid);
                } else {
                    send(&format!("connect\n{}", n.ssid));
                }
            }
            Key::Back => self.close(),
            Key::Show => self.show = !self.show,
            Key::Board(k) => match self.keyboard.press(k, time) {
                Some((keyboard::Key::Char(c), _)) if self.pass.len() + c.len_utf8() <= 63 => self.pass.push(c),
                Some((keyboard::Key::Delete, _)) => {
                    self.pass.pop();
                }
                Some((keyboard::Key::Enter, _)) if self.pass.len() >= 8 => {
                    if let Some(ssid) = &self.asking {
                        send(&format!("connect\n{ssid}\n{}", self.pass));
                    }
                    self.close();
                }
                _ => {}
            },
        }
    }
}
