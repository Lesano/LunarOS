//! Bateria, brilho e escolha dos núcleos, por /sys.

use lunar_device::device;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Junta o medidor e o cabo. O medidor só vê o sentido da corrente: ligado a
/// um PC ela inverte-se nos picos de consumo, e leva muitos segundos a dar pela
/// falta do cabo. Por isso, num PC, manda o USB.
#[derive(Default)]
pub struct Meter {
    level: Option<(u8, bool)>,
    read: Option<Instant>,
    cable: bool,
    /// Quando o cabo saiu: durante um tempo não se acredita no medidor
    unplugged: Option<Instant>,
    /// Última vez que um carregador de parede deu corrente
    seen: Option<Instant>,
}

impl Meter {
    /// Pode ser chamado muitas vezes: o medidor só é lido de 2 em 2 segundos.
    pub fn read(&mut self) -> Option<(u8, bool)> {
        if self.read.is_none_or(|t| t.elapsed() >= Duration::from_secs(2)) {
            self.level = battery();
            self.read = Some(Instant::now());
        }
        let (level, current) = self.level?;
        if let Some(on) = plugged() {
            return Some((level, on));
        }
        let cable = fs::read_dir("/sys/class/udc").into_iter().flatten().flatten().any(|e| {
            fs::read_to_string(e.path().join("state")).is_ok_and(|s| s.trim() == "configured")
        });
        if self.cable && !cable {
            (self.unplugged, self.seen) = (Some(Instant::now()), None);
        }
        self.cable = cable;
        self.unplugged = self.unplugged.filter(|t| !cable && t.elapsed() < Duration::from_secs(25));
        if current && !cable && self.unplugged.is_none() {
            self.seen = Some(Instant::now());
        }
        // Num carregador de parede só há a corrente: ignora quebras curtas
        let wall = self.seen.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
        Some((level, cable || wall))
    }
}

/// Largura e altura do recorte da câmara, ao centro em cima; zero se não houver.
pub fn cutout() -> (f32, f32) {
    device().numbers("cutout").map_or((0.0, 0.0), |[w, h]| (w, h))
}

/// Há tensão na entrada USB? É o próprio chip de energia (PM660) que o diz: bit
/// 4 do registo 0x1310. Só leitura; no debugfs cada registo ocupa 9 letras.
pub fn plugged() -> Option<bool> {
    use std::os::unix::fs::FileExt;
    if device().get("pmic") != Some("pm660") {
        return None;
    }
    let f = fs::File::open("/sys/kernel/debug/regmap/0-00/registers").ok()?;
    let mut line = [0; 9];
    f.read_exact_at(&mut line, 0x1310 * 9).ok()?;
    let v = std::str::from_utf8(&line).ok()?.strip_prefix("1310: ")?;
    Some(u8::from_str_radix(v.trim(), 16).ok()? & 0x10 != 0)
}

/// Carga em percentagem e se está a carregar, se houver medidor.
fn battery() -> Option<(u8, bool)> {
    let found = fs::read_dir("/sys/class/power_supply").into_iter().flatten().flatten().find_map(|e| {
        let read = |f: &str| fs::read_to_string(e.path().join(f)).ok();
        if read("type")?.trim() != "Battery" {
            return None;
        }
        let charging = read("status").is_some_and(|s| s.trim() == "Charging");
        Some((read("capacity")?.trim().parse().ok()?, charging))
    });
    // O QEMU não tem bateria: valor do design, ou "lunar.bateria=78+" no arranque
    found.or_else(|| {
        let hw = fs::read_to_string("/proc/device-tree/compatible").unwrap_or_default();
        if !hw.contains("dummy-virt") {
            return None;
        }
        let line = fs::read_to_string("/proc/cmdline").unwrap_or_default();
        let t = line.split_whitespace().find_map(|w| w.strip_prefix("lunar.bateria=")).unwrap_or("78");
        Some((t.trim_end_matches('+').parse().ok()?, t.ends_with('+')))
    })
}

/// Carga em percentagem.
pub fn level() -> Option<u8> {
    battery().map(|b| b.0)
}

pub struct Backlight(Option<(PathBuf, u32)>);

impl Backlight {
    pub fn find() -> Self {
        Self(fs::read_dir("/sys/class/backlight").into_iter().flatten().flatten().find_map(|e| {
            let max = fs::read_to_string(e.path().join("max_brightness")).ok()?.trim().parse().ok()?;
            Some((e.path().join("brightness"), max))
        }))
    }

    /// 0 a 1. O olho percebe melhor uma escala quadrática; o mínimo nunca
    /// apaga o ecrã. `None` apaga a luz.
    pub fn set(&self, level: Option<f32>) {
        let Some((path, max)) = &self.0 else { return };
        let v = level.map_or(0, |l| ((0.02 + 0.98 * l * l) * *max as f32) as u32);
        if let Err(e) = fs::write(path, v.to_string()) {
            eprintln!("[ui] brilho: {e}");
        }
    }
}

