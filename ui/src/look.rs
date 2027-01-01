//! Personalização: fundos, relógio do bloqueio, cores e ícones, com amostras
//! do resultado.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::settings::{card, switch, Settings};
use crate::{battery, face, theme, wall, BG, FG, LINE, MUTED, SURFACE};

enum Show {
    Lock,
    Home,
    Menu,
}

/// Miniatura de um ecrã, com `w` de largura.
fn mini(v: &mut View, x: f32, y: f32, w: f32, s: &Settings, show: Show) {
    let now = crate::clock();
    let mut m = v.c.sub(w, w / 390.0 * v.h);
    match show {
        Show::Lock => {
            m.wall(s.wall_lock);
            face::draw(&mut m, v.h, s, &now);
        }
        Show::Home => {
            crate::home::mini(&mut m, s, s.launcher, &now, v.h);
        }
        Show::Menu => {
            m.menu(v.h, 0.0);
            m.text("Todas as apps", 24.0, 78.5, 0.0, 24.0, Bold, 0.0, FG);
            for (i, a) in crate::home::LIVE.into_iter().enumerate() {
                crate::Ui::app_tile(&mut m, a, crate::Ui::drawer_app(i));
            }
        }
    }
    let h = w / 390.0 * v.h;
    v.c.image(&m.pm, x, y, w, h, 16.0);
    v.c.outline(x, y, w, h, 16.0, 1.0, LINE);
}

pub fn choice(v: &mut View, y: f32, name: &str, names: &[&str], now: u8, act: fn(u8) -> Act) {
    card(v, y, 92.0);
    v.c.text(name, 34.0, y + 23.0, 0.0, 16.0, SemiBold, 0.0, FG);
    chips(v, y + 42.0, names, now, act);
}

/// Linha de botões de escolha.
pub fn chips(v: &mut View, y: f32, names: &[&str], now: u8, act: fn(u8) -> Act) {
    let w = (326.0 - 8.0 * (names.len() - 1) as f32) / names.len() as f32;
    for (i, name) in names.iter().enumerate() {
        let x = 32.0 + i as f32 * (w + 8.0);
        let on = i == now as usize;
        v.c.rect(x, y, w, 38.0, 14.0, if on { theme::accent() } else { 0x24252c });
        v.c.text(name, x + w / 2.0, y + 19.0, 0.5, 13.0, SemiBold, 0.0, if on { BG } else { FG });
        v.zone([x - 4.0, y - 5.0, w + 8.0, 48.0], act(i as u8));
    }
}

