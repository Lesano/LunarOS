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
const LEVELS: [f32; 5] = [-48.0, -42.0, -36.0, -30.0, -24.0];
const LOUDEST: f32 = -24.0;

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
    path()?;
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

/// Caminho até ao altifalante. Só há se o ficheiro do aparelho também disser
/// qual é o amplificador, e for um que se sabe usar.
fn path() -> io::Result<&'static str> {
    let d = lunar_device::device();
    let known = d.get("amp") == Some("tfa9894");
    d.get("sound_route").filter(|_| known).ok_or_else(|| io::Error::other("som por preparar neste aparelho"))
}

/// Liga ou desliga o caminho do som.
fn route(on: bool) -> io::Result<()> {
    let name = path()?;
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
        // Noutro aparelho este endereço pode ser outra peça
        path()?;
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
    route(true)?;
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
    let off = route(false);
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
    route(true)?;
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
    let off = route(false);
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

/// Uma nota: quando entra, frequência, quanto demora a desaparecer, força, e
/// por quanto se multiplica a frequência enquanto soa (1 = não escorrega).
type Note = (f32, f32, f32, f32, f32);

/// Os sons do sistema, todos feitos de notas de percussão suave.
fn notes(name: &str) -> Vec<Note> {
    let list: &[Note] = match name {
        "volume" => &[(0.0, 880.0, 0.09, 1.0, 1.0)],
        "ligar-cabo" => &[(0.0, 523.3, 0.14, 0.7, 1.0), (0.10, 784.0, 0.16, 0.7, 1.0), (0.20, 1046.5, 0.32, 0.8, 1.0)],
        "tirar-cabo" => &[(0.0, 784.0, 0.12, 0.7, 1.0), (0.10, 523.3, 0.22, 0.7, 1.0)],
        // A lua a nascer: quintas que sobem sobre a mesma nota
        "arranque" => &[(0.0, 392.0, 0.34, 0.4, 1.0), (0.17, 587.3, 0.32, 0.35, 1.0), (0.34, 784.0, 0.34, 0.35, 1.0), (0.52, 1174.7, 0.42, 0.3, 1.0), (0.52, 392.0, 0.42, 0.2, 1.0)],
        "tecla" => &[(0.0, 1500.0, 0.010, 0.45, 1.0), (0.0, 700.0, 0.014, 0.35, 1.0)],
        _ => {
            if let Some((g, v)) = name.strip_prefix("mexer:").and_then(|n| n.split_once(':')) {
                return stroke(g, v.parse().unwrap_or(0));
            }
            if let Some(i) = name.strip_prefix("abrir:").and_then(|n| n.parse::<usize>().ok()) {
                return OPEN.get(i).map_or(vec![], |l| l.to_vec());
            }
            // Bloquear é o mesmo som ao contrário: a última nota vem primeiro
            // e o que subia desce
            let Some(l) = name.strip_prefix("fechar:").and_then(|n| n.parse::<usize>().ok()).and_then(|i| OPEN.get(i)) else { return vec![] };
            let end = l.iter().map(|n| n.0).fold(0.0, f32::max);
            return l.iter().map(|&(at, hz, fade, k, slide)| (end - at, hz * slide.max(1.0) * if l.len() == 1 { 0.75 } else { 1.0 }, fade * 0.8, k * 0.85, 1.0 / slide)).collect();
        }
    };
    list.to_vec()
}

/// O dedo a passar no bloqueio: `v` é o sítio, da esquerda para a direita.
/// Leves, porque se ouvem muitos seguidos.
fn stroke(gesture: &str, v: usize) -> Vec<Note> {
    // Escala de cinco notas: quaisquer duas ficam bem juntas
    let step = [1.0, 1.125, 1.25, 1.5, 1.6667][v.min(PLACES - 1)];
    match gesture {
        // Raios: um brilho agudo e o eco dele
        "6" => vec![(0.0, 1046.5 * step, 0.07, 0.36, 1.0), (0.05, 2093.0 * step, 0.06, 0.09, 1.0)],
        // Cores: nota redonda
        "7" => vec![(0.0, 440.0 * step, 0.10, 0.28, 1.0), (0.0, 660.0 * step, 0.07, 0.10, 1.0)],
        // Água: uma gota, com a frequência a subir
        _ => vec![(0.0, 480.0 * step, 0.035, 0.32, 2.3)],
    }
}

/// Sítios diferentes em que o dedo pode estar
const PLACES: usize = 5;

/// Um som por forma de desbloquear, pela ordem de GESTURES na interface.
const OPEN: [&[Note]; 13] = [
    // Subir: três notas a subir
    &[(0.0, 440.0, 0.08, 0.6, 1.0), (0.06, 659.3, 0.10, 0.7, 1.0), (0.12, 880.0, 0.20, 0.8, 1.0)],
    // Para o lado: duas, como uma porta de correr
    &[(0.0, 587.3, 0.07, 0.7, 1.12), (0.09, 880.0, 0.14, 0.8, 1.0)],
    // Pressionar: uma nota cheia que assenta
    &[(0.0, 392.0, 0.18, 0.6, 1.5), (0.0, 784.0, 0.22, 0.4, 1.0)],
    // Círculo: roda de quatro notas que volta ao princípio
    &[(0.0, 523.3, 0.07, 0.6, 1.0), (0.05, 659.3, 0.07, 0.6, 1.0), (0.10, 784.0, 0.07, 0.6, 1.0), (0.15, 1046.5, 0.22, 0.7, 1.0)],
    // Dois toques: toc, toc
    &[(0.0, 700.0, 0.03, 0.9, 1.0), (0.11, 1050.0, 0.05, 0.9, 1.0)],
    // Aproximar: uma nota que cresce para nós
    &[(0.0, 330.0, 0.20, 0.8, 2.0), (0.16, 988.0, 0.14, 0.4, 1.0)],
    // Raios de luz: brilhos agudos
    &[(0.0, 1046.5, 0.12, 0.4, 1.0), (0.05, 1318.5, 0.12, 0.4, 1.0), (0.10, 1568.0, 0.14, 0.4, 1.0), (0.15, 2093.0, 0.28, 0.4, 1.0)],
    // Cores: um acorde que se abre
    &[(0.0, 440.0, 0.26, 0.35, 1.0), (0.03, 554.4, 0.26, 0.35, 1.0), (0.06, 659.3, 0.26, 0.35, 1.0), (0.09, 830.6, 0.30, 0.35, 1.0)],
    // Lua: sino calmo
    &[(0.0, 587.3, 0.38, 0.6, 1.0), (0.14, 880.0, 0.42, 0.4, 1.0)],
    // Água: gotas
    &[(0.0, 520.0, 0.05, 0.7, 2.2), (0.10, 700.0, 0.045, 0.7, 2.2), (0.19, 950.0, 0.06, 0.7, 2.0)],
    // Fecho: dentes a abrir, cada vez mais agudos
    &[
        (0.0, 500.0, 0.012, 0.6, 1.0), (0.035, 580.0, 0.012, 0.6, 1.0), (0.066, 670.0, 0.012, 0.6, 1.0), (0.094, 780.0, 0.012, 0.6, 1.0),
        (0.119, 900.0, 0.012, 0.6, 1.0), (0.142, 1040.0, 0.012, 0.6, 1.0), (0.163, 1200.0, 0.05, 0.8, 1.0),
    ],
    // Gatinho: "mi-au", a nota sobe e depois cai
    &[(0.0, 620.0, 0.07, 0.6, 1.6), (0.09, 1000.0, 0.13, 0.8, 0.6)],
    // Aurora: quintas que sobem devagar, como luz a acender
    &[(0.0, 392.0, 0.28, 0.45, 1.5), (0.10, 588.0, 0.30, 0.4, 1.5), (0.24, 1176.0, 0.34, 0.3, 1.0)],
];

/// O som inteiro, de -1 a 1.
fn wave(name: &str) -> Vec<f32> {
    let at = |i: usize| i as f32 / RATE as f32;
    if name == "ronrom" {
        // Sopro grave a pulsar 25 vezes por segundo; o altifalante não desce
        // aos graves, por isso o corpo do som está nos 220 a 440 Hz
        return (0..RATE as usize * 45 / 100)
            .map(|i| {
                let t = at(i);
                let pulse = (0.5 - 0.5 * (std::f32::consts::TAU * 25.0 * t).cos()).powi(2);
                let body = [(220.0, 0.5), (311.0, 0.3), (441.0, 0.2)].iter().map(|(f, k)| k * (std::f32::consts::TAU * f * t).sin()).sum::<f32>();
                body * pulse * (t / 0.08).min((0.45 - t) / 0.15).clamp(0.0, 1.0) * 0.8
            })
            .collect();
    }
    let list = notes(name);
    let secs = list.iter().map(|n| n.0 + n.2 * 5.0).fold(0.0, f32::max);
    let mut v: Vec<f32> = (0..(secs * RATE as f32) as usize)
        .map(|i| {
            list.iter()
                .map(|&(from, hz, fade, k, slide)| {
                    let t = at(i) - from;
                    if t < 0.0 {
                        return 0.0;
                    }
                    // A frequência escorrega até ao fim; aqui, a fase já somada
                    let x = std::f32::consts::TAU * hz * (t + (slide - 1.0) * (t - fade * (1.0 - (-t / fade).exp())));
                    // Um segundo harmónico que morre depressa dá o toque de madeira
                    let body = x.sin() + 0.25 * (3.0 * x).sin() * (-t / (fade * 0.25)).exp();
                    body * k * 0.8 * (t / 0.003).min(1.0) * (-t / fade).exp()
                })
                .sum::<f32>()
        })
        .collect();
    // Acaba sempre no zero, para não dar estalos
    let n = v.len();
    for (i, x) in v.iter_mut().rev().take(n.min(240)).enumerate() {
        *x *= i as f32 / 240.0;
    }
    v
}

const NAMES: [&str; 6] = ["arranque", "volume", "ligar-cabo", "tirar-cabo", "tecla", "ronrom"];

fn names() -> impl Iterator<Item = String> {
    let two = |k: &'static str| (0..OPEN.len()).map(move |i| format!("{k}:{i}"));
    NAMES.iter().map(|n| n.to_string()).chain(two("abrir")).chain(two("fechar")).chain(["6", "7", "9"].into_iter().flat_map(|g| (0..PLACES).map(move |v| format!("mexer:{g}:{v}"))))
}

/// Os sons já calculados: fazê-los na hora atrasava o que está a tocar.
fn ready(name: &str) -> Option<&'static [f32]> {
    use std::sync::OnceLock;
    static ALL: OnceLock<Vec<(String, OnceLock<Vec<f32>>)>> = OnceLock::new();
    let all = ALL.get_or_init(|| names().map(|n| (n, OnceLock::new())).collect());
    all.iter().find(|(n, _)| n == name).map(|(n, w)| &w.get_or_init(|| wave(n))[..])
}

