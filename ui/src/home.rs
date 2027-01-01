//! Ecrã inicial: páginas com apps, widgets e pastas onde se quiser, ou a
//! Órbita, com as apps a rodar à volta da lua.

use crate::draw::{Canvas, Weight::*};
use crate::{face, inside, keyboard, lang, lay, settings, short, theme, widgets, window};
use crate::{mix, Act, Clock, Hit, Ui, Glide, APPS, BG, CALC, CALENDAR, CLOCK, FG, FILES, GALLERY, LINE, MUTED, NOTES, SETTINGS, SHEET, SURFACE, TERMINAL};
use std::f32::consts::TAU;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

/// Página da doca, que está em todas
pub const DOCK: u8 = 255;
const COLS: u8 = 4;
const TILE_W: f32 = 83.5;
pub const TILE_H: f32 = 96.0;
const STEP: (f32, f32) = (91.5, 104.0);
const PAGES: usize = 9;
/// Tempo encostado ao lado até a página mudar
const AT_EDGE: Duration = Duration::from_millis(550);
const IN_FOLDER: usize = 9;
/// Apps que fazem alguma coisa; as outras não aparecem
pub const LIVE: [usize; 8] = [NOTES, CALENDAR, CLOCK, TERMINAL, SETTINGS, CALC, FILES, GALLERY];
const FOLDERS: [&str; 6] = ["Pasta", "Ferramentas", "Trabalho", "Estudo", "Jogos", "Favoritas"];

/// Estilos do início: nome, explicação e desenho
pub const STYLES: [(&str, &str); 2] = [
    ("Páginas", "Apps, pastas e widgets onde quiseres"),
    ("Órbita", "As apps rodam à volta da lua de hoje"),
];
pub const ORBIT: u8 = 1;

#[derive(Clone, PartialEq, Debug)]
pub enum Item {
    App(usize),
    Widget(u8),
    /// Nome (lugar em FOLDERS) e apps
    Folder(u8, Vec<usize>),
}

