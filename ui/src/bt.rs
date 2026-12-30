//! Página do Bluetooth: ligar, desligar e ver o que há por perto.

use std::os::unix::net::UnixDatagram;
use std::time::Instant;

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::settings::switch;
use crate::{FG, MUTED, SURFACE};

const ROW: f32 = 64.0;
const LIST: f32 = 232.0;

#[derive(Clone, PartialEq, Default, Debug)]
struct Device {
    kind: String,
    name: String,
}

#[derive(Default)]
pub struct Page {
    pub on: bool,
    phase: String,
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
        let Some((on, phase)) = lines.next().and_then(|l| l.split_once('\t')) else { return false };
        let list: Vec<Device> = lines
            .filter_map(|l| {
                let mut f = l.splitn(3, '\t').skip(1);
                Some(Device { kind: f.next()?.into(), name: f.next()?.into() })
            })
            .collect();
        // Só a ordem mudou: deixa estar, para a lista não andar aos saltos
        let same = list.len() == self.list.len() && list.iter().all(|d| self.list.contains(d));
        if (on == "on", phase) == (self.on, &self.phase) && same {
            return false;
        }
        (self.on, self.phase) = (on == "on", phase.into());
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

    pub fn draw(&self, v: &mut View) {
        v.back("Bluetooth");
        switch(v, 120.0, "Bluetooth", self.on, Act::BtSwitch);
        let note = match self.phase.as_str() {
            "sem-radio" => "Este aparelho não tem Bluetooth",
            "falhou" => "O rádio não respondeu. Desliga e liga outra vez",
            _ if !self.on => "Desligado",
            "a-iniciar" => "A ligar o rádio…",
            _ if self.list.is_empty() => "A procurar aparelhos…",
            _ => "Aparelhos por perto. Ainda não dá para ligar a eles",
        };
        v.c.text(note, 24.0, 206.0, 0.0, 13.5, Regular, 0.0, MUTED);
        let rows = ((v.h - 44.0 - LIST) / ROW) as usize;
        for (i, d) in self.list.iter().take(if self.on { rows } else { 0 }).enumerate() {
            let y = LIST + i as f32 * ROW;
            v.c.rect(16.0, y, 358.0, ROW - 8.0, 20.0, SURFACE);
            v.c.icon(icon(&d.kind), 34.0, y + 17.0, 22.0, FG);
            v.c.text(&crate::short(&d.name, 28), 70.0, y + 28.0, 0.0, 15.5, SemiBold, 0.0, FG);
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
        assert!(p.read("on\tparado\n-50\tsom\tA\n-60\trato\tB C\n"));
        assert!(p.on && p.list[1] == Device { kind: "rato".into(), name: "B C".into() });
        // Trocar só a ordem não redesenha
        assert!(!p.read("on\tparado\n-50\trato\tB C\n-60\tsom\tA\n"));
        assert!(p.read("off\tparado\n") && !p.on && p.list.is_empty());
    }
}
