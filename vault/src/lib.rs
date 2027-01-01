//! Cofre: a pasta de /data onde fica, cifrado, tudo o que é do utilizador.
//!
//! Quem cifra é o kernel (fscrypt, AES-256), com uma chave aleatória. Essa
//! chave fica em `KEY_FILE`, ela própria fechada pelo código do bloqueio, e só
//! vive aberta na memória do kernel. Sem código fica legível: os dados estão
//! cifrados na mesma, mas qualquer um os abre.

pub mod files;

use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const DATA: &str = "/data";
pub const DIR: &str = "/data/cofre";
const KEY_FILE: &str = "/data/cofre.chave";
/// "aberto", "fechado" ou porque é que não há cofre
const STATE: &str = "/run/cofre";
/// O que é do utilizador e se passa para o cofre
const PRIVATE: [&str; 11] = ["notas", "calendario", "home", "wifi", "wifi.ip", "bluetooth", "bluetooth-aparelhos", "ficheiros", "lixo", "fundos", "miniaturas"];

/// Memória (KiB) e voltas do Argon2: cada tentativa de adivinhar custa isto
const COST: (u32, u32) = (64 * 1024, 3);

type Key = [u8; 64];

// --- Chave guardada --------------------------------------------------------

/// O que está em `KEY_FILE`.
#[derive(Clone, PartialEq, Debug)]
enum Kept {
    Free(Key),
    /// `pad` é a forma do código e quantos toques tem, para o bloqueio saber que
    /// teclado mostrar. Vive aqui para mudar ao mesmo tempo que a chave.
    Coded { mem: u32, turns: u32, pad: (u8, u8), salt: [u8; 32], locked: Key, tag: [u8; 32] },
}

fn random<const N: usize>() -> [u8; N] {
    let mut b = [0u8; N];
    let mut at = 0;
    while at < N {
        let n = unsafe { libc::getrandom(b[at..].as_mut_ptr().cast(), N - at, 0) };
        assert!(n > 0, "sem números aleatórios");
        at += n as usize;
    }
    b
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex<const N: usize>(t: &str) -> Option<[u8; N]> {
    let mut out = [0; N];
    if t.len() != N * 2 || !t.is_ascii() {
        return None;
    }
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

fn mac(key: &[u8], parts: &[&[u8]]) -> Hmac<Sha256> {
    let mut m = <Hmac<Sha256> as Mac>::new_from_slice(key).expect("qualquer tamanho serve");
    parts.iter().for_each(|p| m.update(p));
    m
}

/// Do código saem uma máscara para a chave e uma chave para a autenticar. O
/// sal é novo de cada vez, por isso a máscara nunca se repete.
fn stretch(code: &str, salt: &[u8], mem: u32, turns: u32) -> io::Result<([u8; 64], [u8; 32])> {
    let bad = |e: argon2::Error| io::Error::other(format!("Argon2: {e}"));
    let params = argon2::Params::new(mem, turns, 1, Some(96)).map_err(bad)?;
    let mut out = [0u8; 96];
    argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params).hash_password_into(code.as_bytes(), salt, &mut out).map_err(bad)?;
    Ok((out[..64].try_into().unwrap(), out[64..].try_into().unwrap()))
}

impl Kept {
    fn close(key: &Key, code: &str, pad: (u8, u8), (mem, turns): (u32, u32)) -> io::Result<Self> {
        let salt = random::<32>();
        let (mask, auth) = stretch(code, &salt, mem, turns)?;
        let locked = std::array::from_fn(|i| key[i] ^ mask[i]);
        let tag = mac(&auth, &[&salt, &locked, &[pad.0, pad.1]]).finalize().into_bytes().into();
        Ok(Self::Coded { mem, turns, pad, salt, locked, tag })
    }

    /// A chave, se o código for o certo.
    fn open(&self, code: &str) -> io::Result<Option<Key>> {
        match self {
            Self::Free(k) => Ok(Some(*k)),
            Self::Coded { mem, turns, pad, salt, locked, tag } => {
                let (mask, auth) = stretch(code, salt, *mem, *turns)?;
                let good = mac(&auth, &[salt, locked, &[pad.0, pad.1]]).verify_slice(tag).is_ok();
                Ok(good.then(|| std::array::from_fn(|i| locked[i] ^ mask[i])))
            }
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Free(k) => format!("1 livre {}\n", hex(k)),
            Self::Coded { mem, turns, pad, salt, locked, tag } => format!("1 codigo {mem} {turns} {} {} {} {} {}\n", pad.0, pad.1, hex(salt), hex(locked), hex(tag)),
        }
    }

    fn parse(t: &str) -> Option<Self> {
        let f: Vec<&str> = t.split_whitespace().collect();
        match f[..] {
            ["1", "livre", k] => Some(Self::Free(unhex(k)?)),
            ["1", "codigo", mem, turns, kind, taps, salt, locked, tag] => {
                Some(Self::Coded { mem: mem.parse().ok()?, turns: turns.parse().ok()?, pad: (kind.parse().ok()?, taps.parse().ok()?), salt: unhex(salt)?, locked: unhex(locked)?, tag: unhex(tag)? })
            }
            _ => None,
        }
    }

    fn read() -> io::Result<Option<Self>> {
        match fs::read_to_string(KEY_FILE) {
            Ok(t) => Self::parse(&t).map(Some).ok_or_else(|| io::Error::other("a chave do cofre está estragada")),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e),
        }
    }

    /// Troca o ficheiro de uma vez: um corte de energia deixa o antigo ou o
    /// novo, nunca meio. Só volta com tudo no cartão.
    fn write(&self) -> io::Result<()> {
        let tmp = format!("{KEY_FILE}.novo");
        let mut f = OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
        f.write_all(self.text().as_bytes())?;
        f.sync_all()?;
        fs::rename(&tmp, KEY_FILE)?;
        File::open(DATA)?.sync_all()
    }
}

