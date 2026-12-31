//! Toques e capturas pelo cabo, para experimentar a interface à distância.
//! As coordenadas são as do design: 390 de largura.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::thread::sleep;
use std::time::Duration;

const SYN: (u16, u16) = (0, 0);
const TOUCH: (u16, u16) = (1, 0x14a);

fn send(f: &mut File, events: &[((u16, u16), i32)]) -> io::Result<()> {
    let mut b = Vec::new();
    for &((kind, code), value) in events.iter().chain(&[(SYN, 0)]) {
        // A hora fica a zero: quem a põe é o kernel
        b.extend([0; 16]);
        b.extend(kind.to_ne_bytes());
        b.extend(code.to_ne_bytes());
        b.extend(value.to_ne_bytes());
    }
    f.write_all(&b)
}

fn devices() -> impl Iterator<Item = File> {
    let dir = fs::read_dir("/dev/input").into_iter().flatten().flatten();
    dir.filter(|e| e.file_name().to_string_lossy().starts_with("event"))
        .filter_map(|e| OpenOptions::new().read(true).write(true).open(e.path()).ok())
}

/// Valor máximo de um eixo, se o dispositivo o tiver.
fn axis(f: &File, axis: u32) -> Option<f32> {
    let mut info = [0i32; 6];
    let r = unsafe { libc::ioctl(f.as_raw_fd(), (0x8018_4540u32 + axis) as _, info.as_mut_ptr()) };
    (r >= 0 && info[2] > info[1]).then_some(info[2] as f32)
}

pub fn swipe(from: (f32, f32), to: (f32, f32), hold: u64) -> io::Result<()> {
    let found = devices().find_map(|f| Some((axis(&f, 0)?, axis(&f, 1)?, f)));
    let (w, h, mut f) = found.ok_or_else(|| io::Error::other("sem ecrã tátil"))?;
    let height = lunar_device::device().height();
    let at = |p: (f32, f32)| [((3, 0), (p.0 / 390.0 * w) as i32), ((3, 1), (p.1 / height * h) as i32)];
    let [x, y] = at(from);
    send(&mut f, &[x, y, (TOUCH, 1)])?;
    if from != to {
        for i in 1..=12 {
            sleep(Duration::from_millis(16));
            let k = i as f32 / 12.0;
            send(&mut f, &at((from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k)))?;
        }
    }
    sleep(Duration::from_millis(hold));
    send(&mut f, &[(TOUCH, 0)])
}

pub fn key(name: &str) -> io::Result<()> {
    let code = match name {
        "power" => 116,
        "up" => 115,
        "down" => 114,
        _ => return Err(io::Error::other("teclas: power, up, down")),
    };
    for down in [1, 0] {
        // Cada dispositivo ignora as teclas que não tem
        devices().for_each(|mut f| drop(send(&mut f, &[((1, code), down)])));
        sleep(Duration::from_millis(60));
    }
    Ok(())
}

/// Pede uma imagem à interface e mostra-a comprimida, em base64.
pub fn screen() -> io::Result<()> {
    let _ = fs::remove_file("/tmp/ecra");
    for e in fs::read_dir("/proc")?.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<libc::pid_t>() else { continue };
        if fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "lunar-ui") {
            unsafe { libc::kill(pid, libc::SIGUSR2) };
        }
    }
    for _ in 0..30 {
        sleep(Duration::from_millis(100));
        if fs::exists("/tmp/ecra")? {
            std::process::Command::new("/bin/sh").args(["-c", "/bin/gzip -c /tmp/ecra | /bin/base64"]).status()?;
            return Ok(());
        }
    }
    Err(io::Error::other("a interface não respondeu"))
}
