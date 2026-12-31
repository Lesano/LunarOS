//! Leitor de impressões digitais: por agora só se vê se responde.
//!
//! Só mexe nas três linhas que o sistema de origem também usa: energia, reset
//! e aviso. O barramento SPI fica de fora, porque pode estar reservado à zona
//! segura do processador, e tocar-lhe reiniciaria o telemóvel.

use std::fs::{self, File};
use std::io;
use std::os::fd::{AsRawFd, FromRawFd};
use std::thread::sleep;
use std::time::{Duration, Instant};

const INPUT: u64 = 1 << 2;
const OUTPUT: u64 = 1 << 3;
const PULL_UP: u64 = 1 << 8;
const PULL_DOWN: u64 = 1 << 9;

/// struct gpio_v2_line_request do kernel, com uma linha e sem atributos.
#[repr(C)]
struct Request {
    offsets: [u32; 64],
    consumer: [u8; 32],
    flags: u64,
    attrs: [u64; 33],
    lines: u32,
    buffer: u32,
    pad: [u32; 5],
    fd: i32,
}

struct Line(File);

impl Line {
    fn open(chip: &File, line: u32, flags: u64) -> io::Result<Self> {
        let mut r: Request = unsafe { std::mem::zeroed() };
        (r.offsets[0], r.lines, r.flags) = (line, 1, flags);
        r.consumer[..5].copy_from_slice(b"lunar");
        if unsafe { libc::ioctl(chip.as_raw_fd(), 0xc250_b407u32 as _, &mut r) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(unsafe { File::from_raw_fd(r.fd) }))
    }

    fn get(&self) -> io::Result<bool> {
        let mut v = [0u64, 1];
        match unsafe { libc::ioctl(self.0.as_raw_fd(), 0xc010_b40eu32 as _, v.as_mut_ptr()) } {
            r if r < 0 => Err(io::Error::last_os_error()),
            _ => Ok(v[0] & 1 == 1),
        }
    }

    fn set(&self, on: bool) -> io::Result<()> {
        let mut v = [on as u64, 1];
        match unsafe { libc::ioctl(self.0.as_raw_fd(), 0xc010_b40fu32 as _, v.as_mut_ptr()) } {
            r if r < 0 => Err(io::Error::last_os_error()),
            _ => Ok(()),
        }
    }
}

fn chip(lines: u32) -> io::Result<File> {
    for e in fs::read_dir("/dev")?.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("gpiochip")) {
        let f = File::open(e.path())?;
        let mut info = [0u32; 17];
        if unsafe { libc::ioctl(f.as_raw_fd(), 0x8044_b401u32 as _, info.as_mut_ptr()) } >= 0 && info[16] == lines {
            return Ok(f);
        }
    }
    Err(io::Error::other("sem controlador de GPIO"))
}

/// O aviso, lido a puxar para baixo e para cima. Iguais: alguém o segura.
fn held(chip: &File, ready: u32) -> io::Result<(bool, bool)> {
    let read = |pull| {
        let l = Line::open(chip, ready, INPUT | pull)?;
        sleep(Duration::from_millis(3));
        l.get()
    };
    Ok((read(PULL_DOWN)?, read(PULL_UP)?))
}

fn say(name: &str, (down, up): (bool, bool)) {
    let what = match (down, up) {
        (false, true) => "solto (ninguém responde)",
        (true, _) => "seguro em cima",
        (false, false) => "seguro em baixo",
    };
    println!("{name}: aviso {what}");
}

/// Conta os impulsos no aviso e mede-lhes o ritmo. Com `live`, mostra-os a
/// cada segundo, para se ver se um dedo no leitor muda alguma coisa.
fn count(chip: &File, line: u32, secs: f32, live: bool) -> io::Result<String> {
    let ready = Line::open(chip, line, INPUT | PULL_DOWN)?;
    let from = Instant::now();
    let (mut was, mut high, mut all) = (ready.get()?, 0, 0);
    let (mut rises, mut second, mut seen) = (vec![], 1, 0);
    while from.elapsed().as_secs_f32() < secs {
        let now = ready.get()?;
        if now && !was {
            rises.push(from.elapsed().as_secs_f64());
        }
        (was, high, all) = (now, high + now as u32, all + 1);
        if live && from.elapsed().as_secs_f32() >= second as f32 {
            println!("{second:3} s: {} impulsos, {}", rises.len() - seen, if now { "em cima" } else { "em baixo" });
            (second, seen) = (second + 1, rises.len());
        }
        sleep(Duration::from_micros(50));
    }
    Ok(format!("{} impulsos, em cima {:.1}% do tempo{}", rises.len(), high as f32 * 100.0 / all as f32, rhythm(&rises)))
}

/// O passo mais curto que acerta em todos os impulsos, mesmo faltando alguns.
fn rhythm(rises: &[f64]) -> String {
    let Some(short) = rises.windows(2).map(|w| w[1] - w[0]).filter(|g| *g > 0.002).min_by(f64::total_cmp) else { return String::new() };
    let (mut step, mut off) = (short, 0.0);
    // Afina o passo à medida que a distância cresce
    for t in rises.iter().map(|t| t - rises[0]).filter(|t| *t > short * 0.5) {
        let n = (t / step).round().max(1.0);
        off = (t - n * step).abs().max(off);
        step = t / n;
    }
    format!(", de {:.3} em {:.3} ms (desvio até {:.2} ms)", step * 1e3, step * 1e3, off * 1e3)
}

/// Liga o leitor, vê como responde e, durante `secs`, conta os avisos.
pub fn probe(secs: u64) -> io::Result<()> {
    let pins = lunar_device::device().numbers("finger");
    let [lines, power, reset, ready]: [u32; 4] = pins.ok_or_else(|| io::Error::other("este aparelho não diz onde está o leitor"))?;
    let chip = chip(lines)?;
    let power = Line::open(&chip, power, OUTPUT)?;
    let reset = Line::open(&chip, reset, OUTPUT)?;
    power.set(false)?;
    reset.set(false)?;
    sleep(Duration::from_millis(50));
    say("sem energia", held(&chip, ready)?);
    let run = || -> io::Result<()> {
        power.set(true)?;
        sleep(Duration::from_millis(10));
        say("com energia, em reset", held(&chip, ready)?);
        // Primeiro em reset, para saber o que é só ruído
        println!("em reset: {}", count(&chip, ready, 2.0, false)?);
        reset.set(true)?;
        println!("a trabalhar: {}", count(&chip, ready, secs.clamp(1, 60) as f32, secs > 5)?);
        say("no fim", held(&chip, ready)?);
        Ok(())
    };
    let r = run();
    // Fica sempre desligado, corra como correr
    reset.set(false)?;
    power.set(false)?;
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn ritmo_com_falhas() {
        let t: Vec<f64> = (0..150).filter(|i| i % 7 != 3).map(|i| 0.5 + i as f64 * 0.01987).collect();
        assert!(super::rhythm(&t).starts_with(", de 19.870 em 19.870"), "{}", super::rhythm(&t));
        assert_eq!(super::rhythm(&[1.0]), "");
    }

    #[test]
    fn tamanhos_do_kernel() {
        // Os ioctl levam o tamanho dentro do número
        assert_eq!(std::mem::size_of::<super::Request>(), 0x250);
        assert_eq!(std::mem::offset_of!(super::Request, flags), 288);
        assert_eq!(std::mem::offset_of!(super::Request, lines), 560);
    }
}
