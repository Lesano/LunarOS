//! Ficheiros: pastas, copiar, mover, mudar o nome e lixo. Tudo dentro do
//! cofre; o que demora corre noutro fio.

use crate::apps::{Act, Editor, View};
use crate::draw::Weight::*;
use crate::keyboard::{Extras, Key, Keyboard};
use crate::spring::Glide;
use crate::{lang, short, BG, FG, GRIP, MUTED, SHEET, SURFACE};
use lunar_vault::files::{discard, free_name, hidden, shift, valid};
use std::ffi::CString;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, SystemTime};

/// Pastas que já vêm feitas: nome no disco e nome no ecrã
const STANDARD: [(&str, &str); 5] =
    [("Documents", "Documentos"), ("Downloads", "Transferências"), ("Music", "Músicas"), ("Pictures", "Imagens"), ("Videos", "Vídeos")];
const TOP: f32 = 124.0;
const ROW: f32 = 66.0;
/// Barra de baixo: colar, a seleção ou o que está a correr
const BAR: f32 = 72.0;
/// Do texto só se mostra isto
const TEXT_MAX: u64 = 64 * 1024;
const TEXT_LEAD: f32 = 23.0;

/// Cópia a meio, na raiz; se o telemóvel se desligar, apaga-se ao voltar
const HALF: &str = ".a-copiar";

const FOLDER: &str = "M3 6h6l2 2.500h10V19H3z";
const PAPER: &str = "M6 3h8l4 4v14H6zM14 3v4h4";
const PHOTO: &str = "M3 5h18v14H3zM3 16l5-5 4 4 3-3 6 6";
const SOUND: &str = "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z";
const FILM: &str = "M3 5h18v14H3zM10 9l5 3-5 3z";
const BIN: &str = "M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10.500 11v5M13.500 11v5";
const DOTS: &str = "M12 5.500v.1M12 12v.1M12 18.500v.1";
const COPY: &str = "M9 9h11v11H9zM5 15H4V4h11v1";
const MOVE: &str = "M4 12h15M13 6l6 6-6 6";
const TICK: &str = "M5 12l5 5 9-10";
const CROSS: &str = "M6 6l12 12M18 6L6 18";

/// O que se pode tocar aqui.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Do {
    Row(u16),
    More(u16),
    Trash,
    Read,
    /// Abre a fotografia na Galeria
    Look,
    Rename,
    Copy,
    Move,
    Bin,
    Paste,
    /// Larga o que estava para colar, ou pára o que está a correr
    Stop,
    Restore,
    Empty,
    Yes,
    Hush,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Entry {
    path: PathBuf,
    dir: bool,
    /// Bytes ou, numa pasta, quantas coisas tem
    size: u64,
    when: i64,
}

impl Entry {
    fn read(path: PathBuf) -> Option<Self> {
        use std::os::unix::fs::MetadataExt;
        let m = fs::symlink_metadata(&path).ok()?;
        let dir = m.is_dir();
        let size = if dir { fs::read_dir(&path).map_or(0, |d| d.flatten().filter(|e| !hidden(&e.path())).count() as u64) } else { m.len() };
        Some(Self { path, dir, size, when: m.mtime() })
    }

    fn name(&self) -> String {
        name(&self.path)
    }

    fn icon(&self) -> &'static str {
        if self.dir {
            return FOLDER;
        }
        match ending(&self.path).as_str() {
            "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" => PHOTO,
            "mp3" | "ogg" | "wav" | "flac" | "m4a" | "opus" => SOUND,
            "mp4" | "mkv" | "webm" | "mov" | "3gp" => FILM,
            _ => PAPER,
        }
    }

    fn about(&self) -> String {
        match (self.dir, self.size) {
            (true, 0) => lang::tr("Vazia").into_owned(),
            (true, 1) => lang::tr("1 item").into_owned(),
            (true, n) => lang::tr(&format!("{n} itens")).into_owned(),
            (false, n) => format!("{} · {}", bytes(n), date(self.when)),
        }
    }
}

fn name(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn ending(p: &Path) -> String {
    p.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}

fn bytes(n: u64) -> String {
    let (k, unit) = match n {
        0..=999 => return format!("{n} B"),
        1_000..=999_999 => (1e3, "kB"),
        1_000_000..=999_999_999 => (1e6, "MB"),
        _ => (1e9, "GB"),
    };
    let x = n as f64 / k;
    let t = if x < 10.0 { format!("{x:.1} {unit}") } else { format!("{x:.0} {unit}") };
    if lang::english() { t } else { t.replace('.', ",") }
}

fn date(t: i64) -> String {
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    };
    format!("{:02}/{:02}/{} {:02}:{:02}", tm.tm_mday, tm.tm_mon + 1, tm.tm_year + 1900, tm.tm_hour, tm.tm_min)
}

/// Pastas primeiro, e depois por nome sem ligar a maiúsculas.
fn list(dir: &Path) -> Vec<Entry> {
    let all = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut v: Vec<Entry> = all.filter(|p| !hidden(p)).filter_map(Entry::read).collect();
    v.sort_by_cached_key(|e| (!e.dir, e.name().to_lowercase(), e.name()));
    v
}

fn erase(p: &Path) -> io::Result<()> {
    if fs::symlink_metadata(p)?.is_dir() { fs::remove_dir_all(p) } else { fs::remove_file(p) }
}

// --- O que demora ----------------------------------------------------------

#[derive(Default)]
struct Meter {
    total: AtomicU64,
    done: AtomicU64,
    stop: AtomicBool,
}

