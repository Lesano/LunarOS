//! Partições do aparelho. Todas só para leitura, menos a de dados do LunarOS.

use std::ffi::CString;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;
use std::time::Duration;

/// (nome, dispositivo, tamanho em MB)
pub fn list() -> Vec<(String, String, u64)> {
    let mut v = Vec::new();
    for e in fs::read_dir("/sys/class/block").into_iter().flatten().flatten() {
        let info = fs::read_to_string(e.path().join("uevent")).unwrap_or_default();
        let field = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)).map(str::to_string);
        if let (Some(name), Some(dev)) = (field("PARTNAME="), field("DEVNAME=")) {
            let sectors: u64 = fs::read_to_string(e.path().join("size"))
                .ok()
                .and_then(|s| s.trim().parse().ok())
                .unwrap_or(0);
            v.push((name, format!("/dev/{dev}"), sectors / 2048));
        }
    }
    v.sort();
    v
}

/// Monta a partição em `target` sem permitir escrita nenhuma.
pub fn mount_ro(name: &str, target: &str) -> io::Result<()> {
    let dev = list()
        .into_iter()
        .find(|p| p.0 == name)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "partição não existe"))?
        .1;
    fs::create_dir_all(target)?;
    let c = |s: &str| CString::new(s).unwrap();
    let (dev, target) = (c(&dev), c(target));
    let flags = libc::MS_RDONLY | libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    // noload: sem isto o ext4 escreveria ao recuperar o diário
    for (fs, data) in [("ext4", "noload"), ("vfat", "")] {
        let (fs, data) = (c(fs), c(data));
        let r = unsafe {
            libc::mount(dev.as_ptr(), target.as_ptr(), fs.as_ptr(), flags, data.as_ptr().cast())
        };
        if r == 0 {
            return Ok(());
        }
    }
    Err(io::Error::last_os_error())
}

pub const DATA: &str = "/data";
/// Existe quando já se sabe se há espaço para dados; diz o resultado
pub const DATA_READY: &str = "/run/dados";
/// Nome gravado no sistema de ficheiros por scripts/instalar-dados.sh
const LABEL: &[u8] = b"lunar-dados";

/// Só o que nós formatámos: nunca escreve por cima de dados do Android.
fn is_ours(dev: &str) -> io::Result<bool> {
    let mut f = fs::File::open(dev)?;
    let mut sb = [0u8; 256];
    f.seek(SeekFrom::Start(1024))?;
    f.read_exact(&mut sb)?;
    let label = &sb[0x78..0x88];
    let end = label.iter().position(|b| *b == 0).unwrap_or(16);
    Ok(sb[0x38..0x3a] == [0x53, 0xef] && &label[..end] == LABEL)
}

