//! Vigia a carga da bateria: pára-a fora da temperatura segura e guarda um
//! registo em /run/carga. O chip também tem limites próprios; este é mais cedo.

use std::fmt::Write as _;
use std::fs::{self, OpenOptions};
use std::io::{self, Write as _};
use std::time::Duration;
use lunar_device::device;

/// Tensão a que se pára, em microvolts, se o aparelho não disser outra. Acima
/// de `HIGHEST` não se vai, diga o que disser.
const CAUTIOUS: i64 = 4_200_000;
const HIGHEST: i64 = 4_450_000;
const LOG: &str = "/run/carga";

fn number(dir: &str, name: &str) -> Option<i64> {
    fs::read_to_string(format!("{dir}/{name}")).ok()?.trim().parse().ok()
}

/// Pode carregar? `temp` em décimos de grau, `volts` em microvolts. A Xiaomi
/// carrega entre 0 e 58 graus; aqui fica-se entre 5 e 45, com folga para não
/// andar sempre a ligar e desligar. Sem leitura, não carrega.
fn allowed(now: bool, temp: Option<i64>, volts: Option<i64>, most: i64) -> bool {
    let (Some(t), Some(v)) = (temp, volts) else { return false };
    if v > most {
        return false;
    }
    if now { (50..450).contains(&t) } else { (70..420).contains(&t) }
}

fn set(charger: &str, on: bool) -> io::Result<()> {
    fs::write(format!("{charger}/charge_behaviour"), if on { "auto" } else { "inhibit-charge" })
}

pub fn status() -> String {
    let show = |v: Option<i64>, by: f64| v.map_or("?".into(), |v| format!("{:.2}", v as f64 / by));
    let text = |d: &str, n: &str| fs::read_to_string(format!("{d}/{n}")).map_or("?".into(), |t| t.trim().to_string());
    let mut s = String::new();
    let (Some(battery), Some(charger)) = (device().power("battery"), device().power("charger")) else { return "este aparelho não diz como se carrega".into() };
    let (battery, charger) = (&battery[..], &charger[..]);
    let _ = write!(
        s,
        "{}% {} V {} A {} C | cabo {} {} V {} A max {} | {} {}",
        text(battery, "capacity"),
        show(number(battery, "voltage_now"), 1e6),
        show(number(battery, "current_now"), 1e6),
        show(number(battery, "temp"), 10.0),
        text(charger, "online"),
        show(number(charger, "voltage_now"), 1e6),
        show(number(charger, "current_now"), 1e6),
        show(number(charger, "current_max"), 1e6),
        text(charger, "status"),
        text(charger, "charge_behaviour"),
    );
    s
}

pub fn watch() {
    let (Some(battery), Some(charger)) = (device().power("battery"), device().power("charger")) else { return };
    let most = device().numbers("battery_max_uv").map_or(CAUTIOUS, |[v]: [i64; 1]| v.min(HIGHEST));
    // O controlador aparece pouco depois do arranque
    for _ in 0..100 {
        if fs::exists(&charger).unwrap_or(false) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !fs::exists(&charger).unwrap_or(false) {
        return;
    }
    let mut on = true;
    for n in 0u64.. {
        let ok = allowed(on, number(&battery, "temp"), number(&battery, "voltage_now"), most);
        // Repete a ordem de parar, para o caso de se perder
        if ok != on || !ok {
            match set(&charger, ok) {
                Ok(()) => on = ok,
                Err(e) => eprintln!("[carga] {e}"),
            }
        }
        if n % 6 == 0 {
            if fs::metadata(LOG).is_ok_and(|m| m.len() > 512 * 1024) {
                let _ = fs::remove_file(LOG);
            }
            if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(LOG) {
                let up = fs::read_to_string("/proc/uptime").unwrap_or_default();
                let _ = writeln!(f, "{} s: {}", up.split('.').next().unwrap_or("?"), status());
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;
    const MOST: i64 = 4_430_000;

    #[test]
    fn para_fora_da_temperatura() {
        let v = Some(4_000_000);
        assert!(allowed(true, Some(300), v, MOST));
        assert!(!allowed(true, Some(450), v, MOST) && !allowed(true, Some(49), v, MOST));
        // Depois de parar, só volta quando já arrefeceu ou aqueceu bem
        assert!(!allowed(false, Some(430), v, MOST) && !allowed(false, Some(60), v, MOST) && allowed(false, Some(410), v, MOST));
        assert!(!allowed(true, None, v, MOST) && !allowed(true, Some(300), None, MOST) && !allowed(true, Some(300), Some(4_440_000), MOST));
    }
}
