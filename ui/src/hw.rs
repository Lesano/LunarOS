//! Bateria, brilho e escolha dos núcleos, por /sys.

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

/// Há tensão na entrada USB? É o próprio chip de energia (PM660) que o diz: bit
/// 4 do registo 0x1310. Só leitura; no debugfs cada registo ocupa 9 letras.
fn plugged() -> Option<bool> {
    use std::os::unix::fs::FileExt;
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
