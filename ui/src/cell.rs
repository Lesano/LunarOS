//! Rede móvel nas Definições: estado do cartão, operadora e PIN.
//!
//! Fala com o serviço do init: ordens por socket, estado num ficheiro.

use crate::apps::{Act, View};
use crate::draw::{Canvas, Weight::*};
use crate::pin::{Entry, Pad};
use crate::settings::{card, switch};
use crate::{FG, MUTED};
use std::os::unix::net::UnixDatagram;
use std::time::{Duration, Instant};

const ALERT: u32 = 0xf0876a;
/// O modem responde em segundos; depois disto deixa-se tentar outra vez
const PATIENCE: Duration = Duration::from_secs(20);

#[derive(Clone, PartialEq, Default, Debug)]
pub struct Status {
    pub on: bool,
    state: String,
    /// Tentativas que sobram
    left: u8,
    name: String,
    tech: String,
    bars: u8,
    roaming: bool,
    answers: u32,
    good: bool,
}

impl Status {
    fn parse(t: &str) -> Option<Self> {
        let f: Vec<&str> = t.lines().next()?.split('\t').collect();
        let &[on, state, left, name, tech, bars, roaming, answers, good] = f.as_slice() else { return None };
        Some(Self {
            on: on == "on",
            state: state.into(),
            left: left.parse().ok()?,
            name: name.into(),
            tech: tech.into(),
            bars: bars.parse().ok()?,
            roaming: roaming == "1",
            answers: answers.parse().ok()?,
            good: good == "1",
        })
    }

    /// Operadora, se estiver ligado a ela.
    pub fn connected(&self) -> Option<&str> {
        (self.on && self.state == "ligado").then_some(self.name.as_str())
    }

    pub fn bars(&self) -> u8 {
        if self.connected().is_some() { self.bars } else { 0 }
    }

    pub fn tech(&self) -> Option<&str> {
        self.connected().and(Some(self.tech.as_str())).filter(|t| !t.is_empty())
    }

    /// Há cartão, e portanto sinal a mostrar.
    pub fn card(&self) -> bool {
        self.on && matches!(self.state.as_str(), "ligado" | "procura" | "recusado" | "pin" | "puk")
    }

    pub fn wants_pin(&self) -> bool {
        self.on && self.state == "pin"
    }

    /// Uma linha para a lista das Definições.
    pub fn summary(&self) -> &str {
        match self.state.as_str() {
            _ if !self.on && !self.state.is_empty() => "Desligada",
            "ligado" => &self.name,
            "pin" => "O cartão pede o PIN",
            "puk" => "Cartão bloqueado",
            "procura" => "À procura de rede",
            "recusado" => "A operadora recusou o cartão",
            "a-ler" => "A ler o cartão",
            "estragado" => "Não consigo ler o cartão",
            "sem-cartao" => "Sem cartão",
            _ => "Modem por responder",
        }
    }
}

/// Triângulo do sinal, com `h` de lado e centrado em `cy`, cheio da ponta
/// esquerda até `bars`.
pub fn draw_icon(c: &mut Canvas, x: f32, cy: f32, h: f32, bars: u8, fg: u32, dim: u32) {
    // Num quadro de 24 ocupa 20, de 2 a 22. Encher é o mesmo triângulo mais
    // pequeno, com a ponta no mesmo sítio
    for (part, hex) in [(1.0, dim), (bars.min(4) as f32 / 4.0, fg)] {
        let size = h * 1.2 * part;
        if size > 0.0 {
            c.shape("M3.2 22H20.8A1.2 1.2 0 0 0 22 20.8V3.2A.7.7 0 0 0 20.8 2.7L2.7 20.8A.7.7 0 0 0 3.2 22z", x - size / 12.0, cy + h / 2.0 - size * 22.0 / 24.0, size, hex);
        }
    }
}

/// "4G", "3G+"…, encostado a `x` pela direita. O mais fica pequeno, em cima.
/// Devolve onde começa.
pub fn draw_tech(c: &mut Canvas, t: &str, mut x: f32, cy: f32, size: f32, ink: u32) -> f32 {
    let main = t.trim_end_matches('+');
    if main.len() < t.len() {
        let (w, arm) = (size * 0.44, size * 0.12);
        let (mx, my) = (x - w / 2.0, cy - size * 0.24);
        c.rect(mx - w / 2.0, my - arm / 2.0, w, arm, arm / 2.0, ink);
        c.rect(mx - arm / 2.0, my - w / 2.0, arm, w, arm / 2.0, ink);
        x -= w + 1.0;
    }
    c.raw(main, x, cy, 1.0, size, Bold, 0.0, ink);
    x - main.chars().map(c.measure(size)).sum::<f32>()
}

#[derive(Default)]
pub struct Page {
    pub status: Status,
    pad: Pad,
    /// Quando se mandou o PIN, à espera da resposta
    sent: Option<Instant>,
}

