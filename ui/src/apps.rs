//! O que é comum às apps, e as pequenas: relógio, notas, calendário e
//! calculadora.

use crate::draw::{Canvas, Weight, Weight::*};
use crate::keyboard::{Key, Keyboard};
use crate::settings::{storage, write};
use crate::{BG, FG, GRIP, LINE, MUTED, SURFACE};
use std::collections::BTreeMap;
use std::fs;
use std::time::{Duration, Instant};

/// Tudo o que se pode tocar dentro das apps.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Back,
    // Definições
    Bluetooth,
    BtSwitch,
    BtDevice(u8),
    BtForget(u8),
    Light,
    Icon(u8),
    Clock(u8),
    Shape(u8),
    LookPage,
    WallPage,
    FacePage,
    /// Relógio do ecrã inicial
    HomeFacePage,
    HomeFace(u8),
    ColorPage,
    IconPage,
    BarPage,
    Tiles(u8),
    Menu(u8),
    Hour(u8),
    /// Com a geração, só o ícone, ou nada
    BarWifi(u8),
    Notices,
    Tint,
    Target(u8),
    Wall(u8),
    Accent(u8),
    Face(u8),
    Size(u8),
    Place(u8),
    BatteryPage,
    SafePage,
    Sleep(u8),
    LockAfter(u8),
    AboutPage,
    MobilePage,
    Mobile,
    /// O cartão do LunarOS e o que ele esconde
    Secret,
    Pet,
    Battery(u8),
    Percent,
    Labels,
    Vibrate,
    SoundPage,
    HardwarePage,
    // Idioma, hora e preparação
    RegionPage,
    Lang(u8),
    Zone(u8),
    LauncherPage,
    Launcher(u8),
    BootPage,
    Boot(u8),
    ResetPage,
    Reset,
    Next,
    /// Experimentar uma peça: lugar em hardware
    Try(u8),
    /// Som, vibração ou silêncio
    Mode(u8),
    // Arrumar as definições rápidas
    PanelPage,
    TilePick(u8),
    TileAdd(u8),
    TileMore,
    TileSize,
    TileOut,
    TileReset,
    QsSliders(u8),
    QsShape(u8),
    QsNames,
    QsUp,
    /// Lugar em settings::SOUNDS
    Sound(u8),
    CodePage,
    GesturePage,
    PinSet(u8),
    PinRemove,
    Shuffle,
    HideCode,
    Layout(u8),
    Gesture(u8),
    /// Quadro do desenho: o dedo segue-se à parte
    Trace,
    Digit(char),
    Wifi,
    /// Rede da lista, na preparação; e ligar o Wi-Fi a partir de lá
    Net(u8),
    WifiOn,
    // Relógio
    Tab(u8),
    Go,
    Lap,
    Minutes(i32),
    // Notas e calendário
    Open(usize),
    New,
    Delete,
    Text,
    Month(i32),
    Day(i64),
    Key(Key),
    File(crate::files::Do),
    Pic(crate::gallery::Pic),
    /// Abre a Galeria para escolher um fundo
    Photos,
    // Calculadora
    Calc(char),
}

pub type Zones = Vec<([f32; 4], Act)>;

/// Folha onde uma app desenha e marca o que se pode tocar.
pub struct View<'a, 'f> {
    pub c: &'a mut Canvas<'f>,
    pub zones: &'a mut Zones,
    pub h: f32,
}

impl View<'_, '_> {
    pub fn zone(&mut self, r: [f32; 4], a: Act) {
        self.zones.push((r, a));
    }

    /// Cabeçalho com seta para voltar.
    pub fn back(&mut self, t: &str) {
        self.c.icon("M15 5l-7 7 7 7", 18.0, 76.0, 24.0, FG);
        self.c.text(t, 52.0, 88.0, 0.0, 22.0, Bold, 0.0, FG);
        self.zone([0.0, 60.0, 270.0, 56.0], Act::Back);
    }

    pub fn button(&mut self, x: f32, y: f32, w: f32, t: &str, main: bool, a: Act) {
        self.c.rect(x, y, w, 52.0, 26.0, if main { crate::theme::accent() } else { 0x24252c });
        self.c.text(t, x + w / 2.0, y + 26.0, 0.5, 16.0, SemiBold, 0.0, if main { BG } else { FG });
        self.zone([x, y, w, 52.0], a);
    }

    /// Números em colunas certas, para não tremerem a contar.
    fn digits(&mut self, t: &str, cy: f32, size: f32, w: Weight, hex: u32) {
        let wide = |c: char| if c.is_ascii_digit() { size * 0.63 } else { size * 0.3 };
        let mut x = 195.0 - t.chars().map(wide).sum::<f32>() / 2.0;
        for c in t.chars() {
            self.c.raw(&c.to_string(), x + wide(c) / 2.0, cy, 0.5, size, w, 0.0, hex);
            x += wide(c);
        }
    }
}

