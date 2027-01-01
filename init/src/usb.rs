//! Terminal pelo cabo USB: o aparelho aparece no computador como porta série.
//! Serve para diagnóstico quando o ecrã ou o toque ainda não funcionam.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::process::Command;
use std::time::Duration;

const ROOT: &str = "/sys/kernel/config/usb_gadget/lunar";

/// Escreve no registo do kernel, que fica guardado: com o cabo avariado é a
/// única forma de saber o que se passou.
pub fn note(t: &str) {
    let _ = fs::write("/dev/kmsg", format!("<6>usb-lunar: {t}\n"));
}

/// Este processo já pôs a parte dos ficheiros?
static FILES: AtomicBool = AtomicBool::new(false);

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
    if lunar_vault::code().is_some() && !Path::new(OPEN).exists() {
        return false;
    }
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
            match fs::write(&link, "\n") {
                Ok(()) => note("desligado, por estar bloqueado"),
                Err(e) => note(&format!("desligar: {e}")),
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
        // Linux Foundation, dispositivo composto. A versão sobe quando muda o que
        // se mostra: o Windows lembra-se do que viu antes
        set("bcdDevice", "0x0200")?;
        set("idVendor", "0x1d6b")?;
        set("idProduct", "0x0104")?;
        fs::create_dir(root.join("strings/0x409"))?;
        set("strings/0x409/manufacturer", "LunarOS")?;
        set("strings/0x409/product", "LunarOS")?;
        set("strings/0x409/serialnumber", "lunar")?;
        fs::create_dir(root.join("configs/c.1"))?;
        fs::create_dir(root.join("functions/acm.0"))?;
        std::os::unix::fs::symlink(root.join("functions/acm.0"), root.join("configs/c.1/acm.0"))?;
    }
    if !FILES.swap(true, Ordering::Relaxed) {
        // O que um serviço anterior deixou já não tem quem o sirva
        crate::mtp::clear(root);
        // Sem os ficheiros, o terminal continua a servir
        if let Err(e) = crate::mtp::prepare(root, may_enter) {
            note(&format!("ficheiros: {e}"));
            crate::mtp::clear(root);
        }
    }
    if fs::read_to_string(root.join("UDC"))?.trim().is_empty() {
        fs::write(root.join("UDC"), udc.file_name().to_string_lossy().as_bytes())?;
        note("ligado");
    }
    Ok(true)
}

fn session() -> io::Result<()> {
    // Sem O_NOCTTY este processo ficava dono do terminal, e desligar o cabo
    // matava-o: com ele ia-se o canal dos ficheiros, e o cabo não voltava
    let tty = OpenOptions::new().read(true).write(true).custom_flags(libc::O_NOCTTY).open("/dev/ttyGS0")?;
    let mut cmd = Command::new("/proc/self/exe");
    cmd.arg("shell").stdin(tty.try_clone()?).stdout(tty.try_clone()?).stderr(tty.try_clone()?);
    // O dono do terminal é o shell, que sai quando o cabo é desligado
    unsafe {
        cmd.pre_exec(|| {
            libc::setsid();
            libc::ioctl(0, libc::TIOCSCTTY as _, 0);
            Ok(())
        });
    }
    let status = cmd.status()?;
    note(&format!("terminal fechou: {status}"));
    unsafe { libc::tcflush(tty.as_raw_fd(), libc::TCIOFLUSH) };
    Ok(())
}

pub fn run() {
    let mut last = String::new();
    note("serviço a começar");
    std::thread::spawn(guard);
    // O que o computador vê
    std::thread::spawn(|| {
        let mut was = String::new();
        loop {
            let now = fs::read_dir("/sys/class/udc").into_iter().flatten().flatten().next()
                .and_then(|u| fs::read_to_string(u.path().join("state")).ok()).unwrap_or_default();
            if now != was {
                note(&format!("cabo: {}", now.trim()));
                was = now;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
    loop {
        if !may_enter() {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }
        match setup().and_then(|ready| if ready { session() } else { Ok(()) }) {
            Err(e) if e.to_string() != last => {
                last = e.to_string();
                note(&last);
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
