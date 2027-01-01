//! Definições rápidas: que botões há, onde ficam e a página que os arruma.

use crate::apps::{Act, View};
use crate::draw::{Canvas, Weight::*};
use crate::settings::Settings;
use crate::{mix, theme, BG, FG, MUTED, SURFACE};

/// Nome por extenso, nome curto e símbolo.
pub const TOGGLES: [(&str, &str, &str); 19] = [
    ("Wi-Fi", "Wi-Fi", crate::WIFI_ICON),
    ("Dados móveis", "Dados", "M8 20V5M4.5 8.5L8 5l3.5 3.5M16 4v15M12.5 15.5L16 19l3.5-3.5"),
    ("Bluetooth", "Bluetooth", "M6.5 7.5l11 9-5.5 4.5V3l5.5 4.5-11 9"),
    ("Lanterna", "Lanterna", "M8 3h8v4l-2 4v10h-4V11L8 7zM8 7h8"),
    ("Som", "Som", MODES[0].1),
    ("Modo de voo", "Voo", crate::PLANE_ICON),
    ("Modo claro", "Claro", "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 3v1.5M12 19.5V21M3 12h1.5M19.5 12H21M5.6 5.6l1.1 1.1M17.3 17.3l1.1 1.1M5.6 18.4l1.1-1.1M17.3 6.7l1.1-1.1"),
    ("Sempre aceso", "Aceso", "M2.5 12c5-8 14-8 19 0-5 8-14 8-19 0zM12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z"),
    ("Bloquear", "Bloquear", "M6 11h12v9H6zM8.5 11V7.5a3.500 3.500 0 0 1 7 0V11"),
    ("Reiniciar rede", "Rede", "M19 12a7 7 0 1 1-2.2-5.100M17 3v4h-4"),
    ("Captura de ecrã", "Captura", "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M9 9h6v6H9z"),
    ("Brilho máximo", "Máximo", "M12 16a4 4 0 1 0 0-8v8zM12 16a4 4 0 0 1 0-8M12 2v2.500M12 19.500V22M2 12h2.500M19.500 12H22M5 5l1.700 1.700M17.300 17.300L19 19M19 5l-1.700 1.700M6.700 17.300L5 19"),
    ("Vibrar ao tocar", "Vibrar", "M8.500 4h7v16h-7zM5 8.500v7M19 8.500v7M11 16.500h2"),
    ("Desligar", "Desligar", crate::widgets::POWER_ICON),
    ("Bateria", "Bateria", "M7 6h10v15H7zM10 3h4v3h-4z"),
    ("Ficheiros", "Ficheiros", "M3 6h6l2 2.500h10V19H3zM3 11h18"),
    ("Calculadora", "Contas", "M6 3h12v18H6zM9 7h6M9 12h.1M12 12h.1M15 12h.1M9 16h.1M12 16h.1M15 16h.1"),
    ("Relógio", "Relógio", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2"),
    ("Notas", "Notas", "M6 3h9l4 4v14H6zM9 11h7M9 15h7"),
];
pub const COUNT: usize = TOGGLES.len();
/// O modem ainda não faz chamadas nem dados: o botão fica apagado
pub const MOBILE: usize = 1;
pub const BLUETOOTH: usize = 2;
pub const TORCH: usize = 3;
pub const SOUND: usize = 4;
pub const PLANE: usize = 5;
pub const LIGHT: usize = 6;
pub const AWAKE: usize = 7;
pub const LOCK: usize = 8;
/// Os que se seguem fazem uma coisa em vez de ligarem e desligarem, menos o
/// brilho e a vibração
pub const NET: usize = 9;
pub const SHOT: usize = 10;
pub const SUN: usize = 11;
pub const BUZZ: usize = 12;
pub const POWER: usize = 13;
pub const BATTERY: usize = 14;
pub const FILES: usize = 15;
pub const CALC: usize = 16;
pub const CLOCK: usize = 17;
pub const NOTES: usize = 18;

/// Modos de som, pela ordem em que o botão os percorre.
pub const MODES: [(&str, &str); 3] = [
    ("Som", "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.500 4.500 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11"),
    ("Vibração", "M8.5 4h7v16h-7zM5 8.5v7M19 8.5v7M2.200 10.5v3M21.800 10.5v3"),
    ("Silêncio", "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM16 9.5l5 5M21 9.5l-5 5"),
];
pub const VIBRATE: u8 = 1;
pub const MUTE: u8 = 2;

/// Topo dos botões, altura de cada um, e quanto avança cada fila.
const TOP: f32 = 104.0;
pub const TILE: f32 = 72.0;
const STEP: f32 = 80.0;
pub const ROWS: usize = 3;
const SLIDER: f32 = 62.0;
pub const SLIDERS: [&str; 4] = ["Os dois", "Brilho", "Volume", "Nenhum"];
pub const SHAPES: [&str; 3] = ["Suave", "Redondo", "Reto"];

pub type Tiles = Vec<(u8, bool)>;
pub type Place = (f32, f32, f32);

pub fn default() -> Tiles {
    vec![(0, true), (2, true), (3, false), (5, false), (4, false), (6, false)]
}

pub fn parse(t: &str) -> Tiles {
    let mut v = Tiles::new();
    for n in t.split(',') {
        let (id, big) = n.strip_suffix('g').map_or((n, false), |n| (n, true));
        if let Some(id) = id.parse::<u8>().ok().filter(|&i| (i as usize) < COUNT && v.iter().all(|t| t.0 != i)) {
            v.push((id, big));
            if rows(&v) > ROWS {
                v.pop();
            }
        }
    }
    v
}

pub fn text(v: &Tiles) -> String {
    v.iter().map(|(i, big)| format!("{i}{}", if *big { "g" } else { "" })).collect::<Vec<_>>().join(",")
}

/// Reparte os botões por filas de quatro partes; os grandes valem duas. Cada
/// fila estica até às margens, para nunca ficarem buracos.
fn split(v: &Tiles) -> Vec<Vec<usize>> {
    let (mut out, mut used) = (vec![], 4);
    for (i, t) in v.iter().enumerate() {
        let n = 1 + t.1 as usize;
        if used + n > 4 {
            out.push(vec![]);
            used = 0;
        }
        used += n;
        out.last_mut().expect("fila").push(i);
    }
    out
}

pub fn rows(v: &Tiles) -> usize {
    split(v).len()
}

/// Onde fica cada botão, pela ordem da lista, com a primeira fila em `top`.
pub fn places(v: &Tiles, top: f32) -> Vec<Place> {
    let mut out = vec![];
    for (r, row) in split(v).iter().enumerate() {
        let parts: usize = row.iter().map(|&i| 1 + v[i].1 as usize).sum();
        // Um botão grande cobre também o intervalo do meio
        let one = (358.0 - 8.0 * (parts - 1) as f32) / parts as f32;
        let mut x = 16.0;
        for &i in row {
            let w = if v[i].1 { 2.0 * one + 8.0 } else { one };
            out.push((x, top + r as f32 * STEP, w));
            x += w + 8.0;
        }
    }
    out
}

/// Barras à vista (0 brilho, 1 volume) e onde começam.
pub fn sliders(s: &Settings) -> Vec<(usize, f32)> {
    let which: &[usize] = match s.qs_sliders {
        0 => &[0, 1],
        1 => &[0],
        2 => &[1],
        _ => &[],
    };
    let top = if s.qs_up { TOP } else { TOP + rows(&s.panel) as f32 * STEP + 2.0 };
    which.iter().enumerate().map(|(n, &i)| (i, top + n as f32 * SLIDER)).collect()
}

/// Onde começam os botões: por baixo das barras, se elas estiverem em cima.
pub fn tiles_top(s: &Settings) -> f32 {
    TOP + if s.qs_up { sliders(s).len() as f32 * SLIDER } else { 0.0 }
}

pub fn height(s: &Settings) -> f32 {
    TOP + rows(&s.panel) as f32 * STEP + 2.0 + sliders(s).len() as f32 * SLIDER + 34.0
}

/// Só com largura para isso é que o nome vai ao lado do símbolo.
pub fn wide(w: f32) -> bool {
    w > 150.0
}

/// Raio dos cantos, para uma peça com altura `h`.
pub fn round(s: &Settings, h: f32) -> f32 {
    match s.qs_shape {
        1 => h / 2.0,
        2 => 10.0,
        _ => 22.0,
    }
}

pub struct Tile<'a> {
    pub id: usize,
    pub title: &'a str,
    pub state: &'a str,
    /// Quanto está ligado, de 0 a 1
    pub on: f32,
}

