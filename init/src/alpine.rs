//! Base do Alpine Linux em /data/alpine: é dentro dela que corre o Terminal,
//! para "apk add" instalar programas como em qualquer computador.

use crate::part::DATA_READY;
use std::ffi::CString;
use std::fs::{self, Permissions};
use std::io;
use std::os::unix::fs::{symlink, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

const ROOT: &str = "/data/alpine";
const PACKED: &str = "/alpine.tar.gz";
/// "ok", ou o que correu mal
const READY: &str = "/run/alpine";

fn bind(from: &str, to: &str, inner: libc::c_ulong) -> io::Result<()> {
    let (a, b) = (CString::new(from)?, CString::new(to)?);
    let flags = libc::MS_BIND | inner;
    let r = unsafe { libc::mount(a.as_ptr(), b.as_ptr(), std::ptr::null(), flags, std::ptr::null()) };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Abre a base em `dir`; devolve se correu tudo bem. Corre no PID 1, que recolhe
/// os filhos todos noutro fio: a resposta vem por um ficheiro, não pelo `wait`.
fn unpack(dir: &str) -> io::Result<bool> {
    const DONE: &str = "/run/alpine.tar";
    let _ = fs::remove_file(DONE);
    Command::new("/bin/sh")
        .args(["-c", &format!("/bin/tar -xzf {PACKED} -C {dir}; echo $? >{DONE}.novo; mv {DONE}.novo {DONE}")])
        .spawn()?;
    loop {
        if let Ok(t) = fs::read_to_string(DONE) {
            return Ok(t.trim() == "0");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn prepare() -> io::Result<()> {
    if fs::read_to_string(DATA_READY)?.trim() != "ok" {
        return Err(io::Error::other("sem espaço de dados"));
    }
    if !fs::exists(format!("{ROOT}/etc/alpine-release"))? {
        // À parte e só depois com o nome certo: um corte a meio não deixa meia base
        let tmp = format!("{ROOT}.novo");
        let _ = fs::remove_dir_all(&tmp);
        fs::create_dir_all(&tmp)?;
        if !unpack(&tmp)? {
            return Err(io::Error::other("não consegui abrir a base"));
        }
        unsafe { libc::sync() };
        fs::rename(&tmp, ROOT)?;
    }
    // Já não faz falta na memória
    let _ = fs::remove_file(PACKED);

    let at = |p: &str| format!("{ROOT}{p}");
    fs::create_dir_all(at("/data"))?;
    let dns = at("/etc/resolv.conf");
    if fs::read_link(&dns).is_err() {
        let _ = fs::remove_file(&dns);
        symlink("/run/resolv.conf", &dns)?;
    }
    // Os do Alpine falam com um init que não é o nosso
    for (name, cmd) in [("reboot", "reboot"), ("poweroff", "poweroff"), ("halt", "poweroff")] {
        let p = at(&format!("/usr/local/bin/{name}"));
        fs::write(&p, format!("#!/bin/sh\nexec lunar {cmd}\n"))?;
        fs::set_permissions(&p, Permissions::from_mode(0o755))?;
    }
    // Primeiro e sem o que tem montado dentro, para não se conter a si próprio
    bind("/data", &at("/data"), 0)?;
    for d in ["/dev", "/proc", "/sys", "/run", "/tmp"] {
        bind(d, &at(d), libc::MS_REC)?;
    }
    let lunar = at("/usr/local/bin/lunar");
    if !fs::exists(&lunar)? {
        fs::write(&lunar, "")?;
    }
    bind("/init", &lunar, 0)
}

pub fn setup() {
    let r = prepare().map_or_else(|e| e.to_string(), |_| "ok".into());
    let _ = fs::write(READY, r);
}

/// Processo do Terminal: entra na base e passa a ser a shell.
pub fn enter() -> ! {
    let mut said = false;
    let state = loop {
        if let Ok(s) = fs::read_to_string(READY) {
            break s;
        }
        if !std::mem::replace(&mut said, true) {
            println!("A preparar o Terminal…");
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let mut said = false;
    while lunar_vault::locked() {
        if !std::mem::replace(&mut said, true) {
            println!("Desbloqueia o telemóvel para abrir os teus ficheiros…");
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    let home = &lunar_vault::path("home");
    let mut cmd = Command::new("/bin/sh");
    if state == "ok" && fs::create_dir_all(home).is_ok() {
        cmd.env("HOME", home).env("PATH", "/usr/local/bin:/usr/local/sbin:/usr/bin:/usr/sbin:/bin:/sbin");
        let root = CString::new(ROOT).unwrap();
        if unsafe { libc::chroot(root.as_ptr()) } != 0 {
            println!("chroot: {}", io::Error::last_os_error());
        }
        let _ = std::env::set_current_dir(home);
    } else {
        println!("Sem apps instaladas: {state}");
        cmd.env("HOME", "/tmp").env("PATH", "/bin");
        let _ = std::env::set_current_dir("/tmp");
    }
    let e = cmd.exec();
    println!("não consegui abrir a shell: {e}");
    std::process::exit(1);
}
