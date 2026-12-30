//! Toque, botões, e teclados, ratos e comandos externos, por evdev.
//! Toque: Usa só um dedo: ABS_X/ABS_Y e BTN_TOUCH, que o kernel
//! também emula para telas multitoque.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::{Duration, Instant};

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_REL: u16 = 2;
const EV_ABS: u16 = 3;
const BTN_LEFT: u16 = 0x110;
const BTN_RIGHT: u16 = 0x111;
const BTN_SIDE: u16 = 0x113;
const BTN_SOUTH: u16 = 0x130;
const BTN_EAST: u16 = 0x131;
const BTN_MODE: u16 = 0x13c;
const BTN_TOUCH: u16 = 0x14a;
const KEY_POWER: u16 = 116;
const KEY_VOLUMEDOWN: u16 = 114;
const KEY_VOLUMEUP: u16 = 115;
const EVENT: usize = std::mem::size_of::<libc::input_event>();

pub enum Event {
    /// Botão de ligar: premido ou solto, e a hora
    Power(bool, Duration),
    /// Volume: subir ou descer, e se foi premido ou solto
    Volume(bool, bool),
    /// Posição e hora do toque
    Down(f32, f32, Duration),
    Move(f32, f32, Duration),
    Up(Duration),
    /// Tecla de um teclado externo
    Key(Typed),
    /// Rato ou comando: andar (em unidades do ecrã), roda, e botão premido ou
    /// solto
    Pointer(f32, f32),
    Wheel(f32),
    Click(bool, Duration),
    Back,
    Home,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Typed {
    Char(char),
    Ctrl(char),
    Enter,
    Delete,
    Esc,
    Tab,
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, PartialEq)]
enum Class {
    /// Ecrã tátil e botões do telemóvel
    Own,
    Keys,
    Mouse,
    Pad,
}

/// Esquemas de teclado, pela ordem em que ficam guardados.
pub const LAYOUTS: [&str; 3] = ["Português", "Brasil", "Americano"];

/// Teclas iguais em todos: código, normal, com Shift e com AltGr.
const LETTERS: [(u16, &str); 26] = [
    (16, "qQ"), (17, "wW"), (18, "eE€"), (19, "rR"), (20, "tT"), (21, "yY"), (22, "uU"), (23, "iI"), (24, "oO"), (25, "pP"),
    (30, "aA"), (31, "sS"), (32, "dD"), (33, "fF"), (34, "gG"), (35, "hH"), (36, "jJ"), (37, "kK"), (38, "lL"),
    (44, "zZ"), (45, "xX"), (46, "cCç"), (47, "vV"), (48, "bB"), (49, "nN"), (50, "mM"),
];
const PT: &[(u16, &str)] = &[
    (41, "\\|"), (2, "1!"), (3, "2\"@"), (4, "3#£"), (5, "4$§"), (6, "5%€"), (7, "6&"), (8, "7/{"), (9, "8(["), (10, "9)]"),
    (11, "0=}"), (12, "'?"), (13, "«»"), (26, "+*¨"), (27, "´`"), (39, "çÇ"), (40, "ºª"), (43, "~^"), (86, "<>"),
    (51, ",;"), (52, ".:"), (53, "-_"),
];
const BR: &[(u16, &str)] = &[
    (41, "'\""), (2, "1!¹"), (3, "2@²"), (4, "3#³"), (5, "4$£"), (6, "5%¢"), (7, "6¨¬"), (8, "7&"), (9, "8*"), (10, "9("),
    (11, "0)"), (12, "-_"), (13, "=+§"), (26, "´`"), (27, "[{ª"), (39, "çÇ"), (40, "~^"), (43, "]}º"), (86, "\\|"),
    (51, ",<"), (52, ".>"), (53, ";:"), (89, "/?°"),
];
/// Sem acentos à espera, que só saem com AltGr: ' ` ^ \ dão ´ ` ^ ~.
const US: &[(u16, &str)] = &[
    (41, "`~`"), (2, "1!"), (3, "2@"), (4, "3#"), (5, "4$"), (6, "5%"), (7, "6^^"), (8, "7&"), (9, "8*"), (10, "9("),
    (11, "0)"), (12, "-_"), (13, "=+"), (26, "[{"), (27, "]}"), (39, ";:"), (40, "'\"´"), (43, "\\|~"), (86, "\\|"),
    (51, ",<"), (52, ".>"), (53, "/?"),
];

/// Teclas de modificação e acento à espera da letra.
#[derive(Default)]
struct Mods {
    shift: bool,
    ctrl: bool,
    alt: bool,
    caps: bool,
    dead: Option<char>,
}