impl Meter {
    fn weigh(&self, p: &Path) -> io::Result<()> {
        let m = fs::symlink_metadata(p)?;
        if m.is_dir() {
            for e in fs::read_dir(p)? {
                self.weigh(&e?.path())?;
            }
        }
        self.total.fetch_add(if m.is_file() { m.len() } else { 0 }, Relaxed);
        Ok(())
    }

    fn halted(&self) -> io::Result<()> {
        if self.stop.load(Relaxed) { Err(io::Error::from(io::ErrorKind::Interrupted)) } else { Ok(()) }
    }

    fn copy(&self, from: &Path, to: &Path) -> io::Result<()> {
        self.halted()?;
        let m = fs::symlink_metadata(from)?;
        if m.is_symlink() {
            return std::os::unix::fs::symlink(fs::read_link(from)?, to);
        }
        if m.is_dir() {
            fs::create_dir(to)?;
            for e in fs::read_dir(from)? {
                let e = e?;
                self.copy(&e.path(), &to.join(e.file_name()))?;
            }
        } else if m.is_file() {
            let (mut a, mut b) = (File::open(from)?, File::create_new(to)?);
            let mut buf = vec![0; 256 * 1024];
            loop {
                self.halted()?;
                let n = a.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                b.write_all(&buf[..n])?;
                self.done.fetch_add(n as u64, Relaxed);
            }
            b.sync_all()?;
        } else {
            return Err(io::Error::from(io::ErrorKind::Unsupported));
        }
        File::open(to)?.set_times(fs::FileTimes::new().set_modified(m.modified()?))
    }

    /// Copia para um nome escondido, que só fica à vista depois de completo.
    fn bring(&self, from: &Path, dir: &Path, root: &Path) -> io::Result<()> {
        let is_dir = fs::symlink_metadata(from)?.is_dir();
        let tmp = root.join(HALF);
        if fs::symlink_metadata(&tmp).is_ok() {
            erase(&tmp)?;
        }
        let r = self.copy(from, &tmp).and_then(|_| shift(&tmp, &free_name(dir, &name(from), is_dir)));
        if r.is_err() && tmp.exists() {
            let _ = erase(&tmp);
        }
        r
    }
}

struct Job {
    label: &'static str,
    meter: Arc<Meter>,
    run: JoinHandle<io::Result<()>>,
}

impl Job {
    fn new(label: &'static str, f: impl FnOnce(&Meter) -> io::Result<()> + Send + 'static) -> Self {
        let meter = Arc::new(Meter::default());
        let m = meter.clone();
        Self { label, meter, run: std::thread::spawn(move || f(&m)) }
    }

    fn part(&self) -> f32 {
        let (d, t) = (self.meter.done.load(Relaxed), self.meter.total.load(Relaxed));
        if t == 0 { 0.0 } else { (d as f32 / t as f32).min(1.0) }
    }
}

// --- Lixo ------------------------------------------------------------------

/// O que está no lixo, do mais recente para o mais antigo.
fn trashed(trash: &Path) -> Vec<Entry> {
    let mut slots: Vec<PathBuf> = fs::read_dir(trash).into_iter().flatten().flatten().map(|e| e.path()).collect();
    slots.sort_by(|a, b| b.cmp(a));
    slots.iter().flat_map(|s| list(s)).collect()
}

fn put_back(root: &Path, p: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStringExt;
    let slot = p.parent().ok_or(io::ErrorKind::NotFound)?;
    let from = PathBuf::from(std::ffi::OsString::from_vec(fs::read(slot.join(".origem"))?));
    // Só nomes simples: o ficheiro não pode mandar para fora da pasta
    let safe = from.components().all(|c| matches!(c, std::path::Component::Normal(_)));
    let dir = from.parent().filter(|_| safe).map_or(root.to_path_buf(), |d| root.join(d));
    fs::create_dir_all(&dir)?;
    shift(p, &free_name(&dir, &name(p), fs::symlink_metadata(p)?.is_dir()))?;
    fs::remove_dir_all(slot)
}

// --- A app -----------------------------------------------------------------

/// O que se está a perguntar ou a mostrar.
pub enum Page {
    Folder(PathBuf),
    Info(Entry),
    /// Nome novo para isto ou, sem nada, para uma pasta nova
    Name(Option<PathBuf>, Editor, Keyboard),
    Text(PathBuf, Editor),
    Trash,
    /// Coisa que está no lixo
    Lost(Entry),
    Empty,
}

pub struct Files {
    root: PathBuf,
    trash: PathBuf,
    /// Da raiz até à página à vista, cada uma com o quanto deslizou
    stack: Vec<(Page, f32)>,
    list: Vec<Entry>,
    lost: usize,
    chosen: Vec<PathBuf>,
    /// À espera de ser colado: o quê, e se é para mover
    held: Option<(Vec<PathBuf>, bool)>,
    job: Option<Job>,
    /// Última percentagem desenhada
    shown: u32,
    message: &'static str,
    /// Quando se viu a pasta pela última vez, e a data que ela tinha
    seen: (Instant, Option<SystemTime>),
    scroll: Glide,
    grabbed: f32,
    finger: bool,
    /// Até onde a página desliza
    most: f32,
}

impl Default for Files {
    fn default() -> Self {
        Self::at("/run/ficheiros".into(), "/run/lixo".into())
    }
}