impl Page {
    pub fn open(&mut self) {
        if self.sent.is_none() {
            self.pad.clear();
        }
    }

    pub fn act(&mut self, a: Act) {
        match a {
            Act::Mobile => {
                self.status.on = !self.status.on;
                send(if self.status.on { "on" } else { "off" });
            }
            Act::Digit(d) if self.status.wants_pin() => {
                if let Entry::Done(code) = self.pad.press(d) {
                    send(&format!("pin\n{code}"));
                    self.sent = Some(Instant::now());
                    self.pad.busy = true;
                    self.pad.message = "A confirmar…".into();
                }
            }
            _ => {}
        }
    }

    /// Lê o estado; devolve se há algo novo a mostrar.
    pub fn refresh(&mut self) -> bool {
        let t = std::fs::read_to_string("/run/cell.status").unwrap_or_default();
        self.take(Status::parse(&t).unwrap_or_default())
    }

    fn take(&mut self, new: Status) -> bool {
        let answered = new.answers != self.status.answers;
        if self.sent.is_some_and(|t| answered || t.elapsed() > PATIENCE) {
            self.sent = None;
            self.pad.busy = false;
            self.pad.message = match (answered, new.good) {
                (true, true) => String::new(),
                (true, false) => "PIN errado".into(),
                _ => "O modem não respondeu. Tenta outra vez".into(),
            };
        } else if new == self.status {
            return false;
        }
        self.status = new;
        true
    }

    /// Cima do teclado do PIN.
    fn pad_top(h: f32) -> f32 {
        h / 2.0 - 140.0
    }

    pub fn draw(&self, v: &mut View) {
        v.back("Rede móvel");
        let st = &self.status;
        switch(v, 116.0, "Rede móvel", st.on, Act::Mobile);
        if st.wants_pin() {
            v.c.text("PIN do cartão", 195.0, 206.0, 0.5, 20.0, SemiBold, 0.0, FG);
            let (text, color) = match st.left {
                1 => ("É a última tentativa: se falhar, o cartão bloqueia".to_string(), ALERT),
                n => (format!("Restam {n} tentativas"), MUTED),
            };
            v.c.text(&text, 195.0, 234.0, 0.5, 13.5, Regular, 0.0, color);
            self.pad.draw(v, Self::pad_top(v.h));
            return;
        }
        card(v, 188.0, 84.0);
        draw_icon(v.c, 34.0, 230.0, 24.0, st.bars(), FG, 0x45464e);
        v.c.text(st.summary(), 78.0, 220.0, 0.0, 17.0, SemiBold, 0.0, FG);
        let about = match st.state.as_str() {
            _ if !st.on => "Sem chamadas, mensagens nem dados",
            "ligado" if st.roaming => "Fora da tua rede: pode custar mais",
            "ligado" => match st.tech.as_str() {
                "4G" => "Ligado à rede 4G",
                "4G+" => "Ligado à rede 4G+",
                "3G+" => "Ligado à rede 3G+",
                "3G" => "Ligado à rede 3G",
                _ => "Ligado à rede 2G",
            },
            "puk" => "Precisa do PUK, que vem com o cartão",
            "sem-cartao" => "Põe um cartão SIM na gaveta",
            "recusado" => "Confirma se o cartão está ativo",
            _ => "Pode demorar uns segundos",
        };
        v.c.text(about, 78.0, 245.0, 0.0, 13.0, Regular, 0.0, MUTED);
        v.c.text("Chamadas, mensagens e dados ainda não funcionam", 195.0, 300.0, 0.5, 12.5, Regular, 0.0, MUTED);
    }
}

pub fn send(t: &str) {
    if let Err(e) = UnixDatagram::unbound().and_then(|s| s.send_to(t.as_bytes(), "/run/cell.sock")) {
        eprintln!("[ui] rede móvel: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_estado() {
        let s = Status::parse("on\tligado\t0\tWOO\t4G\t3\t0\t1\t1\n").unwrap();
        assert_eq!((s.connected(), s.bars, s.summary()), (Some("WOO"), 3, "WOO"));
        assert!(!s.wants_pin() && s.card());
        assert_eq!(Status::parse("on\tligado"), None);
        assert_eq!(Status::parse(""), None);
    }

    #[test]
    fn a_resposta_ao_pin_liberta_o_teclado() {
        let st = |n, left| Status { on: true, state: "pin".into(), answers: n, left, ..Status::default() };
        let mut p = Page { status: st(0, 3), ..Page::default() };
        "1111k".chars().for_each(|d| p.act(Act::Digit(d)));
        assert!(p.pad.busy, "à espera do modem");
        assert!(!p.take(st(0, 3)) && p.pad.busy);
        assert!(p.take(st(1, 2)) && !p.pad.busy);
        assert_eq!(p.pad.message, "PIN errado");
    }
}
