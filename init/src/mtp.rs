//! Ficheiros pelo cabo, em MTP: o computador vê a pasta Ficheiros sem instalar
//! nada. Só responde com o telemóvel desbloqueado.
//!
//! `Server` fala o protocolo por qualquer `Pipe`; o resto liga-o ao FunctionFS.

use lunar_vault::files::{discard, free_name, hidden, shift, valid};
use std::collections::HashMap;
use std::ffi::CString;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Um pedido de cada vez ao controlador USB; múltiplo do tamanho do pacote
const CHUNK: usize = 64 * 1024;
const PACKET: usize = 512;
const STORAGE: u32 = 0x0001_0001;
const ROOT: u32 = 0xffff_ffff;
/// Ficheiro a chegar, na raiz e escondido até estar completo
const HALF: &str = ".a-receber";

const COMMAND: u16 = 1;
const DATA: u16 = 2;
const RESPONSE: u16 = 3;

const OK: u16 = 0x2001;
const GENERAL_ERROR: u16 = 0x2002;
const NOT_OPEN: u16 = 0x2003;
const NOT_SUPPORTED: u16 = 0x2005;
const PARTIAL: u16 = 0x2007;
const BAD_STORAGE: u16 = 0x2008;
const BAD_HANDLE: u16 = 0x2009;
const NO_PROP: u16 = 0x200a;
const FULL: u16 = 0x200c;
const DENIED: u16 = 0x200f;
const NO_INFO: u16 = 0x2015;
const BAD_PARENT: u16 = 0x201a;
const ALREADY_OPEN: u16 = 0x201e;
const BAD_VALUE: u16 = 0xa803;

const FOLDER: u16 = 0x3001;
const UNKNOWN: u16 = 0x3000;

const OPS: [u16; 19] = [
    0x1001, 0x1002, 0x1003, 0x1004, 0x1005, 0x1006, 0x1007, 0x1008, 0x1009, 0x100b, 0x100c, 0x100d, 0x1019, 0x101b, 0x9801, 0x9802, 0x9803, 0x9804, 0x9810,
];
/// Propriedade, tipo e se se pode mudar
const PROPS: [(u16, u16, bool); 9] = [
    (0xdc01, 6, false),
    (0xdc02, 4, false),
    (0xdc03, 4, false),
    (0xdc04, 8, false),
    (0xdc07, 0xffff, true),
    (0xdc09, 0xffff, false),
    (0xdc0b, 6, false),
    (0xdc41, 0xa, false),
    // O título não se muda: o Windows manda-o sem a extensão
    (0xdc44, 0xffff, false),
];

pub trait Pipe {
    /// Um pedido de leitura: acaba com o pacote mais curto do que o normal, ou
    /// com `b` cheio.
    fn get(&mut self, b: &mut [u8]) -> io::Result<usize>;
    fn put(&mut self, b: &[u8]) -> io::Result<()>;
}

// --- Formato ---------------------------------------------------------------

#[derive(Default)]
struct Out(Vec<u8>);

