//! Ecrã do Wi-Fi: lista de redes e teclado para a palavra-passe.
//!
//! Fala com o serviço do init: ordens por socket, estado num ficheiro.

use crate::apps::{Act, View};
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
const PAD_Y: f32 = 426.0;
const SAVE_Y: f32 = 680.0;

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
    /// Segurança antiga, a que não se consegue ligar
    old: bool,
    /// Wi-Fi 4, 5…; 0 quando não se sabe
    era: u8,
    mhz: u32,
    /// Endereço escolhido à mão, "ip máscara router dns"; vazio se automático
    manual: String,
}

impl Net {
    fn channel(&self) -> u32 {
        match self.mhz {
            2484 => 14,
            m @ 2412..=2472 => (m - 2407) / 5,
            m => m.saturating_sub(5000) / 5,
        }
    }
}

const NUMBERS: [&str; 4] = ["Endereço IP", "Máscara", "Router", "DNS"];
const PAD: [char; 12] = ['1', '2', '3', '4', '5', '6', '7', '8', '9', '.', '0', '<'];

/// O que falta corrigir num endereço; vazio se está bem.
fn wrong(v: &[String; 4]) -> &'static str {
    let Some(a) = v.iter().map(|t| t.parse::<std::net::Ipv4Addr>().ok().map(u32::from)).collect::<Option<Vec<_>>>() else {
        return "Cada campo tem quatro números, como 192.168.1.50";
    };
    let (ip, mask, router) = (a[0], a[1], a[2]);
    let host = |x: u32| x & !mask != 0 && x & !mask != !mask;
    match () {
        _ if mask.leading_ones() + mask.trailing_zeros() != 32 || !(8..=30).contains(&mask.leading_ones()) => "A máscara costuma ser 255.255.255.0",
        _ if ip & mask != router & mask => "O endereço e o router têm de ser da mesma rede",
        _ if ip == router => "Esse endereço é o do router",
        _ if !host(ip) || !host(router) || matches!(ip >> 24, 127 | 224..) => "Esse endereço está reservado",
        _ if a[3] == 0 => "Falta o DNS; pode ser o do router",
        _ => "",
    }
}

/// Página do endereço de uma rede.
#[derive(Clone)]
struct Edit {
    by_hand: bool,
    values: [String; 4],
    at: usize,
    /// Só se queixa depois de tentar guardar
    tried: bool,
}

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Status {
    pub on: bool,
    phase: String,
    ssid: String,
    note: String,
    /// Endereço, máscara, router e DNS da ligação
    link: [String; 4],
    mac: String,
    speed: u32,
    nets: Vec<Net>,
}

