//! Página do Bluetooth: ligar, desligar, emparelhar e esquecer aparelhos.

use std::os::unix::net::UnixDatagram;
use std::time::Instant;

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::look::chips;
use crate::settings::{card, switch};
use crate::{BG, FG, MUTED, SURFACE};

const ROW: f32 = 64.0;
const LIST: f32 = 232.0;

#[derive(Clone, PartialEq, Default, Debug)]
struct Device {
    /// novo, guardado, a-ligar ou ligado
    state: String,
    addr: String,
    kind: String,
    name: String,
}

#[derive(Default)]
pub struct Page {
    pub on: bool,
    phase: String,
    note: String,
    list: Vec<Device>,
    asked: Option<Instant>,
}

pub fn send(msg: &str) {
    let r = UnixDatagram::unbound().and_then(|s| s.send_to(msg.as_bytes(), "/run/bt.sock"));
    if let Err(e) = r {
        eprintln!("[ui] Bluetooth: {e}");
    }
}

fn icon(kind: &str) -> &'static str {
    match kind {
        "som" => "M4 14v-2a8 8 0 0 1 16 0v2M4 14h3.5v6H6a2 2 0 0 1-2-2zM20 14h-3.5v6H18a2 2 0 0 0 2-2z",
        "teclado" => "M3 7h18v10H3zM6.5 10.5v.1M10 10.5v.1M14 10.5v.1M17.5 10.5v.1M8 14h8",
        "rato" => "M12 3a5.5 5.5 0 0 1 5.5 5.5v7a5.5 5.5 0 0 1-11 0v-7A5.5 5.5 0 0 1 12 3zM12 7v3",
        "comando" => "M8 7h8a5 5 0 0 1 5 5v2.500a3 3 0 0 1-5.500 1.500H8.500A3 3 0 0 1 3 14.500V12a5 5 0 0 1 5-5zM8 10v4M6 12h4M16 12v.1",
        "telefone" => "M8 3h8a1.500 1.500 0 0 1 1.500 1.500v15A1.500 1.500 0 0 1 16 21H8a1.500 1.500 0 0 1-1.500-1.500v-15A1.500 1.500 0 0 1 8 3zM11 18h2",
        "computador" => "M5 5h14v10H5zM2.500 19h19",
        "relogio" => "M12 17a5 5 0 1 0 0-10 5 5 0 0 0 0 10zM9 7l.7-4h4.600L15 7M9 17l.7 4h4.600L15 17",
        _ => "M7 7.500l10 9L12 21V3l5 4.500-10 9",
    }
}

impl Page {
    /// Lê o estado publicado; devolve se mudou.
    pub fn refresh(&mut self, visible: bool) -> bool {
        if visible && self.on && self.asked.is_none_or(|t| t.elapsed().as_secs() >= 12) {
            self.asked = Some(Instant::now());
            send("scan");
        }
        self.read(&std::fs::read_to_string("/run/bt.status").unwrap_or_default())
    }

    fn read(&mut self, t: &str) -> bool {
        let mut lines = t.lines();
        let head: Option<[&str; 3]> = lines.next().and_then(|l| l.splitn(3, '\t').collect::<Vec<_>>().try_into().ok());
        let Some([on, phase, note]) = head else { return false };
        let list: Vec<Device> = lines
            .filter_map(|l| {
                let [state, addr, kind, name]: [&str; 4] = l.splitn(4, '\t').collect::<Vec<&str>>().try_into().ok()?;
                Some(Device { state: state.into(), addr: addr.into(), kind: kind.into(), name: name.into() })
            })
            .collect();
        // Só a ordem mudou: deixa estar, para a lista não andar aos saltos
        let same = list.len() == self.list.len() && list.iter().all(|d| self.list.contains(d));
        if (on == "on", phase, note) == (self.on, &self.phase, &self.note) && same {
            return false;
        }
        (self.on, self.phase, self.note) = (on == "on", phase.into(), note.into());
        if !same {
            self.list = list;
        }
        true
    }

    pub fn open(&mut self) {
        self.asked = None;
    }

    pub fn missing(&self) -> bool {
        self.phase == "sem-radio"
    }

    pub fn set(&mut self, on: bool) {
        if self.missing() {
            return;
        }
        (self.on, self.phase) = (on, if on { "a-iniciar" } else { "parado" }.into());
        self.list.clear();
        self.asked = None;
        send(if on { "on" } else { "off" });
    }

    /// Nome de um aparelho ligado, para o painel.
    pub fn connected(&self) -> Option<&str> {
        self.list.iter().find(|d| self.on && d.state == "ligado").map(|d| d.name.as_str())
    }

