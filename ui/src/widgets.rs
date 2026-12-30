//! Widgets do ecrã inicial: até quatro, por baixo do próximo evento.

use crate::draw::{Canvas, Weight::*};
use crate::{short, theme, wifi, FG, LINE, MUTED, SURFACE, WIFI_ICON};

pub const MAX: usize = 4;
pub const H: f32 = 104.0;
pub const TOP: f32 = 407.0;

pub const BATTERY: u8 = 0;
pub const WIFI: u8 = 1;
pub const POWER: u8 = 2;
pub const LOCK: u8 = 3;
pub const SPACE: u8 = 4;
pub const POWER_ICON: &str = "M12 3v9M6.5 6.5a8 8 0 1 0 11 0";
pub const ALL: [(&str, &str); 6] = [
    ("Bateria", "M7 6h10v15H7zM10 3h4v3h-4z"),
    ("Wi-Fi", WIFI_ICON),
    ("Desligar", POWER_ICON),
    ("Bloquear", "M6 11h12v9H6zM8.5 11V7.5a3.5 3.5 0 0 1 7 0V11"),
    ("Espaço", "M4 7c0-2 3.6-3.5 8-3.5S20 5 20 7v10c0 2-3.6 3.5-8 3.5S4 19 4 17zM4 7c0 2 3.6 3.5 8 3.5S20 9 20 7M4 12c0 2 3.6 3.5 8 3.5s8-1.5 8-3.5"),
    ("Memória", "M6 6h12v12H6zM9 3v3M15 3v3M9 18v3M15 18v3M3 9h3M3 15h3M18 9h3M18 15h3M10 10h4v4h-4z"),
];

pub struct Info<'a> {
    pub battery: Option<(u8, bool)>,
    pub wifi_on: bool,
    pub network: Option<&'a str>,
    pub bars: i32,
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
    c.rect(x, y, w, H, theme::radius(), SURFACE);
    if id == POWER || id == LOCK {
        c.icon(icon, x + w / 2.0 - 15.0, y + 22.0, 30.0, theme::icon());
        c.text(name, x + w / 2.0, y + 76.0, 0.5, 14.0, SemiBold, 0.0, FG);
        return;
    }
    c.text(name, l, y + 25.0, 0.0, 13.0, Regular, 0.0, MUTED);
    let (value, about, part) = match id {
        BATTERY => match i.battery {
            Some((n, on)) => (format!("{n}%"), if on { "Ligada ao cabo" } else { "A usar bateria" }.into(), Some(n as f32 / 100.0)),
            None => ("?".into(), String::new(), None),
        },
        WIFI => match (i.network, i.wifi_on) {
            (Some(n), _) => (["Fraco", "Fraco", "Bom", "Forte"][i.bars.clamp(0, 3) as usize].into(), short(n, 18), None),
            (None, true) => ("Sem rede".into(), "Toca para escolher".into(), None),
            _ => ("Desligado".into(), String::new(), None),
        },
        SPACE => match crate::settings::space("/data").filter(|_| crate::settings::storage()) {
            Some((free, all)) => (format!("{free:.0} GB"), format!("livres de {all:.0} GB"), Some(1.0 - free / all)),
            None => ("Sem espaço".into(), "Nada fica guardado".into(), None),
        },
        _ => match memory() {
            Some((used, all)) => (format!("{used:.0} MB"), format!("de {:.1} GB em uso", all / 1024.0), Some(used / all)),
            None => ("?".into(), String::new(), None),
        },
    };
    c.text(&value, l, y + 51.0, 0.0, 22.0, SemiBold, 0.0, FG);
    c.text(&about, l, y + 73.0, 0.0, 12.0, Regular, 0.0, MUTED);
    if let Some(p) = part {
        bar(c, l, y + 86.0, r - l, p);
    }
    match (id, i.battery) {
        (WIFI, _) => {
            let dim = theme::map(LINE) | theme::FIXED;
            wifi::draw_icon(c, r - 26.0, y + 14.0, 26.0, if i.network.is_some() { i.bars as f32 } else { 0.0 }, theme::icon(), dim);
        }
        (BATTERY, Some((_, true))) => c.bolt(r - 11.0, y + 17.0, 16.0, 0x7fc08a),
        (BATTERY, _) => {}
        _ => c.icon(icon, r - 20.0, y + 16.0, 20.0, theme::icon()),
    }
}