impl Status {
    fn parse(t: &str) -> Option<Self> {
        let mut lines = t.lines();
        let f: Vec<&str> = lines.next()?.split('\t').collect();
        let &[on, phase, ssid, note, ip, mask, router, dns, mac, speed] = f.as_slice() else { return None };
        let mut nets: Vec<Net> = lines
            .filter_map(|l| {
                let mut f = l.splitn(7, '\t');
                let dbm = f.next()?.parse().ok()?;
                let lock = f.next()?;
                Some(Net {
                    dbm,
                    secure: lock != "0",
                    old: lock == "2",
                    saved: f.next()? == "1",
                    era: f.next()?.parse().ok()?,
                    mhz: f.next()?.parse().ok()?,
                    manual: f.next()?.into(),
                    ssid: f.next()?.to_string(),
                })
            })
            .collect();
        // A rede em uso fica em primeiro; as outras já vêm por força do sinal
        nets.sort_by_key(|n| n.ssid != ssid);
        Some(Self { on: on == "on", phase: phase.into(), ssid: ssid.into(), note: note.into(), link: [ip, mask, router, dns].map(String::from), mac: mac.into(), speed: speed.parse().ok()?, nets })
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
    /// Informações da rede
    Info(usize),
    Join,
    Forget,
    Address,
    ByHand(bool),
    Field(usize),
    Pad(char),
    Save,
    Back,
    Show,
    Board(keyboard::Key),
}

impl Key {
    /// Teclas que agem ao pousar o dedo, para se escrever depressa.
    pub fn instant(self) -> bool {
        matches!(self, Key::Pad(_)) || matches!(self, Key::Board(k) if k != keyboard::Key::Enter)
    }
}

pub struct Page {
    pub status: Status,
    /// Rede para a qual se pede a palavra-passe
    asking: Option<String>,
    /// Rede com as informações abertas
    info: Option<String>,
    edit: Option<Edit>,
    /// Já tocou uma vez em esquecer
    sure: bool,
    pass: String,
    show: bool,
    pub keyboard: Keyboard,
}

/// Onde se estava, para desfazer um "voltar" que o dedo só espreitou.
pub struct Place {
    asking: Option<String>,
    info: Option<String>,
    edit: Option<Edit>,
    pass: String,
    show: bool,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            status: Status::default(),
            asking: None,
            info: None,
            edit: None,
            sure: false,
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
        if visible && self.info.is_some() {
            send("look");
        }
        if visible && self.top() && self.status.on && self.status.phase != "a-ligar" {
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

    /// Está na lista de redes, e não a pedir a palavra-passe?
    pub fn top(&self) -> bool {
        self.asking.is_none() && self.info.is_none()
    }

    /// Quantas páginas para dentro está: lista, rede, endereço.
    pub fn depth(&self) -> u8 {
        !self.top() as u8 + self.edit.is_some() as u8
    }

    pub fn place(&self) -> Place {
        Place { asking: self.asking.clone(), info: self.info.clone(), edit: self.edit.clone(), pass: self.pass.clone(), show: self.show }
    }

    pub fn restore(&mut self, p: Place) {
        (self.asking, self.info, self.edit, self.pass, self.show) = (p.asking, p.info, p.edit, p.pass, p.show);
    }

    /// Ao abrir o ecrã, começa sempre pela lista.
    pub fn open(&mut self) {
        self.close();
        if self.status.on {
            send("scan");
        }
    }

    fn close(&mut self) {
        (self.asking, self.info, self.edit, self.sure) = (None, None, None, false);
        self.pass.clear();
        self.show = false;
        self.keyboard.reset();
    }

    // --- Desenho ----------------------------------------------------------

    pub fn draw(&mut self, w: usize, hpx: usize, s: f32, fonts: &Fonts) -> Pixmap {
        let mut c = Canvas::new(w, hpx, s, fonts);
        c.fill(SHEET);
        // A rede das informações pode ter desaparecido entretanto
        let net = self.info.as_ref().map(|name| self.net(name));
        match self.asking.clone() {
            _ if net.is_some() => match (&self.edit, &net) {
                (Some(e), Some(n)) => Self::draw_edit(&mut c, e, &n.ssid),
                (_, Some(n)) => self.draw_info(&mut c, n),
                _ => {}
            },
            Some(ssid) => {
                self.draw_password(&mut c, &ssid);
                self.keyboard.paint(&mut c.pm, s, fonts);
            }
            None => self.draw_list(&mut c, hpx as f32 / s),
        }
        c.pm
    }

    fn net(&self, name: &str) -> Net {
        let gone = || Net { ssid: name.into(), dbm: -100, secure: false, saved: false, old: false, era: 0, mhz: 0, manual: String::new() };
        self.status.nets.iter().find(|n| n.ssid == name).cloned().unwrap_or_else(gone)
    }

    fn mine(&self, n: &Net) -> bool {
        n.ssid == self.status.ssid && matches!(self.status.phase.as_str(), "ligado" | "a-ligar")
    }

    fn title(c: &mut Canvas, t: &str, own: bool) {
        c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
        // O nome da rede não se traduz
        let t = if own { t.into() } else { crate::lang::tr(t) };
        c.raw(&short(&t, 24), 52.0, 88.0, 0.0, 22.0, Bold, 0.0, FG);
    }

    fn rows_of(&self, n: &Net) -> Vec<(&'static str, String)> {
        let st = &self.status;
        let state = match () {
            _ if n.ssid == st.ssid && !st.note.is_empty() => st.note.clone(),
            _ if n.mhz == 0 => "Fora do alcance".into(),
            _ if n.saved => "Guardada".into(),
            _ => "Ao alcance".into(),
        };
        let mut v = vec![("Estado", state)];
        if n.mhz > 0 {
            v.push(("Sinal", format!("{} · {} dBm", ["Fraco", "Médio", "Forte"][level(n.dbm) as usize - 1], n.dbm)));
            v.push(("Banda", format!("{} · canal {}", if n.mhz > 4900 { "5 GHz" } else { "2,4 GHz" }, n.channel())));
            v.push(("Segurança", if n.old { "Antiga, não suportada" } else if n.secure { "WPA2" } else { "Nenhuma, rede aberta" }.into()));
        }
        if n.era > 0 {
            v.push(("Geração", format!("Wi-Fi {}", n.era)));
        }
        if st.connected() == Some(&n.ssid) {
            // Sempre presente: se aparecesse depois, empurrava os botões
            v.push(("Velocidade", if st.speed > 0 { format!("{} Mb/s", st.speed) } else { "A medir…".into() }));
            v.extend(NUMBERS.into_iter().zip(st.link.iter().cloned()));
        }
        v.push(("MAC do telemóvel", st.mac.clone()));
        v.retain(|r| !r.1.is_empty());
        v
    }

    /// Onde começa a linha do endereço, por baixo das informações.
    fn below(&self, n: &Net) -> f32 {
        116.0 + self.rows_of(n).len() as f32 * 38.0 + 8.0 + 12.0
    }

    fn draw_info(&self, c: &mut Canvas, n: &Net) {
        Self::title(c, &n.ssid, true);
        let rows = self.rows_of(n);
        c.rect(16.0, 116.0, 358.0, rows.len() as f32 * 38.0 + 8.0, 22.0, SURFACE);
        for (i, (name, value)) in rows.iter().enumerate() {
            let mid = 120.0 + 38.0 * (i as f32 + 0.5);
            let bad = i == 0 && n.ssid == self.status.ssid && self.status.phase == "falhou";
            c.text(name, 34.0, mid, 0.0, 14.0, SemiBold, 0.0, FG);
            c.text(&short(&crate::lang::tr(value), 32), 356.0, mid, 1.0, 13.0, Regular, 0.0, if bad { ERROR } else { MUTED });
        }
        if !n.saved && !self.mine(n) {
            if n.mhz > 0 && !n.old {
                c.rect(16.0, self.below(n), 358.0, 54.0, 20.0, FG);
                c.text("Ligar", 195.0, self.below(n) + 27.0, 0.5, 15.0, SemiBold, 0.0, BG);
            }
            return;
        }
        let y = self.below(n);
        c.rect(16.0, y, 358.0, 54.0, 20.0, SURFACE);
        c.text("Mudar o endereço IP", 34.0, y + 27.0, 0.0, 15.0, SemiBold, 0.0, FG);
        c.text(if n.manual.is_empty() { "Automático" } else { "Manual" }, 334.0, y + 27.0, 1.0, 13.0, Regular, 0.0, MUTED);
        c.icon("M9 6l6 6-6 6", 338.0, y + 18.0, 18.0, MUTED);
        let join = !self.mine(n) && n.mhz > 0;
        let (x, w) = if join { (199.0, 175.0) } else { (16.0, 358.0) };
        if join {
            c.rect(16.0, y + 64.0, 175.0, 54.0, 20.0, FG);
            c.text("Ligar", 103.5, y + 91.0, 0.5, 15.0, SemiBold, 0.0, BG);
        }
        c.rect(x, y + 64.0, w, 54.0, 20.0, if self.sure { ERROR } else { SURFACE });
        let (t, fg) = if self.sure { ("Toca outra vez", BG) } else { ("Esquecer rede", ERROR) };
        c.text(t, x + w / 2.0, y + 91.0, 0.5, 15.0, SemiBold, 0.0, fg);
    }

    fn draw_edit(c: &mut Canvas, e: &Edit, ssid: &str) {
        Self::title(c, "Endereço IP", false);
        c.rect(16.0, 116.0, 358.0, 46.0, 18.0, SURFACE);
        for (i, t) in ["Automático", "Manual"].into_iter().enumerate() {
            let (x, on) = (20.0 + i as f32 * 175.0, e.by_hand == (i == 1));
            if on {
                c.rect(x, 120.0, 175.0, 38.0, 15.0, FG);
            }
            c.text(t, x + 87.5, 139.0, 0.5, 14.0, SemiBold, 0.0, if on { BG } else { MUTED });
        }
        if !e.by_hand {
            c.text("O router escolhe o endereço do telemóvel.", 195.0, 196.0, 0.5, 14.0, Regular, 0.0, MUTED);
            c.text(&format!("Só para a rede {}.", short(ssid, 24)), 195.0, 218.0, 0.5, 13.0, Regular, 0.0, GRIP);
            return;
        }
        for (i, name) in NUMBERS.into_iter().enumerate() {
            let y = 174.0 + i as f32 * 54.0;
            let on = i == e.at;
            c.rect(16.0, y, 358.0, 48.0, 16.0, if on { 0x2b2c34 } else { SURFACE });
            c.text(name, 34.0, y + 24.0, 0.0, 14.0, SemiBold, 0.0, if on { FG } else { MUTED });
            c.raw(&e.values[i], 352.0, y + 24.0, 1.0, 16.0, Regular, 0.0, FG);
            if on {
                c.rect(355.0, y + 14.0, 2.0, 20.0, 1.0, FG);
            }
        }
        let bad = wrong(&e.values);
        let (t, color) = if e.tried && !bad.is_empty() { (bad, ERROR) } else { ("Escolhe um que mais ninguém use na tua rede", GRIP) };
        c.text(t, 195.0, 405.0, 0.5, 12.5, Regular, 0.0, color);
        for (i, k) in PAD.into_iter().enumerate() {
            let (x, y) = (16.0 + (i % 3) as f32 * 121.0, PAD_Y + (i / 3) as f32 * 62.0);
            c.rect(x, y, 116.0, 56.0, 18.0, if k.is_ascii_digit() { 0x24252c } else { 0x1a1b20 });
            match k {
                '<' => c.icon("M9 6h11v12H9l-6-6zM12.5 9.500l5 5M17.500 9.500l-5 5", x + 47.0, y + 17.0, 22.0, FG),
                k => {
                    c.text(&k.to_string(), x + 58.0, y + 28.0, 0.5, 20.0, SemiBold, 0.0, FG);
                }
            }
        }
        c.rect(16.0, SAVE_Y, 358.0, 54.0, 20.0, FG);
        c.text("Guardar", 195.0, SAVE_Y + 27.0, 0.5, 15.0, SemiBold, 0.0, BG);
    }

    fn draw_password(&self, c: &mut Canvas, ssid: &str) {
        c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
        c.raw(&short(ssid, 20), 52.0, 88.0, 0.0, 24.0, Bold, 0.0, FG);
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
            c.raw(&shown, 34.0, 192.0, 0.0, 18.0, Regular, 0.0, FG);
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
            _ => "Toca para ligar, ou na seta para mais",
        };
        c.text(note, 24.0, 123.0, 0.0, 14.0, Regular, 0.0, MUTED);
        self.draw_nets(c, LIST_Y, Self::rows(h), true);
    }