impl Files {
    fn at(root: PathBuf, trash: PathBuf) -> Self {
        Self {
            stack: vec![(Page::Folder(root.clone()), 0.0)],
            root,
            trash,
            list: Vec::new(),
            lost: 0,
            chosen: Vec::new(),
            held: None,
            job: None,
            shown: 0,
            message: "",
            seen: (Instant::now(), None),
            scroll: Glide::new(7.0, 0.3),
            grabbed: 0.0,
            finger: false,
            most: 0.0,
        }
    }

    pub fn open(&mut self) {
        if crate::settings::storage() {
            let (root, trash) = (crate::settings::place("ficheiros"), crate::settings::place("lixo"));
            if root != self.root {
                *self = Self::at(root, trash);
            }
        }
        if !self.root.exists() {
            for (dir, _) in STANDARD {
                if let Err(e) = fs::create_dir_all(self.root.join(dir)) {
                    eprintln!("[ui] ficheiros: {e}");
                }
            }
        }
        let half = self.root.join(HALF);
        if self.job.is_none() && fs::symlink_metadata(&half).is_ok() {
            let _ = erase(&half);
        }
        self.load();
    }

    /// Antes de desligar: pára o que estiver a correr, sem deixar restos.
    pub fn halt(&mut self) {
        if let Some(j) = self.job.take() {
            j.meter.stop.store(true, Relaxed);
            let _ = j.run.join();
        }
    }

    /// Volta à raiz na próxima vez; o que está a correr continua.
    pub fn reset(&mut self) {
        self.stack = vec![(Page::Folder(self.root.clone()), 0.0)];
        (self.held, self.message) = (None, "");
        self.chosen.clear();
        self.scroll.set(0.0);
    }

    fn load(&mut self) {
        // Pastas que entretanto desapareceram
        while self.stack.len() > 1 && matches!(&self.stack.last().unwrap().0, Page::Folder(d) if !d.is_dir()) {
            self.stack.pop();
        }
        self.seen = (Instant::now(), self.stamp());
        self.lost = fs::read_dir(&self.trash).map_or(0, |d| d.count());
        match &self.page() {
            Page::Folder(d) => self.list = list(d),
            Page::Trash => self.list = trashed(&self.trash),
            _ => {}
        }
        self.chosen.retain(|p| self.list.iter().any(|e| e.path == *p));
    }

    /// Data da pasta à vista: muda quando entra ou sai alguma coisa.
    fn stamp(&self) -> Option<SystemTime> {
        if let Page::Folder(d) = self.page() { fs::metadata(d).ok()?.modified().ok() } else { None }
    }

    fn page(&self) -> &Page {
        &self.stack.last().expect("há sempre a raiz").0
    }

    /// Pasta onde se está, mesmo com outra página por cima.
    fn here(&self) -> PathBuf {
        self.stack.iter().rev().find_map(|p| if let Page::Folder(d) = &p.0 { Some(d.clone()) } else { None }).unwrap_or(self.root.clone())
    }

    fn push(&mut self, p: Page) {
        self.stack.last_mut().expect("há sempre a raiz").1 = self.scroll.x;
        self.stack.push((p, 0.0));
        self.scroll.set(0.0);
        self.message = "";
        self.load();
    }

    /// Tira a página de cima e devolve-a, para a poder repor.
    fn pop(&mut self) -> Option<(Page, f32)> {
        if self.stack.len() < 2 {
            return None;
        }
        let mut was = self.stack.pop()?;
        was.1 = self.scroll.x;
        self.scroll.set(self.stack.last().map_or(0.0, |p| p.1));
        self.message = "";
        self.load();
        Some(was)
    }

    pub fn depth(&self) -> u8 {
        (self.stack.len() - 1).min(250) as u8
    }

    pub fn choosing(&self) -> bool {
        !self.chosen.is_empty()
    }

    /// O dedo espreita a página de trás.
    pub fn peek(&mut self) -> Option<(Page, f32)> {
        if self.choosing() { None } else { self.pop() }
    }

    pub fn restore(&mut self, (page, x): (Page, f32)) {
        self.push(page);
        self.scroll.set(x);
    }

    // --- Deslizar ---

    /// O dedo pousou. Devolve se a lista ia a correr: aí o toque só a pára.
    pub fn grab(&mut self) -> bool {
        let ran = self.scroll.moving && self.scroll.speed().abs() > 40.0;
        (self.grabbed, self.finger) = (self.scroll.x, true);
        self.scroll.set(self.scroll.x);
        ran
    }

    pub fn drag(&mut self, dy: f32) {
        // Um dedo a tremer não desliza nada
        let to = self.grabbed - dy.signum() * (dy.abs() - 8.0).max(0.0);
        // Nas pontas cede, mas a custo
        let over = to - to.clamp(0.0, self.most);
        self.scroll.hold(to - over * 0.65);
    }

    pub fn release(&mut self) {
        self.finger = false;
        let to = self.scroll.x + self.scroll.speed() / self.scroll.pace;
        self.scroll.go(to.clamp(0.0, self.most));
    }

    // --- Trabalhos ---

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// Devolve se há algo novo a mostrar.
    pub fn tick(&mut self, dt: f32) -> bool {
        let mut new = self.scroll.tick(dt);
        // O computador pode ter mexido aqui pelo cabo
        if !self.finger && !self.scroll.moving && self.seen.0.elapsed() > Duration::from_secs(1) {
            self.seen.0 = Instant::now();
            if self.seen.1 != self.stamp() {
                self.load();
                new = true;
            }
        }
        if let Some(j) = &self.job {
            if j.run.is_finished() {
                let r = self.job.take().unwrap().run.join().unwrap_or_else(|_| Err(io::ErrorKind::Other.into()));
                self.tell(r);
                self.load();
                return true;
            }
            let now = (j.part() * 200.0) as u32;
            new |= now != self.shown;
            self.shown = now;
        }
        new
    }

