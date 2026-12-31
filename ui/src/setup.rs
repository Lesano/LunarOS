//! Preparação da primeira vez: idioma, hora, Wi-Fi, aspeto e código.
//!
//! É desenhada pelas definições, para aproveitar as páginas que elas já têm.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::settings::{card, mark, Settings};
use crate::{lang, look, pin, short, theme, BG, FG, GRIP, MUTED, SURFACE};

pub const PAGES: u8 = 8;
/// Página das redes: quem as desenha é o Wi-Fi
pub const WIFI: u8 = 2;

fn head(v: &mut View, page: u8, title: &str, about: &str) {
    if page > 0 {
        v.c.icon("M15 5l-7 7 7 7", 18.0, 54.0, 24.0, FG);
        v.zone([0.0, 44.0, 90.0, 48.0], Act::Back);
    }
    for i in 0..PAGES {
        let w = if i == page { 20.0 } else { 6.0 };
        let x = 192.0 - 7.0 * PAGES as f32 + i as f32 * 14.0 + if i > page { 14.0 } else { 0.0 };
        v.c.rect(x, 63.0, w, 6.0, 3.0, if i == page { theme::accent() } else { GRIP });
    }
    v.c.text(title, 24.0, 126.0, 0.0, 28.0, Bold, 0.0, FG);
    v.c.text(about, 24.0, 158.0, 0.0, 14.0, Regular, 0.0, MUTED);
}

fn next(v: &mut View, t: &str, main: bool) {
    let y = v.h - 112.0;
    v.c.rect(16.0, y, 358.0, 56.0, 28.0, if main { theme::accent() } else { 0x24252c });
    v.c.text(t, 195.0, y + 28.0, 0.5, 16.0, SemiBold, 0.0, if main { BG } else { FG });
    v.zone([16.0, y, 358.0, 60.0], Act::Next);
}

/// Lista de idiomas, cada um escrito no seu.
pub fn languages(v: &mut View, y: f32, row: f32, s: &Settings) {
    card(v, y, row * lang::NAMES.len() as f32);
    for (i, name) in lang::NAMES.iter().enumerate() {
        let y = y + i as f32 * row;
        v.c.raw(name, 34.0, y + row / 2.0, 0.0, 16.0, SemiBold, 0.0, FG);
        mark(v, y + row / 2.0, s.lang == i as u8);
        v.zone([16.0, y, 358.0, row], Act::Lang(i as u8));
    }
}

pub fn zones(v: &mut View, y: f32, row: f32, s: &Settings) {
    for (i, (name, _)) in lang::ZONES.iter().enumerate() {
        let (x, y, on) = (16.0 + (i % 2) as f32 * 182.0, y + (i / 2) as f32 * row, s.zone == i as u8);
        v.c.rect(x, y, 176.0, row - 6.0, 14.0, if on { theme::accent() } else { SURFACE });
        v.c.text(name, x + 88.0, y + row / 2.0 - 3.0, 0.5, 14.0, SemiBold, 0.0, if on { BG } else { FG });
        v.zone([x, y, 176.0, row], Act::Zone(i as u8));
    }
}