/// Dia e hora locais, para os registos.
fn stamp() -> String {
    let tm = unsafe {
        let (now, mut tm) = (libc::time(std::ptr::null_mut()), std::mem::zeroed::<libc::tm>());
        libc::localtime_r(&now, &mut tm);
        tm
    };
    format!("{:02}/{:02} {:02}:{:02}", tm.tm_mday, tm.tm_mon + 1, tm.tm_hour, tm.tm_min)
}

/// Suspende o telemóvel, com um alarme para daqui a `limit` segundos. Volta
/// quando ele acorda e diz quanto tempo dormiu.
pub fn suspend(limit: u64) -> Duration {
    let now = || {
        let mut t: libc::timespec = unsafe { std::mem::zeroed() };
        unsafe { libc::clock_gettime(libc::CLOCK_BOOTTIME, &mut t) };
        Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
    };
    let alarm = "/sys/class/rtc/rtc0/wakealarm";
    // Sem alarme não se dorme: é ele que garante que o telemóvel acorda
    if let Err(e) = fs::write(alarm, "0").and_then(|_| fs::write(alarm, format!("+{limit}"))) {
        eprintln!("[ui] alarme: {e}");
        return Duration::ZERO;
    }
    let (level, start) = (battery().map_or(0, |b| b.0), now());
    let r = fs::write("/sys/power/state", "freeze");
    let slept = now() - start;
    // Mal acorda, o medidor ainda mostra a corrente de quando dormia
    let ma = gauge("current_now").map_or(0, |a| (a / 1000.0) as i32);
    let _ = fs::write(alarm, "0");
    // Em /data, para sobreviver a uma noite que acabe sem bateria
    let log = if crate::settings::storage() { "/data/sono.log" } else { "/run/sono.log" };
    if fs::metadata(log).is_ok_and(|m| m.len() > 32 * 1024) {
        let _ = fs::rename(log, format!("{log}.1"));
    }
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(log) {
        use std::io::Write;
        let after = battery().map_or(0, |b| b.0);
        let _ = writeln!(f, "{} dormiu {} s, bateria {level}% -> {after}%, {ma} mA {}", stamp(), slept.as_secs(), r.err().map_or(String::new(), |e| e.to_string()));
    }
    slept
}

/// Quantos núcleos há, mesmo os que este fio não usa.
pub fn cores() -> usize {
    // O sysconf da musl só conta os que este fio pode usar
    (0..64).take_while(|i| fs::exists(format!("/sys/devices/system/cpu/cpu{i}")).unwrap_or(false)).count().max(1)
}

/// Deixa o fio atual correr em qualquer núcleo.
pub fn use_all_cores() {
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        (0..cores()).for_each(|i| libc::CPU_SET(i, &mut set));
        libc::sched_setaffinity(0, std::mem::size_of_val(&set), &set);
    }
}

/// Mantém a interface nos núcleos rápidos.
pub fn use_fast_cores() {
    let cap: Vec<u32> = (0..64)
        .map_while(|i| fs::read_to_string(format!("/sys/devices/system/cpu/cpu{i}/cpu_capacity")).ok())
        .map(|c| c.trim().parse().unwrap_or(0))
        .collect();
    let Some(&best) = cap.iter().max() else { return };
    unsafe {
        let mut set: libc::cpu_set_t = std::mem::zeroed();
        for (i, _) in cap.iter().enumerate().filter(|c| *c.1 == best) {
            libc::CPU_SET(i, &mut set);
        }
        libc::sched_setaffinity(0, std::mem::size_of_val(&set), &set);
    }
}

pub fn gauge(name: &str) -> Option<f32> {
    fs::read_to_string(format!("{}/{name}", device().power("battery")?)).ok()?.trim().parse().ok()
}

/// Bateria mesmo no fim, pela tensão: a percentagem sozinha pode enganar-se.
pub fn empty() -> bool {
    gauge("voltage_now").is_some_and(|v| v > 1e6 && v < 3.4e6)
}

/// O que a bateria está a fazer e, a carregar, quanto falta. Estar ligada ao
/// cabo não chega: com o ecrã aceso pode gastar mais do que recebe.
pub fn state(battery: Option<(u8, bool)>) -> (&'static str, Option<String>) {
    let Some((level, cable)) = battery else { return ("Sem leitura", None) };
    let amps = gauge("current_now").unwrap_or(0.0) / 1e6;
    match (cable, amps) {
        (false, _) => ("A usar bateria", None),
        (true, _) if level >= 100 => ("Carregada", None),
        (true, a) if a > 0.03 => ("A carregar", device().numbers("battery_mah").map(|[c]: [f32; 1]| left(level, a, c / 1000.0))),
        _ => ("Ligada, mas não sobe", None),
    }
}

