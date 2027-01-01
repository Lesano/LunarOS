//! Widgets do ecrã inicial: até quatro, por baixo do próximo evento.

use crate::draw::{Canvas, Weight::*};
use crate::{short, theme, wifi, FG, LINE, MUTED, WIFI_ICON};

pub const H: f32 = 96.0;
pub const TOP: f32 = 407.0;

pub const BATTERY: u8 = 0;
pub const WIFI: u8 = 1;
pub const POWER: u8 = 2;
pub const LOCK: u8 = 3;
pub const SPACE: u8 = 4;
pub const LAMP: u8 = 6;
pub const SOUND: u8 = 7;
pub const BT: u8 = 8;
pub const MOON: u8 = 9;
pub const EVENT: u8 = 10;
pub const NOTE: u8 = 11;
pub const UP: u8 = 12;
pub const NET: u8 = 13;
pub const SHOT: u8 = 14;
pub const POWER_ICON: &str = "M12 3v9M6.5 6.5a8 8 0 1 0 11 0";
pub const ALL: [(&str, &str); 15] = [
    ("Bateria", "M7 6h10v15H7zM10 3h4v3h-4z"),
    ("Wi-Fi", WIFI_ICON),
    ("Desligar", POWER_ICON),
    ("Bloquear", "M6 11h12v9H6zM8.5 11V7.5a3.5 3.5 0 0 1 7 0V11"),
    ("Espaço", "M4 7c0-2 3.6-3.5 8-3.5S20 5 20 7v10c0 2-3.6 3.5-8 3.5S4 19 4 17zM4 7c0 2 3.6 3.5 8 3.5S20 9 20 7M4 12c0 2 3.6 3.5 8 3.5s8-1.5 8-3.5"),
    ("Memória", "M6 6h12v12H6zM9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3M10 10h4v4h-4z"),
    ("Lanterna", "M8 3h8v4l-2 4v10h-4V11L8 7zM8 7h8"),
    ("Som", "M4 9.500v5h3.500L12 18.500v-13L7.500 9.500zM15.500 9a4.500 4.500 0 0 1 0 6M18 6.500a8 8 0 0 1 0 11"),
    ("Bluetooth", "M6.500 7.500l11 9-5.500 4.500V3l5.500 4.500-11 9"),
    ("Lua", "M20 14.500A8.500 8.500 0 0 1 9.500 4 8.500 8.500 0 1 0 20 14.500z"),
    ("Evento", "M4 5h16v16H4zM4 10h16M8 3v4M16 3v4"),
    ("Nota", "M6 3h9l4 4v14H6zM9 11h7M9 15h7"),
    ("Ligado há", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2"),
    ("Reiniciar rede", "M19 12a7 7 0 1 1-2.200-5.100M17 3v4h-4"),
    ("Captura", "M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4M9 9h6v6H9z"),
];

#[derive(Default)]
pub struct Info {
    pub battery: Option<(u8, bool)>,
    pub wifi_on: bool,
    pub network: Option<String>,
    pub bars: i32,
    pub lamp: bool,
    /// Aparelho ligado, vazio se não há nenhum; `None` com o rádio desligado
    pub bt: Option<String>,
    pub mode: u8,
    pub moon: f32,
    /// Nome e quando
    pub event: Option<(String, String)>,
    pub note: Option<String>,
}

/// Memória usada e total, em MB.
pub fn memory() -> Option<(f32, f32)> {
    let t = std::fs::read_to_string("/proc/meminfo").ok()?;
    let get = |k: &str| {
        t.lines().find_map(|l| l.strip_prefix(k))?.split_whitespace().next()?.parse::<f32>().ok().map(|k| k / 1024.0)
    };
    let all = get("MemTotal:")?;
    Some((all - get("MemAvailable:")?, all))
}

fn bar(c: &mut Canvas, x: f32, y: f32, w: f32, part: f32) {
    c.rect(x, y, w, 5.0, 2.5, LINE);
    c.rect(x, y, (w * part.clamp(0.0, 1.0)).max(5.0), 5.0, 2.5, theme::icon());
}

pub fn draw(c: &mut Canvas, id: u8, (x, y, w): (f32, f32, f32), i: &Info) {
    let Some((name, icon)) = ALL.get(id as usize) else { return };
    let (l, r) = (x + 18.0, x + w - 18.0);
    c.tile(x, y, w, H);
    if matches!(id, POWER | LOCK | NET | SHOT) {
        c.icon(icon, x + w / 2.0 - 15.0, y + 18.0, 30.0, theme::icon());
        c.text(name, x + w / 2.0, y + 71.0, 0.5, 14.0, SemiBold, 0.0, FG);
        return;
    }
    c.text(name, l, y + 21.0, 0.0, 13.0, Regular, 0.0, MUTED);
    let (value, about, part) = match id {
        BATTERY => match i.battery {
            Some((n, _)) => (format!("{n}%"), crate::hw::state(i.battery).0.into(), Some(n as f32 / 100.0)),
            None => ("?".into(), String::new(), None),
        },
        WIFI => match (&i.network, i.wifi_on) {
            (Some(n), _) => (["Fraco", "Fraco", "Bom", "Forte"][i.bars.clamp(0, 3) as usize].into(), short(n, 18), None),
            (None, true) => ("Sem rede".into(), "Toca para escolher".into(), None),
            _ => ("Desligado".into(), String::new(), None),
        },
        LAMP => (if i.lamp { "Acesa" } else { "Apagada" }.into(), "Toca para mudar".into(), None),
        SOUND => (["Ligado", "Só vibração", "Tudo calado"][i.mode as usize % 3].into(), "Toca para mudar".into(), None),
        BT => match &i.bt {
            Some(n) if n.is_empty() => ("Ligado".into(), "Nenhum aparelho".into(), None),
            Some(n) => ("Ligado".into(), short(n, 18), None),
            None => ("Desligado".into(), "Toca para mudar".into(), None),
        },
        MOON => (format!("{:.0}%", (1.0 - (std::f32::consts::TAU * i.moon).cos()) * 50.0), crate::face::phase_name(i.moon).into(), None),
        EVENT => match &i.event {
            Some((n, when)) => (short(n, 12), when.clone(), None),
            None => ("Livre".into(), "Sem eventos marcados".into(), None),
        },
        NOTE => match &i.note {
            Some(n) => (short(n, 12), "A mais recente".into(), None),
            None => ("Vazio".into(), "Toca para escrever".into(), None),
        },
        UP => (crate::about::uptime(), "desde que arrancou".into(), None),
        SPACE => match crate::settings::space("/data").filter(|_| crate::settings::storage()) {
            Some((free, all)) => (format!("{free:.0} GB"), format!("livres de {all:.0} GB"), Some(1.0 - free / all)),
            None => ("Sem espaço".into(), "Nada fica guardado".into(), None),
        },
        _ => match memory() {
            Some((used, all)) => (format!("{used:.0} MB"), format!("de {:.1} GB em uso", all / 1024.0), Some(used / all)),
            None => ("?".into(), String::new(), None),
        },
    };
    // O que a pessoa escreveu não se traduz
    if matches!(id, EVENT | NOTE) {
        c.raw(&crate::lang::tr(&value).to_string(), l, y + 45.0, 0.0, 20.0, SemiBold, 0.0, FG);
    } else {
        c.text(&value, l, y + 45.0, 0.0, 22.0, SemiBold, 0.0, FG);
    }
    c.text(&about, l, y + 66.0, 0.0, 12.0, Regular, 0.0, MUTED);
    if let Some(p) = part {
        bar(c, l, y + 80.0, r - l, p);
    }
    match (id, i.battery) {
        (WIFI, _) => {
            let dim = theme::map(LINE) | theme::FIXED;
            wifi::draw_icon(c, r - 26.0, y + 10.0, 26.0, if i.network.is_some() { i.bars as f32 } else { 0.0 }, theme::icon(), dim);
        }
        (BATTERY, Some((_, true))) => c.bolt(r - 11.0, y + 13.0, 16.0, 0x7fc08a),
        (BATTERY, _) => {}
        (MOON, _) => crate::face::moon(c, r - 14.0, y + 26.0, 14.0, i.moon, 0x4b4c55 | theme::FIXED, 0xf4f1e6 | theme::FIXED),
        _ => c.icon(icon, r - 20.0, y + 12.0, 20.0, theme::icon()),
    }
}