pub fn title(v: &mut View, t: &str) {
    v.c.text(t, 24.0, 88.0, 0.0, 34.0, Bold, 0.0, FG);
}

// --- Relógio ---------------------------------------------------------------

pub struct Clock {
    tab: u8,
    /// Cronómetro: tempo já somado, e desde quando corre
    sum: Duration,
    since: Option<Instant>,
    laps: Vec<Duration>,
    /// Temporizador: escolhido, em curso até, e o que faltava ao parar
    chosen: i32,
    until: Option<Instant>,
    paused: Option<Duration>,
}

impl Default for Clock {
    fn default() -> Self {
        Self { tab: 0, sum: Duration::ZERO, since: None, laps: Vec::new(), chosen: 5, until: None, paused: None }
    }
}

fn stamp(d: Duration) -> String {
    let c = d.as_millis() / 10;
    let (h, m, s, c) = (c / 360_000, c / 6000 % 60, c / 100 % 60, c % 100);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m:02}:{s:02},{c:02}") }
}

impl Clock {
    fn elapsed(&self) -> Duration {
        self.sum + self.since.map_or(Duration::ZERO, |t| t.elapsed())
    }

    fn left(&self) -> Option<Duration> {
        self.until.map(|t| t.saturating_duration_since(Instant::now())).or(self.paused)
    }

    /// De quanto em quanto tempo o ecrã desta app muda.
    pub fn refresh(&self) -> Option<Duration> {
        match self.tab {
            1 => self.since.map(|_| Duration::from_millis(50)),
            2 => self.until.map(|_| Duration::from_millis(200)),
            _ => Some(Duration::from_millis(500)),
        }
    }

    /// Tempo até o temporizador acabar, mesmo com a app fechada.
    pub fn alarm(&self) -> Option<Duration> {
        self.until.map(|t| t.saturating_duration_since(Instant::now()))
    }

    /// Cronómetro ou temporizador a contar?
    pub fn running(&self) -> bool {
        self.since.is_some() || self.until.is_some()
    }

    pub fn finish(&mut self) {
        self.until = None;
    }

    pub fn act(&mut self, a: Act) {
        match (a, self.tab) {
            (Act::Tab(t), _) => self.tab = t,
            (Act::Go, 1) => match self.since.take() {
                Some(t) => self.sum += t.elapsed(),
                None => self.since = Some(Instant::now()),
            },
            (Act::Lap, 1) => {
                if self.since.is_some() {
                    self.laps.push(self.elapsed());
                } else {
                    (self.sum, self.laps) = (Duration::ZERO, Vec::new());
                }
            }
            (Act::Go, 2) => match (self.until.take(), self.paused.take()) {
                (Some(t), _) => self.paused = Some(t.saturating_duration_since(Instant::now())),
                (None, Some(d)) => self.until = Some(Instant::now() + d),
                _ => self.until = Some(Instant::now() + Duration::from_secs(self.chosen as u64 * 60)),
            },
            (Act::Lap, 2) => (self.until, self.paused) = (None, None),
            (Act::Minutes(n), 2) => self.chosen = (self.chosen + n).clamp(1, 600),
            _ => {}
        }
    }