impl Mods {
    /// Traduz uma tecla; pode dar zero, uma ou duas letras.
    fn typed(&mut self, layout: u8, code: u16, value: i32, out: &mut Vec<Event>) {
        let down = value != 0;
        match code {
            42 | 54 => return self.shift = down,
            29 | 97 => return self.ctrl = down,
            100 => return self.alt = down,
            58 if value == 1 => return self.caps = !self.caps,
            _ if !down => return,
            // Teclas do sistema: Windows e Início voltam ao início
            125 | 126 | 172 if value == 1 => return out.push(Event::Home),
            158 if value == 1 => return out.push(Event::Back),
            _ => {}
        }
        let special = match code {
            1 => Some(Typed::Esc),
            14 => Some(Typed::Delete),
            15 => Some(Typed::Tab),
            28 | 96 => Some(Typed::Enter),
            57 => None,
            103 => Some(Typed::Up),
            108 => Some(Typed::Down),
            105 => Some(Typed::Left),
            106 => Some(Typed::Right),
            _ => None,
        };
        if let Some(k) = special {
            self.dead = None;
            return out.push(Event::Key(k));
        }
        const KEYPAD: [(u16, char); 16] = [
            (71, '7'), (72, '8'), (73, '9'), (74, '-'), (75, '4'), (76, '5'), (77, '6'), (78, '+'),
            (79, '1'), (80, '2'), (81, '3'), (82, '0'), (83, ','), (55, '*'), (98, '/'), (57, ' '),
        ];
        let pad = KEYPAD.iter().find(|k| k.0 == code).map(|k| k.1);
        let Some(c) = pad.or_else(|| {
            let mut t = LETTERS.iter().chain([PT, BR, US][layout.min(2) as usize]).find(|k| k.0 == code)?.1.chars();
            let (a, b, third) = (t.next()?, t.next()?, t.next());
            if self.alt {
                return third;
            }
            Some(if self.shift != (self.caps && a.is_alphabetic()) { b } else { a })
        }) else {
            return;
        };
        if self.ctrl {
            return out.push(Event::Key(Typed::Ctrl(c)));
        }
        if let Some(mark) = self.dead.take() {
            // Acento e espaço, ou uma letra que não o leva: saem os dois
            match crate::apps::accent(c, mark) {
                Some(c) => return out.push(Event::Key(Typed::Char(c))),
                None => out.push(Event::Key(Typed::Char(mark))),
            }
            if c == ' ' {
                return;
            }
        }
        // No americano estes sinais só esperam pela letra com AltGr
        if "´`~^".contains(c) && (layout < 2 || self.alt) {
            self.dead = Some(c);
        } else {
            out.push(Event::Key(Typed::Char(c)));
        }
    }
}

struct Device {
    file: File,
    class: Class,
    mods: Mods,
    /// Quanto o rato andou, ou para onde aponta o comando
    motion: [f32; 2],
    /// None: só tem botões
    range: Option<[(f32, f32); 2]>,
    pos: [f32; 2],
    down: bool,
    was_down: bool,
    moved: bool,
}

#[derive(Default)]
pub struct Input {
    devices: HashMap<String, Device>,
    /// Lugar em LAYOUTS
    pub layout: u8,
    /// Última vez que o comando moveu o cursor
    stick: Option<Instant>,
}

/// Faixa de valores de um eixo: EVIOCGABS(eixo)
fn abs_range(f: &File, axis: u32) -> Option<(f32, f32)> {
    let mut info = [0i32; 6];
    let req = 0x8018_4540u32 + axis;
    let r = unsafe { libc::ioctl(f.as_raw_fd(), req as _, info.as_mut_ptr()) };
    (r >= 0 && info[2] > info[1]).then_some((info[1] as f32, info[2] as f32))
}

/// O aparelho tem este código? EVIOCGBIT(tipo)
fn has(f: &File, kind: u32, code: u16) -> bool {
    let mut bits = [0u8; 96];
    let req = 0x8060_4520u32 + kind;
    let r = unsafe { libc::ioctl(f.as_raw_fd(), req as _, bits.as_mut_ptr()) };
    r >= 0 && bits[code as usize / 8] >> (code % 8) & 1 != 0
}

fn class(f: &File) -> Class {
    let key = |c| has(f, EV_KEY as u32, c);
    if key(BTN_SOUTH) {
        Class::Pad
    } else if has(f, EV_REL as u32, 0) && key(BTN_LEFT) {
        Class::Mouse
    } else if key(16) && key(44) && key(57) {
        Class::Keys
    } else {
        Class::Own
    }
}