/// Fundo e textos de um botão; devolve o meio do símbolo e as cores dele.
pub fn tile(c: &mut Canvas, s: &Settings, (x, y, w): Place, t: &Tile) -> (f32, f32, u32, u32) {
    let (bg, fg) = match t.id {
        MOBILE => (0x1b1c21, 0x5c5b57),
        _ => (mix(0x24252c, theme::accent(), t.on), mix(FG, BG, t.on)),
    };
    if wide(w) {
        c.rect(x, y, w, TILE, round(s, TILE), bg);
        c.text(t.title, x + 52.0, y + 28.0, 0.0, 14.0, SemiBold, 0.0, fg);
        let sub = if t.id == MOBILE { fg } else { mix(MUTED, 0x4a4840, t.on) };
        c.text(t.state, x + 52.0, y + 47.0, 0.0, 12.0, Regular, 0.0, sub);
        return (x + 29.0, y + 36.0, fg, bg);
    }
    // Nos pequenos o nome fica por baixo, fora da peça: pesa menos
    let h = if s.qs_names { 50.0 } else { 64.0 };
    c.rect(x, y, w, h, round(s, h), bg);
    if s.qs_names {
        let ink = if t.id == MOBILE { fg } else { mix(MUTED, FG, t.on) };
        c.text(t.title, x + w / 2.0, y + 62.0, 0.5, 11.5, Regular, 0.0, ink);
    }
    (x + w / 2.0, y + h / 2.0, fg, bg)
}