fn try_data() -> io::Result<()> {
    let dev = list().into_iter().find(|p| p.0 == "userdata").ok_or(io::ErrorKind::NotFound)?.1;
    if !is_ours(&dev)? {
        return Err(io::Error::other("a partição userdata não é do LunarOS"));
    }
    fs::create_dir_all(DATA)?;
    match lunar_vault::upgrade(&dev) {
        Ok(true) => println!("[dados] cifra ligada na partição"),
        Ok(false) => {}
        Err(e) => eprintln!("[dados] ligar a cifra: {e}"),
    }
    let c = |s: &str| CString::new(s).unwrap();
    let flags = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOATIME;
    let (dev, dir, fs) = (c(&dev), c(DATA), c("ext4"));
    match unsafe { libc::mount(dev.as_ptr(), dir.as_ptr(), fs.as_ptr(), flags, std::ptr::null()) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Pedido de "Repor o telemóvel", deixado pela interface
const WIPE: &str = ".repor";

/// A limpeza já começou: acaba-se sempre
const GOING: &str = "a apagar";

/// O pedido traz a hora e só vale para o arranque logo a seguir. Se nessa
/// altura arrancar outra versão, que não o conhece, não pode ficar à espera.
fn asked(t: &str, now: i64) -> bool {
    t == GOING || t.trim().parse::<i64>().is_ok_and(|at| (0..300).contains(&(now - at)))
}

/// Apaga o que é do utilizador. Ficam o acerto do relógio e o endereço do
/// Wi-Fi, que são do aparelho. O pedido sai no fim: se faltar a energia a
/// meio, o arranque seguinte acaba o trabalho.
fn wipe(dir: &Path) {
    const KEEP: [&str; 4] = ["lost+found", "relogio", "wifi.mac", WIPE];
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        if KEEP.iter().any(|k| e.file_name() == *k) {
            continue;
        }
        let folder = e.file_type().is_ok_and(|t| t.is_dir());
        if let Err(err) = if folder { fs::remove_dir_all(e.path()) } else { fs::remove_file(e.path()) } {
            eprintln!("[dados] repor: {}: {err}", e.path().display());
        }
    }
    unsafe { libc::sync() };
    let _ = fs::remove_file(dir.join(WIPE));
    unsafe { libc::sync() };
    println!("[dados] telemóvel reposto");
}

/// Monta o espaço de dados; o cartão interno demora a aparecer no arranque.
pub fn mount_data() {
    let mut r = Err(io::ErrorKind::NotFound.into());
    for _ in 0..50 {
        r = try_data();
        if !matches!(&r, Err(e) if e.kind() == io::ErrorKind::NotFound) {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    // Antes do aviso: a interface já abre com a hora certa
    if r.is_ok() {
        crate::clock::restore();
        // Só depois da hora certa: o pedido tem prazo
        let ask = Path::new(DATA).join(WIPE);
        if let Ok(t) = fs::read_to_string(&ask) {
            if asked(&t, unsafe { libc::time(std::ptr::null_mut()) }) {
                let _ = fs::write(&ask, GOING);
                wipe(Path::new(DATA));
            } else {
                eprintln!("[dados] pedido de reposição antigo: ignorado");
                let _ = fs::remove_file(&ask);
            }
        }
        lunar_vault::start();
    } else {
        lunar_vault::absent();
    }
    let _ = fs::write(DATA_READY, r.map_or_else(|e| format!("sem dados: {e}\n"), |_| "ok\n".into()));
}

/// Antes de desligar: fecha o sistema de ficheiros em ordem.
pub fn close_data() {
    let dir = CString::new(DATA).unwrap();
    let flags = libc::MS_REMOUNT | libc::MS_RDONLY;
    unsafe {
        libc::sync();
        // Recusa enquanto alguém escreve: o registo do kernel é um instante
        for _ in 0..20 {
            if libc::mount(std::ptr::null(), dir.as_ptr(), std::ptr::null(), flags, std::ptr::null()) == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    eprintln!("[init] /data não fechou: {}", std::io::Error::last_os_error());
}

/// (total, livre) em MB.
pub fn space() -> Option<(u64, u64)> {
    let dir = CString::new(DATA).unwrap();
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    let ok = fs::read_to_string(DATA_READY).is_ok_and(|t| t.trim() == "ok");
    (ok && unsafe { libc::statvfs(dir.as_ptr(), &mut v) } == 0)
        .then(|| (v.f_blocks as u64 * v.f_frsize as u64 >> 20, v.f_bavail as u64 * v.f_frsize as u64 >> 20))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prazo() {
        assert!(asked("1000", 1040) && asked(GOING, 99999));
        assert!(!asked("", 1000) && !asked("1000", 5000) && !asked("1000", 900));
    }

    #[test]
    fn repor() {
        let dir = std::env::temp_dir().join(format!("lunar-repor-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("dados/alpine/etc")).unwrap();
        fs::write(dir.join("fora"), "x").unwrap();
        for f in ["definicoes", "wifi", "wifi.mac", "relogio", WIPE, "alpine/etc/passwd"] {
            fs::write(dir.join("dados").join(f), "x").unwrap();
        }
        // Uma ligação para fora não leva ninguém atrás
        std::os::unix::fs::symlink(&dir, dir.join("dados/ligacao")).unwrap();
        wipe(&dir.join("dados"));
        let mut left: Vec<_> = fs::read_dir(dir.join("dados")).unwrap().flatten().map(|e| e.file_name()).collect();
        left.sort();
        assert_eq!(left, ["relogio", "wifi.mac"]);
        assert!(dir.join("fora").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