impl Out {
    fn u8(&mut self, v: u8) -> &mut Self {
        self.0.push(v);
        self
    }
    fn u16(&mut self, v: u16) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u32(&mut self, v: u32) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u64(&mut self, v: u64) -> &mut Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    /// UTF-16 com o tamanho à frente; no máximo 254 letras e o zero.
    fn text(&mut self, t: &str) -> &mut Self {
        let mut w: Vec<u16> = t.encode_utf16().take(254).collect();
        if w.is_empty() {
            return self.u8(0);
        }
        w.push(0);
        self.u8(w.len() as u8);
        w.into_iter().for_each(|c| {
            self.u16(c);
        });
        self
    }
    fn list16(&mut self, v: impl IntoIterator<Item = u16>) -> &mut Self {
        let v: Vec<u16> = v.into_iter().collect();
        self.u32(v.len() as u32);
        v.into_iter().for_each(|x| {
            self.u16(x);
        });
        self
    }
    fn list32(&mut self, v: &[u32]) -> &mut Self {
        self.u32(v.len() as u32);
        v.iter().for_each(|x| {
            self.u32(*x);
        });
        self
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn text_at(b: &[u8], at: usize) -> Option<String> {
    let n = *b.get(at)? as usize;
    let w: Option<Vec<u16>> = (0..n).map(|i| u16_at(b, at + 1 + i * 2)).collect();
    String::from_utf16(w?.split(|c| *c == 0).next()?).ok()
}

/// "20270101T174500", na hora local como manda a norma.
fn stamp(t: i64) -> String {
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    format!("{:04}{:02}{:02}T{:02}{:02}{:02}", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

fn unstamp(t: &str) -> Option<SystemTime> {
    let n = |a: usize, b: usize| t.get(a..b)?.parse::<i32>().ok();
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    (tm.tm_year, tm.tm_mon, tm.tm_mday) = (n(0, 4)? - 1900, n(4, 6)? - 1, n(6, 8)?);
    (tm.tm_hour, tm.tm_min, tm.tm_sec, tm.tm_isdst) = (n(9, 11)?, n(11, 13)?, n(13, 15)?, -1);
    let s = unsafe { libc::mktime(&mut tm) };
    (s > 0).then(|| UNIX_EPOCH + Duration::from_secs(s as u64))
}

fn code(e: &io::Error) -> u16 {
    match e.kind() {
        io::ErrorKind::StorageFull => FULL,
        io::ErrorKind::NotFound => BAD_HANDLE,
        io::ErrorKind::AlreadyExists | io::ErrorKind::PermissionDenied => DENIED,
        _ => GENERAL_ERROR,
    }
}

// --- Protocolo -------------------------------------------------------------

/// Ficheiro que o computador disse que ia mandar.
struct Coming {
    handle: u32,
    to: PathBuf,
    when: Option<SystemTime>,
}

/// Resposta a uma operação: código e parâmetros.
type Reply = (u16, Vec<u32>);

/// Um erro que não é do cabo responde-se, em vez de cortar a ligação.
enum Fail {
    Say(u16),
    Lost(io::Error),
}

impl From<u16> for Fail {
    fn from(c: u16) -> Self {
        Fail::Say(c)
    }
}

pub struct Server<P: Pipe> {
    pub pipe: P,
    root: PathBuf,
    trash: PathBuf,
    /// O telemóvel está desbloqueado?
    open: fn() -> bool,
    session: bool,
    /// O número de cada coisa é o lugar aqui mais um; nunca muda nem se repete
    paths: Vec<Option<PathBuf>>,
    known: HashMap<PathBuf, u32>,
    coming: Option<Coming>,
}

impl<P: Pipe> Server<P> {
    pub fn new(pipe: P, root: PathBuf, trash: PathBuf, open: fn() -> bool) -> Self {
        Self { pipe, root, trash, open, session: false, paths: Vec::new(), known: HashMap::new(), coming: None }
    }

    /// Trata de um pedido. Erro só se a ligação caiu.
    pub fn step(&mut self) -> io::Result<()> {
        let mut b = vec![0; PACKET];
        let n = self.pipe.get(&mut b)?;
        b.truncate(n);
        // Um pacote vazio é o fim do que veio antes; lixo ignora-se
        let (Some(COMMAND), Some(op), Some(tid)) = (u16_at(&b, 4), u16_at(&b, 6), u32_at(&b, 8)) else { return Ok(()) };
        let p: [u32; 5] = std::array::from_fn(|i| u32_at(&b, 12 + i * 4).unwrap_or(0));
        let (code, params) = match self.run(op, tid, p) {
            Ok(r) => r,
            Err(Fail::Say(c)) => (c, vec![]),
            Err(Fail::Lost(e)) => return Err(e),
        };
        let mut o = Out::default();
        o.u32(12 + params.len() as u32 * 4).u16(RESPONSE).u16(code).u32(tid);
        params.iter().for_each(|v| {
            o.u32(*v);
        });
        self.pipe.put(&o.0)
    }

    fn run(&mut self, op: u16, tid: u32, p: [u32; 5]) -> Result<Reply, Fail> {
        let done = Ok((OK, vec![]));
        // Quem manda dados manda-os logo: têm de se ler, mesmo para recusar
        let sent = match op {
            0x100c | 0x9804 => Some(self.receive(op)?),
            _ => None,
        };
        match op {
            0x1001 => {
                self.send(op, tid, &self.about())?;
                return done;
            }
            0x1002 if self.session => return Err(ALREADY_OPEN.into()),
            0x1002 => {
                (self.session, self.coming) = (true, None);
                return done;
            }
            0x1003 => {
                self.session = false;
                return done;
            }
            _ if !self.session => {
                if op == 0x100d {
                    self.swallow()?;
                }
                return Err(NOT_OPEN.into());
            }
            0x1004 => {
                // Bloqueado, não há nada para ver
                let all: &[u32] = if (self.open)() { &[STORAGE] } else { &[] };
                self.send(op, tid, &Out::default().list32(all).0)?;
                return done;
            }
            0x9801 => {
                self.send(op, tid, &Out::default().list16(PROPS.iter().map(|p| p.0)).0)?;
                return done;
            }
            0x9802 => {
                let Some(&(prop, kind, set)) = PROPS.iter().find(|x| x.0 as u32 == p[0]) else { return Err(NO_PROP.into()) };
                let mut o = Out::default();
                o.u16(prop).u16(kind).u8(set as u8);
                match kind {
                    4 => o.u16(0),
                    6 => o.u32(0),
                    8 => o.u64(0),
                    0xa => o.u64(0).u64(0),
                    _ => o.u8(0),
                };
                // Grupo, e sem forma especial
                o.u32(0).u8(0);
                self.send(op, tid, &o.0)?;
                return done;
            }
            _ => {}
        }
        if !(self.open)() {
            if op == 0x100d {
                self.swallow()?;
            }
            return Err(DENIED.into());
        }
        match op {
            0x1005 if p[0] != STORAGE => Err(BAD_STORAGE.into()),
            0x1005 => {
                let (total, free) = space(&self.root).ok_or(GENERAL_ERROR)?;
                let mut o = Out::default();
                // Memória fixa, pastas, leitura e escrita
                o.u16(3).u16(2).u16(0).u64(total).u64(free).u32(0xffff_ffff).text("LunarOS").u8(0);
                self.send(op, tid, &o.0)?;
                done
            }
            0x1006 | 0x1007 => {
                if p[0] != STORAGE && p[0] != ROOT {
                    return Err(BAD_STORAGE.into());
                }
                let all = self.list(p[2])?;
                if op == 0x1006 {
                    return Ok((OK, vec![all.len() as u32]));
                }
                self.send(op, tid, &Out::default().list32(&all).0)?;
                done
            }
            0x1008 => {
                let path = self.path(p[0])?;
                let m = fs::symlink_metadata(&path).map_err(|_| BAD_HANDLE)?;
                let parent = self.parent(&path);
                let mut o = Out::default();
                o.u32(STORAGE).u16(format_of(&m)).u16(0).u32(size(&m).min(0xffff_ffff) as u32);
                // Sem miniatura nem medidas de imagem
                o.u16(0).u32(0).u32(0).u32(0).u32(0).u32(0).u32(0);
                o.u32(parent).u16(m.is_dir() as u16).u32(0).u32(0);
                o.text(&name(&path)).text(&stamp(m.mtime())).text(&stamp(m.mtime())).u8(0);
                self.send(op, tid, &o.0)?;
                done
            }
            0x1009 | 0x101b => {
                let path = self.path(p[0])?;
                let mut f = plain(&path)?;
                let len = f.metadata().map_err(|e| code(&e))?.len();
                let (from, n) = if op == 0x1009 { (0, len) } else { (p[1] as u64, (p[2] as u64).min(len.saturating_sub(p[1] as u64))) };
                f.seek(SeekFrom::Start(from)).map_err(|e| code(&e))?;
                let all = self.stream(op, tid, &mut f.take(n), n)?;
                if !all {
                    return Err(PARTIAL.into());
                }
                Ok((OK, if op == 0x101b { vec![n as u32] } else { vec![] }))
            }
            // Apagar no computador vai para o lixo do telemóvel
            0x100b => {
                let path = self.path(p[0])?;
                discard(&self.trash, &self.root, &path).map_err(|e| code(&e))?;
                self.forget(&path);
                done
            }
            0x100c => self.announce(p[1], &sent.unwrap_or_default()),
            0x100d => self.store(),
            0x1019 => {
                let (path, dir) = (self.path(p[0])?, self.folder(p[2])?);
                if dir.starts_with(&path) {
                    return Err(BAD_PARENT.into());
                }
                let to = dir.join(path.file_name().ok_or(BAD_HANDLE)?);
                self.rename(&path, &to)?;
                done
            }
            0x9803 => {
                let path = self.path(p[0])?;
                let m = fs::symlink_metadata(&path).map_err(|_| BAD_HANDLE)?;
                let mut o = Out::default();
                match p[1] {
                    0xdc01 => o.u32(STORAGE),
                    0xdc02 => o.u16(format_of(&m)),
                    0xdc03 => o.u16(0),
                    0xdc04 => o.u64(size(&m)),
                    0xdc07 | 0xdc44 => o.text(&name(&path)),
                    0xdc09 => o.text(&stamp(m.mtime())),
                    0xdc0b => o.u32(self.parent(&path)),
                    0xdc41 => o.u64(m.ino()).u64(m.ctime() as u64),
                    _ => return Err(NO_PROP.into()),
                };
                self.send(op, tid, &o.0)?;
                done
            }
            0x9804 => {
                let path = self.path(p[0])?;
                if p[1] != 0xdc07 {
                    return Err(DENIED.into());
                }
                let new = text_at(&sent.unwrap_or_default(), 0).filter(|n| valid(n)).ok_or(BAD_VALUE)?;
                self.rename(&path, &path.with_file_name(new))?;
                done
            }
            _ => Err(NOT_SUPPORTED.into()),
        }
    }

    fn about(&self) -> Vec<u8> {
        let d = lunar_device::device();
        let mut o = Out::default();
        o.u16(100).u32(6).u16(100).text("microsoft.com: 1.0;").u16(0);
        // Operações, avisos (apareceu e desapareceu o armazenamento) e formatos
        o.list16(OPS).list16([0x4004, 0x4005]).list16([]).list16([]).list16([UNKNOWN, FOLDER]);
        o.text("LunarOS").text(d.get("name").unwrap_or("LunarOS")).text(env!("CARGO_PKG_VERSION")).text("lunar");
        o.0
    }

    // --- Números e pastas ---

    fn handle(&mut self, p: PathBuf) -> u32 {
        if let Some(h) = self.known.get(&p) {
            return *h;
        }
        self.paths.push(Some(p.clone()));
        let h = self.paths.len() as u32;
        self.known.insert(p, h);
        h
    }

    fn path(&self, h: u32) -> Result<PathBuf, u16> {
        self.paths.get((h as usize).wrapping_sub(1)).cloned().flatten().ok_or(BAD_HANDLE)
    }

    fn folder(&self, h: u32) -> Result<PathBuf, u16> {
        if h == 0 || h == ROOT {
            return Ok(self.root.clone());
        }
        // Uma ligação para fora não serve de pasta
        self.path(h).ok().filter(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_dir())).ok_or(BAD_PARENT)
    }

    fn parent(&self, p: &Path) -> u32 {
        p.parent().and_then(|d| self.known.get(d)).copied().unwrap_or(0)
    }

    /// O que há numa pasta; 0 é tudo, em todas.
    fn list(&mut self, parent: u32) -> Result<Vec<u32>, u16> {
        let mut dirs = vec![self.folder(parent)?];
        let mut out = Vec::new();
        while let Some(d) = dirs.pop() {
            for e in fs::read_dir(&d).map_err(|e| code(&e))?.flatten() {
                let (path, Ok(kind)) = (e.path(), e.file_type()) else { continue };
                // Só ficheiros e pastas a sério, e com nome que se possa mostrar
                if hidden(&path) || !(kind.is_file() || kind.is_dir()) || path.to_str().is_none() {
                    continue;
                }
                if parent == 0 && kind.is_dir() {
                    dirs.push(path.clone());
                }
                out.push(self.handle(path));
            }
        }
        Ok(out)
    }

    fn forget(&mut self, p: &Path) {
        for (i, slot) in self.paths.iter_mut().enumerate() {
            if slot.as_ref().is_some_and(|s| s.starts_with(p)) {
                let old = slot.take().unwrap();
                if self.known.get(&old) == Some(&(i as u32 + 1)) {
                    self.known.remove(&old);
                }
            }
        }
    }

    /// Muda de nome ou de pasta; o número de cada coisa continua o mesmo.
    fn rename(&mut self, from: &Path, to: &Path) -> Result<(), u16> {
        if from == to {
            return Ok(());
        }
        shift(from, to).map_err(|e| code(&e))?;
        for (i, slot) in self.paths.iter_mut().enumerate() {
            let Some(rest) = slot.as_ref().and_then(|s| s.strip_prefix(from).ok()).map(PathBuf::from) else { continue };
            let new = if rest.as_os_str().is_empty() { to.to_path_buf() } else { to.join(rest) };
            let old = slot.replace(new.clone()).unwrap();
            self.known.remove(&old);
            self.known.insert(new, i as u32 + 1);
        }
        Ok(())
    }

    // --- Receber ficheiros ---

    /// O computador diz o nome e o tamanho; o conteúdo vem a seguir.
    fn announce(&mut self, parent: u32, info: &[u8]) -> Result<Reply, Fail> {
        self.coming = None;
        let dir = self.folder(parent)?;
        let (kind, size) = (u16_at(info, 4).ok_or(GENERAL_ERROR)?, u32_at(info, 8).ok_or(GENERAL_ERROR)?);
        let name = text_at(info, 52).filter(|n| valid(n)).ok_or(BAD_VALUE)?;
        let after = 52 + 1 + info[52] as usize * 2;
        // Há a data de criação e, depois, a da última mudança
        let when = text_at(info, after + 1 + *info.get(after).unwrap_or(&0) as usize * 2).and_then(|t| unstamp(&t));
        if kind != FOLDER && size != u32::MAX && space(&self.root).is_some_and(|s| s.1 < size as u64) {
            return Err(FULL.into());
        }
        let to = free_name(&dir, &name, kind == FOLDER);
        if kind == FOLDER {
            fs::create_dir(&to).map_err(|e| code(&e))?;
        }
        let handle = self.handle(to.clone());
        if kind != FOLDER {
            self.coming = Some(Coming { handle, to, when });
        }
        Ok((OK, vec![STORAGE, if parent == 0 { ROOT } else { parent }, handle]))
    }

    fn store(&mut self) -> Result<Reply, Fail> {
        let Some(c) = self.coming.take() else {
            self.swallow()?;
            return Err(NO_INFO.into());
        };
        let half = self.root.join(HALF);
        let _ = fs::remove_file(&half);
        let mut r = File::create_new(&half).map_err(|e| code(&e));
        // Um cartão cheio não pára o computador a meio: lê-se o resto na mesma
        let got = self.data(|b| {
            if let Ok(f) = &mut r {
                if let Err(e) = f.write_all(b) {
                    r = Err(code(&e));
                }
            }
        });
        let fail = match (got, r) {
            (Err(e), _) => e,
            (_, Err(c)) => c.into(),
            (Ok(()), Ok(f)) => {
                let when = c.when.map_or(Ok(()), |t| f.set_modified(t));
                match when.and_then(|_| f.sync_all()).and_then(|_| shift(&half, &c.to)) {
                    Ok(()) => return Ok((OK, vec![])),
                    Err(e) => code(&e).into(),
                }
            }
        };
        let _ = fs::remove_file(&half);
        self.paths[c.handle as usize - 1] = None;
        self.known.remove(&c.to);
        Err(fail)
    }

    // --- Dados ---

    /// Lê uma fase de dados inteira e dá-a aos bocados.
    fn data(&mut self, mut f: impl FnMut(&[u8])) -> Result<(), Fail> {
        let mut b = vec![0; CHUNK];
        let mut n = 0;
        // O cabeçalho pode vir sozinho; antes dele, só um pacote vazio
        for _ in 0..3 {
            n = self.pipe.get(&mut b).map_err(Fail::Lost)?;
            if n > 0 {
                break;
            }
        }
        if n < 12 || u16_at(&b, 4) != Some(DATA) {
            return Err(Fail::Lost(io::Error::other("esperavam-se dados")));
        }
        let total = u32_at(&b, 0).unwrap();
        // Maior do que cabe em 32 bits: acaba no pacote mais curto
        let mut left = if total == u32::MAX { u64::MAX } else { (total as u64).saturating_sub(12) };
        let take = (n as u64 - 12).min(left) as usize;
        f(&b[12..12 + take]);
        left = left.saturating_sub(take as u64);
        // Sozinho, o cabeçalho não diz onde acaba o resto
        let mut short = n != 12 && n % PACKET != 0;
        while left > 0 && !(short && total == u32::MAX) {
            n = self.pipe.get(&mut b).map_err(Fail::Lost)?;
            if n == 0 {
                break;
            }
            short = n % PACKET != 0;
            let take = (n as u64).min(left) as usize;
            f(&b[..take]);
            left -= take as u64;
        }
        if left > 0 && total != u32::MAX { Err(PARTIAL.into()) } else { Ok(()) }
    }

    /// Dados pequenos, para a memória.
    fn receive(&mut self, _op: u16) -> Result<Vec<u8>, Fail> {
        let mut all = Vec::new();
        self.data(|b| {
            if all.len() < CHUNK {
                all.extend(b);
            }
        })?;
        Ok(all)
    }

    fn swallow(&mut self) -> Result<(), Fail> {
        self.data(|_| {})
    }

    fn send(&mut self, op: u16, tid: u32, b: &[u8]) -> Result<(), Fail> {
        self.stream(op, tid, &mut &b[..], b.len() as u64).map(|_| ())
    }

    /// Manda `n` bytes de `from`. `false` se não os conseguiu ler todos: a
    /// ligação continua certa, mas o computador sabe que falhou.
    fn stream(&mut self, op: u16, tid: u32, from: &mut dyn Read, n: u64) -> Result<bool, Fail> {
        let total = n + 12;
        let mut o = Out::default();
        o.u32(total.min(u32::MAX as u64) as u32).u16(DATA).u16(op).u32(tid);
        let mut b = o.0;
        let (mut left, mut good) = (n, true);
        loop {
            let want = (CHUNK - b.len()).min(left.min(CHUNK as u64) as usize);
            let at = b.len();
            b.resize(at + want, 0);
            good = good && from.read_exact(&mut b[at..]).is_ok();
            left -= want as u64;
            self.pipe.put(&b).map_err(Fail::Lost)?;
            b.clear();
            if left == 0 {
                break;
            }
        }
        // Um múltiplo certo do pacote não diz que acabou: diz-o um vazio
        if total % PACKET as u64 == 0 {
            self.pipe.put(&[]).map_err(Fail::Lost)?;
        }
        Ok(good)
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn format_of(m: &fs::Metadata) -> u16 {
    if m.is_dir() { FOLDER } else { UNKNOWN }
}

fn size(m: &fs::Metadata) -> u64 {
    if m.is_dir() { 0 } else { m.len() }
}

/// Abre um ficheiro a sério, nunca uma ligação.
fn plain(p: &Path) -> Result<File, u16> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW).open(p).map_err(|e| code(&e))?;
    if f.metadata().is_ok_and(|m| m.is_file()) { Ok(f) } else { Err(BAD_HANDLE) }
}

fn space(p: &Path) -> Option<(u64, u64)> {
    let c = CString::new(p.as_os_str().as_encoded_bytes()).ok()?;
    let mut v: libc::statvfs = unsafe { std::mem::zeroed() };
    let ok = unsafe { libc::statvfs(c.as_ptr(), &mut v) } == 0;
    let unit = |n| n as u64 * v.f_frsize as u64;
    ok.then(|| (unit(v.f_blocks), unit(v.f_bavail)))
}

// --- USB -------------------------------------------------------------------

/// Onde se monta a função
const FFS: &str = "/dev/usb-mtp";

/// Interface de ficheiros com três canais, a 12 e a 480 Mbit/s, e o que faz o
/// Windows escolher o controlador de MTP sozinho.
fn descriptors() -> Vec<u8> {
    let speed = |bulk: u16| {
        let mut o = Out::default();
        o.0.extend([9, 4, 0, 0, 3, 6, 1, 1, 1]);
        for (addr, kind, size, every) in [(0x81, 2, bulk, 0), (0x02, 2, bulk, 0), (0x83, 3, 28, 6)] {
            o.0.extend([7, 5, addr, kind]);
            o.u16(size).u8(every);
        }
        o.0
    };
    let mut b = Out::default();
    b.u32(4).u32(4).u32(1);
    b.0.extend(speed(64));
    b.0.extend(speed(512));
    b.u8(0).u32(35).u16(0x0100).u16(4).u8(1).u8(0);
    b.0.extend([0, 1]);
    b.0.extend(b"MTP\0\0\0\0\0");
    b.0.extend([0; 14]);
    let mut o = Out::default();
    // Segunda versão do formato; velocidades normal e alta, e descritores da Microsoft
    o.u32(3).u32(b.0.len() as u32 + 12).u32(1 | 2 | 8);
    o.0.extend(b.0);
    o.0
}

fn strings() -> Vec<u8> {
    let mut o = Out::default();
    o.u32(2).u32(16 + 2 + 4).u32(1).u32(1).u16(0x0409);
    o.0.extend(b"MTP\0");
    o.0
}

struct Cable {
    input: File,
    output: File,
}

impl Pipe for Cable {
    fn get(&mut self, b: &mut [u8]) -> io::Result<usize> {
        self.input.read(b)
    }
    fn put(&mut self, b: &[u8]) -> io::Result<()> {
        // Um vazio também tem de sair: `write_all` não o mandava
        let n = self.output.write(b)?;
        if n == b.len() { Ok(()) } else { Err(io::ErrorKind::WriteZero.into()) }
    }
}

/// Desfaz o que `prepare` faz. Com uma função sem dono, o cabo não ligava.
pub fn clear(gadget: &Path) {
    let func = gadget.join("functions/ffs.mtp");
    if !func.exists() {
        return;
    }
    let _ = fs::write(gadget.join("UDC"), "\n");
    let _ = fs::remove_file(gadget.join("configs/c.1/ffs.mtp"));
    let _ = fs::remove_file(gadget.join("os_desc/c.1"));
    let at = CString::new(FFS).unwrap();
    unsafe { libc::umount2(at.as_ptr(), libc::MNT_DETACH) };
    if let Err(e) = fs::remove_dir(&func) {
        crate::usb::note(&format!("ficheiros: limpar: {e}"));
    }
}

/// Prepara a função, antes de se ligar o aparelho ao cabo. Depois disto o
/// serviço corre sozinho; só se chama uma vez.
pub fn prepare(gadget: &Path, open: fn() -> bool) -> io::Result<()> {
    let func = gadget.join("functions/ffs.mtp");
    fs::create_dir(&func)?;
    fs::create_dir_all(FFS)?;
    let c = |s: &str| CString::new(s).unwrap();
    if unsafe { libc::mount(c("mtp").as_ptr(), c(FFS).as_ptr(), c("functionfs").as_ptr(), 0, std::ptr::null()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let mut ep0 = OpenOptions::new().read(true).write(true).open(format!("{FFS}/ep0"))?;
    ep0.write_all(&descriptors())?;
    ep0.write_all(&strings())?;
    // O Windows pergunta por isto para escolher o controlador
    fs::write(gadget.join("os_desc/use"), "1")?;
    fs::write(gadget.join("os_desc/b_vendor_code"), "0x01")?;
    fs::write(gadget.join("os_desc/qw_sign"), "MSFT100")?;
    std::os::unix::fs::symlink(gadget.join("configs/c.1"), gadget.join("os_desc/c.1"))?;
    std::os::unix::fs::symlink(&func, gadget.join("configs/c.1/ffs.mtp"))?;
    std::thread::spawn(move || control(ep0));
    std::thread::spawn(move || serve(open));
    std::thread::spawn(move || tell(open));
    Ok(())
}

/// Diz ao computador que o armazenamento apareceu ou desapareceu, quando se
/// desbloqueia ou bloqueia com o cabo ligado.
fn tell(open: fn() -> bool) {
    let Ok(mut events) = OpenOptions::new().write(true).open(format!("{FFS}/ep3")) else { return };
    let mut was = open();
    loop {
        std::thread::sleep(Duration::from_millis(500));
        let now = open();
        if now != was {
            was = now;
            let mut o = Out::default();
            o.u32(16).u16(4).u16(if now { 0x4004 } else { 0x4005 }).u32(0).u32(STORAGE);
            if let Err(e) = events.write(&o.0) {
                crate::usb::note(&format!("ficheiros: aviso: {e}"));
            }
        }
    }
}

/// Pedidos de controlo: só o estado e o cancelar, que não têm nada que saber.
fn control(mut ep0: File) {
    let mut b = [0; 12];
    loop {
        match ep0.read(&mut b) {
            Ok(12) if b[8] == 4 => {
                let to_host = b[0] & 0x80 != 0;
                let r = match b[1] {
                    0x67 if to_host => ep0.write(&[4, 0, 0x01, 0x20]),
                    0x64 | 0x66 if !to_host => ep0.read(&mut [0; 64]),
                    // Recusar é responder no sentido contrário
                    _ if to_host => ep0.read(&mut []),
                    _ => ep0.write(&[]),
                };
                let _ = r;
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

fn serve(open: fn() -> bool) {
    let mut last = String::new();
    loop {
        // Cada ligação começa do zero, com os dados já abertos
        while !open() {
            std::thread::sleep(Duration::from_millis(300));
        }
        if let Err(e) = talk(open) {
            if e.to_string() != last {
                last = e.to_string();
                crate::usb::note(&format!("ficheiros: {last}"));
            }
        }
        std::thread::sleep(Duration::from_millis(300));
    }
}

fn talk(open: fn() -> bool) -> io::Result<()> {
    if !fs::read_to_string(crate::part::DATA_READY).is_ok_and(|t| t.trim() == "ok") {
        std::thread::sleep(Duration::from_secs(1));
        return Ok(());
    }
    let (root, trash) = (PathBuf::from(lunar_vault::path("ficheiros")), PathBuf::from(lunar_vault::path("lixo")));
    fs::create_dir_all(&root)?;
    let _ = fs::remove_file(root.join(HALF));
    let pipe = Cable { output: OpenOptions::new().write(true).open(format!("{FFS}/ep1"))?, input: File::open(format!("{FFS}/ep2"))? };
    let mut s = Server::new(pipe, root, trash, open);
    loop {
        s.step()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Cabo a fingir: cada bloco que o computador manda parte-se em pacotes.
    #[derive(Default)]
    struct Fake {
        host: VecDeque<Vec<u8>>,
        sent: Vec<Vec<u8>>,
    }

    impl Pipe for Fake {
        fn get(&mut self, b: &mut [u8]) -> io::Result<usize> {
            let Some(mut m) = self.host.pop_front() else { return Err(io::ErrorKind::UnexpectedEof.into()) };
            let n = m.len().min(b.len());
            b[..n].copy_from_slice(&m[..n]);
            if m.len() > n {
                self.host.push_front(m.split_off(n));
            }
            Ok(n)
        }
        fn put(&mut self, b: &[u8]) -> io::Result<()> {
            self.sent.push(b.to_vec());
            Ok(())
        }
    }

    fn block(kind: u16, op: u16, body: &[u8]) -> Vec<u8> {
        let mut o = Out::default();
        o.u32(12 + body.len() as u32).u16(kind).u16(op).u32(7);
        o.0.extend(body);
        o.0
    }

    /// Um pedido, com dados ou sem eles: (código, parâmetros, dados recebidos).
    fn ask(s: &mut Server<Fake>, op: u16, p: &[u32], data: Option<&[u8]>, split: bool) -> (u16, Vec<u32>, Vec<u8>) {
        s.pipe.sent.clear();
        s.pipe.host.push_back(block(COMMAND, op, &p.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()));
        if let Some(d) = data {
            let b = block(DATA, op, d);
            if split {
                s.pipe.host.push_back(b[..12].to_vec());
                s.pipe.host.push_back(b[12..].to_vec());
            } else {
                s.pipe.host.push_back(b);
            }
        }
        s.step().unwrap();
        while !s.pipe.host.is_empty() {
            s.step().unwrap();
        }
        let all: Vec<u8> = s.pipe.sent.concat();
        let reply = s.pipe.sent.last().unwrap().clone();
        assert_eq!((u16_at(&reply, 4), u32_at(&reply, 8)), (Some(RESPONSE), Some(7)));
        let got = if u16_at(&all, 4) == Some(DATA) {
            let n = u32_at(&all, 0).unwrap() as usize;
            assert_eq!(n, all.len() - reply.len(), "o tamanho anunciado é o que foi");
            all[12..n].to_vec()
        } else {
            vec![]
        };
        (u16_at(&reply, 6).unwrap(), reply[12..].chunks(4).map(|c| u32_at(c, 0).unwrap()).collect(), got)
    }

    fn info(name: &str, kind: u16, size: u32) -> Vec<u8> {
        let mut o = Out::default();
        o.u32(0).u16(kind).u16(0).u32(size).u16(0);
        for _ in 0..6 {
            o.u32(0);
        }
        o.u32(0).u16(0).u32(0).u32(0);
        assert_eq!(o.0.len(), 52);
        o.text(name).text("20260102T030405").text("20260102T030405").u8(0);
        o.0
    }

    fn server(t: &str) -> Server<Fake> {
        let base = std::env::temp_dir().join(format!("lunar-mtp-{t}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("f/Documents")).unwrap();
        fs::write(base.join("f/Documents/olá.txt"), "bom dia").unwrap();
        fs::write(base.join("segredo"), "x").unwrap();
        std::os::unix::fs::symlink("../segredo", base.join("f/atalho")).unwrap();
        Server::new(Fake::default(), base.join("f"), base.join("lixo"), || true)
    }

    fn handles(b: &[u8]) -> Vec<u32> {
        b[4..].chunks(4).map(|c| u32_at(c, 0).unwrap()).collect()
    }

    #[test]
    fn computador_le_escreve_e_apaga() {
        let mut s = server("uso");
        assert_eq!(ask(&mut s, 0x1004, &[], None, false).0, NOT_OPEN);
        assert_eq!(ask(&mut s, 0x1002, &[1], None, false).0, OK);
        // A ligação que aponta para fora não aparece
        let top = handles(&ask(&mut s, 0x1007, &[STORAGE, 0, ROOT], None, false).2);
        assert_eq!(top.len(), 1);
        let docs = top[0];
        let inside = handles(&ask(&mut s, 0x1007, &[STORAGE, 0, docs], None, false).2);
        assert_eq!(ask(&mut s, 0x1009, &[inside[0]], None, false).2, b"bom dia");
        assert_eq!(ask(&mut s, 0x101b, &[inside[0], 4, 99], None, false), (OK, vec![3], b"dia".to_vec()));
        let i = ask(&mut s, 0x1008, &[inside[0]], None, false).2;
        assert_eq!((text_at(&i, 52).unwrap(), u32_at(&i, 38)), ("olá.txt".into(), Some(docs)));
        // Tamanhos à volta do pacote e do bloco, com o cabeçalho junto e à parte
        for split in [false, true] {
            for n in [0, 1, 499, 500, 501, 512, 1024, CHUNK - 12, CHUNK, CHUNK * 3 + 5] {
                let body: Vec<u8> = (0..n).map(|i| (i * 7) as u8).collect();
                let (c, p, _) = ask(&mut s, 0x100c, &[STORAGE, docs], Some(&info("foto.jpg", UNKNOWN, n as u32)), split);
                assert_eq!((c, p[0], p[1]), (OK, STORAGE, docs));
                assert_eq!(ask(&mut s, 0x100d, &[], Some(&body), split).0, OK, "{n} {split}");
                assert_eq!(ask(&mut s, 0x1009, &[p[2]], None, false).2, body, "{n} {split}");
                if n == 500 {
                    assert!(s.pipe.sent[1].is_empty(), "um múltiplo certo acaba com um pacote vazio");
                }
                assert_eq!(fs::metadata(s.root.join("Documents/foto.jpg")).unwrap().modified().unwrap(), unstamp("20260102T030405").unwrap());
                assert_eq!(ask(&mut s, 0x100b, &[p[2]], None, false).0, OK);
                assert_eq!(ask(&mut s, 0x1009, &[p[2]], None, false).0, BAD_HANDLE);
            }
        }
        // Apagar foi para o lixo, com o sítio de onde veio
        assert_eq!(fs::read_dir(&s.trash).unwrap().count(), 20);
        // Mudar o nome de uma pasta não troca os números do que lá está
        let new = Out::default().text("Papéis").0.clone();
        assert_eq!(ask(&mut s, 0x9804, &[inside[0], 0xdc44], Some(&new), false).0, DENIED);
        assert_eq!(ask(&mut s, 0x9804, &[docs, 0xdc07], Some(&new), true).0, OK);
        assert_eq!(ask(&mut s, 0x1009, &[inside[0]], None, false).2, b"bom dia");
        assert!(s.root.join("Papéis/olá.txt").exists());
        assert_eq!(ask(&mut s, 0x1019, &[docs, STORAGE, docs], None, false).0, BAD_PARENT);
        let _ = fs::remove_dir_all(s.root.parent().unwrap());
    }

    #[test]
    fn nao_sai_da_pasta_nem_responde_bloqueado() {
        let mut s = server("seguro");
        ask(&mut s, 0x1002, &[1], None, false);
        for bad in ["../fora", "..", "a/b", ".x", ""] {
            assert_ne!(ask(&mut s, 0x100c, &[STORAGE, ROOT], Some(&info(bad, FOLDER, 0)), false).0, OK, "{bad}");
        }
        let docs = handles(&ask(&mut s, 0x1007, &[STORAGE, 0, ROOT], None, false).2)[0];
        s.open = || false;
        assert_eq!(handles(&ask(&mut s, 0x1004, &[], None, false).2), []);
        for (op, p) in [(0x1005, vec![STORAGE]), (0x1007, vec![STORAGE, 0, ROOT]), (0x1008, vec![docs]), (0x1009, vec![docs]), (0x100b, vec![docs]), (0x9803, vec![docs, 0xdc07])] {
            let r = ask(&mut s, op, &p, None, false);
            assert_eq!((r.0, r.2.len()), (DENIED, 0), "{op:x}");
        }
        assert_eq!(ask(&mut s, 0x100c, &[STORAGE, ROOT], Some(&info("a", FOLDER, 0)), false).0, DENIED);
        assert_eq!(ask(&mut s, 0x100d, &[], Some(&[1; 2000]), false).0, DENIED);
        // Cabo tirado a meio: não fica nada à vista
        s.open = || true;
        ask(&mut s, 0x100c, &[STORAGE, ROOT], Some(&info("meio.bin", UNKNOWN, 5000)), false);
        s.pipe.host.push_back(block(COMMAND, 0x100d, &[]));
        s.pipe.host.push_back(block(DATA, 0x100d, &[1; 5000])[..1024].to_vec());
        assert!(s.step().is_err());
        assert!(!s.root.join("meio.bin").exists() && !s.root.join(HALF).exists());
        let _ = fs::remove_dir_all(s.root.parent().unwrap());
    }

    #[test]
    fn descritores_com_o_tamanho_certo() {
        for b in [descriptors(), strings()] {
            assert_eq!(u32_at(&b, 4), Some(b.len() as u32));
        }
        assert_eq!(descriptors().len(), 12 + 12 + 2 * 30 + 35);
    }
}
