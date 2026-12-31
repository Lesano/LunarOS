//! Terminal pelo cabo USB: o aparelho aparece no computador como porta série.
//! Serve para diagnóstico quando o ecrã ou o toque ainda não funcionam.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const ROOT: &str = "/sys/kernel/config/usb_gadget/lunar";

/// Existe enquanto o ecrã está desbloqueado; é a interface que o põe
const OPEN: &str = "/run/aberto";

/// Pode-se entrar pelo cabo? Sem código, sempre. Com código, só desbloqueado.
/// `ready` é o estado dos dados, `None` enquanto não se sabe.
fn allowed(ready: Option<&str>, prefs: Option<&str>, open: bool) -> bool {
    match ready {
        None => false,
        Some("ok") => open || !prefs.is_some_and(|t| t.lines().any(|l| l.starts_with("pin="))),
        // Sem dados não há código guardado
        Some(_) => true,
    }
}

fn may_enter() -> bool {
    let ready = fs::read_to_string(crate::part::DATA_READY).ok();
    let prefs = fs::read_to_string("/data/definicoes").ok();
    allowed(ready.as_deref().map(str::trim), prefs.as_deref(), Path::new(OPEN).exists())
}

/// Um computador está mesmo a usar a ligação?
fn in_use() -> bool {
    fs::read_dir("/sys/class/udc").into_iter().flatten().flatten()
        .any(|u| fs::read_to_string(u.path().join("state")).is_ok_and(|s| s.trim() == "configured"))
}

/// Tira o aparelho do cabo quando fica bloqueado: só carrega. Uma ligação já
/// aberta continua, até alguém a desligar.
fn guard() {
    let link = Path::new(ROOT).join("UDC");
    loop {
        let on = fs::read_to_string(&link).is_ok_and(|t| !t.trim().is_empty());
        if on && !in_use() && !may_enter() {
            if let Err(e) = fs::write(&link, "\n") {
                eprintln!("[usb] fechar: {e}");
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Cria o dispositivo USB. `Ok(false)`: ainda não há controlador.
fn setup() -> io::Result<bool> {
    let Some(udc) = fs::read_dir("/sys/class/udc")?.flatten().next() else { return Ok(false) };
    let root = Path::new(ROOT);
    if !root.exists() {
        fs::create_dir(root)?;
        let set = |f: &str, v: &str| fs::write(root.join(f), v);
        // Linux Foundation, dispositivo composto
        set("idVendor", "0x1d6b")?;
        set("idProduct", "0x0104")?;
        fs::create_dir(root.join("strings/0x409"))?;
        set("strings/0x409/manufacturer", "LunarOS")?;
        set("strings/0x409/product", "LunarOS terminal")?;
        set("strings/0x409/serialnumber", "lunar")?;
        fs::create_dir(root.join("configs/c.1"))?;
        fs::create_dir(root.join("functions/acm.0"))?;
        std::os::unix::fs::symlink(root.join("functions/acm.0"), root.join("configs/c.1/acm.0"))?;
    }
    if fs::read_to_string(root.join("UDC"))?.trim().is_empty() {
        fs::write(root.join("UDC"), udc.file_name().to_string_lossy().as_bytes())?;
    }
    Ok(true)
}

fn session() -> io::Result<()> {
    let tty = OpenOptions::new().read(true).write(true).open("/dev/ttyGS0")?;
    let mut cmd = Command::new("/proc/self/exe");
    cmd.arg("shell").stdin(tty.try_clone()?).stdout(tty.try_clone()?).stderr(tty.try_clone()?);
    // O shell sai quando o cabo é desligado
    cmd.status()?;
    unsafe { libc::tcflush(tty.as_raw_fd(), libc::TCIOFLUSH) };
    Ok(())
}

pub fn run() {
    let mut last = String::new();
    std::thread::spawn(guard);
    loop {
        if !may_enter() {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        match setup().and_then(|ready| if ready { session() } else { Ok(()) }) {
            Err(e) if e.to_string() != last => {
                last = e.to_string();
                eprintln!("[usb] {last}");
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn cabo_com_codigo() {
        let (with, without) = (Some("claro=0\npin=abc\n"), Some("claro=0\n"));
        assert!(!allowed(None, None, true));
        assert!(!allowed(Some("ok"), with, false));
        assert!(allowed(Some("ok"), with, true));
        assert!(allowed(Some("ok"), without, false));
        assert!(allowed(Some("ok"), None, false));
        assert!(allowed(Some("sem dados: x"), None, false));
    }
}