    /// Símbolo do aparelho ligado, para o aviso.
    pub fn connected_icon(&self) -> &'static str {
        self.list.iter().find(|d| d.state == "ligado").map_or(icon(""), |d| icon(&d.kind))
    }

    /// A ligar o rádio ou um aparelho.
    pub fn joining(&self) -> bool {
        self.on && (self.phase == "a-iniciar" || self.list.iter().any(|d| d.state == "a-ligar"))
    }

    /// Toque num aparelho: liga, ou desliga se já está ligado.
    pub fn tap(&mut self, i: usize) {
        let Some(d) = self.list.get_mut(i).filter(|_| self.on) else { return };
        self.note.clear();
        match d.state.as_str() {
            "ligado" => send(&format!("disconnect\t{}", d.addr)),
            "a-ligar" => {}
            _ if d.kind == "som" => self.note = "Os auscultadores ficam para quando houver som".into(),
            _ if ["telefone", "computador"].contains(&d.kind.as_str()) => self.note = "Por agora só teclados, ratos e comandos".into(),
            _ => {
                send(&format!("connect\t{}", d.addr));
                d.state = "a-ligar".into();
            }
        }
    }

    pub fn forget(&mut self, i: usize) {
        if i < self.list.len() {
            send(&format!("forget\t{}", self.list.remove(i).addr));
        }
    }

    pub fn draw(&self, v: &mut View, keys: u8) {
        v.back("Bluetooth");
        switch(v, 120.0, "Bluetooth", self.on, Act::BtSwitch);
        let note = match self.phase.as_str() {
            "sem-radio" => "Este aparelho não tem Bluetooth",
            "falhou" => "O rádio não respondeu. Desliga e liga outra vez",
            _ if !self.on => "Desligado",
            "a-iniciar" => "A ligar o rádio…",
            _ if !self.note.is_empty() => &self.note,
            _ if self.list.is_empty() => "A procurar aparelhos…",
            _ => "Toca num teclado, rato ou comando para ligar",
        };
        v.c.text(note, 24.0, 206.0, 0.0, 13.5, Regular, 0.0, MUTED);
        let typing = self.on && self.list.iter().any(|d| d.kind == "teclado" && d.state == "ligado");
        let foot = if typing { 104.0 } else { 0.0 };
        if typing {
            let y = v.h - 44.0 - 96.0;
            card(v, y, 96.0);
            v.c.text("Teclas do teclado", 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
            chips(v, y + 44.0, &crate::input::LAYOUTS, keys, Act::Layout);
        }
        let rows = ((v.h - 44.0 - foot - LIST) / ROW) as usize;
        for (i, d) in self.list.iter().take(if self.on { rows } else { 0 }).enumerate() {
            let y = LIST + i as f32 * ROW;
            let live = d.state == "ligado";
            let (bg, fg, sub) = if live { (FG, BG, 0x4a4840) } else { (SURFACE, FG, MUTED) };
            v.c.rect(16.0, y, 358.0, ROW - 8.0, 20.0, bg);
            v.c.icon(icon(&d.kind), 34.0, y + 17.0, 22.0, fg);
            let about = match d.state.as_str() {
                "ligado" => "Ligado",
                "a-ligar" => "A ligar…",
                "guardado" => "Emparelhado",
                _ => "",
            };
            let up = if about.is_empty() { 0.0 } else { 9.0 };
            v.c.text(&crate::short(&d.name, 25), 70.0, y + 28.0 - up, 0.0, 15.5, SemiBold, 0.0, fg);
            v.c.text(about, 70.0, y + 39.0, 0.0, 12.0, Regular, 0.0, sub);
            v.zone([16.0, y, 358.0, ROW - 8.0], Act::BtDevice(i as u8));
            if ["ligado", "guardado"].contains(&d.state.as_str()) {
                v.c.icon("M5 7h14M10 7V4.500h4V7M7 7l1 13h8l1-13M10.500 11v5M13.500 11v5", 330.0, y + 17.0, 21.0, sub);
                v.zone([314.0, y, 60.0, ROW - 8.0], Act::BtForget(i as u8));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status() {
        let mut p = Page::default();
        assert!(!p.read(""));
        assert!(p.read("on\tparado\t\nnovo\tx/0\tsom\tA\nligado\ty/1\trato\tB C\n"));
        assert!(p.on && p.list[1].name == "B C" && p.connected() == Some("B C"));
        // Trocar só a ordem não redesenha
        assert!(!p.read("on\tparado\t\nligado\ty/1\trato\tB C\nnovo\tx/0\tsom\tA\n"));
        assert!(p.read("off\tparado\t\n") && !p.on && p.list.is_empty());
    }
}
