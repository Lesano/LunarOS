//! Toque e botão de ligar por evdev. Usa só um dedo: ABS_X/ABS_Y e BTN_TOUCH, que o kernel
//! também emula para telas multitoque.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::time::Duration;

const EV_SYN: u16 = 0;
const EV_KEY: u16 = 1;
const EV_ABS: u16 = 3;
const BTN_LEFT: u16 = 0x110;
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
}

struct Device {
    file: File,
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
}

/// Faixa de valores de um eixo: EVIOCGABS(eixo)
fn abs_range(f: &File, axis: u32) -> Option<(f32, f32)> {
    let mut info = [0i32; 6];
    let req = 0x8018_4540u32 + axis;
    let r = unsafe { libc::ioctl(f.as_raw_fd(), req as _, info.as_mut_ptr()) };
    (r >= 0 && info[2] > info[1]).then_some((info[1] as f32, info[2] as f32))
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
            let range = abs_range(&file, 0).zip(abs_range(&file, 1)).map(|(x, y)| [x, y]);
            let dev = Device {
                file,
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
                    match (ev.type_, ev.code) {
                        // 1 premido, 0 solto, 2 repetição
                        (EV_KEY, KEY_POWER) if ev.value != 2 => {
                            let at = Duration::new(ev.time.tv_sec as u64, ev.time.tv_usec as u32 * 1000);
                            out.push(Event::Power(ev.value == 1, at));
                        }
                        (EV_KEY, k @ (KEY_VOLUMEDOWN | KEY_VOLUMEUP)) if ev.value != 2 => {
                            out.push(Event::Volume(k == KEY_VOLUMEUP, ev.value == 1));
                        }
                        (EV_ABS, a @ (0 | 1)) => {
                            let Some(range) = d.range else { continue };
                            let (lo, hi) = range[a as usize];
                            d.pos[a as usize] = ((ev.value as f32 - lo) / (hi - lo)).clamp(0.0, 1.0);
                            d.moved = true;
                        }
                        (EV_KEY, BTN_LEFT | BTN_TOUCH) if d.range.is_some() => d.down = ev.value != 0,
                        (EV_SYN, 0) => {
                            let [x, y] = d.pos;
                            // Hora em que aconteceu, não em que foi lido
                            let at = Duration::new(ev.time.tv_sec as u64, ev.time.tv_usec as u32 * 1000);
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
        out
    }
}
