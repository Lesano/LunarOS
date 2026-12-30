//! Som: liga o processador de áudio (ADSP) e toca pelo altifalante.
//!
//! O amplificador ainda trabalha sem a protecção do altifalante. Por isso tudo
//! o que daqui sai passa por `LOUDEST`, muito abaixo do máximo do chip.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const RATE: u32 = 48_000;
/// Tramas de cada bloco: o ADSP só aceita múltiplos de 480
const PERIOD: usize = 960;
/// Níveis do teste, em dB abaixo do máximo digital
const LEVELS: [f32; 5] = [-60.0, -54.0, -48.0, -42.0, -36.0];
const LOUDEST: f32 = -36.0;
const ROUTE: &str = "SEC_MI2S_RX Audio Mixer MultiMedia1";

fn ioctl<T>(f: &File, op: u32, arg: *mut T) -> io::Result<()> {
    let r = unsafe { libc::ioctl(f.as_raw_fd(), op as _, arg) };
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

fn adsp() -> Option<PathBuf> {
    fs::read_dir("/sys/class/remoteproc").ok()?.flatten().map(|e| e.path()).find(|p| {
        fs::read_to_string(p.join("device/modalias")).is_ok_and(|m| m.contains("adsp"))
    })
}

fn open(name: &str) -> io::Result<File> {
    OpenOptions::new().read(true).write(true).open(format!("/dev/snd/{name}"))
}

/// Liga o ADSP, se preciso, e espera que a placa de som apareça.
pub fn start() -> io::Result<()> {
    let p = adsp().ok_or_else(|| io::Error::other("este aparelho não tem ADSP"))?.join("state");
    if fs::read_to_string(&p)?.trim() != "running" {
        // O firmware vem da partição do modem, que o serviço do modem monta
        if !fs::exists("/mnt/modem/image/adsp.mdt")? {
            return Err(io::Error::other("o firmware de áudio ainda não está à vista"));
        }
        fs::write(&p, "start")?;
    }
    let end = Instant::now() + Duration::from_secs(10);
    while Instant::now() < end {
        if fs::exists("/dev/snd/pcmC0D0p")? {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(io::Error::other("a placa de som não apareceu"))
}

/// Liga ou desliga um caminho do som.
fn route(name: &str, on: bool) -> io::Result<()> {
    // struct snd_ctl_elem_value: identificação (64 bytes), aviso, valores
    let mut v = [0u64; 153];
    let b = unsafe { std::slice::from_raw_parts_mut(v.as_mut_ptr().cast::<u8>(), 1224) };
    b[4..8].copy_from_slice(&2u32.to_ne_bytes()); // misturador
    b[16..16 + name.len()].copy_from_slice(name.as_bytes());
    v[9] = on as u64;
    ioctl(&open("controlC0")?, 0xc4c8_5513, v.as_mut_ptr()).map_err(|e| io::Error::other(format!("caminho: {e}")))
}

/// struct snd_pcm_hw_params: máscaras e intervalos do formato pedido.
fn format() -> [u32; 152] {
    let mut p = [0u32; 152];
    let mask = |p: &mut [u32], i: usize, bit: u32| p[1 + i * 8] = 1 << bit;
    // Intercalado, 16 bits, formato normal
    mask(&mut p, 0, 3);
    mask(&mut p, 1, 2);
    mask(&mut p, 2, 0);
    for i in 0..12 {
        let at = 65 + i * 3;
        // canais, frequência, tramas por período, períodos; o resto fica livre
        let (lo, hi, whole) = match i {
            2 => (2, 2, 4),
            3 => (RATE, RATE, 4),
            5 => (PERIOD as u32, PERIOD as u32, 4),
            7 => (4, 4, 4),
            _ => (0, u32::MAX, 0),
        };
        (p[at], p[at + 1], p[at + 2]) = (lo, hi, whole);
    }
    p[128] = u32::MAX;
    p
}

#[repr(C)]
struct Transfer {
    result: isize,
    data: *const i16,
    frames: usize,
}

fn play(sound: &[i16]) -> io::Result<()> {
    let f = open("pcmC0D0p")?;
    let at = |what: &'static str| move |e: io::Error| io::Error::other(format!("{what}: {e}"));
    ioctl(&f, 0xc260_4111, format().as_mut_ptr()).map_err(at("formato"))?;
    ioctl::<u8>(&f, 0x4140, std::ptr::null_mut()).map_err(at("preparar"))?;
    for part in sound.chunks(PERIOD * 2) {
        ioctl(&f, 0x4018_4150, &mut Transfer { result: 0, data: part.as_ptr(), frames: part.len() / 2 }).map_err(at("tocar"))?;
    }
    ioctl::<u8>(&f, 0x4144, std::ptr::null_mut()).map_err(at("acabar"))
}

/// Tom curto, a subir e a descer devagar para não dar estalos.
fn tone(hz: f32, secs: f32, db: f32) -> Vec<i16> {
    let (n, top) = ((RATE as f32 * secs) as usize, 32767.0 * 10f32.powf(db.min(LOUDEST) / 20.0));
    (0..n)
        .flat_map(|i| {
            let t = i as f32 / RATE as f32;
            let edge = (t / 0.08).min((secs - t) / 0.08).clamp(0.0, 1.0);
            let v = ((std::f32::consts::TAU * hz * t).sin() * edge * top) as i16;
            [v, v]
        })
        .collect()
}

/// Formato dos dados que o controlador põe nos registos 0x20 a 0x22.
const NORMAL: [u16; 3] = [0x0747, 0x8110, 0x3c0f];

/// Registo 1 com o bit 2 (MANSCONF): o amplificador só arranca com ele, e
/// apaga-o quando se desliga.
const READY: u16 = 0x15d4;

/// Registos do amplificador, por I2C. `set` recusa tudo o que não seja o
/// formato dos dados ou desligar a saída.
struct Amp(File);

#[repr(C)]
struct Message {
    addr: u16,
    flags: u16,
    len: u16,
    data: *mut u8,
}

#[repr(C)]
struct Batch {
    all: *mut Message,
    count: u32,
}

impl Amp {
    fn open() -> io::Result<Self> {
        Ok(Self(OpenOptions::new().read(true).write(true).open("/dev/i2c-0")?))
    }

    fn run(&self, all: &mut [Message]) -> io::Result<()> {
        ioctl(&self.0, 0x0707, &mut Batch { all: all.as_mut_ptr(), count: all.len() as u32 })
    }

    fn get(&self, reg: u8) -> io::Result<u16> {
        let (mut r, mut v) = ([reg], [0u8; 2]);
        self.run(&mut [
            Message { addr: 0x34, flags: 0, len: 1, data: r.as_mut_ptr() },
            Message { addr: 0x34, flags: 1, len: 2, data: v.as_mut_ptr() },
        ])?;
        Ok(u16::from_be_bytes(v))
    }

    fn set(&self, reg: u8, v: u16) -> io::Result<()> {
        // Do registo 0 só se aceita desligar a saída e o reforço (bits 3 e 4)
        if !(0x20..=0x22).contains(&reg) && !(reg == 0 && v & 0x18 == 0) && !(reg == 1 && v == READY) {
            return Err(io::Error::other("só se mexe no formato dos dados"));
        }
        let [a, b] = v.to_be_bytes();
        self.run(&mut [Message { addr: 0x34, flags: 0, len: 3, data: [reg, a, b].as_mut_ptr() }])
    }
}

/// Experimenta formatos de dados até o amplificador deixar de marcar erro
/// (TDMERR, registo 0x11, bit 10; estado no 0x14).
///
/// Em silêncio absoluto: só se mandam zeros e a saída fica desligada. Num
/// formato desalinhado, até o tom mais baixo sai no volume máximo.
pub fn formats() -> io::Result<()> {
    use std::io::Write;
    start()?;
    route(ROUTE, true)?;
    let player = std::thread::spawn(|| play(&vec![0i16; RATE as usize * 2 * 11]));
    std::thread::sleep(Duration::from_millis(400));
    let amp = Amp::open()?;
    let mut out = File::create("/run/formatos.txt")?;
    let r = (|| {
        let power = amp.get(0)? & !0x18;
        amp.set(0, power)?;
        if amp.get(0)? & 8 != 0 {
            return Err(io::Error::other("a saída não se desligou: parei"));
        }
        // Primeiro o formato normal: sem o sinal de pronto e com ele
        for step in 0..12 {
            if step == 4 {
                amp.set(1, READY)?;
            }
            if step == 8 {
                amp.set(0x20, NORMAL[0] & !1)?;
                amp.set(0x20, NORMAL[0])?;
            }
            std::thread::sleep(Duration::from_millis(80));
            writeln!(out, "passo {step:2}  01 {:04x} 10 {:04x} 11 {:04x} 12 {:04x} 14 {:04x}", amp.get(1)?, amp.get(0x10)?, amp.get(0x11)?, amp.get(0x12)?, amp.get(0x14)?)?;
        }
        for (name, r21, r22) in [("32 fs", 0x8110, 0x3c0f), ("48 fs", 0x8111, 0x3c17), ("64 fs", 0x8112, 0x3c1f), ("64 fs, 16", 0x8112, 0x3c0f)] {
            for i in 0..16u16 {
                // Relógio invertido, sentido do FS, atraso e ajuste
                let r20 = 0x0047 | (i & 1) << 7 | (i >> 1 & 1) << 8 | (i >> 2 & 1) << 9 | (i >> 3) << 10;
                amp.set(0x20, r20 & !1)?;
                amp.set(0x21, r21)?;
                amp.set(0x22, r22)?;
                amp.set(0x20, r20)?;
                amp.set(1, READY)?;
                std::thread::sleep(Duration::from_millis(50));
                amp.get(0x11)?;
                std::thread::sleep(Duration::from_millis(50));
                let (a, b, c, p) = (amp.get(0x11)?, amp.get(0x10)?, amp.get(0x14)?, amp.get(0)?);
                writeln!(out, "{name:9} {r20:04x} erro {} estado {} relogios {b:04x} saida {}", a >> 10 & 1, c & 7, p >> 3 & 1)?;
            }
        }
        Ok(())
    })();
    for (i, v) in NORMAL.into_iter().enumerate() {
        let _ = amp.set(0x20 + i as u8, v);
    }
    let played = player.join().unwrap_or_else(|_| Err(io::Error::other("a reprodução parou")));
    let off = route(ROUTE, false);
    r.and(played).and(off)
}

/// `level` de 1, quase inaudível, a 5.
pub fn beep(level: usize) -> io::Result<()> {
    start()?;
    // Fora do formato certo o som sai no máximo, qualquer que seja o nível
    let amp = Amp::open()?;
    for (i, v) in NORMAL.into_iter().enumerate() {
        if amp.get(0x20 + i as u8)? != v {
            return Err(io::Error::other("o amplificador está noutro formato: não toco"));
        }
    }
    route(ROUTE, true)?;
    // O estado a meio do tom diz se o amplificador chegou mesmo a ligar
    let look = std::thread::spawn(move || {
        for _ in 0..4 {
            std::thread::sleep(Duration::from_millis(200));
            let v: Vec<_> = [0, 1, 0x10, 0x11, 0x12, 0x14].iter().map(|&r| amp.get(r).map_or("?".into(), |v| format!("{r:02x}={v:04x}"))).collect();
            println!("{}", v.join(" "));
        }
    });
    let r = play(&tone(700.0, 1.0, LEVELS[level.clamp(1, 5) - 1]));
    let _ = look.join();
    let off = route(ROUTE, false);
    r.and(off)
}

const SOCKET: &str = "/run/som.sock";
pub const LOG: &str = "/run/som.log";
/// Passos do volume, os mesmos da interface
const STEPS: i32 = 16;

/// Volume em dB: 2 por passo, até ao limite sem proteção do altifalante.
fn volume(step: i32) -> f32 {
    LOUDEST - 2.0 * (STEPS - step.clamp(1, STEPS)) as f32
}

/// Toque curto, com silêncio antes para o amplificador ter tempo de arrancar.
fn tick(step: i32) -> io::Result<()> {
    start()?;
    let mut sound = vec![0i16; RATE as usize / 10 * 2];
    sound.extend(tone(880.0, 0.17, volume(step)));
    sound.resize(sound.len() + RATE as usize / 20 * 2, 0);
    route(ROUTE, true)?;
    let r = play(&sound);
    r.and(route(ROUTE, false))
}

/// Serviço do som: recebe da interface o passo do volume e dá um toque.
pub fn run() {
    let _ = fs::remove_file(SOCKET);
    let sock = match std::os::unix::net::UnixDatagram::bind(SOCKET) {
        Ok(s) => s,
        Err(e) => return eprintln!("[som] {e}"),
    };
    let mut buf = [0; 16];
    let mut last = String::new();
    loop {
        let Ok(mut n) = sock.recv(&mut buf) else { return };
        // Só interessa o último: com o botão premido chegam muitos seguidos
        let _ = sock.set_nonblocking(true);
        while let Ok(m) = sock.recv(&mut buf) {
            n = m;
        }
        let _ = sock.set_nonblocking(false);
        let step = std::str::from_utf8(&buf[..n]).ok().and_then(|t| t.trim().parse().ok()).unwrap_or(0);
        if step <= 0 {
            continue;
        }
        let now = tick(step).map_or_else(|e| e.to_string(), |_| "ok".into());
        if now != last {
            let _ = fs::write(LOG, format!("{now}\n"));
            last = now;
        }
    }
}

pub fn report() -> String {
    let state = adsp().and_then(|p| fs::read_to_string(p.join("state")).ok()).unwrap_or("não há".into());
    let cards = fs::read_to_string("/proc/asound/cards").unwrap_or("sem ALSA\n".into());
    let pcm = fs::read_to_string("/proc/asound/pcm").unwrap_or_default();
    format!("ADSP: {}\n{cards}{pcm}", state.trim())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nunca_alto_demais() {
        let top = |v: Vec<i16>| v.iter().map(|x| x.unsigned_abs()).max().unwrap();
        assert!(top(tone(700.0, 0.5, 0.0)) <= 520);
        let quiet = tone(700.0, 0.5, LEVELS[0]);
        assert!(top(quiet.clone()) < 70 && quiet[0] == 0 && quiet.len() == 48_000);
    }

    #[test]
    fn volume_por_passos() {
        assert_eq!((volume(16), volume(1), volume(99), volume(-5)), (LOUDEST, -66.0, LOUDEST, -66.0));
        assert!((1..16).all(|s| volume(s) < volume(s + 1)));
    }

    #[test]
    fn ampli_so_desliga() {
        let a = Amp(File::open("/dev/null").unwrap());
        for (reg, v) in [(0u8, 0xa208u16), (0, 0xa218), (0, 0xa211), (0x52, 0), (0x02, 0), (0x71, 0), (1, 0x15d5)] {
            assert_eq!(a.set(reg, v).unwrap_err().to_string(), "só se mexe no formato dos dados");
        }
    }

    #[test]
    fn estruturas_do_kernel() {
        assert_eq!(std::mem::size_of_val(&format()), 608);
        assert_eq!(std::mem::size_of::<Transfer>(), 24);
    }
}