    /// As redes na página da preparação, que cabem entre `y` e o botão.
    pub fn inline(&self, v: &mut View) {
        const TOP: f32 = 190.0;
        let st = &self.status;
        if !st.on {
            v.c.rect(16.0, TOP, 358.0, ROW_H - 8.0, 20.0, SURFACE);
            v.c.text("Ligar o Wi-Fi", 34.0, TOP + 28.0, 0.0, 16.0, SemiBold, 0.0, FG);
            v.c.rect(304.0, TOP + 13.0, 52.0, 30.0, 15.0, 0x3a3b44);
            v.c.rect(308.0, TOP + 17.0, 22.0, 22.0, 11.0, MUTED);
            return v.zone([16.0, TOP, 358.0, ROW_H], Act::WifiOn);
        }
        if st.nets.is_empty() {
            draw_icon(v.c, 143.0, 300.0, 104.0, 0.0, FG, 0x3a3b44);
            return v.c.text("A procurar redes…", 195.0, 440.0, 0.5, 17.0, SemiBold, 0.0, MUTED);
        }
        let n = ((v.h - 128.0 - TOP) / ROW_H) as usize;
        self.draw_nets(v.c, TOP, n, false);
        for i in 0..st.nets.len().min(n) {
            v.zone([16.0, TOP + i as f32 * ROW_H, 358.0, ROW_H], Act::Net(i as u8));
        }
    }

