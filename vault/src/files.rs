//! Mexer nos ficheiros do utilizador sem nunca perder nada. Usado pela app
//! Ficheiros e pela ligação ao computador.

use std::ffi::CString;
use std::path::{Path, PathBuf};
use std::{fs, io};

/// Começa por ponto: coisas a meio e de programas, que não se mostram.
pub fn hidden(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.as_encoded_bytes().starts_with(b"."))
}

/// Um nome que se possa dar: sem barras, nem escondido, nem comprido demais.
pub fn valid(n: &str) -> bool {
    !n.is_empty() && n.len() <= 200 && !n.starts_with('.') && !n.contains(['/', '\0', '\n'])
}

/// Lugar livre para `name` em `dir`: "foto.jpg", "foto (2).jpg"...
pub fn free_name(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let (stem, end) = match name.rfind('.') {
        Some(i) if i > 0 && !is_dir => name.split_at(i),
        _ => (name, ""),
    };
    let mut to = dir.join(name);
    for n in 2.. {
        if fs::symlink_metadata(&to).is_err() {
            break;
        }
        to = dir.join(format!("{stem} ({n}){end}"));
    }
    to
}

/// Muda de sítio sem nunca pisar o que lá esteja, mesmo que tenha aparecido agora.
pub fn shift(from: &Path, to: &Path) -> io::Result<()> {
    let c = |p: &Path| CString::new(p.as_os_str().as_encoded_bytes()).map_err(io::Error::from);
    let (a, b) = (c(from)?, c(to)?);
    let r = unsafe { libc::syscall(libc::SYS_renameat2, libc::AT_FDCWD, a.as_ptr(), libc::AT_FDCWD, b.as_ptr(), 1 as libc::c_uint) };
    if r == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Cada coisa tem uma pasta só dela no lixo, e ao lado um ficheiro com o sítio
/// de onde veio, escrito antes: um corte de energia nunca a deixa sem dono.
pub fn discard(trash: &Path, root: &Path, p: &Path) -> io::Result<()> {
    fs::create_dir_all(trash)?;
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let slot = free_name(trash, &ms.to_string(), true);
    let from = p.strip_prefix(root).map_err(io::Error::other)?;
    fs::create_dir(&slot)?;
    fs::write(slot.join(".origem"), from.as_os_str().as_encoded_bytes())?;
    shift(p, &slot.join(p.file_name().unwrap_or_default())).inspect_err(|_| {
        let _ = fs::remove_dir_all(&slot);
    })
}