// --- Kernel ----------------------------------------------------------------

const SET_POLICY: u64 = 0x800c_6613;
const ADD_KEY: u64 = 0xc050_6617;

#[repr(C)]
struct AddKey {
    kind: u32,
    _r0: u32,
    id: [u8; 32],
    size: u32,
    key_id: u32,
    flags: u32,
    _r1: [u32; 7],
    raw: Key,
}

fn ioctl<T>(path: &str, op: u64, arg: &mut T) -> io::Result<()> {
    let f = File::open(path)?;
    match unsafe { libc::ioctl(f.as_raw_fd(), op as _, arg as *mut T) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Entrega a chave ao kernel; devolve o nome que ele lhe dá.
fn load_key(key: &Key) -> io::Result<[u8; 16]> {
    let mut a = AddKey { kind: 2, _r0: 0, id: [0; 32], size: 64, key_id: 0, flags: 0, _r1: [0; 7], raw: *key };
    let r = ioctl(DATA, ADD_KEY, &mut a);
    a.raw = std::hint::black_box([0; 64]);
    r.map(|_| a.id[..16].try_into().unwrap())
}

/// A pasta, ainda vazia, passa a cifrar o que lá se puser.
fn encrypt_dir(dir: &str, id: [u8; 16]) -> io::Result<()> {
    let mut p = [0u8; 24];
    // Versão 2, AES-256-XTS no conteúdo, AES-256-CTS nos nomes, à medida de 32
    p[..4].copy_from_slice(&[2, 1, 4, 3]);
    p[8..].copy_from_slice(&id);
    ioctl(dir, SET_POLICY, &mut p)
}

fn crc32c(data: &[u8]) -> u32 {
    data.iter().fold(!0, |c, b| (0..8).fold(c ^ *b as u32, |c, _| (c >> 1) ^ (0x82f6_3b78 & (c & 1).wrapping_neg())))
}

/// Cabeçalho com a cifra ligada; `None` se já estiver ou se não se lhe puder
/// mexer agora (mal desmontado, ou num formato que não é o nosso).
fn with_encryption(sb: &[u8; 1024]) -> Option<[u8; 1024]> {
    let word = |at: usize| u32::from_le_bytes(sb[at..at + 4].try_into().unwrap());
    let (incompat, ro) = (word(0x60), word(0x64));
    let summed = ro & 0x400 != 0 && sb[0x175] == 1 && crc32c(&sb[..0x3fc]) == word(0x3fc);
    // 0x10000: cifra; 0x4: o diário tem coisas por repor, e traria o antigo
    if sb[0x38..0x3a] != [0x53, 0xef] || incompat & 0x1_0004 != 0 || !summed {
        return None;
    }
    let mut new = *sb;
    new[0x60..0x64].copy_from_slice(&(incompat | 0x1_0000).to_le_bytes());
    let sum = crc32c(&new[..0x3fc]);
    new[0x3fc..].copy_from_slice(&sum.to_le_bytes());
    Some(new)
}

/// Antes de montar: liga a cifra numa partição formatada sem ela. Os dados não
/// se alteram.
pub fn upgrade(dev: &str) -> io::Result<bool> {
    let mut f = OpenOptions::new().read(true).write(true).open(dev)?;
    let mut sb = [0u8; 1024];
    f.seek(SeekFrom::Start(1024))?;
    f.read_exact(&mut sb)?;
    let Some(new) = with_encryption(&sb) else { return Ok(false) };
    f.seek(SeekFrom::Start(1024))?;
    f.write_all(&new)?;
    f.sync_all()?;
    Ok(true)
}

// --- Passagem dos ficheiros ------------------------------------------------

/// São iguais, pastas e tudo?
fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let (ta, tb) = (fs::symlink_metadata(a)?.file_type(), fs::symlink_metadata(b)?.file_type());
    if ta != tb {
        return Ok(false);
    }
    if ta.is_symlink() {
        return Ok(fs::read_link(a)? == fs::read_link(b)?);
    }
    if ta.is_dir() {
        let mut n = 0;
        for e in fs::read_dir(a)? {
            let e = e?;
            let other = b.join(e.file_name());
            if fs::symlink_metadata(&other).is_err() || !same(&e.path(), &other)? {
                return Ok(false);
            }
            n += 1;
        }
        return Ok(n == fs::read_dir(b)?.count());
    }
    if !ta.is_file() {
        return Ok(true);
    }
    let (mut x, mut y) = (File::open(a)?, File::open(b)?);
    if x.metadata()?.len() != y.metadata()?.len() {
        return Ok(false);
    }
    let (mut p, mut q) = (vec![0; 1 << 16], vec![0; 1 << 16]);
    loop {
        let n = x.read(&mut p)?;
        if n == 0 {
            return Ok(true);
        }
        y.read_exact(&mut q[..n])?;
        if p[..n] != q[..n] {
            return Ok(false);
        }
    }
}

fn remove(p: &Path) -> io::Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(p),
        Ok(_) => fs::remove_file(p),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Cópia fiel: pastas, ligações, dono, permissões e datas. Feita aqui, e não
/// pelo `cp`, porque o PID 1 recolhe os filhos todos e não se sabia como acabou.
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::unix::fs::{chown, lchown, symlink, MetadataExt};
    let m = fs::symlink_metadata(from)?;
    let kind = m.file_type();
    if kind.is_symlink() {
        symlink(fs::read_link(from)?, to)?;
        return lchown(to, Some(m.uid()), Some(m.gid()));
    }
    if kind.is_dir() {
        fs::create_dir(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy(&e.path(), &to.join(e.file_name()))?;
        }
    } else if kind.is_file() {
        fs::copy(from, to)?;
    } else {
        // Canos e afins, que um programa do Terminal possa ter deixado
        let path = std::ffi::CString::new(to.as_os_str().as_encoded_bytes())?;
        if unsafe { libc::mknod(path.as_ptr(), m.mode(), m.rdev()) } != 0 {
            return Err(io::Error::last_os_error());
        }
        return chown(to, Some(m.uid()), Some(m.gid()));
    }
    // O dono antes das permissões: mudá-lo tira alguns bits
    chown(to, Some(m.uid()), Some(m.gid()))?;
    fs::set_permissions(to, m.permissions())?;
    File::open(to)?.set_times(fs::FileTimes::new().set_modified(m.modified()?).set_accessed(m.accessed()?))
}