    /// `more` põe a seta das informações.
    fn draw_nets(&self, c: &mut Canvas, top: f32, most: usize, more: bool) {
        let st = &self.status;
        for (i, n) in st.nets.iter().take(if st.on { most } else { 0 }).enumerate() {
            let y = top + i as f32 * ROW_H;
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
            c.raw(&short(&n.ssid, 23), 34.0, if line.is_some() { mid - 9.0 } else { mid }, 0.0, 16.0, SemiBold, 0.0, fg);
            if let Some(l) = &line {
                c.text(&short(&crate::lang::tr(l), 40), 34.0, mid + 11.0, 0.0, 12.0, Regular, 0.0, color);
            }
            // Arcos cheios conforme o sinal, os outros esbatidos
            let right = if more { 0.0 } else { 30.0 };
            draw_icon(c, 300.0 + right, mid - 12.0, 24.0, level(n.dbm) as f32, fg, if active { 0xb5b1a6 } else { 0x3a3b44 });
            if n.secure {
                c.icon("M6 11h12v9H6zM8.5 11V8a3.5 3.5 0 0 1 7 0v3", 274.0 + right, mid - 9.0, 18.0, sub);
            }
            if more {
                c.icon("M9 6l6 6-6 6", 338.0, mid - 10.0, 20.0, sub);
            }
        }
    }

