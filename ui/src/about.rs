//! Página "Sobre": o que se sabe do sistema e do aparelho, lido na hora.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::{hw, settings, short, widgets, FG, LINE, MUTED, SURFACE};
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

/// Há quanto tempo o telemóvel está ligado.
pub fn uptime() -> String {
    let s: f64 = read("/proc/uptime").and_then(|t| t.split(' ').next()?.parse().ok()).unwrap_or(0.0);
    let m = s as u64 / 60;
    match (m / 1440, m / 60 % 24, m % 60) {
        (0, 0, m) => format!("{m} min"),
        (0, h, m) => format!("{h} h {m} min"),
        (d, h, _) => format!("{d} d {h} h"),
    }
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
    let own = lunar_device::device();
    let pixels = own.numbers("screen").map_or_else(unknown, |[w, h]: [u32; 2]| format!("{w} × {h}"));
    let battery = match (hw::gauge("temp"), hw::gauge("voltage_now")) {
        (Some(t), Some(u)) => format!("{:.1} °C · {:.2} V", t / 10.0, u / 1e6).replace('.', ","),
        _ => unknown(),
    };
    let up = number("/proc/uptime").or_else(|| read("/proc/uptime")?.split(' ').next()?.parse().ok());
    let groups: [&[(&str, String)]; 3] = [
        &[
            ("Aparelho", read("/proc/device-tree/model").unwrap_or_else(unknown)),
            ("Processador", format!("{} · {cores} núcleos", own.get("chip").unwrap_or("Desconhecido"))),
            ("Ecrã", own.get("inches").map_or(pixels.clone(), |i| format!("{i}\" · {pixels}"))),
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
    const ROW: f32 = 37.0;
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
    v.c.rect(16.0, y, 358.0, 52.0, 22.0, SURFACE);
    v.c.text("Repor o telemóvel", 34.0, y + 26.0, 0.0, 15.0, SemiBold, 0.0, FG);
    v.c.icon("M9 5l7 7-7 7", 336.0, y + 16.0, 20.0, MUTED);
    v.zone([16.0, y, 358.0, 54.0], Act::ResetPage);
}

/// O que a reposição apaga, e o botão que a faz ao segundo toque.
pub fn reset(v: &mut View, armed: bool) {
    v.back("Repor o telemóvel");
    v.c.text("O telemóvel volta ao primeiro dia. Vai apagar:", 24.0, 132.0, 0.0, 14.0, Regular, 0.0, MUTED);
    let gone = [
        ("Notas e calendário", "Tudo o que escreveste"),
        ("Redes e aparelhos", "Palavras-passe do Wi-Fi e Bluetooth"),
        ("Código e personalização", "Cores, fundos, idioma e definições"),
        ("Terminal", "Ficheiros e programas instalados"),
    ];
    v.c.rect(16.0, 156.0, 358.0, gone.len() as f32 * 64.0, 22.0, SURFACE);
    for (i, (name, about)) in gone.iter().enumerate() {
        let y = 156.0 + i as f32 * 64.0;
        v.c.text(name, 34.0, y + 22.0, 0.0, 15.5, SemiBold, 0.0, FG);
        v.c.text(about, 34.0, y + 43.0, 0.0, 12.5, Regular, 0.0, MUTED);
    }
    v.c.text("O sistema continua instalado. Não há volta atrás.", 24.0, 436.0, 0.0, 13.0, Regular, 0.0, MUTED);
    let y = v.h - 114.0;
    if !settings::storage() {
        v.c.text("Sem armazenamento: nada fica guardado", 195.0, y + 28.0, 0.5, 14.0, Regular, 0.0, MUTED);
        return;
    }
    const RED: u32 = 0xc0453a;
    v.c.rect(16.0, y, 358.0, 56.0, 28.0, if armed { RED } else { SURFACE });
    let (text, ink) = if armed { ("Toca outra vez para apagar tudo", 0xffffff | crate::theme::FIXED) } else { ("Apagar tudo", 0xe07a5f) };
    v.c.text(text, 195.0, y + 28.0, 0.5, 16.0, SemiBold, 0.0, ink);
    v.zone([16.0, y, 358.0, 56.0], Act::Reset);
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
