//! Controlador do ecrã: módulos do kernel, carregados depois de o resto estar
//! de pé. Se falharem, fica a imagem que o arranque do telemóvel deixou.

use std::ffi::CStr;
use std::fs::{self, File};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

const DIR: &str = "/modules";
/// A interface só abre o ecrã depois de isto existir
const READY: &str = "/run/ecra-pronto";
const LIMIT: Duration = Duration::from_secs(4);

fn insert(path: &std::path::Path) -> std::io::Result<()> {
    let f = File::open(path)?;
    let none: &CStr = c"";
    match unsafe { libc::syscall(libc::SYS_finit_module, f.as_raw_fd(), none.as_ptr(), 0) } {
        0 => Ok(()),
        _ => Err(std::io::Error::last_os_error()),
    }
}

pub fn start() {
    // Nome que o ecrã passa a ter em /proc/fb
    if let Some(name) = lunar_device::device().get("screen_driver") {
        load(name);
    }
    let _ = fs::write(READY, "");
}

fn load(name: &str) {
    let began = Instant::now();
    let mut files: Vec<_> = fs::read_dir(DIR).into_iter().flatten().flatten().map(|f| f.path()).collect();
    files.sort();
    for f in files {
        if let Err(e) = insert(&f) {
            return eprintln!("[ecra] {}: {e}", f.display());
        }
    }
    while began.elapsed() < LIMIT {
        if fs::read_to_string("/proc/fb").is_ok_and(|t| t.contains(name)) {
            return println!("[ecra] {name} em {} ms", began.elapsed().as_millis());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    eprintln!("[ecra] {name} não apareceu");
}
