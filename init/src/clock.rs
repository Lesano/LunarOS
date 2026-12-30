//! Hora certa logo ao arrancar.
//!
//! O relógio do chip de energia conta mesmo com o telemóvel desligado, mas não
//! se pode acertar. Guarda-se em /data quanto lhe falta para a hora verdadeira.

use std::{fs, io};

const OFFSET: &str = "/data/relogio";
const CHIP: &str = "/sys/class/rtc/rtc0/since_epoch";

fn number(path: &str) -> Option<i64> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn apply(sec: i64) -> io::Result<()> {
    let t = libc::timespec { tv_sec: sec as _, tv_nsec: 0 };
    if unsafe { libc::clock_settime(libc::CLOCK_REALTIME, &t) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Acerta a hora e lembra-se dela para o próximo arranque.
pub fn set(sec: i64) -> io::Result<()> {
    apply(sec)?;
    let ready = fs::read_to_string(crate::part::DATA_READY).is_ok_and(|t| t.trim() == "ok");
    if let Some(chip) = number(CHIP).filter(|_| ready) {
        // Ao lado e só depois com o nome certo: um corte não estraga o ficheiro
        let tmp = format!("{OFFSET}.novo");
        fs::write(&tmp, format!("{}\n", sec - chip)).and_then(|_| fs::rename(&tmp, OFFSET))?;
    }
    Ok(())
}

/// No arranque, com os dados já montados.
pub fn restore() {
    if let (Some(chip), Some(offset)) = (number(CHIP), number(OFFSET)) {
        if let Err(e) = apply(chip + offset) {
            eprintln!("[init] relógio: {e}");
        }
    }
}