pub fn draw(v: &mut View, page: u8, s: &Settings, network: Option<&str>) {
    match page {
        0 => {
            head(v, page, "Olá", "Escolhe o teu idioma");
            v.c.moon(195.0, 270.0, 58.0, 0.62, 0x24252c, FG);
            languages(v, 380.0, 62.0, s);
            next(v, "Continuar", true);
        }
        1 => {
            head(v, page, "Onde estás?", "Para a hora ficar certa, também no verão");
            v.c.text(&crate::clock().time, 195.0, 206.0, 0.5, 40.0, Light, 0.0, FG);
            zones(v, 246.0, 45.0, s);
            next(v, "Continuar", true);
        }
        2 => {
            let on = network.is_some();
            let about = network.map_or("Toca na tua rede".into(), |n| crate::lang::tr("Ligado a {}").replace("{}", &short(n, 28)));
            head(v, page, "Liga-te à internet", &about);
            next(v, if on { "Continuar" } else { "Agora não" }, on);
        }
        3 => {
            head(v, page, "Escolhe o aspeto", "Podes mudar tudo depois, em Personalização");
            for (i, name) in ["Escuro", "Claro"].into_iter().enumerate() {
                let (x, on) = (24.0 + i as f32 * 179.0, s.light == (i == 1));
                let fixed = |dark: u32, light: u32| if i == 1 { light } else { dark } | theme::FIXED;
                v.c.rect(x, 200.0, 163.0, 236.0, 26.0, fixed(0x08090c, 0xf4f1ea));
                v.c.rect(x + 18.0, 226.0, 82.0, 20.0, 8.0, fixed(0xe8e4d8, 0x1c1d22));
                v.c.rect(x + 18.0, 256.0, 56.0, 8.0, 4.0, fixed(0xa5a196, 0x6d6a61));
                for k in 0..4 {
                    let (kx, ky) = (x + 18.0 + (k % 2) as f32 * 67.0, 290.0 + (k / 2) as f32 * 64.0);
                    v.c.rect(kx, ky, 60.0, 56.0, 16.0, fixed(0x24252c, 0xffffff));
                }
                let edge = if on { theme::accent() } else { 0x2c2d33 };
                v.c.outline(x, 200.0, 163.0, 236.0, 26.0, if on { 3.0 } else { 1.0 }, edge);
                v.c.text(name, x + 81.5, 458.0, 0.5, 15.0, SemiBold, 0.0, if on { FG } else { MUTED });
                if !on {
                    v.zone([x, 200.0, 163.0, 276.0], Act::Light);
                }
            }
            look::swatches(v, 496.0, "Cor de destaque", s.accent, Act::Accent);
            next(v, "Continuar", true);
        }
        4 => {
            head(v, page, "Escolhe o ecrã inicial", "Toca no que gostas mais");
            look::launchers(v, 190.0, s);
            next(v, "Continuar", true);
        }
        5 => {
            head(v, page, "Escolhe o relógio", "É o que vês com o telemóvel bloqueado");
            look::face_mini(v, 184.0, 146.0, s);
            look::face_chips(v, 184.0 + 146.0 / 390.0 * v.h + 16.0, s);
            next(v, "Continuar", true);
        }
        6 => {
            head(v, page, "Protege o telemóvel", "Escolhe um código, ou deixa para depois");
            const ROW: f32 = 68.0;
            card(v, 200.0, ROW * pin::KINDS.len() as f32);
            for (i, (name, about)) in pin::KINDS.iter().enumerate() {
                let y = 200.0 + i as f32 * ROW;
                v.c.text(name, 34.0, y + 24.0, 0.0, 16.0, SemiBold, 0.0, FG);
                v.c.text(about, 34.0, y + 46.0, 0.0, 13.0, Regular, 0.0, MUTED);
                mark(v, y + ROW / 2.0, s.pin.is_some() && s.code == i as u8);
                v.zone([16.0, y, 358.0, ROW], Act::PinSet(i as u8));
            }
            let on = s.pin.is_some();
            next(v, if on { "Continuar" } else { "Agora não" }, on);
        }
        _ => {
            head(v, page, "Tudo pronto", "Quatro gestos para começar");
            let tips = [
                ("Ir para o início", "Puxa a barra de baixo para cima", "M12 20V5M6 11l6-6 6 6"),
                ("Trocar de app", "Puxa a barra para cima e segura", "M5 7h10v12H5zM9 7V4h10v12h-4"),
                ("Definições rápidas", "Puxa para baixo a partir do topo", "M12 4v15M6 13l6 6 6-6"),
                ("Voltar atrás", "Puxa para dentro a partir do lado", "M4 12h15M13 6l6 6-6 6"),
            ];
            for (i, (name, about, icon)) in tips.into_iter().enumerate() {
                let y = 200.0 + i as f32 * 92.0;
                card(v, y, 82.0);
                v.c.icon(icon, 36.0, y + 28.0, 26.0, theme::accent());
                v.c.text(name, 82.0, y + 30.0, 0.0, 16.0, SemiBold, 0.0, FG);
                v.c.text(about, 82.0, y + 54.0, 0.0, 13.0, Regular, 0.0, MUTED);
            }
            next(v, "Começar", true);
        }
    }
}
