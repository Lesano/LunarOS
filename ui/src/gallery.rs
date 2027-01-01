//! Galeria: as fotografias que há em Ficheiros, das mais novas para as mais
//! antigas. Ler uma demora, por isso lê-se noutro fio e mostra-se ao chegar.

use crate::apps::{Act, View};
use crate::draw::Weight::*;
use crate::picture::{self, Fit};
use crate::spring::Glide;
use crate::{lang, short, theme, wall, FG, MUTED, SHEET, SURFACE};
use lunar_vault::files::{discard, hidden};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};
use tiny_skia::Pixmap;

const TOP: f32 = 124.0;
const COLS: usize = 3;
const GAP: f32 = 3.0;
const SIDE: f32 = (390.0 - GAP * (COLS as f32 - 1.0)) / COLS as f32;
/// Quantas miniaturas se guardam; cada uma ocupa meio MB
const KEEP: usize = 150;
/// Quantas vezes se aproxima
const ZOOM: f32 = 2.5;
/// Fotografias lidas ao mesmo tempo
const HANDS: usize = 2;
/// Miniaturas guardadas no armazenamento, para abrir logo; cada uma são 400 KB
const SAVED: usize = 200;
/// As que ficam na memória com a app fechada: o que se vê ao abrir
const WARM: usize = 24;
/// O que um passo do tempo obriga a fazer.
#[derive(Clone, Copy, PartialEq, PartialOrd)]
pub enum News {
    None,
    /// Mostrar outra imagem, com a página como está
    Frame,
    /// Desenhar a página outra vez
    Page,
}

/// Dois toques com menos do que isto entre eles aproximam
const TWICE: Duration = Duration::from_millis(320);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pic {
    Open(u16),
    /// Na fotografia: mostra ou esconde os botões; dois seguidos aproximam
    Touch,
    Walls,
    /// 0 os dois, 1 bloqueio, 2 início
    Wall(u8),
    Bin,
    Yes,
    Hush,
}

#[derive(Clone, PartialEq)]
struct Item {
    path: PathBuf,
    when: SystemTime,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Size {
    Small,
    Whole,
    Big,
}
type Key = (PathBuf, Size);

/// O que está por cima da fotografia.
#[derive(Clone, Copy, PartialEq)]
enum Over {
    Bare,
    Buttons,
    Walls,
    Bin,
}

struct Open {
    at: usize,
    /// Lugar na fila das fotografias: 2.0 é a terceira
    x: Glide,
    over: Over,
    zoom: bool,
    /// Meio da fotografia aproximada, de 0 a 1
    eye: (f32, f32),
    /// Hora do último toque, contada pelo ecrã: a app pode estar ocupada
    tapped: Option<Duration>,
}

enum Done {
    Image(Key, Option<Pixmap>),
    /// Fundo pronto: para o bloqueio, para o início
    Wall(Option<(bool, bool)>),
}

/// Uma imagem no ecrã, em pontos verdadeiros; sem ela, um quadrado vazio.
struct Shot {
    x: i32,
    y: i32,
    side: i32,
    pm: Option<Arc<Pixmap>>,
}

struct Film {
    all: Vec<Shot>,
    /// Linhas que são dele
    from: i32,
    to: i32,
    back: [u8; 4],
    hole: [u8; 4],
}

pub struct Gallery {
    root: PathBuf,
    trash: PathBuf,
    list: Vec<Item>,
    /// `None`: não se consegue abrir
    ready: HashMap<Key, Option<Arc<Pixmap>>>,
    /// Por que ordem se usaram as miniaturas
    used: Vec<PathBuf>,
    doing: Vec<Key>,
    want: Vec<Key>,
    line: Arc<Mutex<Vec<Done>>>,
    open: Option<Open>,
    /// A preparar um fundo de ecrã
    hanging: bool,
    hung: Option<(bool, bool)>,
    message: &'static str,
    scroll: Glide,
    grabbed: (f32, (f32, f32)),
    most: f32,
    finger: bool,
    /// Tamanho do ecrã em pontos verdadeiros
    size: (usize, usize),
    film: Option<Film>,
    /// Quando se abriu, até estar completa
    since: Option<Instant>,
    /// Como estava quando se desenhou a página: a lista, a fila e o olho
    drawn: (f32, f32, (f32, f32)),
}

impl Default for Gallery {
    fn default() -> Self {
        Self {
            root: PathBuf::new(),
            trash: PathBuf::new(),
            list: vec![],
            ready: HashMap::new(),
            used: vec![],
            doing: vec![],
            want: vec![],
            line: Arc::default(),
            open: None,
            hanging: false,
            hung: None,
            message: "",
            scroll: Glide::new(7.0, 0.3),
            grabbed: (0.0, (0.0, 0.0)),
            most: 0.0,
            finger: false,
            size: (1080, 2280),
            film: None,
            since: None,
            drawn: (0.0, 0.0, (0.5, 0.5)),
        }
    }
}

fn find(dir: &Path, deep: u8, out: &mut Vec<Item>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let (path, Ok(kind)) = (e.path(), e.file_type()) else { continue };
        if hidden(&path) {
            continue;
        }
        if kind.is_dir() && deep > 0 {
            find(&path, deep - 1, out);
        } else if kind.is_file() && picture::known(&path) {
            let when = e.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            out.push(Item { path, when });
        }
    }
}