/// Passa `from` para `to`. O original só sai depois de a cópia estar no cartão
/// e comparada; um corte de energia em qualquer ponto repete-se sem perder nada.
fn carry(from: &Path, to: &Path) -> io::Result<()> {
    if fs::symlink_metadata(from).is_err() {
        return Ok(());
    }
    if fs::symlink_metadata(to).is_ok() && same(from, to)? {
        return remove(from);
    }
    // Já lá havia outro (uma versão antiga do sistema voltou a escrever fora):
    // guardam-se os dois
    let mut dest = PathBuf::from(to);
    for n in 2.. {
        if fs::symlink_metadata(&dest).is_err() {
            break;
        }
        dest = PathBuf::from(format!("{}.{n}", to.display()));
    }
    let tmp = PathBuf::from(format!("{}.a-passar", to.display()));
    remove(&tmp)?;
    copy(from, &tmp)?;
    unsafe { libc::sync() };
    if !same(from, &tmp)? {
        return Err(io::Error::other(format!("a cópia de {} saiu diferente", from.display())));
    }
    fs::rename(&tmp, &dest)?;
    unsafe { libc::sync() };
    remove(from)
}

fn carry_all() -> io::Result<()> {
    for name in PRIVATE {
        carry(&Path::new(DATA).join(name), &Path::new(DIR).join(name))?;
    }
    Ok(())
}

// --- Uso -------------------------------------------------------------------