/// O que se sabe da bateria e do carregador, para a página da carga.
pub fn details(cable: bool) -> Vec<(&'static str, String)> {
    let num = |v: f32, places: usize| format!("{v:.places$}").replace('.', ",");
    let mut out = Vec::new();
    if let Some(a) = gauge("current_now").map(|a| a / 1e6) {
        let way = if a > 0.0 { "a entrar" } else { "a sair" };
        out.push(("Corrente", format!("{} A {way}", num(a.abs(), 2))));
    }
    if let Some(v) = gauge("voltage_now") {
        out.push(("Tensão", format!("{} V", num(v / 1e6, 2))));
    }
    if let Some(t) = gauge("temp") {
        out.push(("Temperatura", format!("{} °C", num(t / 10.0, 0))));
    }
    let plug = |n: &str| fs::read_to_string(format!("{}/{n}", device().power("charger")?)).ok()?.trim().parse::<f32>().ok();
    let max = plug("current_max").map(|a| a / 1e6).filter(|&a| a > 0.0);
    out.push(("Carregador", match (cable, max) {
        (false, _) => "Desligado".into(),
        (_, Some(a)) if a <= 0.5 => format!("Porta USB, até {} A", num(a, 1)),
        (_, Some(a)) => format!("De parede, até {} A", num(a, 1)),
        _ => "Ligado".into(),
    }));
    out
}

/// Tempo até encher uma bateria de `hours` amperes-hora. O fim é mais lento, daí a folga.
fn left(level: u8, amps: f32, hours: f32) -> String {
    let minutes = (100 - level.min(100)) as f32 / 100.0 * hours / amps * 60.0 * 1.15;
    match minutes as u32 {
        m @ 0..=59 => format!("faltam {} min", m.max(1)),
        m => format!("faltam {} h {:02}", m / 60, m % 60 / 10 * 10),
    }
}

/// Liga ou apaga a luz da câmara; devolve se conseguiu.
pub fn torch(on: bool) -> bool {
    let mut any = false;
    for led in fs::read_dir("/sys/class/leds").into_iter().flatten().flatten() {
        if !led.file_name().to_string_lossy().contains("flash") {
            continue;
        }
        let max = fs::read_to_string(led.path().join("max_brightness")).unwrap_or_default();
        any |= fs::write(led.path().join("brightness"), if on { max.trim() } else { "0" }).is_ok();
    }
    any
}

/// Motor de vibração, por evdev.
#[derive(Default)]
pub struct Buzz {
    file: Option<fs::File>,
    effect: i16,
    length: u16,
}

/// struct ff_effect do kernel, só com o que o "rumble" usa.
#[repr(C, align(8))]
struct Effect {
    kind: u16,
    id: i16,
    direction: u16,
    trigger: [u16; 2],
    length: u16,
    delay: u16,
    pad: u16,
    strong: u16,
    weak: u16,
    rest: [u16; 14],
}

impl Buzz {
    fn open() -> Option<fs::File> {
        let dir = fs::read_dir("/sys/class/input").ok()?.flatten().find(|e| {
            e.file_name().to_string_lossy().starts_with("event")
                && fs::read_to_string(e.path().join("device/capabilities/ff")).is_ok_and(|t| t.trim().chars().any(|c| c != '0' && c != ' '))
        })?;
        fs::OpenOptions::new().read(true).write(true).open(PathBuf::from("/dev/input").join(dir.file_name())).ok()
    }

    /// Vibra `ms` milésimos de segundo. Sem motor não faz nada.
    pub fn play(&mut self, ms: u16) {
        use std::io::Write;
        use std::os::fd::AsRawFd;
        if self.file.is_none() {
            (self.file, self.effect, self.length) = (Self::open(), -1, 0);
        }
        let Some(f) = &mut self.file else { return };
        if self.length != ms {
            let mut e = Effect {
                kind: 0x50, // FF_RUMBLE
                id: self.effect,
                direction: 0,
                trigger: [0; 2],
                length: ms,
                delay: 0,
                pad: 0,
                strong: 0x9000,
                weak: 0x9000,
                rest: [0; 14],
            };
            // EVIOCSFF
            if unsafe { libc::ioctl(f.as_raw_fd(), 0x4030_4580u32 as _, &mut e) } < 0 {
                return;
            }
            (self.effect, self.length) = (e.id, ms);
        }
        let ev = libc::input_event { time: unsafe { std::mem::zeroed() }, type_: 0x15, code: self.effect as u16, value: 1 };
        let bytes = unsafe { std::slice::from_raw_parts((&ev as *const libc::input_event).cast::<u8>(), std::mem::size_of_val(&ev)) };
        let _ = f.write_all(bytes);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tempo_que_falta_e_vibracao() {
        assert_eq!(super::left(10, 1.0, 3.35), "faltam 3 h 20");
        assert_eq!(super::left(95, 0.5, 3.35), "faltam 23 min");
        assert_eq!((std::mem::size_of::<super::Effect>(), std::mem::offset_of!(super::Effect, strong)), (48, 16));
    }
}