impl Item {
    fn span(&self) -> u8 {
        if matches!(self, Item::Widget(_)) { 2 } else { 1 }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Spot {
    page: u8,
    col: u8,
    row: u8,
}

impl Spot {
    /// Topo da grelha e número de filas. A primeira página tem o relógio.
    fn area(page: u8, h: f32) -> (f32, u8) {
        match page {
            DOCK => (h - 136.0, 1),
            0 => (widgets::TOP, 2),
            _ => (52.0, 6),
        }
    }

    fn rect(self, span: u8, h: f32) -> (f32, f32, f32) {
        let x = 16.0 + self.col as f32 * STEP.0;
        (x, Self::area(self.page, h).0 + self.row as f32 * STEP.1, TILE_W + (span - 1) as f32 * STEP.0)
    }

    /// Lugar debaixo do ponto, na página `page` ou na doca.
    fn under(page: u8, p: (f32, f32), h: f32) -> Option<Spot> {
        let page = if p.1 >= h - 140.0 { DOCK } else { page };
        let (top, rows) = Self::area(page, h);
        let row = ((p.1 - top) / STEP.1).floor();
        let col = ((p.0 - 12.0) / STEP.0).clamp(0.0, COLS as f32 - 1.0) as u8;
        (row >= 0.0 && row < rows as f32).then_some(Spot { page, col, row: row as u8 })
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Placed {
    at: Spot,
    pub item: Item,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Grid(pub Vec<Placed>);

impl Default for Grid {
    fn default() -> Self {
        Self::old(&[NOTES, CALENDAR, SETTINGS, TERMINAL], &[])
    }
}

impl Grid {
    /// A partir da doca e dos widgets de antes das páginas.
    pub fn old(dock: &[usize], list: &[u8]) -> Self {
        let mut g = Grid(vec![]);
        for (i, &a) in dock.iter().enumerate().take(COLS as usize) {
            g.put(Spot { page: DOCK, col: i as u8, row: 0 }, Item::App(a));
        }
        for (i, &w) in list.iter().enumerate().take(4) {
            g.put(Spot { page: 0, col: i as u8 % 2 * 2, row: i as u8 / 2 }, Item::Widget(w));
        }
        g
    }

    /// Só aceita o que existe e cabe.
    fn put(&mut self, at: Spot, item: Item) -> bool {
        let known = match &item {
            Item::App(a) => LIVE.contains(a),
            Item::Widget(w) => (*w as usize) < widgets::ALL.len(),
            Item::Folder(n, l) => (*n as usize) < FOLDERS.len() && l.len() > 1 && l.len() <= IN_FOLDER && l.iter().all(|a| LIVE.contains(a)),
        };
        let ok = known && self.free(at, item.span());
        if ok {
            self.0.push(Placed { at, item });
        }
        ok
    }

    pub fn text(&self) -> String {
        let one = |p: &Placed| {
            let what = match &p.item {
                Item::App(a) => format!("a{a}"),
                Item::Widget(w) => format!("w{w}"),
                Item::Folder(n, l) => format!("f{n}:{}", l.iter().map(|a| a.to_string()).collect::<Vec<_>>().join("+")),
            };
            format!("{},{},{},{what}", p.at.page, p.at.col, p.at.row)
        };
        self.0.iter().map(one).collect::<Vec<_>>().join(";")
    }

    pub fn parse(t: &str) -> Self {
        let mut g = Grid(vec![]);
        for part in t.split(';') {
            let mut f = part.splitn(4, ',');
            let mut num = || f.next()?.parse::<u8>().ok();
            let (Some(page), Some(col), Some(row)) = (num(), num(), num()) else { continue };
            let Some((kind, v)) = f.next().and_then(|w| w.split_at_checked(1)) else { continue };
            let item = match kind {
                "a" => v.parse().ok().map(Item::App),
                "w" => v.parse().ok().map(Item::Widget),
                "f" => v.split_once(':').and_then(|(n, l)| Some(Item::Folder(n.parse().ok()?, l.split('+').filter_map(|a| a.parse().ok()).collect()))),
                _ => None,
            };
            if let Some(item) = item {
                g.put(Spot { page, col, row }, item);
            }
        }
        g.tidy();
        g
    }

    fn at(&self, s: Spot) -> Option<usize> {
        self.0.iter().position(|p| p.at.page == s.page && p.at.row == s.row && (p.at.col..p.at.col + p.item.span()).contains(&s.col))
    }

    fn free(&self, s: Spot, span: u8) -> bool {
        let rows = Spot::area(s.page, 800.0).1;
        let fits = s.row < rows && s.col as u16 + span as u16 <= COLS as u16 && (s.page == DOCK && span == 1 || (s.page as usize) < PAGES);
        fits && (0..span).all(|i| self.at(Spot { col: s.col + i, ..s }).is_none())
    }

    /// Primeiro lugar vago a partir da página `page`.
    fn vacant(&self, page: u8, span: u8) -> Option<Spot> {
        (page..PAGES as u8).find_map(|page| {
            let rows = Spot::area(page, 800.0).1;
            (0..rows).flat_map(|row| (0..COLS).step_by(span as usize).map(move |col| Spot { page, col, row })).find(|&s| self.free(s, span))
        })
    }

    pub fn pages(&self) -> usize {
        self.0.iter().filter(|p| p.at.page != DOCK).map(|p| p.at.page as usize + 1).max().unwrap_or(1)
    }

    /// Larga `item` em `s`: num lugar vago fica lá; em cima de outra app faz
    /// uma pasta. Devolve se coube.
    fn drop(&mut self, item: Item, s: Spot) -> bool {
        let s = Spot { col: s.col.min(COLS - item.span()), ..s };
        if self.free(s, item.span()) {
            return self.put(s, item);
        }
        let (Some(i), Item::App(new)) = (self.at(s), item) else { return false };
        match &mut self.0[i].item {
            Item::App(old) if *old != new => self.0[i].item = Item::Folder(0, vec![*old, new]),
            Item::Folder(_, l) if l.len() < IN_FOLDER && !l.contains(&new) => l.push(new),
            _ => return false,
        }
        true
    }

    /// Pastas com uma app só voltam a ser a app; páginas vazias desaparecem.
    fn tidy(&mut self) {
        self.0.retain(|p| !matches!(&p.item, Item::Folder(_, l) if l.is_empty()));
        for p in &mut self.0 {
            if let Item::Folder(_, l) = &p.item {
                if l.len() == 1 {
                    p.item = Item::App(l[0]);
                }
            }
        }
        let mut page = 1;
        while page < self.pages() as u8 {
            if self.0.iter().any(|p| p.at.page == page) {
                page += 1;
            } else {
                self.0.iter_mut().filter(|p| p.at.page != DOCK && p.at.page > page).for_each(|p| p.at.page -= 1);
            }
        }
    }

    pub fn widgets(&self) -> Vec<u8> {
        self.0.iter().filter_map(|p| if let Item::Widget(w) = p.item { Some(w) } else { None }).collect()
    }

    /// Doca à maneira antiga, com quatro apps, para uma versão anterior a ler.
    pub fn dock(&self) -> Vec<usize> {
        let mut l: Vec<usize> = self.0.iter().filter(|p| p.at.page == DOCK).filter_map(|p| if let Item::App(a) = p.item { Some(a) } else { None }).collect();
        for a in LIVE {
            if l.len() < 4 && !l.contains(&a) {
                l.push(a);
            }
        }
        l.truncate(4);
        l
    }

    /// Apps do início, sem repetir: são as que andam à volta da lua.
    fn favourites(&self) -> Vec<usize> {
        let mut out = vec![];
        let mut add = |a: usize| if !out.contains(&a) && out.len() < 8 { out.push(a) };
        for dock in [true, false] {
            for p in self.0.iter().filter(|p| (p.at.page == DOCK) == dock) {
                match &p.item {
                    Item::App(a) => add(*a),
                    Item::Folder(_, l) => l.iter().for_each(|a| add(*a)),
                    Item::Widget(_) => {}
                }
            }
        }
        LIVE.into_iter().for_each(add);
        out
    }
}

/// Página à vista, a deslizar com o dedo ou sozinha.
pub struct Slider {
    pub page: usize,
    x: f32,
    flow: Glide,
}

impl Default for Slider {
    fn default() -> Self {
        Self { page: 0, x: 0.0, flow: Glide::new(18.0, 0.0008) }
    }
}

impl Slider {
    fn go(&mut self, page: usize) {
        self.page = page;
        self.flow.x = self.x;
        self.flow.go(page as f32);
    }

    fn drag(&mut self, by: f32, pages: usize) {
        let (x, last) = (self.page as f32 + by, pages as f32 - 1.0);
        // Nas pontas o dedo faz força
        self.x = if x < 0.0 { x * 0.3 } else if x > last { last + (x - last) * 0.3 } else { x };
        self.flow.hold(self.x);
    }

    fn tick(&mut self) -> bool {
        let moved = self.flow.tick(crate::spring::dt());
        if moved {
            self.x = self.flow.x;
        }
        moved
    }

    fn sliding(&self) -> bool {
        (self.x - self.page as f32).abs() > 0.0005
    }
}

/// O que o dedo leva.
pub struct Carry {
    item: Item,
    /// O início como estava, se não couber em lado nenhum
    before: Grid,
    /// Do dedo ao canto do cartão
    off: (f32, f32),
    at: (f32, f32),
    layer: Pixmap,
    to: Option<Spot>,
    mark: Pixmap,
    /// Encostado a um lado desde quando, aqui e na hora do toque: a página muda
    edge: Option<(Instant, Duration)>,
    bin: [Pixmap; 2],
}

#[derive(Default)]
pub struct Orbit {
    angle: f32,
    speed: f32,
    last: Option<Instant>,
    /// Ângulo do dedo na última vez, e quando
    grab: Option<(f32, Instant)>,
    tiles: Vec<(usize, Pixmap)>,
}

const ORBIT_R: f32 = 136.0;
const ORBIT_TILE: (f32, f32) = (84.0, 86.0);

impl Orbit {
    fn center(h: f32) -> (f32, f32) {
        (195.0, h * 0.5 + 8.0)
    }

    /// Centro do ícone `i` de `n`.
    fn place(&self, i: usize, n: usize, h: f32) -> (f32, f32) {
        let (a, c) = (self.angle - TAU / 4.0 + TAU * i as f32 / n as f32, Self::center(h));
        (c.0 + ORBIT_R * a.cos(), c.1 + ORBIT_R * a.sin())
    }

    fn spin(&mut self, p: (f32, f32), h: f32) {
        let c = Self::center(h);
        let a = (p.1 - c.1).atan2(p.0 - c.0);
        if let Some((was, at)) = self.grab {
            let by = (a - was + TAU * 1.5).rem_euclid(TAU) - TAU / 2.0;
            let dt = at.elapsed().as_secs_f32().max(0.004);
            self.angle += by;
            self.speed = self.speed * 0.6 + (by / dt).clamp(-14.0, 14.0) * 0.4;
        }
        self.grab = Some((a, Instant::now()));
    }

    fn moving(&self) -> bool {
        self.grab.is_none() && self.speed.abs() > 0.05
    }

    fn tick(&mut self) -> bool {
        let dt = self.last.replace(Instant::now()).map_or(0.0, |t| t.elapsed().as_secs_f32().min(0.05));
        if !self.moving() {
            return false;
        }
        self.angle += self.speed * dt;
        self.speed *= (-2.4 * dt).exp();
        if self.speed.abs() <= 0.05 {
            self.speed = 0.0;
        }
        true
    }
}

/// Tudo o que é do ecrã inicial.
#[derive(Default)]
pub struct Home {
    pub slider: Slider,
    /// Primeiro widget à escolha na edição
    pub offer: usize,
    pub edit: bool,
    pub carry: Option<Carry>,
    /// Pasta aberta: pos é a opacidade
    pub fold: crate::Panel,
    folder: usize,
    fold_l: Option<Pixmap>,
    pub orbit: Orbit,
    /// Fundo e doca; cada página; e a composição da página à vista
    base_l: Option<Pixmap>,
    pages_l: Vec<Option<Pixmap>>,
    all_l: Option<Pixmap>,
    dots_l: Option<(usize, usize, Pixmap)>,
    /// O que se procura na lista de apps
    pub find: Option<String>,
    pub board: Option<keyboard::Keyboard>,
}

impl Home {
    /// Falta desenhar alguma coisa do que está à vista.
    pub fn stale(&self) -> bool {
        self.base_l.is_none()
    }
}

/// Sem acentos nem maiúsculas, para a pesquisa.
fn plain(t: &str) -> String {
    let base = |c: char| match c {
        'á' | 'à' | 'â' | 'ã' => 'a',
        'é' | 'ê' => 'e',
        'í' => 'i',
        'ó' | 'ô' | 'õ' => 'o',
        'ú' => 'u',
        'ç' => 'c',
        _ => c,
    };
    t.to_lowercase().chars().map(base).collect()
}

fn folder_tile(c: &mut Canvas, name: u8, list: &[usize], (x, y, w): (f32, f32, f32)) {
    c.tile(x, y, w, TILE_H);
    let top = if theme::labels() { y + 13.0 } else { y + 25.0 };
    // Com uma fila só, fica ao meio
    let top = if list.len() <= 2 { top + 10.0 } else { top };
    for (i, &a) in list.iter().enumerate().take(4) {
        let (dx, dy) = ((i % 2) as f32 * 24.0, (i / 2) as f32 * 21.0);
        c.icon(APPS[a].1, x + w / 2.0 - 21.0 + dx, top + dy, 18.0, theme::icon());
    }
    if theme::labels() {
        c.text(FOLDERS[name as usize], x + w / 2.0, y + 70.0, 0.5, 13.0, Regular, 0.0, FG);
    }
}

fn draw_item(c: &mut Canvas, item: &Item, r: (f32, f32, f32), info: &widgets::Info) {
    match item {
        Item::App(a) => Ui::app_tile(c, *a, r),
        Item::Widget(w) => widgets::draw(c, *w, r, info),
        Item::Folder(n, l) => folder_tile(c, *n, l, r),
    }
}

fn draw_clock(c: &mut Canvas, s: &settings::Settings, now: &Clock) {
    match s.home_face {
        0 => {}
        1 => return face::home(c, s.face, now),
        n => return face::home(c, n - 2, now),
    }
    c.text(&now.time, 24.0, 180.0, 0.0, 104.0, Light, -4.0, theme::clock());
    c.text(&now.date, 24.0, 254.0, 0.0, 17.0, Regular, 0.0, MUTED);
}

/// Fundo da Órbita: hora, lua e o caminho das apps.
fn draw_space(c: &mut Canvas, now: &Clock, h: f32) {
    c.text(&now.time, 195.0, 118.0, 0.5, 64.0, Light, -2.0, theme::clock());
    c.text(&now.date, 195.0, 166.0, 0.5, 15.0, Regular, 0.0, MUTED);
    let (x, y) = Orbit::center(h);
    c.ring(x, y, ORBIT_R, 1.0, 1.0, LINE);
    let (dark, lit) = if theme::light() { (0x4b4c55 | theme::FIXED, 0xffffff) } else { (0x24252c, theme::clock()) };
    face::moon(c, x, y, 56.0, now.moon, dark, lit);
}

/// Miniatura do início, para as páginas da Personalização.
pub fn mini(c: &mut Canvas, s: &settings::Settings, style: u8, now: &Clock, h: f32) {
    c.wall(s.wall_home);
    if style == ORBIT {
        draw_space(c, now, h);
        let (list, o) = (s.home.favourites(), Orbit::default());
        for (i, &a) in list.iter().enumerate() {
            let (x, y) = o.place(i, list.len(), h);
            c.rect(x - 28.0, y - 28.0, 56.0, 56.0, 28.0, SURFACE);
            c.icon(APPS[a].1, x - 13.0, y - 13.0, 26.0, theme::icon());
        }
        return;
    }
    draw_clock(c, s, now);
    let info = widgets::Info { moon: now.moon, ..widgets::Info::default() };
    for p in s.home.0.iter().filter(|p| p.at.page == 0 || p.at.page == DOCK) {
        draw_item(c, &p.item, p.at.rect(p.item.span(), h), &info);
    }
}

/// Junta uma camada pequena à linha `y`, com o canto em (`left`, `top`).
fn stamp(y: usize, dst: &mut [u8], pm: &Pixmap, left: f32, top: f32, alpha: f32) {
    let (left, top) = (left.round() as isize, top.round() as isize);
    let (row, w) = (y as isize - top, pm.width() as isize);
    if row < 0 || row >= pm.height() as isize {
        return;
    }
    let all = dst.len() as isize / 4;
    let (a, b) = (left.clamp(0, all), (left + w).clamp(0, all));
    if a < b {
        let src = &pm.data()[(row * w * 4) as usize..((row + 1) * w * 4) as usize];
        lay(&mut dst[a as usize * 4..b as usize * 4], &src[(a - left) as usize * 4..(b - left) as usize * 4], (alpha.clamp(0.0, 1.0) * 256.0) as u16);
    }
}

impl Ui {
    fn orbiting(&self) -> bool {
        self.prefs.launcher == ORBIT
    }

    /// A página `page` mudou, ou todas com `None`.
    pub fn forget_home(&mut self) {
        let h = &mut self.home;
        (h.base_l, h.all_l, h.fold_l) = (None, None, None);
        h.pages_l.clear();
        h.orbit.tiles.clear();
    }

    fn info(&self) -> widgets::Info {
        let st = &self.wifi.status;
        widgets::Info {
            battery: self.battery,
            wifi_on: st.on,
            network: st.connected().map(String::from),
            bars: self.look.bars,
            lamp: self.on[crate::panel::TORCH],
            bt: self.bt.on.then(|| self.bt.connected().unwrap_or("").to_string()),
            mode: self.prefs.mode,
            moon: self.clock.moon,
            event: self.calendar.next(),
            note: self.notes.first(),
        }
    }

    fn items(&self, c: &mut Canvas, page: u8) {
        let info = self.info();
        for p in self.prefs.home.0.iter().filter(|p| p.at.page == page) {
            let r = p.at.rect(p.item.span(), self.h);
            draw_item(c, &p.item, r, &info);
            if self.home.edit {
                // O sinal de menos tira o que lá está
                c.outline(r.0, r.1, r.2, TILE_H, theme::radius(), 1.5, MUTED);
                c.rect(r.0 + r.2 - 19.0, r.1 - 5.0, 24.0, 24.0, 12.0, FG);
                c.rect(r.0 + r.2 - 13.0, r.1 + 6.0, 12.0, 2.0, 1.0, BG);
            }
        }
    }

    fn draw_page(&self, page: usize) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        if page == 0 {
            draw_clock(&mut c, &self.prefs, &self.clock);
            c.rect(24.0, 312.0, 342.0, 1.0, 0.0, LINE);
            c.rect(24.0, 383.0, 342.0, 1.0, 0.0, LINE);
            self.draw_event(&mut c, 348.0);
        }
        self.items(&mut c, page as u8);
        c.pm
    }

    fn draw_event(&self, c: &mut Canvas, y: f32) {
        match self.calendar.next() {
            Some((name, when)) => {
                c.raw(&short(&name, 24), 24.0, y, 0.0, 17.0, Regular, 0.0, FG);
                c.text(&when, 366.0, y, 1.0, 15.0, Regular, 0.0, MUTED);
            }
            None => c.text("Sem eventos marcados", 24.0, y, 0.0, 17.0, Regular, 0.0, MUTED),
        }
    }

    /// Botões da edição: estilo e fundo, e por baixo os widgets.
    fn edit_button(&self, i: usize) -> (f32, f32, f32) {
        crate::cell(i, 3, 25.0, self.h - 160.0, 36.0, 6.0)
    }

    fn edit_widget(&self, i: usize) -> (f32, f32, f32) {
        crate::cell(i, 3, 25.0, self.h - 118.0, 36.0, 6.0)
    }

    /// Widget no lugar `i` da edição; no último está o botão para ver mais.
    fn offered(&self, i: usize) -> Option<usize> {
        (i < 5).then(|| (self.home.offer + i) % widgets::ALL.len())
    }

    fn draw_base(&self) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        c.wall(self.prefs.wall_home);
        if self.orbiting() {
            draw_space(&mut c, &self.clock, self.h);
            let y = self.h - 122.0;
            match self.calendar.next() {
                Some((name, when)) => {
                    c.raw(&short(&name, 30), 195.0, y - 11.0, 0.5, 15.0, Regular, 0.0, FG);
                    c.text(&when, 195.0, y + 11.0, 0.5, 13.0, Regular, 0.0, MUTED);
                }
                None => c.text("Sem eventos marcados", 195.0, y, 0.5, 15.0, Regular, 0.0, MUTED),
            }
            if self.hint {
                c.text("Roda com o dedo. A lua abre todas as apps", 195.0, self.h - 78.0, 0.5, 13.0, Regular, 0.0, MUTED);
            }
            return c.pm;
        }
        if self.home.edit {
            c.text("Toca num widget para o pôr nesta página", 195.0, self.h - 178.0, 0.5, 13.0, Regular, 0.0, MUTED);
            for (i, name) in ["Estilo do início", "Relógio", "Fundo de ecrã"].into_iter().enumerate() {
                let (x, y, w) = self.edit_button(i);
                c.rect(x, y, w, 36.0, 14.0, FG);
                c.text(name, x + w / 2.0, y + 18.0, 0.5, 13.0, SemiBold, 0.0, BG);
            }
            for i in 0..6 {
                let (x, y, w) = self.edit_widget(i);
                // O último mostra os seguintes
                let name = self.offered(i).map_or("Mais", |w| widgets::ALL[w].0);
                c.rect(x, y, w, 36.0, 14.0, if i == 5 { 0x3a3b44 } else { SURFACE });
                c.text(name, x + w / 2.0, y + 18.0, 0.5, 13.0, SemiBold, 0.0, FG);
            }
            return c.pm;
        }
        if self.hint && self.prefs.home.pages() == 1 {
            c.text("Mantém premido um ícone ou o fundo para mudar", 195.0, self.h - 156.0, 0.5, 13.0, Regular, 0.0, MUTED);
        }
        self.items(&mut c, DOCK);
        c.pm
    }

    fn page_count(&self) -> usize {
        // A levar qualquer coisa há sempre uma página nova à direita
        let n = self.prefs.home.pages().max(self.home.slider.page + 1);
        if self.home.carry.is_some() { (n + 1).min(PAGES) } else { n }
    }

    fn page_layer(&mut self, page: usize) {
        if self.home.pages_l.len() <= page {
            self.home.pages_l.resize_with(page + 1, || None);
        }
        if self.home.pages_l[page].is_none() {
            self.home.pages_l[page] = Some(self.draw_page(page));
        }
    }

    /// Camadas do início que faltam para o quadro seguinte.
    pub fn prepare_home(&mut self) {
        if self.home.base_l.is_none() {
            self.home.base_l = Some(self.draw_base());
            self.home.all_l = None;
        }
        if self.orbiting() {
            if self.home.orbit.tiles.is_empty() {
                self.home.orbit.tiles = self.orbit_tiles();
            }
        } else {
            let (x, now) = (self.home.slider.x.max(0.0), self.home.slider.page);
            for page in [x as usize, x.ceil() as usize] {
                if self.home.slider.sliding() && page < PAGES {
                    self.page_layer(page);
                }
            }
            if !self.home.slider.sliding() && self.home.all_l.is_none() {
                self.page_layer(now);
                let mut pm = self.home.base_l.clone().expect("acabada de desenhar");
                if let Some(Some(l)) = self.home.pages_l.get(now) {
                    lay(pm.data_mut(), l.data(), 256);
                }
                self.home.all_l = Some(pm);
            }
            let n = if self.home.edit { 0 } else { self.page_count() };
            if self.home.dots_l.as_ref().is_none_or(|d| (d.0, d.1) != (now, n)) {
                let px = |v: f32| (v * self.s) as usize;
                let mut c = Canvas::new(self.w, px(8.0), self.s, &self.fonts);
                for i in 0..if n > 1 { n } else { 0 } {
                    let x = 195.0 + (i as f32 - (n - 1) as f32 / 2.0) * 13.0;
                    c.rect(x - 2.5, 1.0, 5.0, 5.0, 2.5, if i == now { FG } else { mix(MUTED, BG, 0.55) });
                }
                self.home.dots_l = Some((now, n, c.pm));
            }
        }
        if self.home.fold.pos > 0.0 && self.home.fold_l.is_none() {
            self.home.fold_l = Some(self.draw_fold());
        }
    }

    /// Adianta uma página vizinha; devolve se fez algo.
    pub fn home_ahead(&mut self) -> bool {
        let missing = |h: &Home, p: usize| h.pages_l.get(p).is_none_or(Option::is_none);
        if self.home.base_l.is_none() || !self.orbiting() && self.home.all_l.is_none() || self.orbiting() && self.home.orbit.tiles.is_empty() {
            self.prepare_home();
            return true;
        }
        if self.orbiting() {
            return false;
        }
        let now = self.home.slider.page;
        let near = [now + 1, now.wrapping_sub(1)].into_iter().find(|&p| p < self.prefs.home.pages() && missing(&self.home, p));
        near.inspect(|&p| self.page_layer(p)).is_some()
    }

    /// Uma linha do início, sem o que lhe fica por cima.
    pub fn home_row(&self, y: usize, dst: &mut [u8]) {
        let (n, h) = (dst.len(), &self.home);
        let line = |pm: &Pixmap| y * n..((y + 1) * n).min(pm.data().len());
        let base = h.base_l.as_ref().expect("camada por preparar");
        if self.orbiting() {
            dst.copy_from_slice(&base.data()[line(base)]);
            let (w, half) = (ORBIT_TILE.0 / 2.0, 30.0);
            for (i, (_, pm)) in h.orbit.tiles.iter().enumerate() {
                let (cx, cy) = h.orbit.place(i, h.orbit.tiles.len(), self.h);
                stamp(y, dst, pm, (cx - w) * self.s, (cy - half) * self.s, 1.0);
            }
            return self.fold_row(y, dst);
        }
        match h.all_l.as_ref().filter(|_| !h.slider.sliding()) {
            Some(l) => dst.copy_from_slice(&l.data()[line(l)]),
            None => {
                dst.copy_from_slice(&base.data()[line(base)]);
                let first = h.slider.x.floor();
                for page in [first, first + 1.0] {
                    if let Some(Some(l)) = h.pages_l.get(page.max(0.0) as usize).filter(|_| page >= 0.0) {
                        stamp(y, dst, l, (page - h.slider.x) * n as f32 / 4.0, 0.0, 1.0);
                    }
                }
            }
        }
        if let Some((_, _, l)) = &h.dots_l {
            stamp(y, dst, l, 0.0, (self.h - 147.0) * self.s, 1.0);
        }
        self.fold_row(y, dst);
    }

    fn fold_row(&self, y: usize, dst: &mut [u8]) {
        let k = self.home.fold.pos;
        if let Some(l) = self.home.fold_l.as_ref().filter(|_| k > 0.0) {
            crate::dim(dst, 1.0 - 0.72 * k);
            stamp(y, dst, l, 0.0, (1.0 - k) * 26.0 * self.s, k);
        }
    }

    /// Por cima de tudo: o que o dedo leva e onde vai cair.
    pub fn carry_row(&self, y: usize, dst: &mut [u8]) {
        let Some(c) = &self.home.carry else { return };
        let s = self.s;
        if let Some(to) = c.to {
            let r = to.rect(1, self.h);
            stamp(y, dst, &c.mark, r.0 * s, r.1 * s, 0.9);
        }
        let over = self.over_bin(c.at);
        stamp(y, dst, &c.bin[over as usize], 95.0 * s, (self.h - 38.0) * s, 1.0);
        stamp(y, dst, &c.layer, (c.at.0 - c.off.0) * s, (c.at.1 - c.off.1) * s, if over { 0.5 } else { 0.92 });
    }

    // --- Pastas ----------------------------------------------------------

    fn folder(&self) -> Option<(u8, &Vec<usize>)> {
        match &self.prefs.home.0.get(self.home.folder)?.item {
            Item::Folder(n, l) => Some((*n, l)),
            _ => None,
        }
    }

    /// Cartão da pasta: topo e altura.
    fn fold_card(&self) -> (f32, f32) {
        let rows = self.folder().map_or(1, |f| f.1.len().div_ceil(3)) as f32;
        let tall = 66.0 + rows * STEP.1 + 8.0;
        (self.h / 2.0 - tall / 2.0, tall)
    }

    fn fold_app(&self, i: usize) -> (f32, f32, f32) {
        crate::cell(i, 3, 48.0, self.fold_card().0 + 66.0, TILE_H, 8.0)
    }

    fn draw_fold(&self) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        let Some((name, list)) = self.folder() else { return c.pm };
        let (y, tall) = self.fold_card();
        c.rect(32.0, y, 326.0, tall, 30.0, SHEET);
        c.text(FOLDERS[name as usize], 195.0, y + 30.0, 0.5, 19.0, SemiBold, 0.0, FG);
        c.text("Toca no nome para mudar", 195.0, y + 51.0, 0.5, 11.5, Regular, 0.0, MUTED);
        for (i, &a) in list.iter().enumerate() {
            Self::app_tile(&mut c, a, self.fold_app(i));
        }
        c.pm
    }

    // --- Lista de apps ---------------------------------------------------

    /// Apps da lista, já com a pesquisa.
    pub fn listed(&self) -> Vec<usize> {
        let want = plain(self.home.find.as_deref().unwrap_or("").trim());
        LIVE.into_iter().filter(|&a| [lang::tr(APPS[a].0).as_ref(), APPS[a].0].iter().any(|n| plain(n).contains(&want))).collect()
    }

    pub fn draw_list(&self, c: &mut Canvas) {
        let glass = "M10.5 17a6.500 6.500 0 1 0 0-13 6.500 6.500 0 0 0 0 13zM15.500 15.500L20 20";
        match &self.home.find {
            None => {
                c.text("Todas as apps", 24.0, 78.5, 0.0, 24.0, Bold, 0.0, FG);
                c.rect(330.0, 57.0, 44.0, 44.0, 22.0, SURFACE);
                c.icon(glass, 341.0, 68.0, 22.0, FG);
            }
            Some(t) => {
                c.rect(16.0, 57.0, 306.0, 44.0, 22.0, SURFACE);
                c.icon(glass, 28.0, 69.0, 20.0, MUTED);
                if t.is_empty() {
                    c.text("Procurar apps", 58.0, 79.0, 0.0, 16.0, Regular, 0.0, MUTED);
                } else {
                    c.raw(t, 58.0, 79.0, 0.0, 16.0, Regular, 0.0, FG);
                }
                c.rect(330.0, 57.0, 44.0, 44.0, 22.0, SURFACE);
                c.icon("M7 7l10 10M17 7L7 17", 341.0, 68.0, 22.0, FG);
            }
        }
        let list = self.listed();
        for (i, &a) in list.iter().enumerate() {
            Self::app_tile(c, a, Self::drawer_app(i));
        }
        if list.is_empty() {
            c.text("Nenhuma app com esse nome", 195.0, 190.0, 0.5, 15.0, Regular, 0.0, MUTED);
        }
    }

    pub fn set_find(&mut self, on: bool) {
        self.home.find = on.then(String::new);
        self.home.board = on.then(|| keyboard::Keyboard::new("Abrir", keyboard::Extras::None));
        self.drawer_l = None;
    }

    pub fn find_key(&mut self, k: keyboard::Key, time: Duration) {
        use keyboard::Key;
        self.drawer_l = None;
        let Some((k, _)) = self.home.board.as_mut().and_then(|b| b.press(k, time)) else { return };
        let Some(t) = &mut self.home.find else { return };
        match k {
            Key::Char(c) if t.chars().count() < 20 => t.push(c),
            Key::Delete => drop(t.pop()),
            Key::Enter => {
                if let Some(&a) = self.listed().first() {
                    self.launch(a, Self::tile_rect(Self::drawer_app(0)));
                }
            }
            _ => {}
        }
    }

    // --- Toque -----------------------------------------------------------

    pub fn home_hit(&self, p: (f32, f32)) -> Hit {
        let on = |(x, y, w): (f32, f32, f32), h: f32| inside(p, x, y, w, h);
        if self.home.fold.open {
            let (y, tall) = self.fold_card();
            let n = self.folder().map_or(0, |f| f.1.len());
            return match (0..n).find(|&i| on(self.fold_app(i), TILE_H)) {
                Some(i) => Hit::Folded(i),
                None if on((32.0, y, 326.0), 62.0) => Hit::FoldName,
                None if on((32.0, y, 326.0), tall) => Hit::Nothing,
                None => Hit::FoldOut,
            };
        }
        if self.orbiting() {
            let near = |c: (f32, f32), r: f32| (p.0 - c.0).hypot(p.1 - c.1) < r;
            let list = &self.home.orbit.tiles;
            if let Some(i) = (0..list.len()).find(|&i| near(self.home.orbit.place(i, list.len(), self.h), 36.0)) {
                return Hit::Ring(list[i].0);
            }
            return if near(Orbit::center(self.h), 60.0) { Hit::Moon } else { Hit::Home };
        }
        if self.home.edit && p.1 >= self.h - 166.0 {
            if let Some(i) = (0..3).find(|&i| on(self.edit_button(i), 36.0)) {
                return Hit::EditHome(i);
            }
            return (0..6).find(|&i| on(self.edit_widget(i), 38.0)).map_or(Hit::Nothing, Hit::Pick);
        }
        let page = self.home.slider.page as u8;
        let hit = |i: &usize| {
            let q = &self.prefs.home.0[*i];
            on(q.at.rect(q.item.span(), self.h), TILE_H)
        };
        let found = Spot::under(page, p, self.h).and_then(|s| self.prefs.home.at(s)).filter(hit);
        found.map_or(Hit::Home, Hit::Item)
    }

    /// Dedo pousado num ícone: desenha já a app que se segue.
    pub fn touch_home(&mut self, hit: Hit) {
        let app = match hit {
            Hit::Item(i) if !self.home.edit => match self.prefs.home.0[i].item {
                Item::App(a) => a,
                _ => return,
            },
            Hit::Ring(a) => a,
            Hit::Folded(i) => match self.folder().and_then(|f| f.1.get(i)) {
                Some(&a) => a,
                None => return,
            },
            _ => return,
        };
        self.preload(app);
    }

    pub fn tap_home(&mut self, hit: Hit, at: (f32, f32), time: Duration) {
        match hit {
            Hit::Item(i) if self.home.edit => {
                self.prefs.home.0.remove(i);
                self.arranged();
            }
            Hit::Item(i) => {
                let q = self.prefs.home.0[i].clone();
                let r = q.at.rect(q.item.span(), self.h);
                match q.item {
                    Item::App(a) => self.launch(a, Self::tile_rect(r)),
                    Item::Folder(..) => {
                        (self.home.folder, self.home.fold_l) = (i, None);
                        self.home.fold.go(true);
                    }
                    Item::Widget(w) => self.tap_widget(w, Self::tile_rect(r), at, time),
                }
            }
            Hit::Folded(i) => {
                if let Some(&a) = self.folder().and_then(|f| f.1.get(i)) {
                    self.launch(a, Self::tile_rect(self.fold_app(i)));
                    self.home.fold.go(false);
                }
            }
            Hit::FoldName => {
                if let Some(Item::Folder(n, _)) = self.prefs.home.0.get_mut(self.home.folder).map(|p| &mut p.item) {
                    *n = (*n + 1) % FOLDERS.len() as u8;
                    self.arranged();
                }
            }
            Hit::FoldOut => self.home.fold.go(false),
            Hit::Ring(a) => {
                let n = self.home.orbit.tiles.len();
                let i = self.home.orbit.tiles.iter().position(|t| t.0 == a).unwrap_or(0);
                let (x, y) = self.home.orbit.place(i, n, self.h);
                self.launch(a, [x - 30.0, y - 30.0, 60.0, 60.0, 0.0]);
            }
            Hit::Moon => {
                self.vibrate(15);
                self.drawer.up = false;
                self.drawer.go(true);
            }
            Hit::EditHome(i) => self.open_look([Act::LauncherPage, Act::HomeFacePage, Act::WallPage][i]),
            Hit::Pick(i) => {
                let Some(i) = self.offered(i) else {
                    self.home.offer = (self.home.offer + 5) % widgets::ALL.len();
                    return self.forget_home();
                };
                let page = self.home.slider.page as u8;
                if let Some(s) = self.prefs.home.vacant(page, 2) {
                    self.prefs.home.put(s, Item::Widget(i as u8));
                    self.arranged();
                    if s.page != page {
                        self.home.slider.go(s.page as usize);
                    }
                }
            }
            _ => {}
        }
    }

    fn tap_widget(&mut self, w: u8, from: window::Rect, at: (f32, f32), time: Duration) {
        match w {
            widgets::POWER => self.show_menu(),
            widgets::LOCK => self.sleep(),
            widgets::WIFI => {
                self.wifi.open();
                self.launch(crate::WIFI, from);
            }
            widgets::BATTERY => {
                self.launch(SETTINGS, from);
                self.app_act(Act::BatteryPage, time, at);
            }
            widgets::LAMP => self.press_tile(crate::panel::TORCH),
            widgets::SOUND => self.press_tile(crate::panel::SOUND),
            widgets::BT => self.press_tile(crate::panel::BLUETOOTH),
            widgets::NET => self.press_tile(crate::panel::NET),
            widgets::SHOT => self.press_tile(crate::panel::SHOT),
            widgets::EVENT | widgets::MOON => self.launch(CALENDAR, from),
            widgets::NOTE => self.launch(NOTES, from),
            _ => {}
        }
        if matches!(w, widgets::LAMP | widgets::SOUND | widgets::BT) {
            self.forget_home();
        }
    }

    /// Abre uma página da Personalização a partir do início.
    fn open_look(&mut self, page: Act) {
        self.set_edit(false);
        self.shoot();
        self.prefs_app.open();
        self.win_l = None;
        self.launch(SETTINGS, [95.0, self.h - 160.0, 200.0, 60.0, 0.0]);
        self.app_act(page, Duration::ZERO, (0.0, 0.0));
    }

    /// O início mudou: arruma, guarda e volta a desenhar.
    fn arranged(&mut self) {
        self.prefs.home.tidy();
        self.prefs.save();
        let last = self.prefs.home.pages() - 1;
        if self.home.slider.page > last && self.home.carry.is_none() {
            self.home.slider.go(last);
        }
        self.forget_home();
    }

    pub fn set_edit(&mut self, on: bool) {
        if self.home.edit != on {
            self.home.edit = on;
            self.forget_home();
        }
    }

    /// Toque longo no início ou na lista de apps.
    pub fn hold_home(&mut self, hit: Hit, p: (f32, f32), time: Duration) {
        let before = self.prefs.home.clone();
        let (item, r) = match hit {
            Hit::Item(i) => {
                let q = self.prefs.home.0.remove(i);
                let r = q.at.rect(q.item.span(), self.h);
                (q.item, r)
            }
            Hit::Folded(i) => {
                let r = self.fold_app(i);
                let Some(Item::Folder(_, l)) = self.prefs.home.0.get_mut(self.home.folder).map(|p| &mut p.item) else { return };
                let a = l.remove(i);
                self.home.fold.go(false);
                (Item::App(a), r)
            }
            Hit::DrawerApp(i) => {
                let Some(&a) = self.listed().get(i) else { return };
                if self.orbiting() {
                    return;
                }
                self.drawer.up = false;
                self.drawer.go(false);
                (Item::App(a), Self::drawer_app(i))
            }
            Hit::Home if self.orbiting() => return self.open_look(Act::LauncherPage),
            Hit::Home => return self.set_edit(true),
            _ => return,
        };
        self.set_edit(false);
        let px = |v: f32| (v * self.s).ceil() as usize;
        let info = self.info();
        // Um pouco maior do que no lugar: está na mão
        let mut c = Canvas::new(px(r.2 * 1.06), px(TILE_H * 1.06), self.s * 1.06, &self.fonts);
        c.rect(0.0, 0.0, r.2, TILE_H, theme::radius(), 0x24252c);
        draw_item(&mut c, &item, (0.0, 0.0, r.2), &info);
        let layer = c.pm;
        let mut m = Canvas::new(px(r.2), px(TILE_H), self.s, &self.fonts);
        m.outline(0.0, 0.0, r.2, TILE_H, theme::radius(), 2.0, FG);
        let bin = [(0x24252c, FG), (0xc0453a | theme::FIXED, 0xffffff | theme::FIXED)].map(|(back, ink)| {
            let mut c = Canvas::new(px(200.0), px(34.0), self.s, &self.fonts);
            c.rect(0.0, 0.0, 200.0, 34.0, 17.0, back);
            c.text("Tirar do início", 100.0, 17.0, 0.5, 13.0, SemiBold, 0.0, ink);
            c.pm
        });
        let off = ((p.0 - r.0) * 1.06, (p.1 - r.1) * 1.06);
        self.home.carry = Some(Carry { item, before, off, at: p, layer, to: None, mark: m.pm, edge: None, bin });
        self.forget_home();
        self.carry_to(p, time);
    }

    fn over_bin(&self, p: (f32, f32)) -> bool {
        p.1 >= self.h - 42.0
    }

    pub fn carry_to(&mut self, p: (f32, f32), time: Duration) {
        self.late_edge(time);
        let (h, page, bin) = (self.h, self.home.slider.page as u8, self.over_bin(p));
        let Some(c) = &mut self.home.carry else { return };
        c.at = p;
        let span = c.item.span();
        // Conta o meio do cartão, ou a primeira metade de um widget
        let mid = if span == 1 { p } else { (p.0 - c.off.0 + 60.0, p.1) };
        c.to = Spot::under(page, mid, h).filter(|s| !bin && (s.page != DOCK || span == 1));
        if let Some(s) = &mut c.to {
            s.col = s.col.min(COLS - span);
            let mut g = self.prefs.home.clone();
            if !g.drop(c.item.clone(), *s) {
                c.to = None;
            }
        }
        let side = p.0 < 14.0 || p.0 > 376.0;
        c.edge = if side { c.edge.or_else(|| Some((Instant::now(), time))) } else { None };
    }

    /// Larga o que o dedo leva.
    pub fn drop_carry(&mut self) {
        let Some(c) = self.home.carry.take() else { return };
        self.press = None;
        if !self.over_bin(c.at) && !c.to.is_some_and(|s| self.prefs.home.drop(c.item, s)) {
            self.prefs.home = c.before;
        }
        self.vibrate(15);
        self.arranged();
    }

    pub fn cancel_carry(&mut self) {
        if let Some(c) = self.home.carry.take() {
            self.prefs.home = c.before;
            self.arranged();
        }
    }

    /// Dedo a andar para o lado no início: muda de página, ou roda a Órbita.
    pub fn turns_page(&self, hit: Hit, start: (f32, f32), dx: f32, dy: f32) -> Option<Hit> {
        if self.home.fold.open {
            return None;
        }
        // Na Órbita, perto das apps o dedo roda-as
        let (x, y) = Orbit::center(self.h);
        let free = !self.orbiting() || (start.0 - x).hypot(start.1 - y) > ORBIT_R + 48.0;
        if free && !self.home.edit && matches!(hit, Hit::Home | Hit::Item(_)) && dy < -12.0 && -dy > dx.abs() * 1.2 {
            return Some(Hit::Pull);
        }
        if self.orbiting() {
            return (matches!(hit, Hit::Home | Hit::Ring(_) | Hit::Moon) && dx.hypot(dy) > 12.0).then_some(Hit::Spin);
        }
        (matches!(hit, Hit::Home | Hit::Item(_)) && dx.abs() > 12.0 && dx.abs() > dy.abs() * 1.2).then_some(Hit::Page)
    }

    pub fn drag_home(&mut self, hit: Hit, p: (f32, f32), dx: f32) {
        if hit == Hit::Spin {
            self.home.orbit.spin(p, self.h);
        } else {
            let n = self.page_count();
            self.home.slider.drag(-dx / 390.0, n);
        }
    }

    pub fn release_home(&mut self, hit: Hit, dx: f32) {
        if hit == Hit::Spin {
            // Parado antes de levantar: não continua a rodar
            if self.home.orbit.grab.take().is_some_and(|g| g.1.elapsed() > Duration::from_millis(80)) {
                self.home.orbit.speed = 0.0;
            }
            return;
        }
        let (now, last) = (self.home.slider.page, self.page_count() - 1);
        let to = if dx < -50.0 { (now + 1).min(last) } else if dx > 50.0 { now.saturating_sub(1) } else { now };
        self.turn_to(to);
    }

    fn turn_to(&mut self, page: usize) {
        if page != self.home.slider.page {
            self.home.all_l = None;
        }
        self.home.slider.go(page);
    }

    /// Com a interface atrasada, o dedo já pode ter saído do lado: conta o
    /// tempo que lá esteve mesmo.
    pub fn late_edge(&mut self, time: Duration) {
        let since = self.home.carry.as_ref().and_then(|c| c.edge);
        if since.is_some_and(|e| time.saturating_sub(e.1) > AT_EDGE) {
            self.turn_edge(time);
        }
    }

    /// Muda para a página do lado em que o dedo está.
    fn turn_edge(&mut self, time: Duration) {
        let Some(at) = self.home.carry.as_ref().map(|c| c.at) else { return };
        let (now, last) = (self.home.slider.page, self.page_count() - 1);
        let to = if at.0 < 195.0 { now.saturating_sub(1) } else { (now + 1).min(last) };
        if to != now {
            self.turn_to(to);
            self.vibrate(15);
        }
        if let Some(c) = &mut self.home.carry {
            c.edge = Some((Instant::now(), time));
        }
        self.carry_to(at, time);
    }

    pub fn tick_home(&mut self) -> bool {
        if let Some((since, time)) = self.home.carry.as_ref().and_then(|c| c.edge) {
            if since.elapsed() > AT_EDGE {
                self.turn_edge(time + since.elapsed());
            }
        }
        if self.home.find.is_some() && !self.drawer.open && self.drawer.pos <= 0.0 {
            self.set_find(false);
        }
        let (a, b, c) = (self.home.slider.tick(), self.home.fold.tick(), self.home.orbit.tick());
        a || b || c
    }

    pub fn home_moving(&self) -> bool {
        let h = &self.home;
        h.carry.is_some() || h.slider.flow.moving || h.fold.anim.is_some() || h.orbit.moving()
    }

    fn orbit_tiles(&self) -> Vec<(usize, Pixmap)> {
        let px = |v: f32| (v * self.s).ceil() as usize;
        let one = |a: usize| {
            let mut c = Canvas::new(px(ORBIT_TILE.0), px(ORBIT_TILE.1), self.s, &self.fonts);
            let m = ORBIT_TILE.0 / 2.0;
            c.rect(m - 29.0, 1.0, 58.0, 58.0, 29.0, SURFACE);
            c.outline(m - 29.0, 1.0, 58.0, 58.0, 29.0, 1.0, LINE);
            c.icon(APPS[a].1, m - 13.0, 17.0, 26.0, theme::icon());
            if theme::labels() {
                c.text(APPS[a].0, m, 72.0, 0.5, 12.0, Regular, 0.0, FG);
            }
            (a, c.pm)
        };
        self.prefs.home.favourites().into_iter().map(one).collect()
    }

    /// Prepara o início para a cena `kind` da medição da fluidez.
    pub fn demo_home(&mut self, kind: &str) {
        (self.home.slider, self.home.fold.pos) = (Slider::default(), 0.0);
        match kind {
            "pagina" | "pasta" => {
                self.prefs.launcher = 0;
                self.prefs.home = Grid::parse("255,0,0,a5;0,0,0,w0;0,1,1,f1:5+6+8;1,0,0,a9;1,1,0,a10;1,2,3,a11");
                self.home.folder = 2;
            }
            "orbita" => self.prefs.launcher = ORBIT,
            "" => {}
            _ => return,
        }
        self.forget_home();
    }

    pub fn demo_step(&mut self, kind: &str, k: f32) {
        match kind {
            "pagina" => self.home.slider.x = 0.02 + 0.95 * k,
            "pasta" => self.home.fold.pos = k,
            _ => self.home.orbit.angle = k,
        }
    }

    /// Para onde encolhe uma app ao ir para o início: o ícone dela, se se vê.
    pub fn home_rect(&self) -> window::Rect {
        if self.orbiting() {
            let list = &self.home.orbit.tiles;
            if let Some(i) = list.iter().position(|t| t.0 == self.app) {
                let (x, y) = self.home.orbit.place(i, list.len(), self.h);
                return [x - 30.0, y - 30.0, 60.0, 60.0, 0.0];
            }
        }
        let seen = |p: &&Placed| !self.orbiting() && (p.at.page == DOCK || p.at.page as usize == self.home.slider.page);
        let holds = |p: &&Placed, deep: bool| match &p.item {
            Item::App(a) => *a == self.app && !deep,
            Item::Folder(_, l) => deep && l.contains(&self.app),
            Item::Widget(_) => false,
        };
        let find = |deep: bool| self.prefs.home.0.iter().filter(seen).find(|p| holds(p, deep));
        match find(false).or_else(|| find(true)) {
            Some(p) => Self::tile_rect(p.at.rect(1, self.h)),
            None => [150.0, self.h * 0.42, 90.0, 110.0, 0.0],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(page: u8, col: u8, row: u8) -> Spot {
        Spot { page, col, row }
    }

    #[test]
    fn guardar_e_ler() {
        let mut g = Grid::old(&[NOTES, 0, CALC], &[3, 1]);
        // O telefone ainda não existe: o lugar dele fica vago
        assert_eq!(g.0.len(), 4);
        assert!(g.drop(Item::App(CLOCK), at(DOCK, 0, 0)));
        assert!(g.drop(Item::App(TERMINAL), at(1, 2, 5)));
        assert_eq!(g.text(), "255,0,0,f0:5+8;255,2,0,a11;0,0,0,w3;0,2,0,w1;1,2,5,a9");
        assert_eq!(Grid::parse(&g.text()), g);
        // Lixo, lugares que não existem e lugares ocupados ficam de fora
        assert_eq!(Grid::parse("x;9,9,9,a5;0,3,0,w1;0,0,7,a5;0,0,0,a5;0,0,0,a6;0,1,0,f9:5+6;0,1,0,a99;0,1,0,;200,0,0,a5").text(), "0,0,0,a5");
    }

    #[test]
    fn largar() {
        let mut g = Grid::old(&[NOTES], &[0]);
        assert!(!g.drop(Item::Widget(1), at(DOCK, 1, 0)), "um widget não cabe na doca");
        assert!(!g.drop(Item::App(CALC), at(0, 1, 0)), "nem uma app em cima de um widget");
        assert!(!g.drop(Item::App(NOTES), at(DOCK, 0, 0)), "nem uma pasta com a mesma app duas vezes");
        assert!(g.drop(Item::Widget(1), at(0, 3, 0)), "na ponta, encosta para dentro");
        assert_eq!(g.vacant(0, 2), Some(at(0, 0, 1)));
        assert!(g.drop(Item::App(CALC), at(4, 0, 0)));
        g.tidy();
        assert_eq!(g.pages(), 2, "as páginas vazias saem");
    }

    #[test]
    fn pastas_e_favoritas() {
        let mut g = Grid::old(&[NOTES], &[]);
        assert!(g.drop(Item::App(CALC), at(DOCK, 0, 0)) && g.drop(Item::App(CLOCK), at(DOCK, 0, 0)));
        assert_eq!(g.favourites()[..3], [NOTES, CALC, CLOCK]);
        assert_eq!(g.favourites().len(), LIVE.len());
        assert_eq!(g.dock().len(), 4);
        if let Item::Folder(_, l) = &mut g.0[0].item {
            l.truncate(1);
        }
        g.tidy();
        assert_eq!(g.0[0].item, Item::App(NOTES));
    }

    #[test]
    fn lugar_do_dedo() {
        let h = 823.0;
        assert_eq!(Spot::under(0, (60.0, h - 76.0), h), Some(at(DOCK, 0, 0)));
        assert_eq!(Spot::under(0, (380.0, 420.0), h), Some(at(0, 3, 0)));
        assert_eq!(Spot::under(0, (60.0, 200.0), h), None, "o relógio não é da grelha");
        assert_eq!(Spot::under(2, (60.0, 200.0), h), Some(at(2, 0, 1)));
        assert_eq!(plain("Calendário"), "calendario");
    }
}
