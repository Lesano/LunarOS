//! Página "Sobre": o que se sabe do sistema e do aparelho, lido na hora.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::{settings, short, widgets, FG, LINE, MUTED, SURFACE};
use std::fs;

fn read(path: &str) -> Option<String> {
    let t = fs::read_to_string(path).ok()?;
    Some(t.trim_end_matches(['\0', '\n']).to_string())
}

fn number(path: &str) -> Option<f32> {
    read(path)?.trim().parse().ok()
}

/// "2 d 3 h", "3 h 12 min" ou "5 min 20 s".
fn span(s: u64) -> String {
    match s {
        0..=3599 => format!("{} min {} s", s / 60, s % 60),
        3600..=86399 => format!("{} h {} min", s / 3600, s / 60 % 60),
        _ => format!("{} d {} h", s / 86400, s / 3600 % 24),
    }
}

/// Temperatura do primeiro núcleo, em graus.
fn cpu_heat() -> Option<f32> {
    let zone = fs::read_dir("/sys/class/thermal").ok()?.flatten().find(|z| {
        fs::read_to_string(z.path().join("type")).is_ok_and(|t| t.trim() == "cpu0-thermal")
    })?;
    Some(number(zone.path().join("temp").to_str()?)? / 1000.0)
}

/// Programas instalados com o apk.
fn programs() -> Option<usize> {
    let t = fs::read_to_string("/data/alpine/lib/apk/db/installed").ok()?;
    Some(t.lines().filter(|l| l.starts_with("P:")).count())
}

pub fn draw(v: &mut View) {
    v.back("Sobre");
    v.c.rect(16.0, 124.0, 358.0, 88.0, 22.0, SURFACE);
    v.c.moon(60.0, 168.0, 24.0, 0.62, LINE, FG);
    v.c.text("LunarOS", 100.0, 157.0, 0.0, 22.0, Bold, 0.0, FG);
    v.c.text(concat!("Versão ", env!("CARGO_PKG_VERSION")), 100.0, 183.0, 0.0, 14.0, Regular, 0.0, MUTED);

    v.zone([16.0, 124.0, 358.0, 88.0], Act::Secret);

    let unknown = || "Desconhecido".to_string();
    let cores = read("/proc/cpuinfo").map_or(0, |t| t.lines().filter(|l| l.starts_with("processor")).count());
    let bat = |f: &str| number(&format!("/sys/class/power_supply/qcom-battery/{f}"));
    let battery = match (bat("temp"), bat("voltage_now")) {
        (Some(t), Some(u)) => format!("{:.1} °C · {:.2} V", t / 10.0, u / 1e6).replace('.', ","),
        _ => unknown(),
    };
    let up = number("/proc/uptime").or_else(|| read("/proc/uptime")?.split(' ').next()?.parse().ok());
    let groups: [&[(&str, String)]; 3] = [
        &[
            ("Aparelho", read("/proc/device-tree/model").unwrap_or_else(unknown)),
            ("Processador", format!("Snapdragon 660 · {cores} núcleos")),
            ("Ecrã", "6,26\" · 1080 × 2280".into()),
            ("Bateria", battery),
        ],
        &[
            ("Memória", widgets::memory().map_or_else(unknown, |(u, t)| format!("{u:.0} MB de {:.1} GB", t / 1024.0).replace('.', ","))),
            ("Espaço livre", settings::space("/data").filter(|_| settings::storage()).map_or_else(|| "Sem armazenamento".into(), |(f, t)| format!("{f:.0} GB de {t:.0} GB"))),
            ("Temperatura", cpu_heat().map_or_else(unknown, |t| format!("{t:.0} °C no processador"))),
            ("Ligado há", up.map_or_else(unknown, |s| span(s as u64))),
        ],
        &[
            ("Linux", read("/proc/sys/kernel/osrelease").unwrap_or_else(unknown)),
            ("Programas do Terminal", programs().map_or_else(|| "Nenhum".into(), |n| n.to_string())),
            ("Código", "github.com/Lesano/LunarOS".into()),
            ("Licença", "GPL-3.0 ou posterior".into()),
        ],
    ];
    const ROW: f32 = 43.0;
    let mut y = 222.0;
    for rows in groups {
        let h = rows.len() as f32 * ROW + 6.0;
        v.c.rect(16.0, y, 358.0, h, 22.0, SURFACE);
        for (i, (name, value)) in rows.iter().enumerate() {
            let mid = y + 3.0 + ROW * (i as f32 + 0.5);
            v.c.text(name, 34.0, mid, 0.0, 14.0, Regular, 0.0, MUTED);
            v.c.text(&short(&crate::lang::tr(value), 30), 356.0, mid, 1.0, 14.0, SemiBold, 0.0, FG);
        }
        y += h + 10.0;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tempo_ligado() {
        assert_eq!(super::span(320), "5 min 20 s");
        assert_eq!(super::span(11_520), "3 h 12 min");
        assert_eq!(super::span(183_600), "2 d 3 h");
    }
}