    fn rows(h: f32) -> usize {
        ((h - 44.0 - LIST_Y) / ROW_H) as usize
    }

    // --- Toque ------------------------------------------------------------

    pub fn hit(&self, p: (f32, f32), h: f32) -> Option<Key> {
        if let Some(name) = &self.info {
            if inside(p, 0.0, 60.0, 200.0, 50.0) {
                return Some(Key::Back);
            }
            let Some(e) = &self.edit else {
                let n = self.net(name);
                let y = self.below(&n);
                let (kept, join) = (n.saved || self.mine(&n), !self.mine(&n) && n.mhz > 0 && !n.old);
                return match () {
                    _ if !kept => (join && inside(p, 16.0, y, 358.0, 54.0)).then_some(Key::Join),
                    _ if inside(p, 16.0, y, 358.0, 58.0) => Some(Key::Address),
                    _ if !inside(p, 16.0, y + 60.0, 358.0, 62.0) => None,
                    _ if n.mhz > 0 && !self.mine(&n) && p.0 < 195.0 => Some(Key::Join),
                    _ => Some(Key::Forget),
                };
            };
            if inside(p, 16.0, 112.0, 358.0, 54.0) {
                return Some(Key::ByHand(p.0 > 195.0));
            }
            if !e.by_hand {
                return None;
            }
            if inside(p, 16.0, 171.0, 358.0, 216.0) {
                return Some(Key::Field(((p.1 - 171.0) / 54.0) as usize));
            }
            if inside(p, 14.0, PAD_Y - 3.0, 362.0, 248.0) {
                let (i, j) = (((p.0 - 14.0) / 121.0) as usize, ((p.1 - PAD_Y + 3.0) / 62.0) as usize);
                return PAD.get(j.min(3) * 3 + i.min(2)).map(|&k| Key::Pad(k));
            }
            return inside(p, 16.0, SAVE_Y, 358.0, 58.0).then_some(Key::Save);
        }
        if self.asking.is_none() {
            if inside(p, 300.0, 60.0, 90.0, 56.0) {
                return Some(Key::Switch);
            }
            if inside(p, 0.0, 60.0, 200.0, 56.0) {
                return Some(Key::Back);
            }
            let i = ((p.1 - LIST_Y) / ROW_H).floor();
            let n = self.status.nets.len().min(Self::rows(h));
            return (i >= 0.0 && (i as usize) < n && self.status.on).then_some(if p.0 > 326.0 { Key::Info(i as usize) } else { Key::Net(i as usize) });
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
        // Só o segundo toque seguido é que esquece
        let sure = std::mem::take(&mut self.sure);
        match key {
            Key::Info(i) => self.info = self.status.nets.get(i).map(|n| n.ssid.clone()),
            Key::Join => {
                let Some(i) = self.info.take().and_then(|n| self.status.nets.iter().position(|x| x.ssid == n)) else { return };
                self.act(Key::Net(i), time);
            }
            Key::Forget if !sure => self.sure = true,
            Key::Forget => {
                if let Some(name) = self.info.take() {
                    send(&format!("forget\n{name}"));
                }
            }
            Key::Address => {
                let Some(n) = self.info.as_ref().map(|n| self.net(n)) else { return };
                let mut values = self.status.link.clone();
                if !n.manual.is_empty() {
                    values.iter_mut().zip(n.manual.split(' ')).for_each(|(v, m)| *v = m.into());
                } else if self.status.connected() != Some(&n.ssid) || values[0].is_empty() {
                    values = ["192.168.1.", "255.255.255.0", "192.168.1.1", "192.168.1.1"].map(String::from);
                }
                self.edit = Some(Edit { by_hand: !n.manual.is_empty(), values, at: 0, tried: false });
            }
            Key::ByHand(on) => {
                let Some(e) = &mut self.edit else { return };
                e.by_hand = on;
                let name = self.info.clone().unwrap_or_default();
                if !on && !self.net(&name).manual.is_empty() {
                    send(&format!("ip\n{name}\n"));
                    self.edit = None;
                }
            }
            Key::Field(i) => {
                if let Some(e) = &mut self.edit {
                    e.at = i.min(3);
                }
            }
            Key::Pad(k) => {
                let Some(e) = &mut self.edit else { return };
                let v = &mut e.values[e.at];
                match k {
                    '<' => {
                        v.pop();
                    }
                    k if v.len() < 15 => v.push(k),
                    _ => {}
                }
            }
            Key::Save => {
                let Some(e) = &mut self.edit else { return };
                e.tried = true;
                if !wrong(&e.values).is_empty() {
                    return;
                }
                send(&format!("ip\n{}\n{}", self.info.as_deref().unwrap_or(""), e.values.join(" ")));
                self.edit = None;
            }
            // Um teclado a sério também serve para escrever o endereço
            Key::Board(k) if self.info.is_some() => match k {
                keyboard::Key::Char(c) if c.is_ascii_digit() || c == '.' => self.act(Key::Pad(c), time),
                keyboard::Key::Delete => self.act(Key::Pad('<'), time),
                keyboard::Key::Enter if self.edit.as_ref().is_some_and(|e| e.by_hand) => self.act(Key::Save, time),
                _ => {}
            },
            Key::Back if self.edit.take().is_some() => {}
            Key::Switch => {
                self.status.on = !self.status.on;
                self.status.nets.clear();
                send(if self.status.on { "on" } else { "off" });
            }
            Key::Net(i) => {
                let Some(n) = self.status.nets.get(i).cloned() else { return };
                if self.status.connected() == Some(&n.ssid) {
                    return self.act(Key::Info(i), time);
                }
                // Se a guardada já não serve, volta a perguntar
                let failed = self.status.ssid == n.ssid && self.status.phase == "falhou" && self.status.note == "Palavra-passe errada";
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_estado() {
        let t = "on\tligado\tCasa\tLigado\t10.0.0.5\t255.0.0.0\t10.0.0.1\t1.1.1.1\t02:00:00:00:00:01\t433\n\
                 -70\t0\t0\t4\t2437\t\tCafé\tnovo\n-50\t1\t1\t5\t5180\t10.0.0.5 255.0.0.0 10.0.0.1 1.1.1.1\tCasa\n";
        let s = Status::parse(t).unwrap();
        assert_eq!((s.nets[0].ssid.as_str(), s.nets[0].channel(), s.speed), ("Casa", 36, 433));
        assert_eq!((s.nets[1].ssid.as_str(), s.nets[1].channel()), ("Café\tnovo", 6));
        assert_eq!(s.link[2], "10.0.0.1");
    }

    #[test]
    fn enderecos_errados() {
        let w = |a: [&str; 4]| wrong(&a.map(String::from));
        assert_eq!(w(["192.168.1.50", "255.255.255.0", "192.168.1.1", "1.1.1.1"]), "");
        for bad in [["192.168.1.", "255.255.255.0", "192.168.1.1", "1.1.1.1"], ["192.168.2.5", "255.255.255.0", "192.168.1.1", "1.1.1.1"],
            ["192.168.1.1", "255.255.255.0", "192.168.1.1", "1.1.1.1"], ["192.168.1.255", "255.255.255.0", "192.168.1.1", "1.1.1.1"],
            ["192.168.1.5", "255.0.255.0", "192.168.1.1", "1.1.1.1"]] {
            assert_ne!(w(bad), "", "{bad:?}");
        }
    }
}