/// Nome da miniatura de `i`; muda se a fotografia mudar.
fn label(i: &Item, side: usize) -> String {
    let mut h = std::hash::DefaultHasher::new();
    (&i.path, i.when, side).hash(&mut h);
    format!("{:016x}", h.finish())
}

/// A miniatura guardada, ou feita agora e guardada para a próxima.
fn thumb(path: &Path, side: usize, file: Option<PathBuf>) -> Option<Pixmap> {
    let saved = file.as_ref().and_then(|f| fs::read(f).ok()).filter(|b| b.len() == side * side * 3);
    if let Some(b) = saved {
        let px = b.chunks_exact(3).flat_map(|p| [p[0], p[1], p[2], 255]).collect();
        return Pixmap::from_vec(px, tiny_skia::IntSize::from_wh(side as u32, side as u32)?);
    }
    let pm = picture::load(path, side, side, Fit::Cover)?;
    if let Some(f) = file {
        let b: Vec<u8> = pm.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
        let tmp = f.with_extension("novo");
        let save = || {
            fs::create_dir_all(f.parent()?).ok()?;
            fs::write(&tmp, &b).ok()?;
            fs::rename(&tmp, &f).ok()
        };
        // Armazenamento cheio: não se deixa lá metade
        if save().is_none() {
            let _ = fs::remove_file(&tmp);
        }
    }
    Some(pm)
}

/// Copia `src` para (x, y), em pontos verdadeiros, só entre as linhas de `clip`.
fn place(dst: &mut Pixmap, src: &Pixmap, x: i32, y: i32, clip: (i32, i32)) {
    let (dw, dh, sw, sh) = (dst.width() as i32, dst.height() as i32, src.width() as i32, src.height() as i32);
    let (x0, x1) = (x.max(0), (x + sw).min(dw));
    if x0 >= x1 {
        return;
    }
    for yy in y.max(clip.0).max(0)..(y + sh).min(clip.1).min(dh) {
        let from = (((yy - y) * sw + x0 - x) * 4) as usize;
        let to = ((yy * dw + x0) * 4) as usize;
        let n = ((x1 - x0) * 4) as usize;
        dst.data_mut()[to..to + n].copy_from_slice(&src.data()[from..from + n]);
    }
}

impl Gallery {
    pub fn open(&mut self) {
        self.root = crate::settings::place("ficheiros");
        self.trash = crate::settings::place("lixo");
        self.since = Some(Instant::now());
        self.load();
    }

    fn load(&mut self) {
        let mut v = vec![];
        find(&self.root, 6, &mut v);
        v.sort_by(|a, b| b.when.cmp(&a.when).then_with(|| a.path.cmp(&b.path)));
        v.truncate(u16::MAX as usize);
        if v == self.list {
            return;
        }
        // A aberta continua à vista, mesmo com outras a chegarem
        if let Some(o) = &mut self.open {
            let was = self.list.get(o.at).map(|i| i.path.clone());
            match v.iter().position(|i| Some(&i.path) == was.as_ref()) {
                Some(at) => o.at = at,
                None if v.is_empty() => self.open = None,
                None => o.at = o.at.min(v.len() - 1),
            }
        }
        if let Some(o) = &mut self.open {
            o.x.set(o.at as f32);
        }
        // O mesmo nome com outra data já é outra fotografia
        let old = std::mem::replace(&mut self.list, v);
        let same: HashSet<_> = self.list.iter().filter(|i| old.contains(i)).map(|i| &i.path).collect();
        self.ready.retain(|k, _| same.contains(&k.0));
        self.used.retain(|p| same.contains(p));
        self.tidy();
    }