    fn tell(&mut self, r: io::Result<()>) {
        self.message = match r {
            Ok(()) => "",
            Err(e) => {
                eprintln!("[ui] ficheiros: {e}");
                match e.kind() {
                    io::ErrorKind::Interrupted => "Parado a meio",
                    io::ErrorKind::StorageFull => "Não há espaço que chegue",
                    io::ErrorKind::NotFound => "Já lá não está",
                    io::ErrorKind::AlreadyExists => "Já existe uma coisa com esse nome",
                    _ => "Não deu para fazer isso",
                }
            }
        };
    }

    fn paste(&mut self) {
        let (dir, Some((what, moving))) = (self.here(), self.held.take()) else { return };
        if what.iter().any(|p| dir.starts_with(p)) {
            self.message = "Uma pasta não cabe dentro dela própria";
            return;
        }
        if moving {
            let go = |p: &PathBuf| {
                if p.parent() == Some(&dir) {
                    return Ok(());
                }
                shift(p, &free_name(&dir, &name(p), fs::symlink_metadata(p)?.is_dir()))
            };
            let r = what.iter().try_for_each(go);
            self.tell(r);
            return self.load();
        }
        let root = self.root.clone();
        self.job = Some(Job::new("A copiar", move |m| {
            what.iter().try_for_each(|p| m.weigh(p))?;
            what.iter().try_for_each(|p| m.bring(p, &dir, &root))
        }));
    }

    /// Aquilo em que se vai mexer: a seleção ou a coisa aberta.
    fn target(&self) -> Vec<PathBuf> {
        match self.page() {
            Page::Info(e) | Page::Lost(e) => vec![e.path.clone()],
            _ => self.chosen.clone(),
        }
    }

    /// Acabou de se mexer: volta à lista, sem seleção.
    fn back_to_list(&mut self) {
        self.chosen.clear();
        if matches!(self.page(), Page::Info(_) | Page::Lost(_)) {
            let _ = self.pop();
        }
        self.load();
    }

    pub fn holds(&self) -> bool {
        matches!(self.page(), Page::Folder(_))
    }

    pub fn moving(&self) -> bool {
        self.scroll.moving
    }

    /// Toque longo: começa a seleção. Devolve se pegou nalguma coisa.
    pub fn hold(&mut self, a: Act) -> bool {
        let (Act::File(Do::Row(i)), Page::Folder(_)) = (a, self.page()) else { return false };
        self.choose(i as usize);
        true
    }

    fn choose(&mut self, i: usize) {
        let Some(e) = self.list.get(i) else { return };
        match self.chosen.iter().position(|p| *p == e.path) {
            Some(at) => drop(self.chosen.remove(at)),
            None => self.chosen.push(e.path.clone()),
        }
    }

    pub fn act(&mut self, a: Act, time: Duration) {
        match a {
            Act::Back if self.choosing() => self.chosen.clear(),
            Act::Back => drop(self.pop()),
            Act::New => self.push(Page::Name(None, Editor::default(), Keyboard::new("OK", Extras::Accents))),
            Act::Key(k) => self.key(k, time),
            Act::File(d) => self.file(d),
            _ => {}
        }
    }

    fn file(&mut self, d: Do) {
        self.message = "";
        match d {
            Do::Row(i) if self.choosing() => self.choose(i as usize),
            Do::Row(i) | Do::More(i) => {
                let Some(e) = self.list.get(i as usize).cloned() else { return };
                let page = match self.page() {
                    Page::Trash => Page::Lost(e),
                    _ if e.dir && matches!(d, Do::Row(_)) => Page::Folder(e.path),
                    _ => Page::Info(e),
                };
                self.push(page);
            }
            Do::Trash => self.push(Page::Trash),
            Do::Read => {
                let Page::Info(e) = self.page() else { return };
                let path = e.path.clone();
                let mut raw = Vec::new();
                match File::open(&path).and_then(|f| f.take(TEXT_MAX).read_to_end(&mut raw)) {
                    Ok(_) if raw.contains(&0) => self.message = "Isto não é texto",
                    Ok(_) => self.push(Page::Text(path, Editor::new(String::from_utf8_lossy(&raw).replace('\r', "").replace('\t', "    ")))),
                    Err(e) => self.tell(Err(e)),
                }
            }
            Do::Rename => {
                let Some(p) = self.target().pop() else { return };
                let e = Editor::new(name(&p));
                self.push(Page::Name(Some(p), e, Keyboard::new("OK", Extras::Accents)));
            }
            Do::Copy | Do::Move => {
                self.held = Some((self.target(), d == Do::Move));
                self.back_to_list();
            }
            Do::Bin => {
                let r = self.target().iter().try_for_each(|p| discard(&self.trash, &self.root, p));
                self.back_to_list();
                self.tell(r);
            }
            Do::Paste if self.job.is_none() => self.paste(),
            Do::Stop => match &self.job {
                Some(j) => j.meter.stop.store(true, Relaxed),
                None => self.held = None,
            },
            Do::Restore => {
                let r = self.target().iter().try_for_each(|p| put_back(&self.root, p));
                self.back_to_list();
                self.tell(r);
            }
            Do::Empty => self.push(Page::Empty),
            Do::Yes if self.job.is_none() => {
                let trash = self.trash.clone();
                let _ = self.pop();
                self.job = Some(Job::new("A esvaziar", move |_| fs::remove_dir_all(trash)));
            }
            _ => {}
        }
    }