fn tell(state: &str) {
    let tmp = format!("{STATE}.novo");
    let _ = fs::write(&tmp, state).and_then(|_| fs::rename(&tmp, STATE));
}

fn state() -> String {
    fs::read_to_string(STATE).unwrap_or_default()
}

/// Já se pode ler e escrever o que é do utilizador? Sem cifra, também sim.
pub fn ready() -> bool {
    !matches!(state().as_str(), "" | "fechado")
}

/// Está à espera do código?
pub fn locked() -> bool {
    state() == "fechado"
}

/// Há cofre, aberto ou fechado?
pub fn works() -> bool {
    matches!(state().as_str(), "aberto" | "fechado")
}

/// Se a chave está fechada por um código: a forma dele e quantos toques tem.
pub fn code() -> Option<(u8, u8)> {
    match Kept::read() {
        Ok(Some(Kept::Coded { pad, .. })) => Some(pad),
        _ => None,
    }
}

/// Não há onde guardar nada: ninguém fica à espera do cofre.
pub fn absent() {
    tell("sem cofre: não há espaço de dados");
}

/// Onde fica `name`: no cofre ou, num sistema sem cifra, em /data.
pub fn path(name: &str) -> String {
    format!("{}/{name}", if works() { DIR } else { DATA })
}

/// Com a chave na mão: abre a pasta, ou cria-a, e traz o que ficou de fora.
fn enter(key: &Key) -> io::Result<()> {
    let id = load_key(key)?;
    if !Path::new(DIR).is_dir() {
        // Noutro nome até estar cifrada: nunca há um cofre que não o seja
        let tmp = format!("{DIR}.novo");
        remove(Path::new(&tmp))?;
        fs::create_dir(&tmp)?;
        encrypt_dir(&tmp, id)?;
        File::open(&tmp)?.sync_all()?;
        fs::rename(&tmp, DIR)?;
        File::open(DATA)?.sync_all()?;
    }
    // A chave é mesmo a desta pasta?
    let probe = format!("{DIR}/.prova");
    fs::write(&probe, "")?;
    let _ = fs::remove_file(&probe);
    if let Err(e) = carry_all() {
        // Fica fora do cofre, mas não se perde: tenta-se no arranque seguinte
        eprintln!("[cofre] {e}");
    }
    tell("aberto");
    Ok(())
}

/// Logo depois de montar /data. Sem código abre já; com código espera por ele.
pub fn start() {
    let r = (|| match Kept::read()? {
        Some(Kept::Coded { .. }) => {
            tell("fechado");
            Ok(())
        }
        Some(Kept::Free(k)) => enter(&k),
        // Há pasta mas não há chave: uma nova não a abria
        None if Path::new(DIR).exists() => Err(io::Error::other("falta a chave do cofre")),
        None => {
            let key = random();
            // O kernel sabe cifrar? Só depois se guarda a chave
            load_key(&key)?;
            Kept::Free(key).write()?;
            enter(&key)
        }
    })();
    if let Err(e) = r {
        eprintln!("[cofre] {e}");
        tell(&format!("sem cofre: {e}"));
    }
}

/// Código certo, resumido com um sal que só existe na memória: depois da
/// primeira vez, confirmá-lo é imediato.
static KNOWN: Mutex<Option<([u8; 32], [u8; 32])>> = Mutex::new(None);

fn remember(code: &str) {
    let salt = random::<32>();
    let sum = mac(&salt, &[code.as_bytes()]).finalize().into_bytes().into();
    *KNOWN.lock().unwrap() = Some((salt, sum));
}

/// Responde já, se o código desta sessão for conhecido.
pub fn quick(code: &str) -> Option<bool> {
    let k = (*KNOWN.lock().unwrap())?;
    Some(mac(&k.0, &[code.as_bytes()]).verify_slice(&k.1).is_ok())
}

/// Confirma o código e, se for preciso, abre o cofre. Demora de propósito.
pub fn unlock(code: &str) -> io::Result<bool> {
    let Some(kept) = Kept::read()? else { return Ok(false) };
    let Some(key) = kept.open(code)? else { return Ok(false) };
    if locked() {
        enter(&key)?;
    }
    remember(code);
    Ok(true)
}