pub fn swatches(v: &mut View, y: f32, name: &str, now: u8, act: fn(u8) -> Act) {
    card(v, y, 96.0);
    v.c.text(name, 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
    for i in 0..theme::COLORS.len() {
        let x = 34.0 + i as f32 * 41.4;
        v.c.rect(x, y + 48.0, 32.0, 32.0, 16.0, theme::color(i));
        if i == now as usize {
            v.c.outline(x - 4.0, y + 44.0, 40.0, 40.0, 20.0, 2.0, FG);
        }
        v.zone([x - 4.7, y + 38.0, 41.4, 52.0], act(i as u8));
    }
}

pub fn main(v: &mut View, s: &Settings) {
    v.back("Personalização");
    let w = 74.0;
    let h = w / 390.0 * v.h;
    for (x, show, name, act) in [(101.0, Show::Lock, "Bloqueio", Act::FacePage), (215.0, Show::Home, "Início", Act::LauncherPage)] {
        mini(v, x, 114.0, w, s, show);
        v.c.text(name, x + w / 2.0, 114.0 + h + 13.0, 0.5, 12.0, Regular, 0.0, MUTED);
        v.zone([x - 10.0, 110.0, w + 20.0, h + 24.0], act);
    }
    let mut y = 114.0 + h + 28.0;
    let walls = if s.wall_lock == s.wall_home {
        wall::ALL[s.wall_home as usize].0.to_string()
    } else {
        format!("{} · {}", wall::ALL[s.wall_lock as usize].0, wall::ALL[s.wall_home as usize].0)
    };
    let rows = [
        ("Ecrã inicial", crate::home::STYLES[s.launcher as usize].0.into(), Act::LauncherPage),
        ("Fundo de ecrã", walls, Act::WallPage),
        ("Relógio do bloqueio", face::STYLES[s.face as usize].into(), Act::FacePage),
        ("Cores", "Destaque, ícones, relógio".into(), Act::ColorPage),
        ("Ícones e menu", "Forma e transparência".into(), Act::IconPage),
        ("Barra de estado", format!("Bateria · {}", battery::STYLES[s.battery as usize]), Act::BarPage),
        ("Definições rápidas", "Botões, barras e forma".into(), Act::PanelPage),
        ("Animação ao ligar", crate::boot::STYLES[s.boot as usize].0.into(), Act::BootPage),
    ];
    for (name, about, act) in rows {
        card(v, y, 46.0);
        v.c.text(name, 34.0, y + 23.0, 0.0, 16.0, SemiBold, 0.0, FG);
        v.c.text(&about, 330.0, y + 23.0, 1.0, 13.0, Regular, 0.0, MUTED);
        v.c.icon("M9 5l7 7-7 7", 336.0, y + 14.0, 18.0, MUTED);
        v.zone([16.0, y - 2.0, 358.0, 51.0], act);
        y += 51.0;
    }
    switch(v, y, "Modo claro", s.light, Act::Light);
}

pub fn bar(v: &mut View, s: &Settings, power: Option<(u8, bool)>) {
    v.back("Barra de estado");
    let ink = s.bar_ink();
    // Amostra da barra, com o recorte da câmara
    let y = 154.0;
    v.c.rect(16.0, 124.0, 358.0, 60.0, 22.0, BG);
    v.c.outline(16.0, 124.0, 358.0, 60.0, 22.0, 1.0, LINE);
    let (w, h) = crate::hw::cutout();
    if w > 0.0 {
        v.c.rect(195.0 - w / 2.0, 124.0, w, h + 2.0, 14.0, theme::FIXED);
    }
    let mut x = 34.0;
    if s.hour != crate::settings::NEVER {
        v.c.text(&crate::clock().time, x, y, 0.0, 13.0, SemiBold, 0.0, ink);
        x += 43.0;
    }
    if s.notices {
        v.c.icon(crate::panel::TOGGLES[crate::panel::TORCH].2, x, y - 7.0, 14.0, ink);
    }
    let (level, cable) = power.unwrap_or((65, false));
    let left = if s.battery == battery::BAR {
        // A linha vai de ponta a ponta do ecrã: aqui, só da amostra
        v.c.rect(36.0, 180.0, 318.0, 2.0, 1.0, LINE);
        v.c.rect(36.0, 180.0, 3.18 * level as f32, 2.0, 1.0, ink);
        let n = level.to_string();
        if s.percent {
            v.c.text(&n, 356.0, y, 1.0, 12.0, SemiBold, 0.0, ink);
        }
        356.0 - if s.percent { n.len() as f32 * 7.6 + 7.0 } else { 0.0 }
    } else {
        battery::draw(v.c, 356.0, y, level, cable as u8 as f32, s.battery, s.percent, ink) - 7.0
    };
    if s.bar_wifi {
        crate::wifi::draw_icon(v.c, left - 17.0, y - 9.0, 17.0, 3.0, ink, 0x45464e);
        if s.era {
            v.c.text("5", left + 0.5, y + 4.5, 1.0, 8.0, Bold, 0.0, ink);
        }
    }

    const W: f32 = 83.5;
    for (i, name) in battery::STYLES.iter().enumerate() {
        let (x, y) = (16.0 + (i % 4) as f32 * 91.5, 196.0 + (i / 4) as f32 * 92.0);
        v.c.rect(x, y, W, 84.0, 22.0, SURFACE);
        if i == s.battery as usize {
            v.c.outline(x, y, W, 84.0, 22.0, 2.0, theme::accent());
        }
        let mid = x + W / 2.0;
        match i as u8 {
            battery::BAR => {
                v.c.rect(mid - 26.0, y + 31.0, 52.0, 3.0, 1.5, LINE);
                v.c.rect(mid - 26.0, y + 31.0, 34.0, 3.0, 1.5, ink);
            }
            battery::NONE => v.c.icon("M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM6 6l12 12", mid - 12.0, y + 20.0, 24.0, MUTED),
            style => {
                // Ampliada, e ao centro qualquer que seja a largura
                const ZOOM: f32 = 1.4;
                let real = v.c.s;
                v.c.s = real * ZOOM;
                let half = [14.5, if s.percent { 14.5 } else { 5.5 }, 9.0, 13.8, 14.0, 0.0, if s.percent { 19.0 } else { 4.8 }][i];
                battery::draw(v.c, mid / ZOOM + half, (y + 32.0) / ZOOM, 65, 0.0, style, s.percent, ink);
                v.c.s = real;
            }
        }
        v.c.text(name, x + W / 2.0, y + 66.0, 0.5, 12.5, SemiBold, 0.0, FG);
        v.zone([x, y, W, 84.0], Act::Battery(i as u8));
    }
    let mut y = 380.0;
    // No estilo de texto não sobrava nada sem o número
    if s.battery != battery::TEXT && s.battery != battery::NONE {
        switch(v, y, "Percentagem da bateria", s.percent, Act::Percent);
        y += 68.0;
    }
    card(v, y, 96.0);
    v.c.text("Hora", 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
    chips(v, y + 44.0, &["Só nas apps", "Sempre", "Nunca"], s.hour, Act::Hour);
    y += 104.0;
    let now = if !s.bar_wifi { 2 } else if s.era { 0 } else { 1 };
    choice(v, y, "Ícone do Wi-Fi", &["Com número", "Sem número", "Nenhum"], now, Act::BarWifi);
    y += 100.0;
    for (name, on, act) in [
        ("Avisos do que está ligado", s.notices, Act::Notices),
        ("Usar a cor de destaque", s.tint, Act::Tint),
    ] {
        switch(v, y, name, on, act);
        y += 68.0;
    }
}

/// `target`: 0 os dois, 1 só o bloqueio, 2 só o início.
pub fn walls(v: &mut View, s: &Settings, target: u8) {
    v.back("Fundo de ecrã");
    card(v, 124.0, 58.0);
    chips(v, 134.0, &["Os dois", "Bloqueio", "Início"], target, Act::Target);
    let w = 82.0;
    let h = w / 390.0 * v.h;
    for (i, (name, _)) in wall::ALL.iter().take(wall::DRAWN).enumerate() {
        let x = 16.0 + (i % 4) as f32 * 92.0;
        let y = 200.0 + (i / 4) as f32 * (h + 42.0);
        let mut m = v.c.sub(w, h);
        m.wall(i as u8);
        v.c.image(&m.pm, x, y, w, h, 14.0);
        let id = i as u8;
        let on = match target {
            0 => s.wall_lock == id && s.wall_home == id,
            1 => s.wall_lock == id,
            _ => s.wall_home == id,
        };
        if on {
            v.c.outline(x - 3.0, y - 3.0, w + 6.0, h + 6.0, 17.0, 2.5, theme::accent());
        } else {
            v.c.outline(x, y, w, h, 14.0, 1.0, LINE);
        }
        v.c.text(name, x + w / 2.0, y + h + 17.0, 0.5, 13.0, SemiBold, 0.0, if on { FG } else { MUTED });
        v.zone([x - 5.0, y - 5.0, w + 10.0, h + 34.0], Act::Wall(id));
    }
    let y = 200.0 + 2.0 * (h + 42.0) + 6.0;
    v.button(16.0, y, 358.0, "Escolher da Galeria", s.wall_lock.max(s.wall_home) >= wall::PHOTO_LOCK, Act::Photos);
}

/// O bloqueio em ponto pequeno, ao meio.
pub fn face_mini(v: &mut View, y: f32, w: f32, s: &Settings) {
    mini(v, 195.0 - w / 2.0, y, w, s, Show::Lock);
}

pub fn face_chips(v: &mut View, y: f32, s: &Settings) {
    card(v, y, 158.0);
    chips(v, y + 14.0, &face::STYLES[..4], s.face, Act::Face);
    chips(v, y + 60.0, &face::STYLES[4..8], s.face.wrapping_sub(4), |i| Act::Face(i + 4));
    chips(v, y + 106.0, &face::STYLES[8..], s.face.wrapping_sub(8), |i| Act::Face(i + 8));
}

pub fn faces(v: &mut View, s: &Settings) {
    v.back("Relógio do bloqueio");
    let w = 118.0;
    face_mini(v, 120.0, w, s);
    let mut y = 120.0 + w / 390.0 * v.h + 14.0;
    face_chips(v, y, s);
    y += 166.0;
    card(v, y, 104.0);
    chips(v, y + 10.0, &face::SIZES, s.size, Act::Size);
    chips(v, y + 56.0, &face::PLACES, s.place, Act::Place);
    y += 112.0;
    swatches(v, y, "Cor do relógio", s.clock, Act::Clock);
}

pub fn home_faces(v: &mut View, s: &Settings) {
    v.back("Relógio do início");
    let w = 150.0;
    let h = w / 390.0 * v.h;
    let mut m = v.c.sub(w, h);
    crate::home::mini(&mut m, s, 0, &crate::clock(), v.h);
    v.c.image(&m.pm, 195.0 - w / 2.0, 118.0, w, h, 20.0);
    v.c.outline(195.0 - w / 2.0, 118.0, w, h, 20.0, 1.0, LINE);
    let mut y = 118.0 + h + 16.0;
    card(v, y, 66.0);
    chips(v, y + 14.0, &["Simples", "Igual ao bloqueio"], s.home_face, Act::HomeFace);
    y += 78.0;
    card(v, y, 158.0);
    chips(v, y + 14.0, &face::STYLES[..4], s.home_face.wrapping_sub(2), |i| Act::HomeFace(i + 2));
    chips(v, y + 60.0, &face::STYLES[4..8], s.home_face.wrapping_sub(6), |i| Act::HomeFace(i + 6));
    chips(v, y + 106.0, &face::STYLES[8..], s.home_face.wrapping_sub(10), |i| Act::HomeFace(i + 10));
}

pub fn colors(v: &mut View, s: &Settings) {
    v.back("Cores");
    // Amostra do que a cor de destaque pinta
    let a = theme::accent();
    v.c.rect(16.0, 124.0, 358.0, 96.0, 22.0, SURFACE);
    v.c.rect(32.0, 140.0, 142.0, 64.0, 22.0, a);
    v.c.icon(crate::WIFI_ICON, 46.0, 161.0, 22.0, BG);
    v.c.text("Ligado", 80.0, 172.0, 0.0, 14.0, SemiBold, 0.0, BG);
    v.c.rect(194.0, 154.0, 160.0, 6.0, 3.0, 0x3a3b44);
    v.c.rect(194.0, 154.0, 104.0, 6.0, 3.0, a);
    v.c.rect(288.0, 147.0, 20.0, 20.0, 10.0, a);
    v.c.rect(302.0, 176.0, 52.0, 30.0, 15.0, a);
    v.c.rect(327.0, 179.0, 24.0, 24.0, 12.0, BG);
    swatches(v, 232.0, "Cor de destaque", if s.accent == theme::AUTO { u8::MAX } else { s.accent }, Act::Accent);
    switch(v, 336.0, "Destaque igual ao fundo", s.accent == theme::AUTO, Act::Accent(theme::AUTO));
    swatches(v, 408.0, "Cor dos ícones", s.icon, Act::Icon);
    swatches(v, 512.0, "Cor do relógio", s.clock, Act::Clock);
}

pub fn icons(v: &mut View, s: &Settings) {
    v.back("Ícones e menu");
    let w = 98.0;
    let h = w / 390.0 * v.h;
    mini(v, 83.0, 120.0, w, s, Show::Home);
    mini(v, 209.0, 120.0, w, s, Show::Menu);
    let y = 120.0 + h + 16.0;
    choice(v, y, "Forma dos ícones", &theme::SHAPES.map(|s| s.0), s.shape, Act::Shape);
    choice(v, y + 100.0, "Fundo dos ícones", &theme::TILES, s.tiles, Act::Tiles);
    choice(v, y + 200.0, "Menu e definições rápidas", &theme::MENUS, s.menu, Act::Menu);
    switch(v, y + 300.0, "Nomes dos ícones", s.labels, Act::Labels);
}

/// Os dois ecrãs iniciais lado a lado; devolve onde acabam.
pub fn launchers(v: &mut View, top: f32, s: &Settings) -> f32 {
    let now = crate::clock();
    let w = 150.0;
    let h = w / 390.0 * v.h;
    for (i, (name, about)) in crate::home::STYLES.into_iter().enumerate() {
        let (x, on) = (34.0 + i as f32 * 172.0, s.launcher == i as u8);
        let mut m = v.c.sub(w, h);
        crate::home::mini(&mut m, s, i as u8, &now, v.h);
        v.c.image(&m.pm, x, top, w, h, 20.0);
        v.c.outline(x - 3.0, top - 3.0, w + 6.0, h + 6.0, 23.0, if on { 2.5 } else { 1.0 }, if on { theme::accent() } else { LINE });
        v.c.text(name, x + w / 2.0, top + h + 24.0, 0.5, 16.0, SemiBold, 0.0, if on { FG } else { MUTED });
        if on {
            v.c.text(about, 195.0, top + h + 62.0, 0.5, 14.0, Regular, 0.0, MUTED);
        }
        v.zone([x - 10.0, top - 10.0, w + 20.0, h + 50.0], Act::Launcher(i as u8));
    }
    top + h + 62.0
}

/// Estilo do início, com uma amostra de cada.
pub fn launcher(v: &mut View, s: &Settings) {
    v.back("Ecrã inicial");
    let mut y = launchers(v, 124.0, s) + 24.0;
    if s.launcher != crate::home::ORBIT {
        card(v, y, 50.0);
        v.c.text("Relógio", 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
        let now = match s.home_face {
            0 => "Simples",
            1 => "Igual ao bloqueio",
            n => face::STYLES[n as usize - 2],
        };
        v.c.text(now, 330.0, y + 25.0, 1.0, 13.0, Regular, 0.0, MUTED);
        v.c.icon("M9 5l7 7-7 7", 336.0, y + 16.0, 18.0, MUTED);
        v.zone([16.0, y, 358.0, 50.0], Act::HomeFacePage);
        y += 60.0;
    }
    let tips: &[&str] = if s.launcher == crate::home::ORBIT {
        &["Roda com o dedo, com balanço", "Toca na lua para veres todas as apps"]
    } else {
        &["Segura um ícone e leva-o para onde quiseres", "Larga-o em cima de outro para fazer uma pasta", "Encosta-o ao lado para mudar de página", "Segura o fundo para pôr widgets"]
    };
    card(v, y, tips.len() as f32 * 38.0 + 14.0);
    for (i, t) in tips.iter().enumerate() {
        v.c.rect(34.0, y + 23.0 + i as f32 * 38.0, 6.0, 6.0, 3.0, theme::accent());
        v.c.text(t, 52.0, y + 26.0 + i as f32 * 38.0, 0.0, 13.5, Regular, 0.0, FG);
    }
}

/// Animações ao ligar: a escolhida repete-se no quadro de cima.
pub fn boot(v: &mut View, s: &Settings, t: f32) {
    v.back("Animação ao ligar");
    // Vê-se inteira, fica parada um pouco e recomeça
    let tall = 358.0 * 260.0 / 390.0;
    let mut m = v.c.sub(358.0, tall);
    m.fill(BG | theme::FIXED);
    crate::boot::draw(&mut m, s.boot, t % 3.0);
    v.c.image(&m.pm, 16.0, 118.0, 358.0, tall, 26.0);
    v.c.text(crate::boot::STYLES[s.boot as usize].1, 195.0, 118.0 + tall + 24.0, 0.5, 14.0, Regular, 0.0, MUTED);
    for (i, (name, _)) in crate::boot::STYLES.into_iter().enumerate() {
        let (x, y) = (16.0 + (i % 3) as f32 * 122.0, 406.0 + (i / 3) as f32 * 68.0);
        let on = i as u8 == s.boot;
        v.c.rect(x, y, 114.0, 60.0, 20.0, if on { FG } else { SURFACE });
        v.c.text(name, x + 57.0, y + 30.0, 0.5, 15.0, SemiBold, 0.0, if on { BG } else { FG });
        v.zone([x, y - 4.0, 114.0, 68.0], Act::Boot(i as u8));
    }
}

/// Junta imagens do mesmo tamanho numa folha, para ver com os olhos.
#[cfg(test)]
pub fn sheet(path: &str, all: &[tiny_skia::Pixmap], cols: usize) {
    let (w, h) = (all[0].width() as usize, all[0].height() as usize);
    let mut out = format!("P6\n{} {}\n255\n", w * cols, h * all.len().div_ceil(cols)).into_bytes();
    for row in all.chunks(cols) {
        for y in 0..h {
            for i in 0..cols {
                match row.get(i) {
                    Some(pm) => out.extend(pm.data()[y * w * 4..(y + 1) * w * 4].chunks(4).flat_map(|p| [p[2], p[1], p[0]])),
                    None => out.resize(out.len() + w * 3, 0),
                }
            }
        }
    }
    std::fs::write(path, out).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{Canvas, Fonts};

    /// Para ver com os olhos: cargo test mostradores -- --ignored
    #[test]
    #[ignore]
    fn mostradores() {
        let fonts = Fonts::load();
        let (w, h, s) = (195, 411, 0.5);
        let mut all = Vec::new();
        let mut now = crate::clock();
        for (n, time) in ["10:54", "21:45", "00:00", "16:07"].into_iter().enumerate() {
            now.time = time.into();
            for face in 0..face::STYLES.len() as u8 {
                let s2 = Settings { face, size: [1, 2, 0, 1][n], place: [0, 0, 1, 2][n], light: n == 3, wall_lock: face % 8, ..Settings::default() };
                s2.apply();
                let mut c = Canvas::new(w, h, s, &fonts);
                c.wall(s2.wall_lock);
                face::draw(&mut c, 823.0, &s2, &now);
                all.push(c.pm);
            }
        }
        sheet("/tmp/lunar-mostradores.ppm", &all, 12);
    }

    /// Para ver com os olhos: cargo test amostras -- --ignored
    /// Deixa em /tmp/lunar-amostras.ppm os relógios e as páginas.
    #[test]
    #[ignore]
    fn amostras() {
        let fonts = Fonts::load();
        let (w, h, s) = (312, 659, 0.8);
        let mut all = Vec::new();
        let base = Settings::default();
        let mut now = crate::clock();
        now.time = "10:54".into();
        let looks = [(0, 1, 0, 2, 0), (1, 2, 0, 5, 0), (2, 1, 0, 4, 0), (3, 1, 0, 6, 0), (4, 1, 0, 1, 0), (4, 2, 1, 3, 1), (2, 0, 2, 7, 1), (3, 2, 1, 5, 1)];
        for (face, size, place, wall, light) in looks {
            let s2 = Settings { face, size, place, wall_lock: wall, wall_home: wall, accent: 8, light: light == 1, ..base.clone() };
            s2.apply();
            let mut c = Canvas::new(w, h, s, &fonts);
            c.wall(wall);
            face::draw(&mut c, h as f32 / s, &s2, &now);
            all.push(c.pm);
        }
        let pages: [fn(&mut View, &Settings); 4] = [main, icons, |v, s| bar(v, s, Some((36, true))), |v, _| {
            v.c.menu(v.h, 32.0);
            crate::home::LIVE.into_iter().enumerate().for_each(|(i, a)| crate::Ui::app_tile(v.c, a, crate::Ui::drawer_app(i)));
        }];
        for (i, page) in pages.into_iter().chain(pages).enumerate() {
            let s2 = Settings { face: 4, tiles: 1, menu: 2, wall_lock: 5, wall_home: if i > 3 { 5 } else { 6 }, accent: 8, tint: i > 3, light: i > 3, ..base.clone() };
            s2.apply();
            let mut c = Canvas::new(w, h, s, &fonts);
            c.fill(crate::SHEET);
            let mut zones = Vec::new();
            page(&mut View { c: &mut c, zones: &mut zones, h: h as f32 / s }, &s2);
            all.push(c.pm);
        }
        // Teclado do PIN sobre o fundo desfocado
        for (light, wall, kind) in [(false, 6, 1), (false, 3, 3), (true, 6, 4), (false, 5, 4)] {
            let s2 = Settings { light, wall_lock: wall, ..base.clone() };
            s2.apply();
            let mut c = Canvas::new(w, h, s, &fonts);
            c.haze(wall, 96);
            let mut zones = Vec::new();
            let mut v = View { c: &mut c, zones: &mut zones, h: h as f32 / s };
            v.c.text("Escreve o PIN", 195.0, v.h / 2.0 - 226.0, 0.5, 20.0, SemiBold, 0.0, FG);
            let (mut pad, top) = (crate::pin::Pad::default(), h as f32 / s / 2.0 - 170.0);
            (pad.kind, pad.shuffle) = (kind, true);
            pad.clear();
            if kind == crate::pin::PATTERN {
                [(101.0, 105.0), (195.0, 199.0), (289.0, 199.0), (289.0, 293.0), (230.0, 300.0)].iter().for_each(|p| pad.trace((p.0, top + p.1), top));
            } else {
                "123".chars().for_each(|k| drop(pad.press(k)));
            }
            pad.draw(&mut v, top);
            all.push(c.pm);
        }
        sheet("/tmp/lunar-amostras.ppm", &all, 8);
    }
}