    fn key(&mut self, k: Key, time: Duration) {
        let here = self.here();
        let Some((Page::Name(what, e, board), _)) = self.stack.last_mut() else { return };
        let Some((k, _)) = board.press(k, time) else { return };
        if k != Key::Enter {
            self.message = "";
            return e.key(k);
        }
        let new = e.text.trim().to_string();
        if !valid(&new) {
            self.message = "Esse nome não serve";
            return;
        }
        let to = here.join(&new);
        let r = match &what {
            Some(p) if *p == to => Ok(()),
            Some(p) => shift(p, &to),
            None => fs::create_dir(&to),
        };
        if r.is_ok() {
            let _ = self.pop();
            // Os dados da coisa mudaram com o nome
            self.back_to_list();
        }
        self.tell(r);
    }

    /// Fotografia nos detalhes, para a Galeria a abrir.
    pub fn picture(&self) -> Option<PathBuf> {
        match self.page() {
            Page::Info(e) if !e.dir && crate::picture::known(&e.path) => Some(e.path.clone()),
            _ => None,
        }
    }

    pub fn keyboard(&mut self) -> Option<&mut Keyboard> {
        match self.stack.last_mut() {
            Some((Page::Name(_, _, k), _)) => Some(k),
            _ => None,
        }
    }

    // --- Desenho ---

    /// Nome de uma pasta no ecrã: as que já vêm feitas traduzem-se.
    fn label(&self, p: &Path) -> String {
        if p == self.root {
            return lang::tr("Ficheiros").into_owned();
        }
        let n = name(p);
        match STANDARD.iter().find(|s| s.0 == n && p.parent() == Some(&self.root)) {
            Some(s) => lang::tr(s.1).into_owned(),
            None => n,
        }
    }

    pub fn draw(&mut self, v: &mut View) {
        let (x, folder) = (self.scroll.x, matches!(self.page(), Page::Folder(_)));
        let bar = folder && (self.choosing() || self.held.is_some() || self.job.is_some());
        let bottom = v.h - 40.0 - if bar { BAR } else { 0.0 };
        // Primeiro o que fica por cima: o toque é de quem está à frente
        let head = self.header(v);
        if bar {
            self.bar_zones(v, bottom);
        }
        let end = match self.page() {
            Page::Folder(_) | Page::Trash => self.rows(v, x, bottom),
            Page::Info(e) | Page::Lost(e) => {
                self.info(v, e);
                0.0
            }
            Page::Text(_, e) => text(v, e, x, bottom),
            Page::Name(_, e, board) => {
                let w = e.text.chars().map(v.c.measure(20.0)).sum::<f32>();
                v.c.rect(24.0, 150.0, 342.0, 60.0, 20.0, SURFACE);
                // Um nome comprido mostra o fim, que é onde se escreve
                let left = (42.0f32).min(42.0 + 300.0 - w);
                v.c.raw(&e.text, left, 180.0, 0.0, 20.0, Regular, 0.0, FG);
                v.c.rect(0.0, 150.0, 24.0, 60.0, 0.0, SHEET);
                v.c.rect(left + w + 1.0, 168.0, 2.0, 24.0, 1.0, crate::theme::color(4));
                for (key, r) in board.zones(v.h) {
                    v.zone(r, Act::Key(key));
                }
                0.0
            }
            Page::Empty => {
                v.c.icon(BIN, 171.0, v.h / 2.0 - 150.0, 48.0, MUTED);
                v.c.text("Apagar tudo o que está no lixo?", 195.0, v.h / 2.0 - 60.0, 0.5, 19.0, SemiBold, 0.0, FG);
                v.c.text("Não há forma de recuperar", 195.0, v.h / 2.0 - 30.0, 0.5, 14.0, Regular, 0.0, MUTED);
                v.button(40.0, v.h / 2.0 + 20.0, 310.0, "Apagar de vez", true, Act::File(Do::Yes));
                0.0
            }
        };
        // Com o dedo em qualquer sítio se desliza; as teclas não precisam
        if !matches!(self.page(), Page::Name(..)) {
            v.zone([0.0, TOP - 4.0, 390.0, bottom - TOP + 4.0], Act::File(Do::Hush));
        }
        // Aqui marcou-se primeiro o que está à frente; quem procura vê do fim
        v.zones.reverse();
        // O que passou para trás do cabeçalho
        v.c.rect(0.0, 44.0, 390.0, TOP - 48.0, 0.0, SHEET);
        self.title(v, &head);
        if bar {
            v.c.rect(0.0, bottom, 390.0, v.h - bottom, 0.0, SHEET);
            self.bar(v, bottom);
        } else if !self.message.is_empty() {
            let y = if let Page::Name(..) = self.page() { 236.0 } else { v.h - 62.0 };
            v.c.rect(24.0, y - 21.0, 342.0, 42.0, 21.0, 0x24252c);
            v.c.text(self.message, 195.0, y, 0.5, 14.0, SemiBold, 0.0, FG);
        }
        self.most = (end - (bottom - TOP)).max(0.0);
        // A lista encolheu: não se fica a olhar para o vazio
        if !self.scroll.moving && !self.finger && self.scroll.x > self.most {
            self.scroll.set(self.most);
        }
    }