impl Input {
    /// Procura dispositivos novos; o toque pode aparecer depois do boot.
    pub fn scan(&mut self) {
        let Ok(dir) = fs::read_dir("/dev/input") else { return };
        for e in dir.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if !name.starts_with("event") || self.devices.contains_key(&name) {
                continue;
            }
            let Ok(file) =
                OpenOptions::new().read(true).custom_flags(libc::O_NONBLOCK).open(e.path())
            else {
                continue;
            };
            let class = class(&file);
            if class != Class::Own {
                println!("[ui] {} externo", match class { Class::Keys => "teclado", Class::Mouse => "rato", _ => "comando" });
                // Só para nós: a consola do kernel não precisa de o ouvir
                unsafe { libc::ioctl(file.as_raw_fd(), 0x4004_4590u32 as _, 1) };
                // O kernel repete ao fim de 250 ms: carregar com calma já dava
                // duas letras. EVIOCSREP, espera e intervalo
                if class == Class::Keys {
                    unsafe { libc::ioctl(file.as_raw_fd(), 0x4008_4503u32 as _, &[550u32, 40]) };
                }
            }
            let range = abs_range(&file, 0).zip(abs_range(&file, 1)).map(|(x, y)| [x, y]);
            let dev = Device {
                file,
                class,
                mods: Mods::default(),
                motion: [0.0; 2],
                range,
                pos: [0.0; 2],
                down: false,
                was_down: false,
                moved: false,
            };
            self.devices.insert(name, dev);
        }
    }

    pub fn fds(&self) -> Vec<libc::pollfd> {
        self.devices
            .values()
            .map(|d| libc::pollfd { fd: d.file.as_raw_fd(), events: libc::POLLIN, revents: 0 })
            .collect()
    }

    /// Com um comando a apontar, o cursor anda a cada quadro.
    pub fn steering(&self) -> bool {
        self.devices.values().any(|d| d.class == Class::Pad && d.motion != [0.0; 2])
    }

    /// Lê o que houver; as posições vão de 0 a 1.
    pub fn read(&mut self) -> Vec<Event> {
        let mut out = Vec::new();
        self.devices.retain(|_, d| {
            let mut buf = [0u8; EVENT * 64];
            loop {
                let n = match d.file.read(&mut buf) {
                    Ok(0) => return true,
                    Ok(n) => n,
                    // ENODEV: dispositivo removido
                    Err(e) => return e.raw_os_error() != Some(libc::ENODEV),
                };
                for ev in buf[..n].chunks_exact(EVENT) {
                    let ev: libc::input_event =
                        unsafe { std::ptr::read_unaligned(ev.as_ptr().cast()) };
                    // Hora em que aconteceu, não em que foi lido
                    let at = Duration::new(ev.time.tv_sec as u64, ev.time.tv_usec as u32 * 1000);
                    match (d.class, ev.type_, ev.code) {
                        (Class::Mouse, EV_REL, a @ (0 | 1)) => d.motion[a as usize] += ev.value as f32,
                        (Class::Mouse, EV_REL, 8) => out.push(Event::Wheel(ev.value as f32)),
                        (Class::Mouse, EV_SYN, 0) if d.motion != [0.0; 2] => {
                            let [x, y] = std::mem::take(&mut d.motion);
                            // Mais depressa quando se quer ir longe
                            let k = 0.45 * (1.0 + x.hypot(y) / 14.0).min(3.0);
                            out.push(Event::Pointer(x * k, y * k));
                        }
                        (Class::Mouse, EV_KEY, BTN_LEFT) | (Class::Pad, EV_KEY, BTN_SOUTH) if ev.value != 2 => {
                            out.push(Event::Click(ev.value == 1, at));
                        }
                        (Class::Mouse, EV_KEY, BTN_RIGHT | BTN_SIDE) | (Class::Pad, EV_KEY, BTN_EAST) if ev.value == 1 => out.push(Event::Back),
                        (Class::Pad, EV_KEY, BTN_MODE) if ev.value == 1 => out.push(Event::Home),
                        (Class::Pad, EV_KEY, c @ 0x220..=0x223) if ev.value != 2 => {
                            let (axis, side) = [(1, -1.0), (1, 1.0), (0, -1.0), (0, 1.0)][c as usize - 0x220];
                            d.motion[axis] = if ev.value == 1 { side * 0.6 } else { 0.0 };
                        }
                        (Class::Pad, EV_ABS, a @ (0x10 | 0x11)) => d.motion[a as usize - 0x10] = ev.value as f32 * 0.6,
                        (Class::Pad, EV_ABS, a @ (0 | 1)) => {
                            let Some(range) = d.range else { continue };
                            let (lo, hi) = range[a as usize];
                            let v = ((ev.value as f32 - lo) / (hi - lo) * 2.0 - 1.0).clamp(-1.0, 1.0);
                            // Os manípulos nunca param mesmo ao centro
                            d.motion[a as usize] = if v.abs() < 0.18 { 0.0 } else { v };
                        }
                        (Class::Keys, EV_KEY, c) if ![KEY_POWER, KEY_VOLUMEUP, KEY_VOLUMEDOWN].contains(&c) => d.mods.typed(self.layout, c, ev.value, &mut out),
                        (Class::Mouse | Class::Pad, ..) => {}
                        // 1 premido, 0 solto, 2 repetição
                        (_, EV_KEY, KEY_POWER) if ev.value != 2 => {
                            out.push(Event::Power(ev.value == 1, at));
                        }
                        (_, EV_KEY, k @ (KEY_VOLUMEDOWN | KEY_VOLUMEUP)) if ev.value != 2 => {
                            out.push(Event::Volume(k == KEY_VOLUMEUP, ev.value == 1));
                        }
                        (_, EV_ABS, a @ (0 | 1)) => {
                            let Some(range) = d.range else { continue };
                            let (lo, hi) = range[a as usize];
                            d.pos[a as usize] = ((ev.value as f32 - lo) / (hi - lo)).clamp(0.0, 1.0);
                            d.moved = true;
                        }
                        (_, EV_KEY, BTN_LEFT | BTN_TOUCH) if d.range.is_some() => d.down = ev.value != 0,
                        (_, EV_SYN, 0) => {
                            let [x, y] = d.pos;
                            match (d.was_down, d.down) {
                                (false, true) => out.push(Event::Down(x, y, at)),
                                (true, true) if d.moved => out.push(Event::Move(x, y, at)),
                                (true, false) => out.push(Event::Up(at)),
                                _ => {}
                            }
                            d.was_down = d.down;
                            d.moved = false;
                        }
                        _ => {}
                    }
                }
            }
        });
        if self.steering() {
            let dt = self.stick.map_or(0.016, |t| t.elapsed().as_secs_f32().min(0.05));
            self.stick = Some(Instant::now());
            for d in self.devices.values().filter(|d| d.class == Class::Pad) {
                let [x, y] = d.motion.map(|v| v * v.abs() * 620.0 * dt);
                out.push(Event::Pointer(x, y));
            }
        } else {
            self.stick = None;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(layout: u8, codes: &[(u16, i32)]) -> Vec<Typed> {
        let (mut m, mut out) = (Mods::default(), Vec::new());
        codes.iter().for_each(|&(c, v)| m.typed(layout, c, v, &mut out));
        out.into_iter().filter_map(|e| if let Event::Key(k) = e { Some(k) } else { None }).collect()
    }

    #[test]
    fn teclado_portugues() {
        use Typed::*;
        // Shift+a, a, AltGr+2, ´+a, ~+o, ^+espaço, Ctrl+c
        assert_eq!(write(0, &[(42, 1), (30, 1), (42, 0), (30, 1)]), [Char('A'), Char('a')]);
        assert_eq!(write(0, &[(100, 1), (3, 1), (100, 0), (3, 1)]), [Char('@'), Char('2')]);
        assert_eq!(write(0, &[(27, 1), (30, 1), (43, 1), (24, 1)]), [Char('á'), Char('õ')]);
        assert_eq!(write(0, &[(42, 1), (43, 1), (42, 0), (57, 1)]), [Char('^')]);
        assert_eq!(write(0, &[(27, 1), (27, 0), (46, 1)]), [Char('´'), Char('c')]);
        assert_eq!(write(0, &[(29, 1), (46, 1), (29, 0), (58, 1), (39, 1), (2, 1)]), [Ctrl('c'), Char('Ç'), Char('1')]);
    }

    #[test]
    fn outros_esquemas() {
        use Typed::*;
        // Nenhuma tecla do americano espera por outra, a não ser com AltGr
        assert_eq!(write(2, &[(27, 1), (31, 1), (40, 1), (41, 1), (39, 1)]), [Char(']'), Char('s'), Char('\''), Char('`'), Char(';')]);
        assert_eq!(write(2, &[(100, 1), (40, 1), (100, 0), (18, 1)]), [Char('é')]);
        assert_eq!(write(1, &[(26, 1), (18, 1), (40, 1), (30, 1), (39, 1), (89, 1)]), [Char('é'), Char('ã'), Char('ç'), Char('/')]);
    }
}