/// O que está a tocar. Mistura tudo e nunca passa do limite do altifalante.
#[derive(Default)]
struct Mixer {
    voices: Vec<(&'static [f32], usize, f32)>,
}

impl Mixer {
    fn add(&mut self, name: &str, step: i32) {
        let Some(sound) = ready(name) else { return };
        let gain = 10f32.powf(volume(step) / 20.0);
        if self.voices.len() >= 4 {
            self.voices.remove(0);
        }
        self.voices.push((sound, 0, gain));
    }

    fn block(&mut self) -> Vec<i16> {
        let top = 10f32.powf(LOUDEST / 20.0);
        let mut out = Vec::with_capacity(PERIOD * 2);
        for i in 0..PERIOD {
            let sum: f32 = self.voices.iter().map(|(v, at, g)| v.get(at + i).unwrap_or(&0.0) * g).sum();
            let v = (sum.clamp(-top, top) * 32767.0) as i16;
            out.extend([v, v]);
        }
        self.voices.iter_mut().for_each(|v| v.1 += PERIOD);
        self.voices.retain(|v| v.1 < v.0.len());
        out
    }
}

/// Um pedido da interface: "passo nome".
fn request(text: &str) -> Option<(i32, &str)> {
    let (step, name) = text.trim().split_once(' ')?;
    let step = step.parse().ok().filter(|s| (1..=STEPS).contains(s))?;
    names().any(|n| n == name).then_some((step, name))
}

/// Toca o que está no misturador e o que for chegando, até haver um segundo
/// e meio de silêncio. A saída fica aberta entretanto: abri-la demora, e as
/// teclas têm de responder logo.
fn session(sock: &std::os::unix::net::UnixDatagram, mix: &mut Mixer) -> io::Result<()> {
    let f = open("pcmC0D0p")?;
    ioctl(&f, 0xc260_4111, format().as_mut_ptr())?;
    ioctl::<u8>(&f, 0x4140, std::ptr::null_mut())?;
    let write = |b: &[i16]| {
        let send = || ioctl(&f, 0x4018_4150, &mut Transfer { result: 0, data: b.as_ptr(), frames: PERIOD });
        match send() {
            // Atrasou-se: recomeça
            Err(e) if e.raw_os_error() == Some(libc::EPIPE) => {
                ioctl::<u8>(&f, 0x4140, std::ptr::null_mut())?;
                send()
            }
            r => r,
        }
    };
    // Silêncio primeiro, enquanto o amplificador arranca
    let hush = [0i16; PERIOD * 2];
    for _ in 0..3 {
        write(&hush)?;
    }
    let (mut buf, mut idle) = ([0; 64], 0);
    while idle < 75 {
        while let Ok(n) = sock.recv(&mut buf) {
            if let Some((step, name)) = std::str::from_utf8(&buf[..n]).ok().and_then(request) {
                mix.add(name, step);
            }
        }
        idle = if mix.voices.is_empty() { idle + 1 } else { 0 };
        write(&mix.block())?;
    }
    ioctl::<u8>(&f, 0x4144, std::ptr::null_mut())
}

/// Liga o ADSP logo no arranque, para o primeiro som não se perder. O firmware
/// só está à vista depois de o serviço do modem montar a partição.
fn warm() -> bool {
    if path().is_err() {
        return false;
    }
    let end = Instant::now() + Duration::from_secs(12);
    // Ligado enquanto o modem arranca, o ADSP cai e tem de recomeçar
    while !crate::modem::running() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(50));
    }
    loop {
        match start() {
            Ok(()) => return true,
            Err(e) if Instant::now() > end => {
                eprintln!("[som] {e}");
                return false;
            }
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// Volume do som de ligar, ou nada se estiver calado nas definições: silêncio,
/// volume a zero ou o sexto grupo de sons desligado.
fn greeting(prefs: &str) -> Option<i32> {
    let get = |k: &str| prefs.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).and_then(|v| v.trim().parse::<i32>().ok());
    // Guardado antes de haver este som, que começa ligado
    let on = get("som_ligar").is_none() || get("sons").is_none_or(|s| s >> 5 & 1 == 1);
    (on && get("modo").unwrap_or(0) == 0).then(|| get("volume").unwrap_or(STEPS / 2)).filter(|v| (1..=STEPS).contains(v))
}

/// Pedido do som de ligar. Uma vez por arranque, mesmo que o serviço recomece.
fn hello() -> Option<(i32, &'static str)> {
    const DONE: &str = "/run/ligou";
    if fs::exists(DONE).unwrap_or(true) || fs::write(DONE, "").is_err() {
        return None;
    }
    let end = Instant::now() + Duration::from_secs(5);
    while !fs::exists(crate::part::DATA_READY).unwrap_or(false) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(100));
    }
    greeting(&fs::read_to_string("/data/definicoes").unwrap_or_default()).map(|v| (v, "arranque"))
}