    /// Zonas do cabeçalho; devolve o título.
    fn header(&self, v: &mut View) -> String {
        if self.choosing() || self.depth() > 0 {
            v.zone([0.0, 60.0, 270.0, 56.0], Act::Back);
        }
        match self.page() {
            Page::Folder(_) if self.choosing() => {}
            Page::Folder(_) => v.zone([310.0, 56.0, 80.0, 64.0], Act::New),
            Page::Trash if !self.list.is_empty() && self.job.is_none() => v.zone([310.0, 56.0, 80.0, 64.0], Act::File(Do::Empty)),
            _ => {}
        }
        v.zone([0.0, 44.0, 390.0, TOP - 48.0], Act::File(Do::Hush));
        match self.page() {
            Page::Folder(_) if self.chosen.len() == 1 => lang::tr("1 escolhido").into_owned(),
            Page::Folder(_) if self.choosing() => lang::tr(&format!("{} escolhidos", self.chosen.len())).into_owned(),
            Page::Folder(d) => self.label(d),
            Page::Info(_) | Page::Lost(_) => lang::tr("Detalhes").into_owned(),
            Page::Name(None, ..) => lang::tr("Pasta nova").into_owned(),
            Page::Name(..) => lang::tr("Mudar o nome").into_owned(),
            Page::Text(p, _) => name(p),
            Page::Trash | Page::Empty => lang::tr("Lixo").into_owned(),
        }
    }

    fn title(&self, v: &mut View, t: &str) {
        if self.choosing() {
            v.c.icon(CROSS, 18.0, 76.0, 24.0, FG);
            v.c.raw(t, 52.0, 88.0, 0.0, 22.0, Bold, 0.0, FG);
            return;
        }
        if self.depth() == 0 {
            v.c.raw(t, 24.0, 88.0, 0.0, 34.0, Bold, 0.0, FG);
        } else {
            v.c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
            v.c.raw(&short(t, 22), 52.0, 88.0, 0.0, 22.0, Bold, 0.0, FG);
        }
        match self.page() {
            Page::Folder(_) => {
                v.c.rect(326.0, 66.0, 44.0, 44.0, 22.0, FG);
                v.c.icon("M12 5v14M5 12h14", 337.0, 77.0, 22.0, BG);
            }
            Page::Trash if !self.list.is_empty() && self.job.is_none() => v.c.icon(BIN, 340.0, 76.0, 24.0, FG),
            _ => {}
        }
    }

    /// Lista de coisas; devolve a altura toda.
    fn rows(&self, v: &mut View, x: f32, bottom: f32) -> f32 {
        let trash = matches!(self.page(), Page::Trash);
        let root = self.depth() == 0;
        if self.list.is_empty() && !root {
            let (t, icon) = if trash { ("O lixo está vazio", BIN) } else { ("Pasta vazia", FOLDER) };
            v.c.icon(icon, 173.0, v.h / 2.0 - 70.0, 44.0, GRIP);
            v.c.text(t, 195.0, v.h / 2.0, 0.5, 15.0, Regular, 0.0, MUTED);
        }
        let first = ((x - ROW) / ROW).max(0.0) as usize;
        for (i, e) in self.list.iter().enumerate().skip(first) {
            let y = TOP + i as f32 * ROW - x;
            if y > bottom {
                break;
            }
            let on = self.chosen.contains(&e.path);
            v.c.rect(16.0, y, 358.0, ROW - 6.0, 20.0, if on { 0x34353f } else { SURFACE });
            let hex = if e.dir { crate::theme::accent() } else { MUTED };
            if on {
                v.c.rect(28.0, y + 12.0, 36.0, 36.0, 18.0, crate::theme::accent());
                v.c.icon(TICK, 35.0, y + 19.0, 22.0, BG);
            } else {
                v.c.icon(e.icon(), 34.0, y + 18.0, 24.0, hex);
            }
            v.c.raw(&short(&self.label(&e.path), 27), 76.0, y + 21.0, 0.0, 16.0, SemiBold, 0.0, FG);
            v.c.raw(&e.about(), 76.0, y + 42.0, 0.0, 12.5, Regular, 0.0, MUTED);
            // Só o que se vê se pode tocar
            let (a, b) = (y.max(TOP - 4.0), (y + ROW).min(bottom));
            if b > a {
                if !trash && !self.choosing() {
                    v.c.icon(DOTS, 338.0, y + 18.0, 24.0, MUTED);
                    v.zone([326.0, a, 64.0, b - a], Act::File(Do::More(i as u16)));
                }
                v.zone([16.0, a, 358.0, b - a], Act::File(Do::Row(i as u16)));
            }
        }
        let mut end = self.list.len() as f32 * ROW;
        if root {
            let y = TOP + end + 8.0 - x;
            end += ROW + 50.0;
            if y < bottom {
                v.c.rect(16.0, y, 358.0, ROW - 6.0, 20.0, SURFACE);
                v.c.icon(BIN, 34.0, y + 18.0, 24.0, MUTED);
                v.c.text("Lixo", 76.0, y + 30.0, 0.0, 16.0, SemiBold, 0.0, FG);
                if self.lost > 0 {
                    v.c.raw(&self.lost.to_string(), 350.0, y + 30.0, 1.0, 14.0, Regular, 0.0, MUTED);
                }
                let (a, b) = (y.max(TOP - 4.0), (y + ROW).min(bottom));
                if b > a && !self.choosing() {
                    v.zone([16.0, a, 358.0, b - a], Act::File(Do::Trash));
                }
                if let Some(free) = space(&self.root) {
                    v.c.text(&format!("{} livres", bytes(free)), 195.0, y + ROW + 18.0, 0.5, 13.0, Regular, 0.0, MUTED);
                }
            }
        }
        end
    }