    pub fn draw(&self, v: &mut View, date: &str) {
        title(v, "Relógio");
        for (i, t) in ["Relógio", "Cronómetro", "Temporizador"].iter().enumerate() {
            let x = 16.0 + i as f32 * 121.0;
            let on = i == self.tab as usize;
            v.c.rect(x, 124.0, 116.0, 40.0, 20.0, if on { FG } else { SURFACE });
            v.c.text(t, x + 58.0, 144.0, 0.5, 14.0, SemiBold, 0.0, if on { BG } else { FG });
            v.zone([x, 118.0, 121.0, 52.0], Act::Tab(i as u8));
        }
        let mid = v.h * 0.4;
        let buttons = v.h - 130.0;
        match self.tab {
            0 => {
                let tm = now();
                let t = format!("{:02}:{:02}:{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec);
                v.digits(&t, mid, 76.0, Light, crate::theme::clock());
                v.c.text(date, 195.0, mid + 70.0, 0.5, 17.0, Regular, 0.0, MUTED);
            }
            1 => {
                v.digits(&stamp(self.elapsed()), mid - 60.0, 70.0, Light, FG);
                let mut last = self.laps.len();
                for l in self.laps.iter().rev().take(((buttons - mid - 30.0) / 38.0) as usize) {
                    let y = mid + 24.0 + (self.laps.len() - last) as f32 * 38.0;
                    let before = if last > 1 { self.laps[last - 2] } else { Duration::ZERO };
                    v.c.text(&format!("Volta {last}"), 34.0, y, 0.0, 15.0, Regular, 0.0, MUTED);
                    v.c.text(&stamp(*l - before), 230.0, y, 1.0, 15.0, SemiBold, 0.0, FG);
                    v.c.text(&stamp(*l), 356.0, y, 1.0, 15.0, Regular, 0.0, MUTED);
                    last -= 1;
                }
                let on = self.since.is_some();
                v.button(24.0, buttons, 165.0, if on { "Volta" } else { "Zerar" }, false, Act::Lap);
                v.button(201.0, buttons, 165.0, if on { "Parar" } else { "Começar" }, true, Act::Go);
            }
            _ => {
                let left = self.left();
                // Arredonda para cima: mostra 0 só quando acaba mesmo
                let s = left.map_or(self.chosen as u64 * 60, |d| d.as_millis().div_ceil(1000) as u64);
                let t = if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) };
                v.digits(&t, mid - 30.0, 84.0, Light, FG);
                if left.is_none() {
                    for (i, n) in [-5, -1, 1, 5].into_iter().enumerate() {
                        let x = 24.0 + i as f32 * 87.0;
                        v.button(x, mid + 60.0, 81.0, &format!("{n:+}"), false, Act::Minutes(n));
                    }
                    v.c.text("minutos", 195.0, mid + 136.0, 0.5, 14.0, Regular, 0.0, MUTED);
                } else {
                    v.button(24.0, buttons, 165.0, "Cancelar", false, Act::Lap);
                }
                let (x, w) = if left.is_some() { (201.0, 165.0) } else { (24.0, 342.0) };
                let t = if self.until.is_some() { "Pausa" } else if left.is_some() { "Continuar" } else { "Começar" };
                v.button(x, buttons, w, t, true, Act::Go);
            }
        }
    }
}

pub fn now() -> libc::tm {
    unsafe {
        let t = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&t, &mut tm);
        tm
    }
}

// --- Notas -----------------------------------------------------------------

fn folder() -> String {
    if storage() { lunar_vault::path("notas") } else { "/run/notas".into() }
}

/// Junta um acento à letra anterior: "a" e "~" dão "ã".
pub fn accent(base: char, mark: char) -> Option<char> {
    const TABLE: [(char, &str, &str); 4] =
        [('´', "aeiouAEIOU", "áéíóúÁÉÍÓÚ"), ('`', "aeoAEO", "àèòÀÈÒ"), ('~', "aonAON", "ãõñÃÕÑ"), ('^', "aeoAEO", "âêôÂÊÔ")];
    let (_, from, to) = TABLE.iter().find(|t| t.0 == mark)?;
    to.chars().nth(from.chars().position(|c| c == base)?)
}

/// Texto com cursor, escrito com o teclado do ecrã.
#[derive(Default)]
pub struct Editor {
    pub text: String,
    at: usize,
}

impl Editor {
    pub fn new(text: String) -> Self {
        Self { at: text.len(), text }
    }

    fn before(&self) -> Option<char> {
        self.text[..self.at].chars().next_back()
    }

    fn insert(&mut self, c: char) {
        self.text.insert(self.at, c);
        self.at += c.len_utf8();
    }

    fn delete(&mut self) {
        if let Some(c) = self.before() {
            self.at -= c.len_utf8();
            self.text.remove(self.at);
        }
    }

    pub fn key(&mut self, k: Key) {
        match k {
            Key::Char(c) => self.insert(c),
            Key::Accent('ç') => self.insert('ç'),
            Key::Accent(m) => {
                if let Some(c) = self.before().and_then(|b| accent(b, m)) {
                    self.delete();
                    self.insert(c);
                }
            }
            Key::Delete => self.delete(),
            Key::Enter => self.insert('\n'),
            _ => {}
        }
    }

    /// Parte o texto em linhas que cabem em `width`: (início, fim) em bytes.
    pub fn wrap(&self, measure: impl Fn(char) -> f32, width: f32) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let (mut start, mut space, mut x) = (0, None, 0.0);
        for (i, c) in self.text.char_indices() {
            if c == '\n' {
                out.push((start, i));
                (start, space, x) = (i + 1, None, 0.0);
                continue;
            }
            x += measure(c);
            if c == ' ' {
                space = Some(i + 1);
            } else if x > width && i > start {
                // Corta no último espaço, ou a meio de uma palavra enorme
                let cut = space.unwrap_or(i);
                out.push((start, cut));
                x = self.text[cut..i + c.len_utf8()].chars().map(&measure).sum();
                (start, space) = (cut, None);
            }
        }
        out.push((start, self.text.len()));
        out
    }
}