/// Serviço do som.
pub fn run() {
    let _ = fs::remove_file(SOCKET);
    let sock = match std::os::unix::net::UnixDatagram::bind(SOCKET) {
        Ok(s) => s,
        Err(e) => return eprintln!("[som] {e}"),
    };
    // Prepara-os à parte, para o serviço responder logo
    std::thread::spawn(|| names().for_each(|n| _ = ready(&n)));
    let mut buf = [0; 64];
    let mut last = String::new();
    let mut first = if warm() { hello() } else { None };
    // O que pediram enquanto ligava já vem tarde
    let _ = sock.set_nonblocking(true);
    while sock.recv(&mut buf).is_ok() {}
    loop {
        let (step, name) = match first.take() {
            Some(f) => f,
            None => {
                let _ = sock.set_nonblocking(false);
                let Ok(n) = sock.recv(&mut buf) else { return };
                let Some(r) = std::str::from_utf8(&buf[..n]).ok().and_then(request) else { continue };
                r
            }
        };
        let asked = Instant::now();
        let _ = sock.set_nonblocking(true);
        let r = start().and_then(|_| {
            // Da primeira vez o ADSP demora a ligar: um som atrasado confunde
            let mut mix = Mixer::default();
            if asked.elapsed() < Duration::from_millis(500) {
                mix.add(name, step);
            }
            route(true)?;
            let r = session(&sock, &mut mix);
            r.and(route(false))
        });
        let now = r.map_or_else(|e| e.to_string(), |_| "ok".into());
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
        assert!(top(tone(700.0, 0.5, 0.0)) <= 2068);
        let quiet = tone(700.0, 0.5, LEVELS[0]);
        assert!(top(quiet.clone()) < 132 && quiet[0] == 0 && quiet.len() == 48_000);
    }

    #[test]
    fn sons_dentro_do_limite() {
        let top = (32767.0 * 10f32.powf(LOUDEST / 20.0)) as i16;
        for name in names() {
            let name = &name[..];
            let v = wave(name);
            assert!(v.len() > 1000 && v.len() < RATE as usize * 3, "{name}: {}", v.len());
            assert!(v[0].abs() < 0.01 && v[v.len() - 1].abs() < 0.01, "{name} dá estalos");
            assert!(v.iter().any(|x| x.abs() > 0.2), "{name} não se ouve");
            assert!(!name.starts_with("mexer") || v.iter().all(|x| x.abs() < 0.4), "{name} é para ser leve");
            // Quatro ao mesmo tempo, no máximo: nem assim passa
            let mut m = Mixer::default();
            (0..6).for_each(|_| m.add(name, 16));
            assert_eq!(m.voices.len(), 4);
            let mut blocks = 0;
            while !m.voices.is_empty() {
                assert!(m.block().iter().all(|x| x.abs() <= top), "{name}");
                blocks += 1;
            }
            assert_eq!(blocks, v.len().div_ceil(PERIOD));
        }
        assert_eq!(request("9 fechar:11"), Some((9, "fechar:11")));
        assert_eq!(request("9 mexer:9:4"), Some((9, "mexer:9:4")));
        assert_eq!(request("7 tecla"), Some((7, "tecla")));
        assert!(["0 tecla", "7 mexer:9:5", "7 mexer:8:0", "7 abrir:13", "7 fechar:",  "17 tecla", "7 outro", "7", "x tecla", ""].iter().all(|t| request(t).is_none()));
    }

    #[test]
    fn som_de_ligar() {
        assert_eq!(greeting(""), Some(8));
        // Definições de antes deste som: ligado
        assert_eq!(greeting("modo=0\nvolume=16\nsons=27\nsom_mexer=1\n"), Some(16));
        assert_eq!(greeting("modo=0\nvolume=16\nsons=27\nsom_ligar=1\n"), None);
        assert_eq!(greeting("modo=0\nvolume=5\nsons=59\nsom_ligar=1\n"), Some(5));
        assert_eq!((greeting("modo=1\nvolume=5\n"), greeting("modo=0\nvolume=0\n")), (None, None));
    }

    #[test]
    fn volume_por_passos() {
        assert_eq!((volume(16), volume(1), volume(99), volume(-5)), (LOUDEST, -54.0, LOUDEST, -54.0));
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
