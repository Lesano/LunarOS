//! Terminal pelo cabo USB: o aparelho aparece no computador como porta série.
//! Serve para diagnóstico quando o ecrã ou o toque ainda não funcionam.

use std::fs::{self, OpenOptions};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const ROOT: &str = "/sys/kernel/config/usb_gadget/lunar";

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
    loop {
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