const SIZE: f32 = 17.0;
const LEAD: f32 = 27.0;
const TEXT_X: f32 = 24.0;
const TEXT_Y: f32 = 136.0;

pub struct Notes {
    /// Ficheiro e texto, da mais recente para a mais antiga
    list: Vec<(String, String)>,
    open: Option<(String, Editor)>,
    keyboard: Keyboard,
    /// Onde acaba o texto e começa o teclado
    bottom: f32,
}

impl Default for Notes {
    fn default() -> Self {
        Self { list: Vec::new(), open: None, keyboard: Keyboard::new("", crate::keyboard::Extras::Accents), bottom: 500.0 }
    }
}

impl Notes {
    /// Primeira linha da nota mais recente.
    pub fn first(&self) -> Option<String> {
        self.list.iter().find_map(|n| n.1.lines().find(|l| !l.trim().is_empty())).map(|l| l.trim().to_string())
    }

    pub fn load(&mut self) {
        if self.open.is_some() {
            return;
        }
        let mut v: Vec<_> = fs::read_dir(folder())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "txt"))
            .filter_map(|e| {
                let when = e.metadata().and_then(|m| m.modified()).ok()?;
                Some((when, e.path().to_string_lossy().into_owned(), fs::read_to_string(e.path()).ok()?))
            })
            .collect();
        v.sort_by(|a, b| b.cmp(a));
        self.list = v.into_iter().map(|(_, p, t)| (p, t)).collect();
    }

    /// Guarda a nota aberta; uma nota vazia não fica.
    pub fn save(&self) {
        let Some((path, e)) = &self.open else { return };
        if e.text.trim().is_empty() {
            let _ = fs::remove_file(path);
        } else if fs::read_to_string(path).ok().as_ref() != Some(&e.text) {
            let _ = fs::create_dir_all(folder());
            if let Err(e) = write(path, &e.text) {
                eprintln!("[ui] nota: {e}");
            }
        }
    }

    pub fn act(&mut self, a: Act, time: Duration, p: (f32, f32), measure: impl Fn(char) -> f32) {
        match a {
            Act::New => {
                let id = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
                self.open = Some((format!("{}/{id}.txt", folder()), Editor::default()));
                self.keyboard.reset();
            }
            Act::Open(i) => {
                if let Some((p, t)) = self.list.get(i) {
                    self.open = Some((p.clone(), Editor::new(t.clone())));
                    self.keyboard.reset();
                }
            }
            Act::Back => {
                self.save();
                self.open = None;
                self.load();
            }
            Act::Delete => {
                if let Some((p, _)) = self.open.take() {
                    let _ = fs::remove_file(p);
                }
                self.load();
            }
            Act::Key(k) => {
                if let (Some((_, e)), Some((k, _))) = (&mut self.open, self.keyboard.press(k, time)) {
                    e.key(k);
                }
            }
            Act::Text => {
                // Põe o cursor na letra tocada
                let h = p.1;
                let Some((_, e)) = &mut self.open else { return };
                let lines = e.wrap(&measure, 390.0 - 2.0 * TEXT_X);
                let row = ((h - TEXT_Y + LEAD / 2.0) / LEAD).max(0.0) as usize + e.first(&lines, self.bottom);
                let (a, b) = lines[row.min(lines.len() - 1)];
                let mut x = TEXT_X;
                let hit = e.text[a..b].char_indices().find(|(_, c)| {
                    let w = measure(*c);
                    x += w;
                    x - w / 2.0 > p.0
                });
                e.at = hit.map_or(b, |(i, _)| a + i);
            }
            _ => {}
        }
    }

    pub fn draw(&mut self, v: &mut View) {
        if let Some((_, e)) = &self.open {
            v.back("Notas");
            v.c.icon("M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13M10.5 11v5M13.5 11v5", 340.0, 76.0, 24.0, MUTED);
            v.zone([320.0, 60.0, 70.0, 56.0], Act::Delete);
            let bottom = self.keyboard.top(v.h);
            self.bottom = bottom;
            v.zone([0.0, 116.0, 390.0, bottom - 120.0], Act::Text);
            let measure = v.c.measure(SIZE);
            let lines = e.wrap(&measure, 390.0 - 2.0 * TEXT_X);
            let first = e.first(&lines, bottom);
            for (i, &(a, b)) in lines.iter().enumerate().skip(first) {
                let y = TEXT_Y + (i - first) as f32 * LEAD;
                if y > bottom - 16.0 {
                    break;
                }
                v.c.raw(&e.text[a..b], TEXT_X, y, 0.0, SIZE, Regular, 0.0, FG);
                if e.line(&lines) == i {
                    let x = TEXT_X + e.text[a..e.at].chars().map(&measure).sum::<f32>();
                    v.c.rect(x, y - 11.0, 2.0, 22.0, 1.0, crate::theme::color(4));
                }
            }
            if e.text.is_empty() {
                v.c.text("Escreve aqui", TEXT_X + 6.0, TEXT_Y, 0.0, SIZE, Regular, 0.0, GRIP);
            }
            keys(v, &self.keyboard);
            return;
        }
        title(v, "Notas");
        plus(v);
        if self.list.is_empty() {
            v.c.text("Toca em + para escrever a primeira", 195.0, v.h / 2.0, 0.5, 15.0, Regular, 0.0, MUTED);
        }
        for (i, (_, t)) in self.list.iter().enumerate().take(((v.h - 170.0) / 78.0) as usize) {
            let y = 128.0 + i as f32 * 78.0;
            v.c.rect(16.0, y, 358.0, 70.0, 22.0, SURFACE);
            let mut lines = t.lines().filter(|l| !l.trim().is_empty());
            v.c.raw(&crate::short(lines.next().unwrap_or(""), 34), 34.0, y + 25.0, 0.0, 16.0, SemiBold, 0.0, FG);
            v.c.raw(&crate::short(lines.next().unwrap_or(&crate::lang::tr("Sem mais texto")), 44), 34.0, y + 48.0, 0.0, 13.0, Regular, 0.0, MUTED);
            v.zone([16.0, y, 358.0, 74.0], Act::Open(i));
        }
    }

    pub fn keyboard(&mut self) -> Option<&mut Keyboard> {
        self.open.is_some().then_some(&mut self.keyboard)
    }
}