/// O que a página de arrumar os botões está a mexer.
#[derive(Default)]
pub struct Editor {
    pick: Option<u8>,
    /// Por onde vai a fila dos que se podem juntar
    from: usize,
}

/// Topo da amostra na página, e do que vem por baixo dela.
const SHOW: f32 = 134.0;
const TOOLS: f32 = SHOW + ROWS as f32 * STEP;

impl Editor {
    pub fn clear(&mut self) {
        self.pick = None;
    }

    /// Devolve se alguma coisa mudou.
    pub fn act(&mut self, a: Act, s: &mut Settings) -> bool {
        let at = |s: &Settings, id: u8| s.panel.iter().position(|t| t.0 == id);
        match a {
            Act::TilePick(id) => match self.pick.take() {
                // O segundo toque leva o escolhido para esse lugar
                Some(p) if p != id => {
                    let (Some(from), Some(to)) = (at(s, p), at(s, id)) else { return false };
                    let mut new = s.panel.clone();
                    let t = new.remove(from);
                    new.insert(to, t);
                    return Self::fit(s, new);
                }
                // Tocar outra vez no mesmo larga-o
                Some(_) => return false,
                None => {
                    self.pick = Some(id);
                    return false;
                }
            },
            Act::TileAdd(id) if at(s, id).is_none() && (id as usize) < COUNT => {
                let mut new = s.panel.clone();
                new.push((id, false));
                return Self::fit(s, new);
            }
            Act::TileMore => {
                self.from += 5;
                return false;
            }
            Act::TileSize => {
                let Some(i) = self.pick.and_then(|p| at(s, p)) else { return false };
                let mut new = s.panel.clone();
                new[i].1 = !new[i].1;
                return Self::fit(s, new);
            }
            Act::TileOut => {
                let Some(i) = self.pick.take().and_then(|p| at(s, p)) else { return false };
                s.panel.remove(i);
            }
            Act::TileReset => {
                self.pick = None;
                (s.panel, s.qs_sliders, s.qs_shape, s.qs_names, s.qs_up) = (default(), 0, 0, true, false);
            }
            Act::QsSliders(i) => s.qs_sliders = i,
            Act::QsShape(i) => s.qs_shape = i,
            Act::QsUp => s.qs_up = !s.qs_up,
            Act::QsNames => s.qs_names = !s.qs_names,
            _ => return false,
        }
        true
    }