/// Põe, troca ou tira o código. `old` é o atual, se houver. Os dados não se
/// voltam a cifrar: muda só o que fecha a chave.
pub fn set_code(old: &str, new: Option<&str>, pad: (u8, u8)) -> io::Result<()> {
    let kept = Kept::read()?.ok_or_else(|| io::Error::other("não há cofre"))?;
    let key = kept.open(old)?.ok_or_else(|| io::Error::other("código errado"))?;
    let next = match new {
        Some(c) => Kept::close(&key, c, pad, COST)?,
        None => Kept::Free(key),
    };
    // Lê o que vai guardar antes de trocar: um engano aqui perdia tudo
    if Kept::parse(&next.text()).map(|k| k.open(new.unwrap_or(""))).transpose()?.flatten() != Some(key) {
        return Err(io::Error::other("a chave nova não abre"));
    }
    next.write()?;
    match new {
        Some(c) => remember(c),
        None => *KNOWN.lock().unwrap() = None,
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAST: (u32, u32) = (64, 1);

    #[test]
    fn so_o_codigo_certo_abre() {
        let key = random::<64>();
        let k = Kept::close(&key, "4821", (1, 4), FAST).unwrap();
        let back = Kept::parse(&k.text()).unwrap();
        assert_eq!(back, k);
        assert_eq!(back.open("4821").unwrap(), Some(key));
        assert_eq!(back.open("4822").unwrap(), None);
        assert_eq!(back.open("").unwrap(), None);
        // O mesmo código nunca dá o mesmo ficheiro
        assert_ne!(Kept::close(&key, "4821", (1, 4), FAST).unwrap(), k);
        // Mexer no ficheiro nota-se
        if let Kept::Coded { mem, turns, pad, salt, mut locked, tag } = k {
            locked[0] ^= 1;
            assert_eq!(Kept::Coded { mem, turns, pad, salt, locked, tag }.open("4821").unwrap(), None);
        }
        assert_eq!(Kept::parse(&Kept::Free(key).text()), Some(Kept::Free(key)));
        for bad in ["", "1 livre 00", "2 livre", "1 codigo 64 1 aa bb cc"] {
            assert_eq!(Kept::parse(bad), None);
        }
    }

    #[test]
    fn soma_conhecida() {
        // O ext4 não inverte o resultado no fim
        assert_eq!(!crc32c(b"123456789"), 0xe306_9283);
    }

    #[test]
    fn cabecalho() {
        let mut sb = [0u8; 1024];
        sb[0x38..0x3a].copy_from_slice(&[0x53, 0xef]);
        sb[0x60..0x64].copy_from_slice(&0x2c2u32.to_le_bytes());
        sb[0x64..0x68].copy_from_slice(&0x46bu32.to_le_bytes());
        sb[0x175] = 1;
        assert!(with_encryption(&sb).is_none(), "soma errada");
        let sum = crc32c(&sb[..0x3fc]);
        sb[0x3fc..].copy_from_slice(&sum.to_le_bytes());
        let new = with_encryption(&sb).unwrap();
        assert_eq!(new[0x60..0x64], 0x1_02c2u32.to_le_bytes());
        assert!(with_encryption(&new).is_none(), "já estava");
        sb[0x60] |= 4;
        let sum = crc32c(&sb[..0x3fc]);
        sb[0x3fc..].copy_from_slice(&sum.to_le_bytes());
        assert!(with_encryption(&sb).is_none(), "por repor");
    }

    #[test]
    fn passar_ficheiros() {
        let dir = std::env::temp_dir().join(format!("lunar-cofre-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (a, b) = (dir.join("home"), dir.join("cofre/home"));
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::create_dir_all(dir.join("cofre")).unwrap();
        fs::write(a.join("sub/x"), vec![7; 200_000]).unwrap();
        std::os::unix::fs::symlink("sub/x", a.join("atalho")).unwrap();
        fs::set_permissions(a.join("sub/x"), std::os::unix::fs::PermissionsExt::from_mode(0o750)).unwrap();
        // Uma cópia interrompida não estorva
        fs::write(dir.join("cofre/home.a-passar"), "meio").unwrap();
        carry(&a, &b).unwrap();
        assert!(!a.exists() && fs::read(b.join("atalho")).unwrap().len() == 200_000);
        assert_eq!(std::os::unix::fs::MetadataExt::mode(&fs::metadata(b.join("sub/x")).unwrap()) & 0o777, 0o750);
        // Corte depois de copiar e antes de apagar: sai só o original
        fs::create_dir_all(a.join("sub")).unwrap();
        fs::write(a.join("sub/x"), vec![7; 200_000]).unwrap();
        std::os::unix::fs::symlink("sub/x", a.join("atalho")).unwrap();
        carry(&a, &b).unwrap();
        assert!(!a.exists() && !dir.join("cofre/home.2").exists());
        // Conteúdo diferente: ficam os dois
        fs::create_dir(&a).unwrap();
        fs::write(a.join("y"), "novo").unwrap();
        carry(&a, &b).unwrap();
        assert!(b.join("sub/x").exists() && dir.join("cofre/home.2/y").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