impl Editor {
    fn line(&self, lines: &[(usize, usize)]) -> usize {
        lines.iter().rposition(|l| l.0 <= self.at).unwrap_or(0)
    }

    /// Primeira linha à vista, para o cursor nunca ficar atrás do teclado.
    fn first(&self, lines: &[(usize, usize)], bottom: f32) -> usize {
        let fit = ((bottom - 16.0 - TEXT_Y) / LEAD) as usize + 1;
        (self.line(lines) + 1).saturating_sub(fit)
    }
}

fn plus(v: &mut View) {
    v.c.rect(326.0, 66.0, 44.0, 44.0, 22.0, FG);
    v.c.icon("M12 5v14M5 12h14", 337.0, 77.0, 22.0, BG);
    v.zone([310.0, 56.0, 80.0, 64.0], Act::New);
}

/// Marca as teclas como zonas de toque.
fn keys(v: &mut View, k: &Keyboard) {
    for (key, r) in k.zones(v.h) {
        v.zone(r, Act::Key(key));
    }
}

// --- Calendário ------------------------------------------------------------

/// Dias desde 1970 de uma data, e o contrário (calendário gregoriano).
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

pub fn date(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

pub const MONTHS: [&str; 12] = [
    "Janeiro", "Fevereiro", "Março", "Abril", "Maio", "Junho", "Julho", "Agosto", "Setembro", "Outubro",
    "Novembro", "Dezembro",
];

fn today() -> i64 {
    let t = now();
    days(t.tm_year as i64 + 1900, t.tm_mon as i64 + 1, t.tm_mday as i64)
}

pub struct Calendar {
    events: BTreeMap<i64, Vec<String>>,
    /// Mês à vista (ano * 12 + mês) e dia escolhido
    month: i64,
    day: i64,
    adding: Option<Editor>,
    keyboard: Keyboard,
}

impl Default for Calendar {
    fn default() -> Self {
        Self {
            events: BTreeMap::new(),
            month: 0,
            day: 0,
            adding: None,
            keyboard: Keyboard::new("Guardar", crate::keyboard::Extras::Accents),
        }
    }
}

impl Calendar {
    fn path() -> String {
        if storage() { lunar_vault::path("calendario") } else { "/run/calendario".into() }
    }

    pub fn load(&mut self) {
        self.events.clear();
        for (d, t) in fs::read_to_string(Self::path()).unwrap_or_default().lines().filter_map(|l| l.split_once('\t')) {
            if let Ok(d) = d.parse() {
                self.events.entry(d).or_default().push(t.to_string());
            }
        }
    }

    /// Ao abrir a app: volta ao dia de hoje.
    pub fn open(&mut self) {
        self.day = today();
        let (y, m, _) = date(self.day);
        self.month = y * 12 + m - 1;
        self.adding = None;
    }

    fn save(&mut self) {
        self.events.retain(|_, v| !v.is_empty());
        let t: String = self.events.iter().flat_map(|(d, v)| v.iter().map(move |t| format!("{d}\t{t}\n"))).collect();
        if let Err(e) = write(&Self::path(), &t) {
            eprintln!("[ui] calendário: {e}");
        }
    }

    /// Próximo evento a partir de hoje: (nome, quando).
    pub fn next(&self) -> Option<(String, String)> {
        let t = today();
        let (d, v) = self.events.range(t..).next()?;
        let when = match d - t {
            0 => "hoje".into(),
            1 => "amanhã".into(),
            _ => {
                let (_, m, d) = date(*d);
                crate::lang::day(d, &MONTHS[m as usize - 1].to_lowercase())
            }
        };
        Some((v.first()?.clone(), when))
    }

    pub fn act(&mut self, a: Act, time: Duration) {
        match a {
            Act::Month(n) => {
                self.month += n as i64;
                self.day = days(self.month.div_euclid(12), self.month.rem_euclid(12) + 1, 1);
            }
            Act::Day(d) => self.day = d,
            Act::New => {
                self.adding = Some(Editor::default());
                self.keyboard.reset();
            }
            Act::Back => self.adding = None,
            Act::Open(i) => {
                if let Some(v) = self.events.get_mut(&self.day).filter(|v| i < v.len()) {
                    v.remove(i);
                    self.save();
                }
            }
            Act::Key(k) => {
                let (Some(e), Some((k, _))) = (&mut self.adding, self.keyboard.press(k, time)) else { return };
                if k != Key::Enter {
                    if e.text.chars().count() < 60 || k == Key::Delete {
                        e.key(k);
                    }
                    return;
                }
                let t = e.text.trim().to_string();
                self.adding = None;
                if !t.is_empty() {
                    self.events.entry(self.day).or_default().push(t);
                    self.save();
                }
            }
            _ => {}
        }
    }

    pub fn draw(&mut self, v: &mut View) {
        let (_, m, d) = date(self.day);
        let chosen = crate::lang::day(d, &MONTHS[m as usize - 1].to_lowercase());
        if let Some(e) = &self.adding {
            v.back(&chosen);
            v.c.rect(16.0, 164.0, 358.0, 56.0, 18.0, SURFACE);
            let end = v.c.measure(SIZE);
            let w: f32 = e.text.chars().map(&end).sum();
            // Texto comprido: mostra o fim, onde se escreve
            let skip = (w - 318.0).max(0.0);
            let mut cut = 0.0;
            let shown: String = e.text.chars().skip_while(|c| { let s = cut < skip; if s { cut += end(*c); } s }).collect();
            v.c.raw(&shown, 34.0, 192.0, 0.0, SIZE, Regular, 0.0, FG);
            v.c.rect(35.0 + w - cut, 181.0, 2.0, 22.0, 1.0, crate::theme::color(4));
            if e.text.is_empty() {
                v.c.text("10:00 Reunião", 42.0, 192.0, 0.0, SIZE, Regular, 0.0, GRIP);
            }
            keys(v, &self.keyboard);
            return;
        }
        let (y, m) = (self.month.div_euclid(12), self.month.rem_euclid(12));
        v.c.text(MONTHS[m as usize], 24.0, 88.0, 0.0, 30.0, Bold, 0.0, FG);
        v.c.text(&y.to_string(), 24.0, 116.0, 0.0, 15.0, Regular, 0.0, MUTED);
        v.c.icon("M15 5l-7 7 7 7", 276.0, 76.0, 24.0, FG);
        v.c.icon("M9 5l7 7-7 7", 332.0, 76.0, 24.0, FG);
        v.zone([260.0, 60.0, 56.0, 56.0], Act::Month(-1));
        v.zone([316.0, 60.0, 74.0, 56.0], Act::Month(1));
        let first = days(y, m + 1, 1);
        let count = days(y + (m == 11) as i64, (m + 1) % 12 + 1, 1) - first;
        // 1970-01-01 foi quinta; as semanas começam à segunda
        let lead = (first + 3).rem_euclid(7);
        let col = |i: i64| 45.0 + i as f32 * 50.0;
        for (i, t) in crate::lang::initials().iter().enumerate() {
            v.c.raw(t, col(i as i64), 154.0, 0.5, 13.0, Regular, 0.0, MUTED);
        }
        let now = today();
        for i in 0..count {
            let (x, y) = (col((lead + i) % 7), 190.0 + ((lead + i) / 7) as f32 * 46.0);
            let z = first + i;
            let on = z == self.day;
            if on {
                v.c.rect(x - 19.0, y - 19.0, 38.0, 38.0, 19.0, FG);
            } else if z == now {
                v.c.outline(x - 19.0, y - 19.0, 38.0, 38.0, 19.0, 1.5, FG);
            }
            v.c.text(&(i + 1).to_string(), x, y, 0.5, 16.0, if z == now { Bold } else { Regular }, 0.0, if on { BG } else { FG });
            if self.events.contains_key(&z) {
                v.c.rect(x - 2.5, y + 11.0, 5.0, 5.0, 2.5, if on { BG } else { crate::theme::color(4) });
            }
            v.zone([x - 25.0, y - 23.0, 50.0, 46.0], Act::Day(z));
        }
        let mut y = 480.0;
        v.c.rect(24.0, y - 12.0, 342.0, 1.0, 0.0, LINE);
        v.c.text(&chosen, 24.0, y + 22.0, 0.0, 17.0, SemiBold, 0.0, FG);
        v.c.rect(330.0, y + 2.0, 40.0, 40.0, 20.0, FG);
        v.c.icon("M12 5v14M5 12h14", 340.0, y + 12.0, 20.0, BG);
        v.zone([310.0, y - 8.0, 80.0, 60.0], Act::New);
        y += 58.0;
        let list = self.events.get(&self.day).map_or(&[][..], |v| v);
        if list.is_empty() {
            v.c.text("Sem eventos", 24.0, y + 16.0, 0.0, 15.0, Regular, 0.0, MUTED);
        }
        for (i, t) in list.iter().enumerate().take(((v.h - 50.0 - y) / 56.0) as usize) {
            v.c.rect(16.0, y, 358.0, 48.0, 16.0, SURFACE);
            v.c.raw(&crate::short(t, 34), 34.0, y + 24.0, 0.0, 15.0, Regular, 0.0, FG);
            v.c.icon("M7 7l10 10M17 7L7 17", 338.0, y + 14.0, 20.0, MUTED);
            v.zone([326.0, y, 64.0, 48.0], Act::Open(i));
            y += 56.0;
        }
    }

    pub fn keyboard(&mut self) -> Option<&mut Keyboard> {
        self.adding.is_some().then_some(&mut self.keyboard)
    }
}

// --- Calculadora -----------------------------------------------------------

#[derive(Default)]
pub struct Calc {
    text: String,
    /// O que está à vista é um resultado: escrever um número recomeça
    done: bool,
}

/// Resolve uma conta com + − × ÷ %, pela ordem certa.
pub fn solve(t: &str) -> Option<f64> {
    let mut sum = 0.0;
    let mut term: Option<f64> = None;
    let mut op = '+';
    let mut chars = t.chars().peekable();
    loop {
        let mut n = String::new();
        if chars.peek() == Some(&'−') {
            chars.next();
            n.push('-');
        }
        while let Some(c) = chars.next_if(|c| c.is_ascii_digit() || *c == ',') {
            n.push(if c == ',' { '.' } else { c });
        }
        let mut x: f64 = n.parse().ok()?;
        while chars.next_if_eq(&'%').is_some() {
            x /= 100.0;
        }
        term = Some(match (op, term) {
            ('×', Some(a)) => a * x,
            ('÷', Some(_)) if x == 0.0 => return None,
            ('÷', Some(a)) => a / x,
            ('−', a) => {
                sum += a.unwrap_or(0.0);
                -x
            }
            (_, a) => {
                sum += a.unwrap_or(0.0);
                x
            }
        });
        match chars.next() {
            Some(c) => op = c,
            None => return Some(sum + term?).filter(|r| r.is_finite()),
        }
    }
}

/// Número com vírgula, sem o lixo binário das casas longínquas.
pub fn show(x: f64) -> String {
    let t = if x != 0.0 && !(1e-6..1e12).contains(&x.abs()) {
        format!("{x:.6e}")
    } else {
        let whole = x.abs().log10().max(0.0) as usize;
        let t = format!("{x:.*}", 11usize.saturating_sub(whole));
        if t.contains('.') { t.trim_end_matches('0').trim_end_matches('.').to_string() } else { t }
    };
    let t = if t == "-0" { "0".into() } else { t };
    t.replace('.', ",").replace('-', "−")
}

impl Calc {
    pub fn act(&mut self, a: Act) {
        let Act::Calc(k) = a else { return };
        let op = |c: char| "+−×÷".contains(c);
        let last = self.text.chars().next_back();
        if std::mem::take(&mut self.done) && (k.is_ascii_digit() || k == ',' || self.text.contains('e')) {
            self.text.clear();
        }
        match k {
            'C' => self.text.clear(),
            '<' => {
                self.text.pop();
            }
            '=' => {
                if let Some(r) = solve(&self.text) {
                    self.text = show(r);
                    self.done = true;
                }
            }
            _ if self.text.chars().count() >= 40 => {}
            // Um sinal novo substitui o anterior; a conta pode começar por menos
            _ if op(k) => {
                // O menos pode vir depois de × ou ÷: 3 × −2
                if !(k == '−' && last.is_some_and(|c| c == '×' || c == '÷')) {
                    while self.text.ends_with(op) {
                        self.text.pop();
                    }
                }
                if !self.text.is_empty() || k == '−' {
                    self.text.push(k);
                }
            }
            '%' if !last.is_some_and(|c| c.is_ascii_digit()) => {}
            ',' => {
                let n = self.text.rsplit(op).next().unwrap_or("");
                if !n.contains(',') {
                    self.text += if n.is_empty() { "0," } else { "," };
                }
            }
            _ => self.text.push(k),
        }
    }

    pub fn draw(&self, v: &mut View) {
        let top = v.h - 46.0 - 5.0 * 90.0;
        let n = self.text.chars().count();
        let size = (340.0 / (n.max(1) as f32 * 0.62)).clamp(17.0, 60.0);
        let t = if self.text.is_empty() { "0" } else { &self.text };
        v.c.text(t, 366.0, top - 110.0, 1.0, size, Light, 0.0, FG);
        if let Some(r) = solve(&self.text).filter(|_| !self.done && self.text.contains(['+', '−', '×', '÷', '%'])) {
            v.c.text(&show(r), 366.0, top - 50.0, 1.0, 24.0, Regular, 0.0, MUTED);
        }
        for (i, k) in "C<%÷789×456−123+0 ,=".chars().enumerate() {
            if k == ' ' {
                continue;
            }
            let (x, y) = (16.0 + (i % 4) as f32 * 91.0, top + (i / 4) as f32 * 90.0);
            let w = if k == '0' { 176.0 } else { 85.0 };
            let (bg, fg) = match k {
                '=' => (FG, BG),
                '0'..='9' | ',' => (SURFACE, FG),
                _ => (0x24252c, FG),
            };
            v.c.rect(x, y, w, 82.0, 28.0, bg);
            if k == '<' {
                v.c.icon("M9 5h12v14H9l-6-7zM12 9.5l5 5M17 9.5l-5 5", x + w / 2.0 - 13.0, y + 28.0, 26.0, fg);
            } else {
                v.c.text(&k.to_string(), x + w / 2.0, y + 41.0, 0.5, 28.0, Regular, 0.0, fg);
            }
            v.zone([x - 3.0, y - 4.0, w + 6.0, 90.0], Act::Calc(k));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contas() {
        for (t, r) in [("2+3×4", "14"), ("10÷4", "2,5"), ("0,1+0,2", "0,3"), ("−5+2", "−3"), ("200×10%", "20"), ("7−2−1", "4"), ("6÷2×3", "9"), ("3×−2", "−6"), ("1÷3", "0,33333333333")] {
            assert_eq!(solve(t).map(show).as_deref(), Some(r), "{t}");
        }
        assert!(solve("5÷0").is_none() && solve("5+").is_none() && solve("").is_none());
        let mut c = Calc::default();
        "12+−×3=".chars().for_each(|k| c.act(Act::Calc(k)));
        assert_eq!(c.text, "36");
        "7,,5".chars().for_each(|k| c.act(Act::Calc(k)));
        assert_eq!(c.text, "7,5");
    }

    #[test]
    fn datas() {
        assert_eq!((days(1970, 1, 1), days(2026, 12, 30), days(2000, 2, 29)), (0, 20_817, 11_016));
        for z in (-200_000..200_000).step_by(37) {
            let (y, m, d) = date(z);
            assert_eq!(days(y, m, d), z);
        }
    }

    #[test]
    fn texto() {
        let mut e = Editor::default();
        for k in [Key::Char('n'), Key::Char('a'), Key::Accent('~'), Key::Char('o'), Key::Accent('ç'), Key::Accent('´')] {
            e.key(k);
        }
        assert_eq!(e.text, "nãoç");
        e.at = 1;
        e.key(Key::Delete);
        assert_eq!((e.text.as_str(), e.at), ("ãoç", 0));
        let e = Editor::new("um dois tres\n\nabcdefghijkl".into());
        let l: Vec<&str> = e.wrap(|_| 1.0, 8.0).iter().map(|&(a, b)| &e.text[a..b]).collect();
        assert_eq!(l, ["um dois ", "tres", "", "abcdefgh", "ijkl"]);
    }
}