    fn info(&self, v: &mut View, e: &Entry) {
        v.c.rect(16.0, TOP, 358.0, 150.0, 24.0, SURFACE);
        v.c.icon(e.icon(), 36.0, TOP + 24.0, 36.0, if e.dir { crate::theme::accent() } else { FG });
        v.c.raw(&short(&self.label(&e.path), 25), 88.0, TOP + 42.0, 0.0, 18.0, SemiBold, 0.0, FG);
        let kind = if e.dir { e.about() } else { bytes(e.size) };
        v.c.raw(&kind, 36.0, TOP + 90.0, 0.0, 14.0, Regular, 0.0, MUTED);
        v.c.raw(&date(e.when), 36.0, TOP + 116.0, 0.0, 14.0, Regular, 0.0, MUTED);
        let all: &[(&str, &str, Do)] = match self.page() {
            Page::Lost(_) => &[("M4 12a8 8 0 1 0 3-6.200M4 4v5h5", "Recuperar", Do::Restore)],
            _ => &[
                if crate::picture::known(&e.path) { (PHOTO, "Ver na Galeria", Do::Look) } else { (PAPER, "Ler como texto", Do::Read) },
                ("M4 20l1-4L16 5l3 3L8 19z", "Mudar o nome", Do::Rename),
                (COPY, "Copiar", Do::Copy),
                (MOVE, "Mover", Do::Move),
                (BIN, "Enviar para o lixo", Do::Bin),
            ],
        };
        for (i, (icon, t, a)) in all.iter().filter(|a| !matches!(a.2, Do::Read | Do::Look) || !e.dir).enumerate() {
            let y = TOP + 166.0 + i as f32 * 62.0;
            v.c.rect(16.0, y, 358.0, 56.0, 20.0, SURFACE);
            v.c.icon(icon, 34.0, y + 16.0, 24.0, FG);
            v.c.text(t, 76.0, y + 28.0, 0.0, 16.0, SemiBold, 0.0, FG);
            v.zone([16.0, y, 358.0, 60.0], Act::File(*a));
        }
    }

    fn bar_zones(&self, v: &mut View, y: f32) {
        let mut z = |x: f32, w: f32, a| v.zone([x, y, w, BAR], Act::File(a));
        if self.choosing() {
            z(0.0, 130.0, Do::Copy);
            z(130.0, 130.0, Do::Move);
            z(260.0, 130.0, Do::Bin);
        } else {
            z(300.0, 90.0, Do::Stop);
            z(0.0, 300.0, if self.job.is_some() { Do::Hush } else { Do::Paste });
        }
    }

    fn bar(&self, v: &mut View, y: f32) {
        if self.choosing() {
            for (i, (icon, t)) in [(COPY, "Copiar"), (MOVE, "Mover"), (BIN, "Lixo")].iter().enumerate() {
                let x = 65.0 + i as f32 * 130.0;
                v.c.icon(icon, x - 12.0, y + 12.0, 24.0, FG);
                v.c.text(t, x, y + 52.0, 0.5, 13.0, SemiBold, 0.0, FG);
            }
            return;
        }
        v.c.rect(16.0, y + 8.0, 358.0, 56.0, 28.0, 0x24252c);
        v.c.icon(CROSS, 330.0, y + 24.0, 24.0, MUTED);
        if let Some(j) = &self.job {
            v.c.text(j.label, 40.0, y + 29.0, 0.0, 15.0, SemiBold, 0.0, FG);
            v.c.rect(40.0, y + 45.0, 270.0, 5.0, 2.5, GRIP);
            v.c.rect(40.0, y + 45.0, (270.0 * j.part()).max(5.0), 5.0, 2.5, crate::theme::accent());
        } else if let Some((what, moving)) = &self.held {
            v.c.text(if *moving { "Mover para aqui" } else { "Colar aqui" }, 40.0, y + 28.0, 0.0, 16.0, SemiBold, 0.0, crate::theme::accent());
            let t = if let [one] = &what[..] { short(&name(one), 30) } else { lang::tr(&format!("{} itens", what.len())).into_owned() };
            v.c.raw(&t, 40.0, y + 47.0, 0.0, 12.5, Regular, 0.0, MUTED);
        }
    }
}

fn text(v: &mut View, e: &Editor, x: f32, bottom: f32) -> f32 {
    let lines = e.wrap(v.c.measure(15.0), 342.0);
    let first = ((x - TEXT_LEAD) / TEXT_LEAD).max(0.0) as usize;
    for (i, &(a, b)) in lines.iter().enumerate().skip(first) {
        let y = TOP + 16.0 + i as f32 * TEXT_LEAD - x;
        if y > bottom {
            break;
        }
        v.c.raw(&e.text[a..b], 24.0, y, 0.0, 15.0, Regular, 0.0, FG);
    }
    lines.len() as f32 * TEXT_LEAD + 40.0
}