    fn side(&self) -> usize {
        (SIDE * self.size.0 as f32 / 390.0).round() as usize
    }

    /// Onde se guardam as miniaturas; sem armazenamento, em lado nenhum.
    fn store(&self) -> Option<PathBuf> {
        crate::settings::storage().then(|| crate::settings::place("miniaturas"))
    }

    /// Apaga as miniaturas das fotografias que já não há.
    fn tidy(&self) {
        let Some(dir) = self.store() else { return };
        let side = self.side();
        let keep: HashSet<String> = self.list.iter().take(SAVED).map(|i| label(i, side)).collect();
        std::thread::spawn(move || {
            for e in fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                // As que estão agora a ser escritas acabam em ".novo"
                if !keep.contains(name.trim_end_matches(".novo")) {
                    let _ = fs::remove_file(e.path());
                }
            }
        });
    }

    /// Volta à grelha e larga a memória, menos a do que se vê ao abrir.
    pub fn reset(&mut self) {
        let hanging = self.hanging;
        let line = self.line.clone();
        let (list, mut ready, mut used) = (std::mem::take(&mut self.list), std::mem::take(&mut self.ready), std::mem::take(&mut self.used));
        let warm: HashSet<_> = list.iter().take(WARM).map(|i| &i.path).collect();
        ready.retain(|k, _| k.1 == Size::Small && warm.contains(&k.0));
        used.retain(|p| warm.contains(p));
        *self = Self { hanging, doing: std::mem::take(&mut self.doing), line, list, ready, used, size: self.size, ..Self::default() };
    }

    pub fn depth(&self) -> u8 {
        match &self.open {
            None => 0,
            Some(o) => 1 + matches!(o.over, Over::Walls | Over::Bin) as u8,
        }
    }

    pub fn busy(&self) -> bool {
        !self.doing.is_empty() || self.hanging || !self.want.is_empty()
    }

    pub fn moving(&self) -> bool {
        self.scroll.moving || self.open.as_ref().is_some_and(|o| o.x.moving)
    }

    /// Um fundo acabou de ficar pronto: para o bloqueio, para o início.
    pub fn hung(&mut self) -> Option<(bool, bool)> {
        self.hung.take()
    }

    // --- Dedo ---

    /// Devolve se ia a correr: aí o toque só a pára.
    pub fn grab(&mut self) -> bool {
        self.finger = true;
        if let Some(o) = &mut self.open {
            let ran = o.x.moving && (o.x.x - o.at as f32).abs() > 0.15;
            self.grabbed = (o.x.x, o.eye);
            o.x.set(o.x.x);
            return ran;
        }
        let ran = self.scroll.moving && self.scroll.speed().abs() > 40.0;
        self.grabbed.0 = self.scroll.x;
        self.scroll.set(self.scroll.x);
        ran
    }

    pub fn drag(&mut self, dx: f32, dy: f32) {
        let soft = |d: f32| d.signum() * (d.abs() - 8.0).max(0.0);
        let Some(o) = &mut self.open else {
            let to = self.grabbed.0 - soft(dy);
            let over = to - to.clamp(0.0, self.most);
            return self.scroll.hold(to - over * 0.65);
        };
        if o.over == Over::Walls || o.over == Over::Bin {
            return;
        }
        if o.zoom {
            let Some(Some(pm)) = self.list.get(o.at).and_then(|i| self.ready.get(&(i.path.clone(), Size::Big))) else { return };
            let s = self.size.0 as f32 / 390.0;
            let ((x, y), (w, h)) = (self.grabbed.1, (pm.width() as f32, pm.height() as f32));
            // Nunca se passa da ponta da fotografia
            let keep = |v: f32, part: f32| if part >= 1.0 { 0.5 } else { v.clamp(part / 2.0, 1.0 - part / 2.0) };
            o.eye = (keep(x - soft(dx) * s / w, self.size.0 as f32 / w), keep(y - soft(dy) * s / h, self.size.1 as f32 / h));
            return;
        }
        let to = self.grabbed.0 - soft(dx) / 390.0;
        let over = to - to.clamp(0.0, (self.list.len() - 1) as f32);
        o.x.hold(to - over * 0.7);
    }

    pub fn release(&mut self) {
        self.finger = false;
        let Some(o) = &mut self.open else {
            let to = self.scroll.x + self.scroll.speed() / self.scroll.pace;
            return self.scroll.go(to.clamp(0.0, self.most));
        };
        if o.zoom || o.x.x == o.at as f32 {
            return;
        }
        // Um toque rápido para o lado chega para mudar
        let d = o.x.x - o.at as f32 + o.x.speed() * 0.12;
        let step = if d > 0.3 { 1 } else if d < -0.3 { -1 } else { 0 };
        o.at = (o.at as i32 + step).clamp(0, self.list.len() as i32 - 1) as usize;
        o.x.go(o.at as f32);
    }

    // --- Trabalho ---

    pub fn tick(&mut self, dt: f32, seen: bool) -> News {
        let mut moved = self.scroll.tick(dt);
        if let Some(o) = &mut self.open {
            moved |= o.x.tick(dt);
        }
        // A correr, as imagens copiam-se direitas; ao parar, desenha-se tudo
        let running = self.finger || self.moving();
        let mut new = match moved {
            true if running => News::Frame,
            true => News::Page,
            false => News::None,
        };
        let fresh = if running { News::Frame } else { News::Page };
        let done = std::mem::take(&mut *self.line.lock().unwrap_or_else(|e| e.into_inner()));
        for d in done {
            new = if new == News::Page { new } else { fresh };
            match d {
                Done::Image(key, pm) => {
                    self.doing.retain(|k| *k != key);
                    if key.1 == Size::Small {
                        self.used.push(key.0.clone());
                    }
                    self.ready.insert(key, pm.map(Arc::new));
                }
                Done::Wall(r) => {
                    (self.hanging, self.hung) = (false, r);
                    self.message = if r.is_some() { "Já está no fundo" } else { "Não deu para usar esta fotografia" };
                }
            }
        }
        while self.used.len() > KEEP {
            let p = self.used.remove(0);
            self.ready.remove(&(p, Size::Small));
        }
        if seen && running {
            self.plan();
        }
        while seen && self.doing.len() < if self.want.first().is_some_and(|k| k.1 == Size::Small) { 2 * HANDS } else { HANDS } && !self.want.is_empty() {
            let key = self.want.remove(0);
            if self.doing.contains(&key) || self.ready.contains_key(&key) {
                continue;
            }
            self.doing.push(key.clone());
            let ((w, h), out, side) = (self.size, self.line.clone(), self.side());
            let file = (key.1 == Size::Small).then(|| self.list.iter().take(SAVED).find(|i| i.path == key.0)).flatten();
            let file = file.and_then(|i| Some(self.store()?.join(label(i, side))));
            std::thread::spawn(move || {
                let big = |n: usize| (n as f32 * ZOOM) as usize;
                // A interface passa à frente disto
                unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, 10) };
                let began = Instant::now();
                let pm = match key.1 {
                    Size::Small => thumb(&key.0, side, file),
                    Size::Whole => picture::load(&key.0, w, h, Fit::Whole),
                    Size::Big => picture::load(&key.0, big(w), big(h), Fit::Whole),
                };
                println!("[ui] fotografia {:?} em {} ms", key.1, began.elapsed().as_millis());
                out.lock().unwrap_or_else(|e| e.into_inner()).push(Done::Image(key, pm));
            });
        }
        if !seen {
            self.want.clear();
        } else if self.drawn.0 == self.scroll.x && new == News::None {
            self.timed();
        }
        new
    }

    /// Se as pastas mudaram, por exemplo pelo cabo. Chamado de vez em quando.
    pub fn look(&mut self) -> bool {
        if self.finger || self.moving() || self.root.as_os_str().is_empty() {
            return false;
        }
        let old = self.list.clone();
        self.load();
        old != self.list
    }

    pub fn act(&mut self, a: Act, time: Duration) {
        self.message = "";
        match a {
            Act::Back => match &mut self.open {
                Some(o) if matches!(o.over, Over::Walls | Over::Bin) => o.over = Over::Buttons,
                _ => {
                    self.open = None;
                    self.ready.retain(|k, _| k.1 == Size::Small);
                }
            },
            Act::Pic(Pic::Open(i)) if (i as usize) < self.list.len() => {
                let mut x = Glide::new(14.0, 0.002);
                x.set(i as f32);
                self.open = Some(Open { at: i as usize, x, over: Over::Buttons, zoom: false, eye: (0.5, 0.5), tapped: None });
            }
            Act::Pic(p) => self.touch(p, time),
            _ => {}
        }
    }

    fn touch(&mut self, p: Pic, time: Duration) {
        let Some(o) = &mut self.open else { return };
        let Some(item) = self.list.get(o.at).cloned() else { return };
        match p {
            Pic::Touch if matches!(o.over, Over::Walls | Over::Bin) => o.over = Over::Buttons,
            Pic::Touch => {
                // O primeiro toque já os escondeu: o segundo põe-nos como estavam
                o.over = if o.over == Over::Bare { Over::Buttons } else { Over::Bare };
                if o.tapped.take().is_some_and(|t| time.saturating_sub(t) < TWICE) {
                    (o.zoom, o.eye) = (!o.zoom, (0.5, 0.5));
                } else {
                    o.tapped = Some(time);
                }
            }
            Pic::Walls if !self.hanging => o.over = Over::Walls,
            Pic::Bin => o.over = Over::Bin,
            Pic::Wall(which) if !self.hanging => {
                o.over = Over::Buttons;
                (self.hanging, self.message) = (true, "A preparar o fundo…");
                let ((w, h), out, to) = (self.size, self.line.clone(), (which != 2, which != 1));
                std::thread::spawn(move || {
                    let pm = picture::load(&item.path, w, h, Fit::Cover);
                    let ok = pm.is_some_and(|pm| wall::hang(&pm, to).is_ok());
                    out.lock().unwrap_or_else(|e| e.into_inner()).push(Done::Wall(ok.then_some(to)));
                });
            }
            Pic::Yes => {
                o.over = Over::Buttons;
                if let Err(e) = discard(&self.trash, &self.root, &item.path) {
                    eprintln!("[ui] galeria: {e}");
                    self.message = "Não deu para fazer isso";
                }
                self.load();
            }
            _ => {}
        }
    }

    // --- Desenho ---

    pub fn draw(&mut self, v: &mut View) {
        self.size = (v.c.pm.width() as usize, v.c.pm.height() as usize);
        self.plan();
        self.drawn = (self.scroll.x, self.open.as_ref().map_or(0.0, |o| o.x.x), self.open.as_ref().map_or((0.5, 0.5), |o| o.eye));
        if self.open.is_some() {
            self.photo(v);
        } else {
            self.grid(v);
        }
        if !self.message.is_empty() {
            let y = v.h - 138.0;
            v.c.rect(44.0, y - 21.0, 302.0, 42.0, 21.0, 0x24252c);
            v.c.text(self.message, 195.0, y, 0.5, 14.0, SemiBold, 0.0, FG);
        }
    }

    /// Que fotografias faz falta ler, pela ordem em que fazem falta.
    fn plan(&mut self) {
        self.want.clear();
        let ask = |path: &PathBuf, size, want: &mut Vec<Key>| {
            let key = (path.clone(), size);
            if !self.ready.contains_key(&key) {
                want.push(key);
            }
        };
        let mut want = vec![];
        let Some(o) = &self.open else {
            let (row, h) = (SIDE + GAP, self.size.1 as f32 * 390.0 / self.size.0 as f32);
            let first = (self.scroll.x / row).max(0.0) as usize * COLS;
            // Duas filas a mais, para já lá estarem ao deslizar
            let n = (((h - TOP) / row) as usize + 4) * COLS;
            self.list.iter().skip(first).take(n).for_each(|i| ask(&i.path, Size::Small, &mut want));
            self.want = want;
            return;
        };
        if o.zoom {
            ask(&self.list[o.at].path, Size::Big, &mut want);
        }
        ask(&self.list[o.at].path, Size::Whole, &mut want);
        // As vizinhas só com tudo parado: ler uma a meio prendia o movimento
        if !self.finger && !o.x.moving {
            for i in [Some(o.at + 1), o.at.checked_sub(1), Some(o.at + 2), o.at.checked_sub(2)].into_iter().flatten().filter(|&i| i < self.list.len()) {
                ask(&self.list[i].path, Size::Whole, &mut want);
            }
        }
        self.want = want;
        let near = |p: &PathBuf| (o.at.saturating_sub(3)..(o.at + 4).min(self.list.len())).any(|i| self.list[i].path == *p);
        self.ready.retain(|k, _| match k.1 {
            Size::Small => true,
            Size::Whole => near(&k.0),
            Size::Big => o.zoom && k.0 == self.list[o.at].path,
        });
    }

    /// A fotografia aproximada, se já está lida, e onde fica o canto dela.
    fn close_up(&self, o: &Open) -> Option<(&Pixmap, i32, i32)> {
        let pm = self.ready.get(&(self.list.get(o.at).filter(|_| o.zoom)?.path.clone(), Size::Big))?.as_ref()?;
        let spot = |eye: f32, pic: u32, all: usize| {
            let (pic, all) = (pic as i32, all as i32);
            if pic <= all { (all - pic) / 2 } else { all / 2 - (eye * pic as f32) as i32 }
        };
        Some((pm, spot(o.eye.0, pm.width(), self.size.0), spot(o.eye.1, pm.height(), self.size.1)))
    }

    /// O que se mexe já não está onde a página o desenhou?
    fn live(&self) -> bool {
        match &self.open {
            Some(o) => o.x.x != self.drawn.1 || o.eye != self.drawn.2,
            None => self.scroll.x != self.drawn.0,
        }
    }

    /// As imagens a passar, prontas a copiar linha a linha por cima da página:
    /// redesenhá-la a cada passo do dedo demorava mais do que um quadro.
    pub fn film(&mut self) {
        self.film = None;
        if !self.live() {
            return;
        }
        let s = self.size.0 as f32 / 390.0;
        let px = |v: f32| (v * s).round() as i32;
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let mut all: Vec<Shot> = vec![];
        let get = |i: usize, size| self.ready.get(&(self.list[i].path.clone(), size)).cloned().flatten();
        let Some(o) = &self.open else {
            let row = SIDE + GAP;
            let first = (self.scroll.x / row).max(0.0) as usize * COLS;
            for i in first..self.list.len() {
                let y = TOP + (i / COLS) as f32 * row - self.scroll.x;
                if px(y) >= h {
                    break;
                }
                all.push(Shot { x: px((i % COLS) as f32 * row), y: px(y), side: px(SIDE), pm: get(i, Size::Small) });
            }
            let hex = |c: u32| (theme::map(c) & 0xff_ffff | 0xff00_0000).to_le_bytes();
            self.film = Some(Film { all, from: px(TOP - 6.0), to: h, back: hex(SHEET), hole: hex(SURFACE) });
            return;
        };
        if let Some(Some(pm)) = o.zoom.then(|| get(o.at, Size::Big)) {
            let (x, y) = self.close_up(o).map_or((0, 0), |c| (c.1, c.2));
            all.push(Shot { x, y, side: 0, pm: Some(pm) });
        } else {
            let (a, b) = (o.x.x.floor().max(0.0) as usize, o.x.x.ceil().max(0.0) as usize);
            for i in (a..=b).filter(|&i| i < self.list.len()) {
                let dx = ((i as f32 - o.x.x) * (w as f32 + 16.0 * s)) as i32;
                if let Some(pm) = get(i, Size::Whole).or_else(|| get(i, Size::Small)) {
                    all.push(Shot { x: dx + (w - pm.width() as i32) / 2, y: (h - pm.height() as i32) / 2, side: 0, pm: Some(pm) });
                }
            }
        }
        let bare = o.over == Over::Bare;
        let black = [0, 0, 0, 255];
        self.film = Some(Film { all, from: if bare { 0 } else { px(116.0) }, to: if bare { h } else { h - px(110.0) }, back: black, hole: black });
    }

    /// Pinta a linha `y`; devolve `false` se ela é da página.
    pub fn row(&self, y: usize, dst: &mut [u8]) -> bool {
        let y = y as i32;
        let Some(f) = self.film.as_ref().filter(|f| (f.from..f.to).contains(&y)) else { return false };
        dst.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&f.back));
        let all = dst.len() as i32 / 4;
        for i in &f.all {
            let (w, h) = i.pm.as_ref().map_or((i.side, i.side), |p| (p.width() as i32, p.height() as i32));
            let (a, b) = (i.x.max(0), (i.x + w).min(all));
            if !(i.y..i.y + h).contains(&y) || a >= b {
                continue;
            }
            let line = &mut dst[a as usize * 4..b as usize * 4];
            match &i.pm {
                Some(pm) => {
                    let from = (((y - i.y) * w + a - i.x) * 4) as usize;
                    line.copy_from_slice(&pm.data()[from..from + line.len()]);
                }
                None => line.chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&f.hole)),
            }
        }
        true
    }

    /// Só se escreve o tempo de abrir depois de chegarem todas as que se veem.
    fn timed(&mut self) {
        if let Some(t) = self.since.filter(|_| !self.list.is_empty() && self.want.is_empty() && self.doing.is_empty()) {
            self.since = None;
            let _ = fs::write("/tmp/galeria", format!("aberta em {} ms\n", t.elapsed().as_millis()));
        }
    }

    /// Fotografias a fingir, para medir a fluidez.
    pub fn demo(&mut self, open: bool) {
        *self = Self::default();
        let paint = |w: u32, h: u32, n: u32| {
            let mut pm = Pixmap::new(w, h).expect("tamanho inválido");
            pm.data_mut().iter_mut().enumerate().for_each(|(i, b)| *b = (i as u32 * 7 + n * 31 + (i as u32 >> 9)) as u8 | 1);
            Some(Arc::new(pm))
        };
        for n in 0..36 {
            let path = PathBuf::from(format!("/{n}"));
            self.ready.insert((path.clone(), Size::Small), paint(354, 354, n));
            if n < 2 {
                self.ready.insert((path.clone(), Size::Whole), paint(1080, 1440, n));
            }
            self.list.push(Item { path, when: SystemTime::UNIX_EPOCH });
        }
        if open {
            self.act(Act::Pic(Pic::Open(0)), Duration::ZERO);
        }
    }

    pub fn demo_step(&mut self, k: f32) {
        match &mut self.open {
            Some(o) => o.x.x = k,
            None => self.scroll.x = 500.0 * k,
        }
    }

    fn grid(&mut self, v: &mut View) {
        let (s, row) = (v.c.s, SIDE + GAP);
        let y = |i: usize| TOP + (i / COLS) as f32 * row - self.scroll.x;
        let x = |i: usize| (i % COLS) as f32 * (SIDE + GAP);
        let first = ((self.scroll.x / row).max(0.0) as usize * COLS).min(self.list.len());
        let clip = (((TOP - 8.0) * s) as i32, (v.h * s) as i32);
        for (i, item) in self.list.iter().enumerate().skip(first) {
            let key = (item.path.clone(), Size::Small);
            let got = self.ready.get(&key);
            if y(i) > v.h {
                break;
            }
            match got {
                Some(Some(pm)) => place(&mut v.c.pm, pm, (x(i) * s).round() as i32, (y(i) * s).round() as i32, clip),
                other => {
                    v.c.rect(x(i), y(i), SIDE, SIDE, 0.0, SURFACE);
                    if other.is_some() {
                        v.c.icon("M3 5h18v14H3zM3 5l18 14", x(i) + SIDE / 2.0 - 13.0, y(i) + SIDE / 2.0 - 13.0, 26.0, MUTED);
                    }
                }
            }
            v.zone([x(i), y(i), SIDE, SIDE], Act::Pic(Pic::Open(i as u16)));
        }
        v.c.rect(0.0, 0.0, 390.0, TOP - 6.0, 0.0, SHEET);
        v.zone([0.0, TOP - 8.0, 390.0, v.h - TOP], Act::Pic(Pic::Hush));
        // Quem está por cima ganha: a última zona é a primeira a ver-se
        v.zones.rotate_right(1);
        v.zone([0.0, 0.0, 390.0, TOP - 8.0], Act::Pic(Pic::Hush));
        crate::apps::title(v, "Galeria");
        let about = match self.list.len() {
            0 => String::new(),
            1 => lang::tr("1 fotografia").into_owned(),
            n => lang::tr(&format!("{n} fotografias")).into_owned(),
        };
        v.c.raw(&about, 366.0, 92.0, 1.0, 13.0, Regular, 0.0, MUTED);
        if self.list.is_empty() {
            v.c.icon("M3 4h18v16H3zM3 17l5-5 4 4 3-3 6 6", 171.0, v.h / 2.0 - 90.0, 48.0, MUTED);
            v.c.text("Ainda não há fotografias", 195.0, v.h / 2.0 - 12.0, 0.5, 17.0, SemiBold, 0.0, FG);
            v.c.text("Liga o telemóvel ao computador e põe-nas em Pictures", 195.0, v.h / 2.0 + 14.0, 0.5, 13.0, Regular, 0.0, MUTED);
        }
        let rows = self.list.len().div_ceil(COLS) as f32;
        self.most = (rows * row + 34.0 - (v.h - TOP)).max(0.0);
        if !self.scroll.moving && !self.finger && self.scroll.x > self.most {
            self.scroll.set(self.most);
        }
    }

    fn photo(&mut self, v: &mut View) {
        let Some(o) = &self.open else { return };
        v.c.fill(theme::FIXED);
        let (w, h) = (self.size.0 as i32, self.size.1 as i32);
        let path = |i: usize| self.list[i].path.clone();
        if let Some((pm, x, y)) = self.close_up(o) {
            place(&mut v.c.pm, pm, x, y, (0, h));
        } else {
            for i in [o.x.x.floor().max(0.0) as usize, o.x.x.ceil().max(0.0) as usize] {
                if i >= self.list.len() || i == o.x.x.ceil() as usize && o.x.x.fract() == 0.0 && i != o.x.x.floor() as usize {
                    continue;
                }
                // Uma faixa preta separa-as enquanto passam
                let dx = ((i as f32 - o.x.x) * (w as f32 + 16.0 * v.c.s)) as i32;
                match self.ready.get(&(path(i), Size::Whole)) {
                    Some(Some(pm)) => place(&mut v.c.pm, pm, dx + (w - pm.width() as i32) / 2, (h - pm.height() as i32) / 2, (0, h)),
                    Some(None) => v.c.text("Não deu para abrir esta fotografia", 195.0 + dx as f32 / v.c.s, v.h / 2.0, 0.5, 15.0, SemiBold, 0.0, MUTED),
                    // Enquanto não chega, a miniatura serve de amostra
                    None => {
                        if let Some(Some(pm)) = self.ready.get(&(path(i), Size::Small)) {
                            place(&mut v.c.pm, pm, dx + (w - pm.width() as i32) / 2, (h - pm.height() as i32) / 2, (0, h));
                        }
                    }
                }
            }
        }
        v.zone([0.0, 0.0, 390.0, v.h], Act::Pic(Pic::Touch));
        if o.over == Over::Bare {
            return;
        }
        let name = self.list[o.at].path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        v.c.rect(0.0, 0.0, 390.0, 116.0, 0.0, SHEET);
        v.c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
        v.c.raw(&short(&name, 24), 52.0, 88.0, 0.0, 17.0, SemiBold, 0.0, FG);
        v.c.raw(&format!("{}/{}", o.at + 1, self.list.len()), 366.0, 88.0, 1.0, 13.0, Regular, 0.0, MUTED);
        v.zone([0.0, 44.0, 270.0, 72.0], Act::Back);
        let y = v.h - 110.0;
        let tall = if o.over == Over::Buttons { 110.0 } else { 164.0 };
        v.c.rect(0.0, v.h - tall, 390.0, tall, 0.0, SHEET);
        v.zone([0.0, v.h - tall, 390.0, tall], Act::Pic(Pic::Hush));
        match o.over {
            Over::Walls => {
                v.c.text("Usar como fundo", 195.0, y - 24.0, 0.5, 15.0, SemiBold, 0.0, FG);
                for (i, (name, n)) in [("Bloqueio", 1), ("Início", 2), ("Os dois", 0)].into_iter().enumerate() {
                    v.button(16.0 + i as f32 * 122.0, y, 114.0, name, n == 0, Act::Pic(Pic::Wall(n)));
                }
            }
            Over::Bin => {
                v.c.text("Mandar para o lixo?", 195.0, y - 24.0, 0.5, 15.0, SemiBold, 0.0, FG);
                v.button(16.0, y, 175.0, "Cancelar", false, Act::Back);
                v.button(199.0, y, 175.0, "Apagar", true, Act::Pic(Pic::Yes));
            }
            _ => {
                v.button(16.0, y + 8.0, 175.0, "Usar como fundo", false, Act::Pic(Pic::Walls));
                v.button(199.0, y + 8.0, 175.0, "Apagar", false, Act::Pic(Pic::Bin));
            }
        }
    }

    /// Abre a fotografia `p`, vinda de outra app.
    pub fn show(&mut self, p: &Path) {
        self.open();
        if let Some(i) = self.list.iter().position(|i| i.path == p) {
            self.act(Act::Pic(Pic::Open(i as u16)), Duration::ZERO);
        }
    }
}