    /// Só aceita o que couber em três filas.
    fn fit(s: &mut Settings, new: Tiles) -> bool {
        let ok = rows(&new) <= ROWS;
        if ok {
            s.panel = new;
        }
        ok
    }

    pub fn draw(&self, v: &mut View, s: &Settings) {
        v.back("Definições rápidas");
        let picked = self.pick.and_then(|p| s.panel.iter().find(|t| t.0 == p));
        let tip = match picked {
            Some(_) => "Toca no lugar para onde vai",
            None if s.panel.is_empty() => "Junta botões aqui em baixo",
            None => "Toca num botão para o mudar",
        };
        v.c.text(tip, 195.0, 118.0, 0.5, 13.0, Regular, 0.0, MUTED);
        for (&(id, _), p) in s.panel.iter().zip(places(&s.panel, SHOW)) {
            let (long, short, icon) = TOGGLES[id as usize];
            let on = self.pick == Some(id);
            let big = wide(p.2);
            let t = Tile { id: id as usize, title: if big { long } else { short }, state: if on { "Escolhido" } else { "Grande" }, on: on as u8 as f32 };
            let (x, y, fg, _) = tile(v.c, s, p, &t);
            v.c.icon(icon, x - 11.0, y - 11.0, 22.0, fg);
            v.zone([p.0, p.1, p.2, TILE], Act::TilePick(id));
        }
        let mut y = TOOLS;
        if let Some(&(_, big)) = picked {
            for (i, (name, act)) in [(if big { "Pôr pequeno" } else { "Pôr grande" }, Act::TileSize), ("Tirar", Act::TileOut)].into_iter().enumerate() {
                let x = 16.0 + i as f32 * 183.0;
                v.c.rect(x, y, 175.0, 44.0, 16.0, 0x24252c);
                v.c.text(name, x + 87.5, y + 22.0, 0.5, 14.0, SemiBold, 0.0, FG);
                v.zone([x, y, 175.0, 44.0], act);
            }
        } else {
            let out: Vec<usize> = (0..COUNT).filter(|&i| s.panel.iter().all(|t| t.0 as usize != i)).collect();
            // Cinco de cada vez; o último botão mostra os seguintes
            let from = if self.from % COUNT.next_multiple_of(5) < out.len() { self.from % COUNT.next_multiple_of(5) } else { 0 };
            let more = out.len() > 5;
            for (i, &id) in out.iter().skip(from).take(5).enumerate() {
                let x = 16.0 + i as f32 * 61.0;
                v.c.rect(x, y, 53.0, 44.0, 16.0, SURFACE);
                v.c.icon(TOGGLES[id].2, x + 16.5, y + 12.0, 20.0, MUTED);
                v.c.icon("M12 6v12M6 12h12", x + 40.0, y + 1.0, 13.0, FG);
                v.c.text(TOGGLES[id].1, x + 26.5, y + 55.0, 0.5, 10.5, Regular, 0.0, MUTED);
                v.zone([x - 4.0, y - 4.0, 61.0, 66.0], Act::TileAdd(id as u8));
            }
            if more {
                let x = 16.0 + 5.0 * 61.0;
                v.c.rect(x, y, 53.0, 44.0, 16.0, 0x24252c);
                v.c.icon("M9 5l7 7-7 7", x + 16.5, y + 12.0, 20.0, FG);
                v.c.text("Mais", x + 26.5, y + 55.0, 0.5, 10.5, Regular, 0.0, MUTED);
                v.zone([x - 4.0, y - 4.0, 61.0, 66.0], Act::TileMore);
            }
        }
        y += 70.0;
        for (name, names, now, act) in [("Barras", &SLIDERS[..], s.qs_sliders, Act::QsSliders as fn(u8) -> Act), ("Forma", &SHAPES[..], s.qs_shape, Act::QsShape)] {
            crate::look::choice(v, y, name, names, now, act);
            y += 98.0;
        }
        crate::settings::switch(v, y, "Barras por cima dos botões", s.qs_up, Act::QsUp);
        y += 66.0;
        crate::settings::switch(v, y, "Nomes nos pequenos", s.qs_names, Act::QsNames);
        v.c.text("Repor", 366.0, 82.0, 1.0, 14.0, SemiBold, 0.0, MUTED);
        v.zone([300.0, 60.0, 90.0, 44.0], Act::TileReset);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filas_sem_buracos() {
        for v in [default(), vec![(0, false), (2, true), (3, true)], vec![(0, false)], vec![(0, true), (2, false)], vec![]] {
            let p = places(&v, 0.0);
            assert_eq!(p.len(), v.len());
            for r in 0..rows(&v) {
                let row: Vec<_> = p.iter().filter(|p| p.1 == r as f32 * STEP).collect();
                assert_eq!(row[0].0, 16.0);
                let end = row[row.len() - 1];
                assert!((end.0 + end.2 - 374.0).abs() < 0.01, "{v:?}");
            }
            assert_eq!(parse(&text(&v)), v);
        }
    }

    #[test]
    fn barras_e_botoes_nao_se_tapam() {
        for up in [false, true] {
            for n in 0..4 {
                let s = Settings { qs_up: up, qs_sliders: n, ..Settings::default() };
                let tiles = (tiles_top(&s), tiles_top(&s) + rows(&s.panel) as f32 * STEP);
                for (_, y) in sliders(&s) {
                    assert!(y + 52.0 <= tiles.0 || y >= tiles.1, "{up} {n}");
                    assert!(y >= TOP && y + 52.0 + 34.0 <= height(&s));
                }
            }
        }
    }

    #[test]
    fn guardado_estragado() {
        assert_eq!(parse("0g,0,99,x,,3"), vec![(0, true), (3, false)]);
        assert!(rows(&parse("0g,1g,2g,3g,4g,5g,6g,7g,8g")) <= ROWS);
    }

    #[test]
    fn arrumar() {
        let (mut s, mut e) = (Settings::default(), Editor::default());
        assert!(!e.act(Act::TilePick(0), &mut s));
        assert!(e.act(Act::TilePick(2), &mut s));
        assert_eq!(s.panel[..2], [(2, true), (0, true)]);
        // Tocar duas vezes no mesmo não muda nada
        e.act(Act::TilePick(3), &mut s);
        e.act(Act::TilePick(3), &mut s);
        assert!(!e.act(Act::TileOut, &mut s) && s.panel.len() == 6);
        e.act(Act::TilePick(3), &mut s);
        assert!(e.act(Act::TileSize, &mut s) && s.panel.contains(&(3, true)));
        assert!(e.act(Act::TileOut, &mut s) && s.panel.len() == 5);
        // Nunca passa de três filas
        for id in 0..COUNT as u8 {
            e.act(Act::TileAdd(id), &mut s);
        }
        for id in 0..COUNT as u8 {
            e.clear();
            e.act(Act::TilePick(id), &mut s);
            e.act(Act::TileSize, &mut s);
        }
        assert!(rows(&s.panel) <= ROWS);
        assert!(e.act(Act::TileReset, &mut s) && s.panel == default());
    }
}