/// Bytes livres onde está `dir`.
fn space(dir: &Path) -> Option<u64> {
    let c = CString::new(dir.as_os_str().as_encoded_bytes()).ok()?;
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    (unsafe { libc::statvfs(c.as_ptr(), &mut s) } == 0).then(|| s.f_bavail as u64 * s.f_frsize as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pasta só para este teste, com uma app lá dentro.
    fn app(t: &str) -> Files {
        let base = std::env::temp_dir().join(format!("lunar-ficheiros-{t}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("f/Documents/sub")).unwrap();
        fs::write(base.join("f/Documents/a.txt"), "olá").unwrap();
        fs::write(base.join("f/Documents/sub/b.bin"), vec![7; 700_000]).unwrap();
        let mut f = Files::at(base.join("f"), base.join("lixo"));
        f.load();
        f
    }

    fn row(f: &mut Files, n: &str) -> Do {
        Do::Row(f.list.iter().position(|e| e.name() == n).unwrap_or_else(|| panic!("falta {n}")) as u16)
    }

    fn finish(f: &mut Files) {
        while f.busy() {
            f.tick(0.0);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn write(f: &mut Files, t: &str) {
        if let Some((Page::Name(_, e, _), _)) = f.stack.last_mut() {
            *e = Editor::new(t.into());
        }
        f.act(Act::Key(Key::Enter), Duration::ZERO);
    }

    #[test]
    fn copiar_mover_e_nomes() {
        let mut f = app("copiar");
        let root = f.root.clone();
        let r = row(&mut f, "Documents");
        f.file(r);
        assert_eq!(f.list.iter().map(|e| e.name()).collect::<Vec<_>>(), ["sub", "a.txt"], "pastas primeiro");
        // Copiar para a mesma pasta dá outro nome e não pisa nada
        let r = row(&mut f, "a.txt");
        assert!(f.hold(Act::File(r)));
        f.file(Do::Copy);
        f.file(Do::Paste);
        finish(&mut f);
        assert_eq!(fs::read_to_string(root.join("Documents/a (2).txt")).unwrap(), "olá");
        // Uma pasta inteira, para a raiz
        let r = row(&mut f, "sub");
        f.hold(Act::File(r));
        f.file(Do::Copy);
        f.act(Act::Back, Duration::ZERO);
        f.file(Do::Paste);
        finish(&mut f);
        assert_eq!(fs::read(root.join("sub/b.bin")).unwrap(), vec![7; 700_000]);
        // Não cabe dentro dela própria
        f.held = Some((vec![root.join("sub")], true));
        f.push(Page::Folder(root.join("sub")));
        f.file(Do::Paste);
        assert!(!f.message.is_empty() && root.join("sub/b.bin").exists());
        // Mover
        f.held = Some((vec![root.join("Documents/a.txt")], true));
        f.file(Do::Paste);
        assert!(root.join("sub/a.txt").exists() && !root.join("Documents/a.txt").exists());
        // Mudar o nome não pisa outro, e recusa nomes que fogem da pasta
        let r = row(&mut f, "a.txt");
        f.hold(Act::File(r));
        f.file(Do::Rename);
        write(&mut f, "b.bin");
        assert!(matches!(f.page(), Page::Name(..)) && fs::read(root.join("sub/b.bin")).unwrap().len() == 700_000);
        for bad in ["../x", "", ".x", "a/b"] {
            write(&mut f, bad);
            assert!(matches!(f.page(), Page::Name(..)), "{bad}");
        }
        write(&mut f, "c d.txt");
        assert!(root.join("sub/c d.txt").exists() && matches!(f.page(), Page::Folder(_)));
        // Nada ficou a meio
        assert!(fs::read_dir(&root).unwrap().flatten().all(|e| !hidden(&e.path())));
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn lixo_vai_e_volta() {
        let mut f = app("lixo");
        let root = f.root.clone();
        let r = row(&mut f, "Documents");
        f.file(r);
        let r = row(&mut f, "a.txt");
        f.hold(Act::File(r));
        f.file(Do::Bin);
        assert!(!root.join("Documents/a.txt").exists());
        // Entretanto apareceu outro com o mesmo nome: ficam os dois
        fs::write(root.join("Documents/a.txt"), "novo").unwrap();
        f.act(Act::Back, Duration::ZERO);
        f.file(Do::Trash);
        assert_eq!(f.list.len(), 1);
        f.file(Do::Row(0));
        f.file(Do::Restore);
        assert_eq!(f.message, "");
        assert_eq!(fs::read_to_string(root.join("Documents/a (2).txt")).unwrap(), "olá");
        assert_eq!(fs::read_to_string(root.join("Documents/a.txt")).unwrap(), "novo");
        assert!(f.list.is_empty());
        // Esvaziar apaga só o lixo
        discard(&f.trash, &root, &root.join("Documents/sub")).unwrap();
        f.file(Do::Empty);
        f.file(Do::Yes);
        finish(&mut f);
        assert!(!f.trash.exists() && root.join("Documents/a.txt").exists());
        let _ = fs::remove_dir_all(root.parent().unwrap());
    }

    #[test]
    fn parar_a_copia_nao_deixa_restos() {
        let f = app("parar");
        let m = Meter::default();
        m.stop.store(true, Relaxed);
        assert!(m.bring(&f.root.join("Documents"), &f.root, &f.root).is_err());
        assert_eq!(fs::read_dir(&f.root).unwrap().count(), 1);
        // E a origem que o lixo diz não sai da pasta
        let slot = f.trash.join("1");
        fs::create_dir_all(&slot).unwrap();
        fs::write(slot.join("x"), "x").unwrap();
        fs::write(slot.join(".origem"), "../../fora/x").unwrap();
        put_back(&f.root, &slot.join("x")).unwrap();
        assert!(f.root.join("x").exists());
        let _ = fs::remove_dir_all(f.root.parent().unwrap());
    }
}
