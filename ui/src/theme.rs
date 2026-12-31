//! Aspecto: modo claro, cores dos ícones e do relógio, forma dos ícones.
//!
//! O resto da interface usa sempre as cores do modo escuro; a troca faz-se aqui,
//! no momento de pintar.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};

static LIGHT: AtomicBool = AtomicBool::new(false);
static ICON: AtomicU32 = AtomicU32::new(0);
static CLOCK: AtomicU32 = AtomicU32::new(0);
static SHAPE: AtomicU32 = AtomicU32::new(0);
static ACCENT: AtomicU32 = AtomicU32::new(0);
static WALL: AtomicU32 = AtomicU32::new(0);
static TILE: AtomicU32 = AtomicU32::new(0);
static MENU: AtomicU32 = AtomicU32::new(0);
static LABELS: AtomicBool = AtomicBool::new(true);
/// Muda a cada troca, para se deitar fora o que está desenhado
static EPOCH: AtomicU32 = AtomicU32::new(0);

/// Cor já final, que não muda com o modo
pub const FIXED: u32 = 0x0100_0000;
/// Cor de destaque tirada do fundo do início
pub const AUTO: u8 = 8;

/// A primeira é a cor normal do texto
pub const COLORS: [u32; 8] =
    [0xe8e4d8, 0x7fa6d6, 0x7cc0bd, 0x8fbf8a, 0xe3c078, 0xe07a5f, 0xe59ab5, 0xb99ad8];
pub const SHAPES: [(&str, f32); 3] = [("Suave", 24.0), ("Quadrado", 10.0), ("Redondo", 42.0)];

pub const TILES: [&str; 3] = ["Cheio", "Translúcido", "Sem fundo"];
pub const MENUS: [&str; 3] = ["Cheio", "Suave", "Vidro"];

/// (modo escuro, modo claro)
const SWAP: [(u32, u32); 22] = [
    (0x08090c, 0xf4f1ea), // fundo
    (0x101116, 0xece8df), // folha das apps
    (0x15161b, 0xffffff), // cartões
    (0x1a1b20, 0xcfcabe),
    (0x1b1c21, 0xe6e2d8),
    (0x24252c, 0xdedad0), // botões
    (0x2c2d33, 0xd8d3c7), // linhas
    (0x3a3b44, 0xc9c4b7),
    (0x45464e, 0xc4bfb2),
    (0x6b6c75, 0xa9a59a),
    (0xe8e4d8, 0x1c1d22), // texto
    (0xa5a196, 0x6d6a61),
    (0x5c5b57, 0xa9a59a),
    (0x4a4840, 0xb5b1a6), // texto secundário sobre a cor do texto
    (0xb5b1a6, 0x5c5b57),
    (0x57554e, 0xb9b5a9), // bateria
    (0x8f8c82, 0x77746b),
    (0x2f6b41, 0x9fd3ab),
    (0x7fc08a, 0x3d8a4c),
    (0x8a3a26, 0xf0b5a4),
    (0xf0876a, 0xc4472a),
    (0x17181e, 0xdedad0),
];

pub fn set(s: &crate::settings::Settings) {
    crate::lang::set(s.lang, s.zone);
    WALL.store(s.wall_home as u32, Relaxed);
    TILE.store(s.tiles as u32, Relaxed);
    MENU.store(s.menu as u32, Relaxed);
    LABELS.store(s.labels, Relaxed);
    LIGHT.store(s.light, Relaxed);
    ICON.store(s.icon as u32, Relaxed);
    CLOCK.store(s.clock as u32, Relaxed);
    SHAPE.store(s.shape as u32, Relaxed);
    let accent = if s.accent == AUTO { crate::wall::ALL[s.wall_home as usize].1 } else { s.accent as usize };
    ACCENT.store(accent as u32, Relaxed);
    EPOCH.fetch_add(1, Relaxed);
}

/// Opacidade dos cartões dos ícones e widgets.
pub fn tile() -> f32 {
    [1.0, 0.5, 0.0][TILE.load(Relaxed) as usize % 3]
}

/// Menus translúcidos: o fundo a usar e quanto dele se vê, em 256 avos.
pub fn menu() -> Option<(u8, u32)> {
    let keep = [0, 110, 190][MENU.load(Relaxed) as usize % 3];
    (keep > 0).then(|| (WALL.load(Relaxed) as u8, keep))
}

/// Os ícones das apps levam o nome por baixo?
pub fn labels() -> bool {
    LABELS.load(Relaxed)
}

pub fn epoch() -> u32 {
    EPOCH.load(Relaxed)
}

pub fn light() -> bool {
    LIGHT.load(Relaxed)
}

/// Escurece uma cor viva, para se ler sobre fundo claro.
pub fn deepen(c: u32) -> u32 {
    [16, 8, 0].iter().fold(0, |o, s| o | ((c >> s & 255) * 5 / 8) << s)
}

/// Cor a pintar no modo actual.
pub fn map(c: u32) -> u32 {
    if c & FIXED != 0 {
        return c & 0xff_ffff;
    }
    if !light() {
        return c;
    }
    SWAP.iter().find(|p| p.0 == c).map_or(c, |p| p.1)
}

/// Cor da paleta `COLORS`, pronta a usar.
pub fn color(i: usize) -> u32 {
    let c = COLORS[i % COLORS.len()];
    if i > 0 && light() { deepen(c) | FIXED } else { c }
}

pub fn icon() -> u32 {
    color(ICON.load(Relaxed) as usize)
}

pub fn clock() -> u32 {
    color(CLOCK.load(Relaxed) as usize)
}

/// Cor do que está ligado ou escolhido.
pub fn accent() -> u32 {
    color(ACCENT.load(Relaxed) as usize)
}

/// O mesmo sobre preto, seja qual for o modo.
pub fn accent_dark() -> u32 {
    COLORS[ACCENT.load(Relaxed) as usize % COLORS.len()] | FIXED
}

/// Raio dos cantos dos ícones.
pub fn radius() -> f32 {
    SHAPES[SHAPE.load(Relaxed) as usize % SHAPES.len()].1
}
