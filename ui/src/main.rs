//! Interface do LunarOS: tela "Dia a dia".
//!
//! Cada painel é desenhado uma vez numa camada; durante os gestos e as
//! animações as camadas são só copiadas, o que é leve o bastante para a CPU.

mod about;
mod apps;
mod aurora;
mod battery;
mod cat;
mod charge;
mod charm;
mod display;
mod draw;
mod face;
mod files;
mod gallery;
mod hardware;
mod home;
mod hw;
mod input;
mod island;
use panel::{BLUETOOTH, PLANE, TOGGLES, TORCH};
use island::Kind;
mod keyboard;
mod lang;
mod look;
mod panel;
mod picture;
mod pin;
mod pool;
mod recents;
mod settings;
mod setup;
mod spark;
mod spring;
mod story;
mod term;
mod theme;
mod terminal;
mod wall;
mod widgets;
mod boot;
mod bt;
mod wifi;
mod cell;
mod window;

use draw::{Canvas, Fonts, Weight::*};
use input::Event;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use apps::Act;
use spring::{mix, Glide, Spring};
use tiny_skia::Pixmap;

const BG: u32 = 0x08090c;
const FG: u32 = 0xe8e4d8;
const MUTED: u32 = 0xa5a196;
const SURFACE: u32 = 0x15161b;
const SHEET: u32 = 0x101116;
const LINE: u32 = 0x2c2d33;
const GRIP: u32 = 0x6b6c75;

const ANIM: f32 = 0.32;
/// Apagar e acender o ecrã
const CLOSE: f32 = 0.4;
/// Quadros pretos antes de apagar a luz, para o painel mostrar o fim
const BLACK: u8 = 4;
const WAKE: f32 = 0.28;
/// Botão de energia da central
const POWER_AT: (f32, f32, f32, f32) = (332.0, 48.0, 42.0, 42.0);
const GEAR_AT: (f32, f32, f32, f32) = (282.0, 48.0, 42.0, 42.0);
const EDIT_AT: (f32, f32, f32, f32) = (232.0, 48.0, 42.0, 42.0);
/// Barras de brilho e volume: topo de cada uma e altura
const SLIDER_H: f32 = 52.0;
const BAR_H: f32 = 44.0;
const PILL_H: f32 = 24.0;
/// Largura, de cada lado, onde começa o gesto de voltar
const EDGE: f32 = 20.0;
const LONG_PRESS: Duration = Duration::from_millis(500);
/// Segurar o botão de ligar abre o menu
const POWER_HOLD: Duration = Duration::from_millis(600);
const RESCAN: Duration = Duration::from_secs(2);
/// 60 quadros por segundo
const FRAME: Duration = Duration::from_micros(16_600);

const APPS: [(&str, &str); 13] = [
    ("Telefone", "M5 3h4l2 5-2.5 1.5a11 11 0 0 0 6 6L16 13l5 2v4a2 2 0 0 1-2 2A16 16 0 0 1 3 5a2 2 0 0 1 2-2z"),
    ("Mensagens", "M3 6h18v12H3zM3 7l9 7 9-7"),
    ("Câmara", "M3 8h4l2-3h6l2 3h4v11H3zM12 17a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7z"),
    ("Música", "M9 18V5l11-2v13M9 18a3 3 0 1 1-6 0 3 3 0 0 1 6 0zM20 16a3 3 0 1 1-6 0 3 3 0 0 1 6 0z"),
    ("Galeria", "M3 4h18v16H3zM3 17l5-5 4 4 3-3 6 6"),
    ("Notas", "M6 3h9l4 4v14H6zM9 11h7M9 15h7"),
    ("Calendário", "M4 5h16v16H4zM4 10h16M8 3v4M16 3v4"),
    ("Browser", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c3 3 3 15 0 18-3-3-3-15 0-18"),
    ("Relógio", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 7v5l3 2"),
    ("Terminal", "M3 5h18v14H3zM7 10l3 2.5L7 15M12.5 15H17"),
    ("Definições", "M4 7h9M17 7h3M4 17h3M11 17h9M15 9a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM9 19a2 2 0 1 0 0-4 2 2 0 0 0 0 4z"),
    ("Calculadora", "M6 3h12v18H6zM9 7h6M9 12h.1M12 12h.1M15 12h.1M9 16h.1M12 16h.1M15 16h.1"),
    ("Ficheiros", "M3 6h6l2 2.500h10V19H3zM3 11h18"),
];
const EDIT_ICON: &str = "M4 20l1-4L16 5l3 3L8 19zM13.500 7.500l3 3";
const CELL_ICON: &str = "M20 4v16H4z";
const WIFI_ICON: &str = "M2 9a15 15 0 0 1 20 0M6 13.5a9 9 0 0 1 12 0M10 18a3 3 0 0 1 4 0";
const PLANE_ICON: &str = "M10.5 9V4.5a1.5 1.5 0 0 1 3 0V9l8 5v2l-8-2.5V18l2.5 2v1.5L12 20.5 8 21.5V20l2.5-2v-4.5L2.5 16v-2z";
/// O cursor desaparece ao fim deste tempo parado
const CURSOR_STAY: Duration = Duration::from_secs(4);
/// Lugares em settings::GESTURES
const SIDE: u8 = 1;
const HOLD: u8 = 2;
const CIRCLE: u8 = 3;
const TWICE: u8 = 4;
const NEARER: u8 = 5;
const RAYS: u8 = 6;
const COLORS: u8 = 7;
const MOON: u8 = 8;
const WATER: u8 = 9;
const ZIP: u8 = 10;
const CAT: u8 = 11;
const AURORA: u8 = 12;
/// Largura a mais que o fecho corre, em unidades, para acabar de abrir
const ZIP_MORE: f32 = 470.0;
/// Segundos a pressionar para desbloquear
const HOLD_TIME: f32 = 0.6;
/// Ecrã apagado há este tempo: o telemóvel dorme. E, a dormir, de quanto em
/// quanto tempo acorda para ver a bateria
const NAP: Duration = Duration::from_secs(20);
/// O som mais comprido e a saída a fechar-se, com folga
const SOUNDING: Duration = Duration::from_secs(7);
const NAP_CHECK: u64 = 1800;
/// A dormir, desliga-se com esta carga em vez de a gastar até ao fim
const NAP_LOW: u8 = 15;
/// O ecrã escurece este tempo antes de se apagar sozinho
const DIM: Duration = Duration::from_secs(4);
/// Com um aparelho ligado, o símbolo ganha um ponto de cada lado
const BT_LINKED: &str = "M7 7.500l10 9L12 21V3l5 4.500-10 9M3.500 12v.1M20.500 12v.1";

const GALLERY: usize = 4;
const NOTES: usize = 5;
const CALENDAR: usize = 6;
const CLOCK: usize = 8;
const TERMINAL: usize = 9;
const SETTINGS: usize = 10;
const CALC: usize = 11;
const FILES: usize = 12;
/// Ecrã do Wi-Fi: usa a janela das apps, mas não está na lista
const WIFI: usize = APPS.len();
const BT: usize = WIFI + 1;
const WIFI_CHECK: Duration = Duration::from_millis(500);

/// Botões que deixam um aviso na barra de status quando ligados
const NOTICES: [usize; 3] = [panel::SOUND, BLUETOOTH, TORCH];
/// Volume: 16 passos, como é costume
const VOLUME_STEPS: i32 = 16;
/// Dentro das apps a barra de gestos esconde-se, para não marcar o ecrã
const PILL_STAY: Duration = Duration::from_secs(3);
/// Dedo parado a meio do gesto de início: abre a multitarefa
const REST: Duration = Duration::from_millis(230);
/// No início, o dedo anda isto antes de a lista de apps o seguir. Parar aqui
/// abre a multitarefa; assim nunca aparecem as duas ao mesmo tempo.
const PULL: f32 = 130.0;

/// Largura da hora e a que sobra para os avisos até ao recorte (x=141)
const CLOCK_W: f32 = 43.0;
const NOTICES_W: f32 = 72.0;

/// cubic-bezier(.2, .8, .2, 1) do design
fn ease(x: f32) -> f32 {
    let bez = |a: f32, b: f32, t: f32| {
        3.0 * a * t * (1.0 - t).powi(2) + 3.0 * b * t * t * (1.0 - t) + t.powi(3)
    };
    let (mut lo, mut hi) = (0.0, 1.0);
    for _ in 0..16 {
        let mid = (lo + hi) / 2.0;
        if bez(0.2, 0.2, mid) < x { lo = mid } else { hi = mid }
    }
    bez(0.8, 1.0, lo)
}

/// Segundos que o menu de desligar demora a surgir, e a trocar um botão pela
/// confirmação
const MENU: f32 = 0.45;
const SWAP: f32 = 0.22;

/// Painel deslizante: pos 0 é fechado, 1 é aberto.
struct Panel {
    pos: f32,
    open: bool,
    /// É o bloqueio, que sai por cima e mais devagar
    up: bool,
    /// É o menu de desligar, que aparece com calma
    calm: bool,
    /// De onde partiu e há quanto tempo
    anim: Option<(f32, f32)>,
    flow: Glide,
}

impl Default for Panel {
    fn default() -> Self {
        Self { pos: 0.0, open: false, up: false, calm: false, anim: None, flow: Glide::new(20.0, 0.001) }
    }
}

impl Panel {
    fn go(&mut self, open: bool) {
        self.open = open;
        self.anim = Some((self.pos, 0.0));
        self.flow.x = self.pos;
        self.flow.pace = if self.up { 14.0 } else { 20.0 };
        self.flow.go(open as u8 as f32);
    }
    fn drag(&mut self, pos: f32) {
        self.anim = None;
        self.pos = pos.clamp(0.0, 1.0);
        // Encostado a uma ponta está parado, e não lançado
        if pos <= 0.0 || pos >= 1.0 { self.flow.set(self.pos) } else { self.flow.hold(self.pos) }
    }
    /// Avança a animação; devolve se algo mudou.
    fn tick(&mut self) -> bool {
        let Some((from, t)) = &mut self.anim else { return false };
        if self.calm {
            // O menu tem a sua própria suavidade, botão a botão
            *t += spring::dt() / MENU;
            self.pos = *from + (self.open as u8 as f32 - *from) * t.min(1.0);
            if *t >= 1.0 {
                self.anim = None;
            }
            return true;
        }
        self.flow.tick(spring::dt());
        self.pos = self.flow.x.clamp(0.0, 1.0);
        if !self.flow.moving {
            self.anim = None;
        }
        true
    }
}

/// Formas de sair do sistema, pela ordem dos botões do menu.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Exit {
    Off,
    Restart,
    Recovery,
    Fastboot,
    /// Só a interface: o init volta a abri-la
    Interface,
}

/// Botões do menu de desligar: os dois primeiros grandes, os outros por baixo.
const EXITS: [(Exit, &str, &str); 5] = [
    (Exit::Off, "Desligar", "M12 3v9M6.5 6.5a8 8 0 1 0 11 0"),
    (Exit::Restart, "Reiniciar", "M20 12a8 8 0 1 1-2.5-5.8M20 3v5h-5"),
    (Exit::Recovery, "Recovery", "M14.7 6.3a4 4 0 0 0-5.4 5.1L4 16.7 7.3 20l5.3-5.3a4 4 0 0 0 5.1-5.4l-2.6 2.6-2.4-.6-.6-2.4z"),
    (Exit::Fastboot, "Fastboot", "M13 3L5 14h6l-1 7 8-11h-6z"),
    (Exit::Interface, "Interface", "M4 5h16v14H4zM4 9.5h16"),
];

/// Ecrã da lua: ao arrancar cresce, ao desligar ou reiniciar mingua.
struct Splash {
    /// Tempo da animação: só avança entre quadros, e nunca aos saltos
    t: f32,
    last: Instant,
    /// Ao terminar: None abre o sistema, Some sai dele
    end: Option<Exit>,
    /// Lugar em boot::STYLES; só se sabe depois de ler as definições
    style: u8,
}

impl Splash {
    /// Altura da faixa desenhada, ao centro
    const H: f32 = 260.0;
    /// A partir daqui a lua está cheia e nada se mexe, até ao fade
    const FULL: f32 = boot::FULL;
    fn new(end: Option<Exit>) -> Self {
        Self { t: 0.0, last: Instant::now(), end, style: if end.is_some() { 0 } else { boot::BLANK } }
    }
    fn step(&mut self) {
        // Num sistema lento a animação demora mais, mas vê-se inteira
        self.t += self.last.elapsed().as_secs_f32().min(0.15);
        self.last = Instant::now();
    }
    fn length(&self) -> f32 {
        if self.end.is_some() { 2.4 } else { 2.3 }
    }
    /// Opacidade sobre o resto da interface
    fn alpha(&self) -> f32 {
        if self.end.is_some() { (self.t - 0.55) / 0.3 } else { (self.length() - self.t) / 0.4 }.clamp(0.0, 1.0)
    }
    /// Ao desligar, o ecrã fecha-se em círculo até ter o tamanho da lua.
    /// Devolve o raio, em unidades do design.
    fn iris(&self) -> Option<f32> {
        self.end?;
        let x = (self.t / 0.75).clamp(0.0, 1.0);
        let k = x * x * (3.0 - 2.0 * x);
        Some(60.0 + (1.0 - k) * 480.0)
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Hit {
    Nothing,
    StatusBar,
    /// Coisa do início, pelo lugar na grelha
    Item(usize),
    /// Início, fora dos ícones
    Home,
    /// Arrastar para o lado: muda de página, ou roda a Órbita
    Page,
    Spin,
    /// Puxar para cima fora da barra: só traz a lista de apps
    Pull,
    /// App a rodar, e a lua ao centro
    Ring(usize),
    Moon,
    /// App dentro da pasta aberta, o nome dela, e fora dela
    Folded(usize),
    FoldName,
    FoldOut,
    /// Edição do início: estilo ou fundo, e o widget a pôr
    EditHome(usize),
    Pick(usize),
    /// Lupa ou cruz da lista de apps, e o teclado da pesquisa
    Find,
    FindKey(keyboard::Key),
    /// Botão de energia da central
    Power,
    /// Título da lista: arrastar para baixo fecha
    DrawerBar,
    DrawerApp(usize),
    /// Barra de gestos, no fundo de todas as telas
    Pill,
    /// Puxar do lado do ecrã para dentro: voltar atrás. `true` é o esquerdo
    Edge(bool),
    QsBar,
    Toggle(usize),
    Wifi(wifi::Key),
    Term(terminal::Zone),
    App(Act),
    /// Tecla do PIN no ecrã de bloqueio
    Pad(char),
    /// Quadro do desenho, no bloqueio ou nas Definições
    Trace,
    Recent(recents::Zone),
    /// 0 brilho, 1 volume
    Slider(usize),
    Gear,
    EditQs,
    Scrim,
    /// Ecrã de bloqueio: deslizar para cima desbloqueia
    Lock,
    /// Botão do menu de desligar, pelo lugar em EXITS
    Exit(usize),
    MenuScrim,
}

/// Seta que sai do lado do ecrã no gesto de voltar.
struct Back {
    out: Spring,
    left: bool,
    y: f32,
    last: Instant,
    layer: Option<Pixmap>,
}

impl Default for Back {
    fn default() -> Self {
        Self { out: Spring::new(520.0, 0.3), left: true, y: 0.0, last: Instant::now(), layer: None }
    }
}

impl Back {
    /// O dedo tem de andar isto para voltar
    const PULL: f32 = 56.0;
    const SIZE: f32 = 64.0;

    fn tick(&mut self) -> bool {
        let dt = std::mem::replace(&mut self.last, Instant::now()).elapsed().as_secs_f32().min(0.05);
        let moving = !self.out.still();
        self.out.step(dt);
        moving
    }

    fn render(&mut self, s: f32, fonts: &Fonts) {
        let k = self.out.x.clamp(0.0, 1.15);
        self.layer = (k > 0.02).then(|| {
            let px = (Self::SIZE * s) as usize;
            let mut c = Canvas::new(px, px, s, fonts);
            // Cheia quando já dá para largar
            let ready = ((k - 0.75) * 4.0).clamp(0.0, 1.0);
            let x = if self.left { -44.0 + 52.0 * k } else { Self::SIZE - 52.0 * k };
            c.rect(x, 10.0, 44.0, 44.0, 22.0, mix(0x3a3b44, FG, ready));
            let arrow = if self.left { "M15 5l-7 7 7 7" } else { "M9 5l7 7-7 7" };
            c.icon(arrow, x + 11.0, 21.0, 22.0, mix(FG, BG, ready));
            c.pm
        });
    }

    fn paint(&self, y: usize, dst: &mut [u8], s: f32) {
        let Some(l) = &self.layer else { return };
        let (w, h) = (l.width() as usize * 4, l.height() as usize);
        let top = ((self.y - Self::SIZE / 2.0).max(0.0) * s) as usize;
        if let Some(r) = y.checked_sub(top).filter(|&r| r < h) {
            let x = if self.left { 0 } else { dst.len() - w };
            over(&mut dst[x..x + w], &l.data()[r * w..(r + 1) * w], 256);
        }
    }
}

/// Ecrã a fechar-se antes de apagar. Só avança entre quadros desenhados, para
/// se ver sempre inteiro.
struct Closing {
    k: f32,
    last: Instant,
    black: u8,
}

struct Press {
    hit: Hit,
    start: (f32, f32),
    at: (f32, f32),
    since: Instant,
    /// Onde o dedo parou, e desde quando
    rest: ((f32, f32), Instant, Duration),
    /// Hora do toque segundo o kernel
    time: Duration,
    /// O toque longo já agiu; soltar não faz mais nada
    long: bool,
}

struct Clock {
    time: String,
    date: String,
    /// Fase da lua, de 0 a 1
    moon: f32,
    /// Tempo até o próximo minuto
    next: Duration,
}

fn clock() -> Clock {
    const DAYS: [&str; 7] = ["domingo", "segunda", "terça", "quarta", "quinta", "sexta", "sábado"];
    const MONTHS: [&str; 12] = [
        "janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro",
        "outubro", "novembro", "dezembro",
    ];
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let tm = unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    };
    Clock {
        time: format!("{:02}:{:02}", tm.tm_hour, tm.tm_min),
        date: format!("{}, {}", lang::tr(DAYS[tm.tm_wday as usize]), lang::day(tm.tm_mday as i64, MONTHS[tm.tm_mon as usize])),
        moon: face::phase(now),
        next: Duration::from_secs(60u64.saturating_sub(tm.tm_sec as u64).max(1)),
    }
}

/// Corta um texto comprido, com reticências.
fn short(t: &str, max: usize) -> String {
    if t.chars().count() > max { t.chars().take(max - 1).chain(['…']).collect() } else { t.into() }
}

/// Nome de uma captura: a data e a hora.
fn stamp_name() -> String {
    let now = unsafe { libc::time(std::ptr::null_mut()) };
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe { libc::localtime_r(&now, &mut tm) };
    format!("{}-{:02}-{:02} {:02}.{:02}.{:02}.png", tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday, tm.tm_hour, tm.tm_min, tm.tm_sec)
}

/// Guarda o ecrã em /tmp/ecra, a um terço do tamanho.
fn save_shot(full_w: usize, full_h: usize, paint: impl Fn(usize, &mut [u8])) -> std::io::Result<()> {
    let (w, h) = (full_w / 3, full_h / 3);
    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
    let mut rows = vec![vec![0; full_w * 4]; 3];
    for y in 0..h {
        for (k, row) in rows.iter_mut().enumerate() {
            paint(y * 3 + k, row);
        }
        for x in 0..w {
            for c in [2, 1, 0] {
                let sum: u32 = rows.iter().map(|r| (0..3).map(|i| r[(x * 3 + i) * 4 + c] as u32).sum::<u32>()).sum();
                out.push((sum / 9) as u8);
            }
        }
    }
    std::fs::write("/tmp/ecra.novo", out)?;
    std::fs::rename("/tmp/ecra.novo", "/tmp/ecra")
}

/// Escurece uma linha; `keep` 1 deixa-a como está.
fn dim(dst: &mut [u8], keep: f32) {
    let k = (keep.clamp(0.0, 1.0) * 256.0) as u16;
    dst.iter_mut().for_each(|d| *d = ((*d as u16 * k) >> 8) as u8);
}

thread_local! {
    static SPARE: std::cell::RefCell<Vec<Vec<u8>>> = const { std::cell::RefCell::new(vec![]) };
}

/// Linha emprestada, com lixo dentro: pedir memória a cada linha punha os
/// núcleos à espera uns dos outros.
struct Spare(Vec<u8>);

fn spare(n: usize) -> Spare {
    let mut v = SPARE.with_borrow_mut(Vec::pop).unwrap_or_default();
    v.resize(n, 0);
    Spare(v)
}

impl Drop for Spare {
    fn drop(&mut self) {
        SPARE.with_borrow_mut(|s| s.push(std::mem::take(&mut self.0)));
    }
}

impl std::ops::Deref for Spare {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        &self.0
    }
}

impl std::ops::DerefMut for Spare {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.0
    }
}

/// Copia `src` esticada a partir do meio; fora dela, `dst` fica como está.
fn stretch(dst: &mut [u8], src: &[u8], zoom: f32) {
    let w = dst.len() / 4;
    let mid = w as f32 / 2.0;
    // Vírgula fixa 16.16: uma soma por píxel
    let step = (65536.0 / zoom) as i64;
    let mut sx = (((0.5 - mid) / zoom + mid) * 65536.0) as i64;
    for d in dst.chunks_exact_mut(4) {
        let x = (sx >> 16) as usize;
        sx += step;
        if x < w {
            d.copy_from_slice(&src[x * 4..x * 4 + 4]);
        }
    }
}

/// Hora no relógio dos eventos do kernel.
fn clock_now() -> Duration {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default()
}

/// Põe `src` (com transparência) por cima de `dst`; `alpha` vai de 0 a 256.
/// Como uma página dá lugar a outra.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Ahead,
    Back,
    Fade,
}

/// Letra ampliada por cima da tecla em que o dedo está, que a tapa.
struct Bubble {
    layer: Pixmap,
    /// Canto de cima, em pontos do ecrã
    x: isize,
    y: isize,
    show: Glide,
    since: Instant,
    down: bool,
}

impl Bubble {
    const W: f32 = 50.0;
    const H: f32 = 58.0;
    /// Num toque muito rápido ainda se vê durante este tempo
    const LEAST: Duration = Duration::from_millis(90);

    fn tick(&mut self) -> bool {
        if !self.down && self.show.x >= 1.0 && self.since.elapsed() > Self::LEAST {
            self.show.pace = 26.0;
            self.show.go(0.0);
        }
        self.show.tick(spring::dt())
    }

    fn over(&self) -> bool {
        !self.down && !self.show.moving && self.show.x <= 0.0
    }
}

/// Tecla do teclado do ecrã, seja de que app for.
fn typed_key(hit: Hit) -> Option<keyboard::Key> {
    match hit {
        Hit::Wifi(wifi::Key::Board(k)) | Hit::Term(terminal::Zone::Key(k)) | Hit::App(Act::Key(k)) | Hit::FindKey(k) => Some(k),
        _ => None,
    }
}

/// Como desfazer um "voltar" que o dedo só espreitou.
enum Undo {
    Step(settings::Step),
    /// Volta ao Wi-Fi ou ao Bluetooth
    Hop(usize),
    Wifi(wifi::Place),
    Files((files::Page, f32)),
}

/// Troca de página dentro de uma app.
struct Turn {
    old: Pixmap,
    way: Way,
    /// De 0 a 1: leva-a o dedo ou, largada, desliza sozinha
    flow: Glide,
    /// Quanto anda a página de trás: na preparação vão lado a lado
    depth: f32,
    app: usize,
    /// O dedo ainda a segura
    held: bool,
    /// Se não chegar ao fim, volta-se atrás assim
    undo: Option<Undo>,
}

impl Turn {
    fn new(old: Pixmap, way: Way, depth: f32, app: usize) -> Self {
        let mut flow = Glide::new(20.0, 0.001);
        flow.go(1.0);
        Self { old, way, flow, depth, app, held: false, undo: None }
    }

    /// Linha `y` das duas páginas. Só copia, para nunca faltar tempo.
    fn row(&self, y: usize, dst: &mut [u8], new: &Pixmap) {
        let row = dst.len();
        let (old, new) = (&self.old.data()[y * row..][..row], &new.data()[y * row..][..row]);
        let (back, front, k) = match self.way {
            Way::Fade => {
                dst.copy_from_slice(old);
                return blend(dst, new, (self.flow.x * 256.0) as u16);
            }
            Way::Ahead => (old, new, self.flow.x),
            Way::Back => (new, old, 1.0 - self.flow.x),
        };
        let cols = (row / 4) as f32;
        // Onde começa a página da frente, e quanto já fugiu a de trás
        let edge = ((cols * (1.0 - k)) as usize).min(row / 4) * 4;
        let off = ((cols * k * self.depth) as usize * 4).min(row - edge);
        dst[..edge].copy_from_slice(&back[off..off + edge]);
        dst[edge..].copy_from_slice(&front[..row - edge]);
        if self.depth < 1.0 {
            // Sombra da folha que passa por cima
            const SHADE: usize = 24;
            for (i, p) in dst[edge.saturating_sub(SHADE * 4)..edge].chunks_exact_mut(4).rev().enumerate() {
                let k = 256 - 90 * (SHADE - i) as u16 / SHADE as u16;
                p[..3].iter_mut().for_each(|c| *c = (*c as u16 * k >> 8) as u8);
            }
        }
    }
}

fn blend(dst: &mut [u8], src: &[u8], k: u16) {
    if k >= 256 {
        return dst.copy_from_slice(src);
    }
    // Só contas de 16 bits, sem saltos: o processador faz 8 de cada vez
    for (d, s) in dst.iter_mut().zip(src) {
        *d = ((*s as u16 * k + *d as u16 * (256 - k)) >> 8) as u8;
    }
}

/// Como `over`, para camadas quase cheias.
fn lay(dst: &mut [u8], src: &[u8], k: u16) {
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        let a = (s[3] as u16 * k) >> 8;
        let inv = 256 - a - (a >> 7);
        for c in 0..4 {
            d[c] = ((s[c] as u16 * k).saturating_add(d[c] as u16 * inv) >> 8) as u8;
        }
    }
}

fn over(dst: &mut [u8], src: &[u8], alpha: u32) {
    if alpha == 0 {
        return;
    }
    for (d, s) in dst.chunks_exact_mut(4).zip(src.chunks_exact(4)) {
        if s[3] == 0 {
            continue;
        }
        let inv = 255 - s[3] as u32 * alpha / 256;
        for k in 0..3 {
            d[k] = (s[k] as u32 * alpha / 256 + d[k] as u32 * inv / 255).min(255) as u8;
        }
    }
}

fn inside(p: (f32, f32), x: f32, y: f32, w: f32, h: f32) -> bool {
    p.0 >= x && p.0 < x + w && p.1 >= y && p.1 < y + h
}

/// Célula de uma grade com margem lateral `m` e espaço `gap`: (x, y, largura)
fn cell(i: usize, cols: usize, m: f32, y: f32, h: f32, gap: f32) -> (f32, f32, f32) {
    let w = (390.0 - 2.0 * m - gap * (cols - 1) as f32) / cols as f32;
    (m + (i % cols) as f32 * (w + gap), y + (i / cols) as f32 * (h + gap), w)
}

/// Folha das definições rápidas: o fundo à parte, e de cada peça o que ela
/// mostrava da última vez que foi desenhada.
struct QsSheet {
    key: String,
    base: Pixmap,
    layer: Pixmap,
    parts: Vec<String>,
    next: usize,
}

impl QsSheet {
    /// A próxima peça mudou? Se sim, limpa-lhe o lugar para se desenhar outra vez.
    fn stale(&mut self, key: String, c: &mut Canvas, (x, y, w, h): (f32, f32, f32, f32)) -> bool {
        let i = self.next;
        self.next += 1;
        if self.parts.get(i) == Some(&key) {
            return false;
        }
        if i < self.parts.len() {
            self.parts[i] = key;
        } else {
            self.parts.push(key);
        }
        let (n, px) = (self.base.width() as usize * 4, |v: f32| (v * c.s).round().max(0.0) as usize);
        let (a, b) = (px(x - 2.0) * 4, (px(x + w + 2.0) * 4).min(n));
        for row in px(y - 1.0)..px(y + h + 1.0).min(self.base.height() as usize) {
            c.pm.data_mut()[row * n + a..row * n + b].copy_from_slice(&self.base.data()[row * n + a..row * n + b]);
        }
        true
    }
}

/// Ícones em movimento: cada um segue o seu estado com uma mola.
struct Look {
    /// Wi-Fi na barra, e quantos arcos tem cheios
    there: Spring,
    level: Spring,
    /// Wi-Fi que o início mostra: ligado, rede e força
    net: (bool, Option<String>, i32),
    bars: i32,
    /// Brilho do símbolo do Bluetooth
    blink: f32,
    charge: Spring,
    /// Botões das definições rápidas: ligado, e o salto do ícone ao tocar
    on: [Spring; panel::COUNT],
    pop: [Spring; panel::COUNT],
    moving: bool,
    born: Instant,
    last: Instant,
}

impl Look {
    fn new() -> Self {
        Self {
            there: Spring::new(300.0, 0.4),
            level: Spring::new(170.0, 0.0),
            net: Default::default(),
            bars: 0,
            blink: 1.0,
            charge: Spring::new(260.0, 0.35),
            on: std::array::from_fn(|_| Spring::new(300.0, 0.25)),
            pop: std::array::from_fn(|_| Spring::new(420.0, 0.62).at(1.0)),
            moving: false,
            born: Instant::now(),
            last: Instant::now(),
        }
    }
}

struct Ui {
    w: usize,
    hpx: usize,
    s: f32,
    /// Altura da tela em unidades do design
    h: f32,
    fonts: Fonts,
    home: home::Home,
    /// Página das definições a dar lugar a outra
    turn: Option<Turn>,
    /// Folha da janela anterior, para as páginas animadas não pedirem outra
    spare: Option<Pixmap>,
    /// Onde e quando soou a última nota de mexer no bloqueio
    rubbed: ((f32, f32), Instant),
    app: usize,
    on: [bool; panel::COUNT],
    /// Quando tirar a captura pedida
    shot: Option<Instant>,
    bright: f32,
    clock: Clock,
    battery: Option<(u8, bool)>,
    meter: hw::Meter,
    buzz: hw::Buzz,
    wifi: wifi::Page,
    bt: bt::Page,
    /// Falta desligar os rádios, por se ter arrancado em modo de voo
    plane_due: bool,
    term: terminal::Terminal,
    /// Tecla premida que se repete, e quando
    repeat: Option<(Hit, Instant)>,
    light: hw::Backlight,
    drawer: Panel,
    win: window::Window,
    qs: Panel,
    lock: Panel,
    /// Multitarefa: pos é a opacidade
    rec: Panel,
    recents: recents::Recents,
    rec_l: Option<Pixmap>,
    island: island::Island,
    back: Back,
    /// De onde se abriu o Wi-Fi, para voltar lá
    page_from: bool,
    prefs: settings::Settings,
    prefs_app: settings::App,
    /// As definições já foram lidas; antes disso não se desbloqueia
    loaded: bool,
    /// Quando abrir a lista de apps, no fim da preparação
    menu_due: Option<Instant>,
    /// O que se disse ao resto do sistema: está desbloqueado?
    opened: bool,
    clock_app: apps::Clock,
    clock_drawn: Instant,
    notes: apps::Notes,
    calendar: apps::Calendar,
    calc: apps::Calc,
    files: files::Files,
    gallery: gallery::Gallery,
    /// Quando se viu se há fotografias novas
    looked: Instant,
    /// O que se pode tocar na app aberta
    zones: apps::Zones,
    /// PIN no bloqueio: pos é a opacidade
    pad: Panel,
    /// Teclado do PIN, e o fundo desfocado dele
    pad_l: Option<Pixmap>,
    haze_l: Option<Pixmap>,
    /// Último sinal de vida, para o ecrã se apagar sozinho
    active: Instant,
    dimmed: bool,
    /// Apagou-se sozinho: só bloqueia a partir daqui
    lock_at: Option<Instant>,
    /// O ecrã está a fechar-se sozinho, e não pelo botão
    drowsy: bool,
    /// Quando pode dormir de vez, com o ecrã apagado
    nap_at: Instant,
    /// Último som pedido: dormir a meio dele estraga o som até reiniciar
    sounded: std::sync::Mutex<Instant>,
    /// Dormiu desde a última vez que se acendeu
    napped: bool,
    /// Círculo que segue o dedo no bloqueio: centro, raio e opacidade
    ring: Option<(f32, f32, f32, f32)>,
    spark: spark::Spark,
    aurora: aurora::Aurora,
    charm: charm::Charm,
    /// Lado para onde o bloqueio sai; 0 é para cima
    side: f32,
    /// De onde abre o círculo ao desbloquear
    eye: (f32, f32),
    /// Cursor do rato ou do comando, se foi usado há pouco
    cursor: Option<((f32, f32), Instant)>,
    last_tap: Option<(Instant, (f32, f32))>,
    pad_zones: apps::Zones,
    pin: pin::Pad,
    pin_wait: Option<u64>,
    /// Barra de gestos: pos é a opacidade; e o último toque no ecrã
    pill: Panel,
    touched: Instant,
    /// Estava à vista ao pousar o dedo? Se não, um toque só a mostra
    pill_seen: bool,
    look: Look,
    volume: i32,
    /// Botão de volume premido: subir ou descer, e quando repete
    volume_key: Option<(bool, Instant)>,
    /// Volume antes de se carregar na tecla
    volume_was: i32,
    /// Menu do botão de ligar: pos é a opacidade
    menu: Panel,
    /// Botão do menu já tocado uma vez, à espera de confirmação
    armed: Option<usize>,
    /// Botão de ligar premido, ainda sem efeito
    power: Option<(Instant, Duration)>,
    /// Ecrã apagado pelo botão de ligar
    off: bool,
    /// A dica some depois do primeiro toque longo
    hint: bool,
    press: Option<Press>,
    // Camadas prontas; None pede novo desenho
    /// Lista de apps: o que tem por cima, e o fundo
    drawer_l: Option<Pixmap>,
    sheet_l: Option<Pixmap>,
    win_l: Option<Pixmap>,
    /// Marca se a folha das definições rápidas está em dia
    qs_l: Option<()>,
    sheet_qs: Option<QsSheet>,
    lock_l: Option<Pixmap>,
    /// Estado, avisos da esquerda e barra de gestos
    bars: Option<[Pixmap; 3]>,
    menu_l: Option<Pixmap>,
    /// Como o menu estava antes de pedir a confirmação, e desde quando troca
    menu_was: Option<(Pixmap, Instant)>,
    /// Como estava a app antes do último toque, e quantas páginas para dentro
    before: Option<(Pixmap, u8)>,
    /// A janela encolhe-se com o dedo que entrou pelo lado
    leaning: bool,
    bubble: Option<Bubble>,
    /// Saída escolhida no menu com o ecrã bloqueado, à espera do código
    leaving: Option<Exit>,
    /// O cofre a abrir-se com o código do bloqueio
    opening: Option<pin::Job>,
    /// O cofre a fechar-se com um código que já existia
    sealing: Option<pin::Job>,
    /// Quanto da troca já passou, neste quadro
    swap: f32,
    splash: Option<Splash>,
    splash_l: Option<Pixmap>,
    /// A lua desenhada já é a cheia
    splash_done: bool,
    /// O ecrã está a fechar-se (vai apagar) ou a acordar, e desde quando
    closing: Option<Closing>,
    lit: Option<Instant>,
    /// Avanço dessa animação, igual para todas as linhas do quadro
    night: f32,
}

impl Ui {
    fn new(w: usize, hpx: usize) -> Self {
        let s = w as f32 / 390.0;
        Self {
            w, hpx, s,
            h: hpx as f32 / s,
            fonts: Fonts::load(),
            home: home::Home::default(),
            spare: None,
            turn: None,
            rubbed: ((0.0, 0.0), Instant::now()),
            app: 0,
            // O primeiro (Wi-Fi) vem do serviço
            on: [false; panel::COUNT],
            shot: None,
            bright: 0.7,
            clock: clock(),
            battery: None,
            meter: hw::Meter::default(),
            buzz: hw::Buzz::default(),
            wifi: wifi::Page::default(),
            bt: bt::Page::default(),
            plane_due: false,
            term: terminal::Terminal::new(w, s, hpx as f32 / s),
            repeat: None,
            light: hw::Backlight::find(),
            drawer: Panel::default(),
            win: window::Window::new(hpx as f32 / s),
            qs: Panel::default(),
            lock: Panel { pos: 1.0, open: true, up: true, ..Default::default() },
            rec: Panel::default(),
            recents: recents::Recents::default(),
            rec_l: None,
            island: island::Island::default(),
            back: Back::default(),
            page_from: false,
            prefs: settings::Settings::default(),
            prefs_app: settings::App::default(),
            loaded: false,
            menu_due: None,
            opened: false,
            clock_app: apps::Clock::default(),
            clock_drawn: Instant::now(),
            notes: apps::Notes::default(),
            calendar: apps::Calendar::default(),
            calc: apps::Calc::default(),
            files: files::Files::default(),
            gallery: gallery::Gallery::default(),
            looked: Instant::now(),
            zones: Vec::new(),
            pad: Panel::default(),
            pad_l: None,
            haze_l: None,
            // Folga ao arrancar
            active: Instant::now() + Duration::from_secs(20),
            dimmed: false,
            lock_at: None,
            drowsy: false,
            nap_at: Instant::now(),
            sounded: std::sync::Mutex::new(Instant::now()),
            napped: false,
            ring: None,
            spark: spark::Spark::new(),
            aurora: aurora::Aurora::new(),
            charm: charm::Charm::new(),
            side: 0.0,
            eye: (195.0, 400.0),
            cursor: None,
            last_tap: None,
            pad_zones: Vec::new(),
            pin: pin::Pad::default(),
            pin_wait: None,
            pill: Panel { pos: 1.0, open: true, ..Default::default() },
            touched: Instant::now(),
            pill_seen: true,
            look: Look::new(),
            volume: VOLUME_STEPS / 2,
            volume_key: None,
            volume_was: 0,
            menu: Panel { calm: true, ..Default::default() },
            armed: None,
            power: None,
            off: false,
            hint: true,
            press: None,
            drawer_l: None,
            sheet_l: None,
            win_l: None,
            qs_l: None,
            sheet_qs: None,
            lock_l: None,
            bars: None,
            menu_l: None,
            menu_was: None,
            before: None,
            leaning: false,
            bubble: None,
            leaving: None,
            opening: None,
            sealing: None,
            swap: 1.0,
            splash: None,
            splash_l: None,
            splash_done: false,
            closing: None,
            lit: None,
            night: 0.0,
        }
    }

    // --- Posições -------------------------------------------------------

    /// Lugar de um botão do menu de desligar: x, y, largura e altura.
    fn menu_tile(&self, i: usize) -> (f32, f32, f32, f32) {
        let mid = self.h / 2.0;
        let ((x, y, w), h) = match i.checked_sub(2) {
            None => (cell(i, 2, 55.0, mid - 64.0, 128.0, 12.0), 128.0),
            Some(i) => (cell(i, 3, 55.0, mid + 76.0, 92.0, 12.0), 92.0),
        };
        (x, y, w, h)
    }
    fn drawer_app(i: usize) -> (f32, f32, f32) {
        cell(i, 3, 16.0, 117.0, 96.0, 8.0)
    }
    // --- Desenho das camadas --------------------------------------------

    /// Leva cada ícone ao estado actual; devolve se algum se mexeu.
    fn animate_icons(&mut self) -> bool {
        let st = &self.wifi.status;
        // O que as definições já sabem não se guarda duas vezes
        (self.on[panel::SOUND], self.on[panel::LIGHT], self.on[panel::BUZZ]) = (self.prefs.mode != 0, self.prefs.light, self.prefs.vibrate);
        let mut stale = false;
        let look = &mut self.look;
        let joining = st.joining();
        look.there.to = (st.connected().is_some() || joining) as u8 as f32;
        if let Some(b) = st.bars(look.bars) {
            look.bars = b;
            look.level.to = b as f32;
        } else if joining {
            // A ligar: os arcos enchem em roda
            look.bars = 0;
            look.level.to = (look.born.elapsed().as_secs_f32() * 3.0 % 4.0).floor();
        }
        let seen = (st.on, st.connected().map(String::from), look.bars);
        if seen != look.net {
            look.net = seen;
            stale = self.prefs.home.widgets().contains(&widgets::WIFI);
        }
        look.charge.to = self.battery.is_some_and(|b| b.1) as u8 as f32;
        for (i, t) in look.on.iter_mut().enumerate() {
            t.to = if i == 0 { st.on } else { self.on[i] } as u8 as f32;
        }
        let dt = std::mem::replace(&mut look.last, Instant::now()).elapsed().as_secs_f32().min(0.05);
        let linking = self.bt.joining();
        // O Bluetooth pisca enquanto liga; ligado, fica fixo
        look.blink = if linking { 0.5 + 0.5 * (look.born.elapsed().as_secs_f32() * 6.0).cos() } else { 1.0 };
        let (mut bar, mut tiles) = (joining || linking, false);
        for s in [&mut look.there, &mut look.level, &mut look.charge] {
            bar |= !s.still();
            s.step(dt);
        }
        for s in look.on.iter_mut().chain(&mut look.pop) {
            tiles |= !s.still();
            s.step(dt);
        }
        look.moving = bar || tiles;
        let moving = look.moving;
        if moving {
            (self.bars, self.qs_l) = (None, None);
        }
        if stale {
            self.forget_home();
        }
        moving
    }

    fn status(&self, c: &mut Canvas) {
        // O recorte da câmera do Mi 8 Lite tem 300x88 px ao centro: nestas
        // unidades vai de x=141 a x=249 e até y=32. Sobram 117 de cada lado.
        let ink = self.prefs.bar_ink();
        if self.prefs.hour != settings::NEVER {
            c.text(&self.clock.time, 24.0, 22.0, 0.0, 13.0, SemiBold, 0.0, ink);
        }
        // Da direita para a esquerda; o que está desligado não ocupa lugar
        let mut x = 366.0;
        if let Some((level, _)) = self.battery {
            let k = self.look.charge.x.max(0.0);
            x = battery::draw(c, x, 22.0, level, k, self.prefs.battery, self.prefs.percent, ink) - 7.0;
        }
        let look = &self.look;
        let grown = |s: &Spring| s.x.clamp(0.0, 1.3);
        let (plane, wifi) = (16.0 * grown(&look.on[PLANE]), 17.0 * grown(&look.there));
        if plane > 1.0 {
            c.icon(PLANE_ICON, x - 8.0 - plane / 2.0, 22.0 - plane / 2.0, plane, ink);
        }
        let cell = &self.prefs_app.cell.status;
        if cell.card() && plane <= 1.0 {
            x -= 15.0;
            cell::draw_icon(c, x, 22.0, 14.0, cell.bars(), ink, 0x45464e);
            // No canto vazio do triângulo. Com Wi-Fi a tecnologia não interessa
            x = match cell.tech().filter(|_| wifi <= 1.0) {
                Some(t) => cell::draw_tech(c, t, x + 6.0, 18.2, 9.0, ink) - 5.0,
                None => x - 5.0,
            };
        }
        if wifi > 1.0 && self.prefs.bar_wifi {
            wifi::draw_icon(c, x - 8.5 - wifi / 2.0, 21.5 - wifi / 2.0, wifi, look.level.x, ink, 0x45464e);
            // Geração do Wi-Fi, no canto livre por baixo dos arcos
            if let Some(e) = self.wifi.status.era().filter(|_| wifi > 15.0 && self.prefs.era) {
                c.text(&e.to_string(), x - 8.5 + wifi / 2.0 + 0.5, 27.0, 1.0, 8.0, Bold, 0.0, ink);
            }
        }
    }

    fn toggle_icon(&self, i: usize) -> &'static str {
        match i {
            BLUETOOTH if self.bt.connected().is_some() => BT_LINKED,
            // Os ícones do som desligado e da vibração também vão à barra
            panel::SOUND => panel::MODES[self.prefs.mode as usize].1,
            _ => TOGGLES[i].2,
        }
    }

    /// O que está ligado e convém lembrar, à esquerda do recorte da câmera.
    fn notices(&self, c: &mut Canvas) {
        if !self.prefs.notices {
            return;
        }
        let mut x = 0.0;
        for i in NOTICES {
            let k = self.look.on[i].x.clamp(0.0, 1.3);
            if k > 0.05 {
                let (icon, ink) = (self.toggle_icon(i), self.prefs.bar_ink());
                let ink = if i == BLUETOOTH { mix(0x26272d, ink, self.look.blink) } else { ink };
                c.icon(icon, x + 7.0 - 7.0 * k, 22.0 - 7.0 * k, 14.0 * k, ink);
                x += 18.0 * k.min(1.0);
            }
        }
    }

    fn app_tile(c: &mut Canvas, app: usize, (x, y, w): (f32, f32, f32)) {
        c.tile(x, y, w, 96.0);
        if !theme::labels() {
            return c.icon(APPS[app].1, x + w / 2.0 - 17.0, y + 31.0, 34.0, theme::icon());
        }
        c.icon(APPS[app].1, x + w / 2.0 - 14.0, y + 22.0, 28.0, theme::icon());
        c.text(APPS[app].0, x + w / 2.0, y + 66.0, 0.5, 13.0, Regular, 0.0, FG);
    }

    /// Barra de status e barra de gestos. Ficam fixas, por cima dos painéis
    /// que deslizam: fundo transparente.
    fn draw_bars(&self) -> [Pixmap; 3] {
        let rows = |h: f32| (h * self.s).round() as usize;
        let mut top = Canvas::new(self.w, rows(BAR_H), self.s, &self.fonts);
        self.status(&mut top);
        let mut left = Canvas::new((NOTICES_W * self.s) as usize, rows(BAR_H), self.s, &self.fonts);
        self.notices(&mut left);
        let mut bottom = Canvas::new(self.w, rows(PILL_H), self.s, &self.fonts);
        bottom.rect(135.0, PILL_H - 13.0, 120.0, 4.0, 2.0, FG);
        [top.pm, left.pm, bottom.pm]
    }

    fn draw_drawer(&mut self) {
        let mut sheet = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        sheet.menu(self.h, 0.0);
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        self.draw_list(&mut c);
        if let Some(b) = &mut self.home.board {
            b.paint(&mut c.pm, self.s, &self.fonts);
        }
        (self.sheet_l, self.drawer_l) = (Some(sheet.pm), Some(c.pm));
    }

    /// Lista de apps a abrir sobre `dst`: o fundo troca no lugar, e os ícones
    /// sobem e aparecem, os de baixo um pouco depois. Só depende da posição,
    /// por isso acompanha o dedo.
    fn drawer_row(&self, y: usize, dst: &mut [u8]) {
        let p = self.drawer.pos;
        let row = dst.len();
        let sheet = &self.sheet_l.as_ref().expect("camada por preparar").data()[y * row..(y + 1) * row];
        blend(dst, sheet, (self.drawer_cover() * 256.0) as u16);
        // Por baixo do último ícone não há nada
        let (_, last, _) = Self::drawer_app(home::LIVE.len() - 1);
        let last = if self.home.find.is_some() { self.h } else { last };
        let part = y as f32 / self.hpx as f32;
        let show = ((p - 0.3 - 0.2 * part) / 0.45).clamp(0.0, 1.0);
        let down = (1.0 - p).powf(1.5) * (90.0 + 130.0 * part) * self.s;
        let from = y.checked_sub(down as usize).filter(|&f| show > 0.0 && (f as f32) < (last + 98.0) * self.s);
        if let Some(from) = from {
            let l = self.drawer_l.as_ref().expect("camada por preparar");
            lay(dst, &l.data()[from * row..(from + 1) * row], (show * show * (3.0 - 2.0 * show) * 256.0) as u16);
        }
    }

    /// Quanto do início a lista de apps já tapou: sai antes de entrarem os ícones.
    fn drawer_cover(&self) -> f32 {
        let k = (self.drawer.pos / 0.42).min(1.0);
        k * (2.0 - k)
    }

    fn draw_win(&mut self) -> Pixmap {
        if self.app == WIFI {
            return self.wifi.draw(self.w, self.hpx, self.s, &self.fonts);
        }
        if self.app == TERMINAL {
            let mut pm = Pixmap::new(self.w as u32, self.hpx as u32).expect("tamanho inválido");
            self.term.render(&mut pm, true, &self.fonts);
            return pm;
        }
        self.clock_drawn = Instant::now();
        let mut c = match self.spare.take() {
            Some(pm) => Canvas::reuse(pm, self.s, &self.fonts),
            None => Canvas::new(self.w, self.hpx, self.s, &self.fonts),
        };
        // As histórias enchem elas o fundo
        if self.app != SETTINGS || !self.prefs_app.fills() {
            c.fill(SHEET);
        }
        self.zones.clear();
        let mut v = apps::View { c: &mut c, zones: &mut self.zones, h: self.h };
        match self.app {
            CLOCK => self.clock_app.draw(&mut v, &self.clock.date),
            NOTES => self.notes.draw(&mut v),
            CALENDAR => self.calendar.draw(&mut v),
            CALC => self.calc.draw(&mut v),
            FILES => self.files.draw(&mut v),
            GALLERY => self.gallery.draw(&mut v),
            BT => self.bt.draw(&mut v, self.prefs.keys),
            SETTINGS => {
                self.prefs_app.network = self.wifi.status.connected().map(String::from);
                self.prefs_app.draw(&mut v, &self.prefs, self.battery);
                if self.prefs_app.choosing_net() {
                    self.wifi.inline(&mut v);
                }
            }
            app => {
                apps::title(&mut v, APPS[app].0);
                let why = match app {
                    0 | 1 => "Precisa da rede móvel, que ainda não funciona",
                    2 => "Precisa da câmara, que ainda não funciona",
                    3 => "Precisa do som, que ainda não funciona",
                    _ => "Ainda não está feito",
                };
                v.c.text("Ainda não disponível", 195.0, self.h / 2.0 - 12.0, 0.5, 17.0, SemiBold, 0.0, FG);
                v.c.text(why, 195.0, self.h / 2.0 + 14.0, 0.5, 14.0, Regular, 0.0, MUTED);
            }
        }
        let keyboard = match self.app {
            NOTES => self.notes.keyboard(),
            CALENDAR => self.calendar.keyboard(),
            FILES => self.files.keyboard(),
            _ => None,
        };
        if let Some(k) = keyboard {
            k.paint(&mut c.pm, self.s, &self.fonts);
        }
        c.pm
    }

    /// Ecrã do PIN, por cima do bloqueio.
    fn draw_haze(&self) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        c.haze(self.prefs.wall_lock, 96);
        c.pm
    }

    fn draw_pad(&mut self) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        self.pad_zones.clear();
        let y = self.h / 2.0 - 170.0;
        let title = match self.pin.kind {
            _ if self.leaving == Some(Exit::Off) => "Código para desligar",
            _ if self.leaving.is_some() => "Código para reiniciar",
            pin::KNOCK => "Toca o teu código",
            pin::PATTERN => "Faz o teu desenho",
            _ => "Escreve o PIN",
        };
        c.text(title, 195.0, y - 56.0, 0.5, 20.0, SemiBold, 0.0, FG);
        let mut v = apps::View { c: &mut c, zones: &mut self.pad_zones, h: self.h };
        self.pin.draw(&mut v, y);
        c.pm
    }

    /// O que quase nunca muda: fundo, data e botões de cima.
    fn draw_qs_base(&self) -> Pixmap {
        let high = panel::height(&self.prefs);
        let h = (high * self.s).round() as usize;
        let mut c = Canvas::new(self.w, h, self.s, &self.fonts);
        // Só os cantos de baixo ficam arredondados
        c.menu(self.h, 32.0);
        let mut date = self.clock.date.clone();
        if let Some(first) = date.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        c.text(&date, 24.0, 61.0, 0.0, 16.0, SemiBold, 0.0, FG);
        if let Some((level, _)) = self.battery {
            let (state, left) = hw::state(self.battery);
            c.text(&format!("{level}% · {}", left.unwrap_or(state.into())), 24.0, 82.0, 0.0, 12.5, Regular, 0.0, MUTED);
        }
        for ((x, y, w, h), icon) in [(EDIT_AT, EDIT_ICON), (GEAR_AT, APPS[SETTINGS].1), (POWER_AT, widgets::POWER_ICON)] {
            c.rect(x, y, w, h, h / 2.0, 0x24252c);
            c.icon(icon, x + w / 2.0 - 9.5, y + h / 2.0 - 9.5, 19.0, FG);
        }
        c.rect(173.0, high - 21.0, 44.0, 5.0, 2.5, GRIP);
        c.pm
    }

    /// Põe a folha em dia, redesenhando só as peças que mudaram: um botão a
    /// animar não pode obrigar a desenhar o painel inteiro a cada quadro.
    fn draw_qs(&mut self) {
        let key = format!("{}|{:?}|{:?}|{:?}", self.clock.date, self.battery, hw::state(self.battery), self.prefs.panel);
        let mut sheet = match self.sheet_qs.take().filter(|s| s.key == key) {
            Some(s) => s,
            None => {
                let base = self.draw_qs_base();
                QsSheet { key, layer: base.clone(), base, parts: vec![], next: 0 }
            }
        };
        sheet.next = 0;
        let layer = std::mem::replace(&mut sheet.layer, Pixmap::new(1, 1).expect("folha"));
        let mut c = Canvas::reuse(layer, self.s, &self.fonts);
        let charge = self.battery.map_or("?".into(), |b| format!("{}%", b.0));
        for (&(id, _), place) in self.prefs.panel.iter().zip(panel::places(&self.prefs.panel, panel::tiles_top(&self.prefs))) {
            let i = id as usize;
            let on = if i == 0 { self.wifi.status.on } else { self.on[i] };
            let big = panel::wide(place.2);
            let name = if big { TOGGLES[i].0 } else { TOGGLES[i].1 };
            let title = match self.wifi.status.era() {
                Some(e) if i == 0 && self.prefs.era => format!("{name} {e}"),
                _ if i == panel::SOUND && !big => panel::MODES[self.prefs.mode as usize].0.into(),
                _ => name.to_string(),
            };
            // O Wi-Fi abre a lista de redes; por baixo, a rede em uso
            let state = match (i, on) {
                (0, true) => self.wifi.status.connected().unwrap_or("Escolher rede"),
                (BLUETOOTH, true) if self.bt.joining() => "A ligar…",
                (BLUETOOTH, true) => self.bt.connected().unwrap_or("Ligado"),
                (panel::MOBILE, _) => "Ainda não há",
                (panel::SOUND, _) => ["Ligado", "Só vibração", "Tudo calado"][self.prefs.mode as usize],
                (panel::LOCK, _) => "Apaga o ecrã",
                (panel::NET, _) => "Wi-Fi e Bluetooth",
                (panel::SHOT, _) => "Guarda em Imagens",
                (panel::POWER, _) => "Abre o menu",
                (panel::BATTERY, _) => &charge,
                (panel::FILES.., _) => "Abrir",
                (_, true) => "Ligado",
                _ => "Desligado",
            };
            let t = panel::Tile { id: i, title: &title, state: &short(state, 16), on: self.look.on[i].x };
            let look = (self.look.on[i].x, self.look.pop[i].x);
            let extra = match i {
                0 => self.look.level.x,
                BLUETOOTH => self.look.blink,
                _ => 0.0,
            };
            let key = format!("{title}|{state}|{look:?}|{extra}|{}", self.toggle_icon(i));
            if !sheet.stale(key, &mut c, (place.0, place.1, place.2, panel::TILE)) {
                continue;
            }
            let (mx, my, fg, bg) = panel::tile(&mut c, &self.prefs, place, &t);
            let size = 22.0 * self.look.pop[i].x.clamp(0.4, 1.6);
            let (ix, iy) = (mx - size / 2.0, my - size / 2.0);
            if i == 0 && self.wifi.status.connected().is_some() {
                wifi::draw_icon(&mut c, ix, iy, size, self.look.level.x, fg, mix(fg, bg, 0.72));
            } else {
                let fg = if i == BLUETOOTH { mix(mix(bg, fg, 0.25), fg, self.look.blink) } else { fg };
                c.icon(self.toggle_icon(i), ix, iy, size, fg);
            }
        }

        let sound = self.volume as f32 / VOLUME_STEPS as f32;
        let round = panel::round(&self.prefs, SLIDER_H);
        for (i, y) in panel::sliders(&self.prefs) {
            let (level, icon) = [(self.bright, TOGGLES[panel::LIGHT].2), (sound, self.speaker())][i];
            if !sheet.stale(format!("{level}|{icon}"), &mut c, (16.0, y, 358.0, SLIDER_H)) {
                continue;
            }
            c.rect(16.0, y, 358.0, SLIDER_H, round, 0x24252c);
            c.rect(16.0, y, 52.0 + 306.0 * level, SLIDER_H, round, theme::accent());
            c.icon(icon, 31.0, y + SLIDER_H / 2.0 - 11.0, 22.0, BG);
        }
        sheet.layer = c.pm;
        self.sheet_qs = Some(sheet);
    }

    fn draw_splash(&self, sp: &Splash, old: Option<Pixmap>) -> Pixmap {
        let mut c = match old {
            Some(pm) => Canvas::reuse(pm, self.s, &self.fonts),
            None => Canvas::new(self.w, (Splash::H * self.s) as usize, self.s, &self.fonts),
        };
        // Sempre escuro, também no modo claro
        const BG: u32 = crate::BG | theme::FIXED;
        const FG: u32 = crate::FG | theme::FIXED;
        c.fill(BG);
        let t = sp.t;
        let Some(exit) = sp.end else {
            boot::draw(&mut c, sp.style, t);
            return c.pm;
        };
        // Suave no início e no fim
        let smooth = |x: f32| {
            let x = x.clamp(0.0, 1.0);
            x * x * (3.0 - 2.0 * x)
        };
        let text = if exit == Exit::Off { "A desligar" } else { "A reiniciar" };
        // O ecrã fecha-se até ser a lua cheia, que depois mingua
        let (lit, show) = (1.0 - smooth((t - 1.0) / 1.1), smooth((t - 0.75) / 0.35));
        c.moon(195.0, 80.0, 60.0, lit, 0x17181e | theme::FIXED, FG);
        c.text(text, 195.0, 200.0, 0.5, 22.0, SemiBold, 0.0, mix(BG, FG, show));
        c.pm
    }

    fn draw_menu(&self) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        for (i, (_, name, icon)) in EXITS.iter().enumerate() {
            let (x, y, w, h) = self.menu_tile(i);
            let armed = self.armed == Some(i);
            let (bg, fg) = if armed { (FG, BG) } else { (0x24252c, FG) };
            // Raio, ícone, letra, e onde fica cada coisa sem e com a confirmação
            let big = h > 100.0;
            let (r, size, text, rest, ask) = if big { (28.0, 32.0, 15.0, (30.0, 92.0), (24.0, 80.0)) } else { (24.0, 24.0, 13.0, (20.0, 64.0), (13.0, 53.0)) };
            let (top, base) = if armed { ask } else { rest };
            c.rect(x, y, w, h, r, bg);
            c.icon(icon, x + (w - size) / 2.0, y + top, size, fg);
            c.text(name, x + w / 2.0, y + base, 0.5, text, SemiBold, 0.0, fg);
            if armed {
                let (down, size) = if big { (21.0, 12.0) } else { (18.0, 10.5) };
                c.text("Toca outra vez", x + w / 2.0, y + base + down, 0.5, size, Regular, 0.0, 0x4a4840);
            }
        }
        c.pm
    }

    fn draw_lock(&self) -> Pixmap {
        let mut c = Canvas::new(self.w, self.hpx, self.s, &self.fonts);
        c.wall(self.prefs.wall_lock);
        face::draw(&mut c, self.h, &self.prefs, &self.clock);
        c.text(settings::GESTURES[self.prefs.gesture as usize].2, 195.0, self.h - 44.0, 0.5, 13.0, Regular, 0.0, MUTED);
        c.pm
    }

    // --- Composição -----------------------------------------------------

    /// Desenha as camadas visíveis que ainda faltam.
    fn prepare(&mut self) {
        if self.off {
            return;
        }
        self.island.render(self.w, self.s, &self.fonts);
        self.back.render(self.s, &self.fonts);
        let lit = self.lit.map(|t| (t.elapsed().as_secs_f32() / WAKE).min(1.0));
        self.night = self.closing.as_ref().map(|c| c.k).or(lit).unwrap_or(0.0);
        match self.splash.take() {
            None => (self.splash_l, self.splash_done) = (None, false),
            Some(sp) => {
                // Depois de cheia, a lua já não muda: não se volta a desenhar
                if !(self.splash_done && self.splash_l.is_some()) {
                    let old = self.splash_l.take();
                    self.splash_l = Some(self.draw_splash(&sp, old));
                    self.splash_done = sp.end.is_none() && sp.t >= Splash::FULL;
                }
                self.splash = Some(sp);
            }
        }
        if self.menu.pos > 0.0 && self.menu_l.is_none() {
            self.menu_l = Some(self.draw_menu());
        }
        if self.bars.is_none() {
            self.bars = Some(self.draw_bars());
        }
        if self.lock.pos > 0.0 && self.lock_l.is_none() {
            self.lock_l = Some(self.draw_lock());
        }
        if self.lock.pos > 0.0 && matches!(self.prefs.gesture, MOON | CAT) {
            if self.charm.cat != (self.prefs.gesture == CAT) {
                self.charm.cat = self.prefs.gesture == CAT;
                self.charm.forget();
            }
            self.charm.render(self.s, &self.fonts);
        }
        if self.lock.pos > 0.0 && self.prefs.gesture == RAYS && !self.spark.ready() {
            self.spark.prepare(self.s);
        }
        if self.pad.pos > 0.0 && self.pad_l.is_none() {
            self.pad_l = Some(self.draw_pad());
        }
        if self.pad.pos > 0.0 && self.haze_l.is_none() {
            self.haze_l = Some(self.draw_haze());
        }
        if self.lock.pos >= 1.0 {
            return;
        }
        // Tapado por uma app não se vê: fica para quando houver descanso
        if !self.win.covers() {
            self.prepare_home();
        }
        if self.drawer.pos > 0.0 && self.drawer_l.is_none() {
            self.draw_drawer();
        }
        if self.rec.pos > 0.0 {
            self.recents.render(&mut self.rec_l, self.w, self.hpx, self.s, &self.fonts, self.prefs.wall_home);
        }
        if self.win.pos > 0.0 {
            match &mut self.win_l {
                None => self.win_l = Some(self.draw_win()),
                // O terminal só refaz as linhas que mudaram
                Some(l) if self.app == TERMINAL => self.term.render(l, false, &self.fonts),
                Some(_) => {}
            }
            // Só depois de desenhada se sabe se a página é outra
            if let Some((old, had)) = self.before.take() {
                let has = self.depth();
                if has != had && self.win.covers() && self.turn.is_none() {
                    self.turn = Some(Turn::new(old, if has > had { Way::Ahead } else { Way::Back }, 0.3, self.app));
                } else {
                    self.spare = Some(old);
                }
            }
        }
        if self.app == GALLERY && self.win.pos > 0.0 {
            self.gallery.film();
        }
        if self.qs.pos > 0.0 && self.qs_l.is_none() {
            self.draw_qs();
            self.qs_l = Some(());
        }
    }

    /// Com o ecrã parado, adianta uma camada para o próximo gesto não
    /// esperar por ela. Devolve se fez algo.
    fn prepare_ahead(&mut self) -> bool {
        if self.off {
            return false;
        }
        if self.lock_l.is_none() {
            self.lock_l = Some(self.draw_lock());
        } else if self.lock.open && self.prefs.gesture == RAYS && !self.spark.ready() {
            self.spark.prepare(self.s);
        } else if self.lock.open && self.prefs.pin.is_some() && self.haze_l.is_none() {
            self.haze_l = Some(self.draw_haze());
        } else if self.lock.open && self.prefs.pin.is_some() && self.pad_l.is_none() {
            self.pad_l = Some(self.draw_pad());
        } else if self.lock.open && self.win.pos > 0.0 && self.win_l.is_none() {
            // A app aberta por baixo do bloqueio é o que aparece ao abrir
            self.win_l = Some(self.draw_win());
        } else if self.home_ahead() {
            // Fundo, doca e página à vista; depois as vizinhas
        } else if self.drawer_l.is_none() {
            self.draw_drawer();
        } else if self.qs_l.is_none() {
            self.draw_qs();
            self.qs_l = Some(());
        } else if self.menu_l.is_none() {
            self.menu_l = Some(self.draw_menu());
        } else if self.rec_l.is_none() {
            // O desfoque da multitarefa fica já feito
            self.recents.render(&mut self.rec_l, self.w, self.hpx, self.s, &self.fonts, self.prefs.wall_home);
        } else {
            return false;
        }
        true
    }

    /// Escreve uma linha do ecrã: painéis e, por cima, as barras fixas.
    /// Linha do ecrã a desligar-se: o sistema só se vê dentro do círculo.
    fn iris_row(&self, y: usize, dst: &mut [u8], r: f32) {
        let l = self.splash_l.as_ref().expect("camada por preparar");
        let n = dst.len();
        let top = (self.hpx - l.height() as usize) / 2;
        let src = y.checked_sub(top).filter(|&r| r < l.height() as usize).map(|r| &l.data()[r * n..(r + 1) * n]);
        let bg = BG.to_le_bytes();
        let cover = self.splash.as_ref().map_or(1.0, Splash::alpha);
        // Centro da lua desenhada na faixa
        let dy = y as f32 + 0.5 - (top as f32 + 80.0 * self.s);
        let half = if cover < 1.0 { (r * r - dy * dy).max(0.0).sqrt() } else { 0.0 };
        let mid = self.w as f32 / 2.0;
        let (a, b) = ((mid - half).max(0.0) as usize * 4, ((mid + half) as usize).min(self.w) * 4);
        if a < b {
            self.paint_system(y, dst);
        }
        let k = (cover * 256.0) as u32;
        for (i, d) in dst.iter_mut().enumerate() {
            let v = src.map_or(bg[i % 4], |s| s[i]);
            *d = if i < a || i >= b { v } else { ((v as u32 * k + *d as u32 * (256 - k)) >> 8) as u8 };
        }
    }

    fn paint_row(&self, y: usize, dst: &mut [u8]) {
        if self.off {
            return dst.fill(0);
        }
        self.paint_screen(y, dst);
        self.cursor_row(y, dst);
    }

    fn paint_screen(&self, y: usize, dst: &mut [u8]) {
        if self.closing.is_some() {
            let k = self.night;
            // Depressa até à largura do ecrã, mais devagar até ao ponto final
            let r = (1.0 - k).powf(1.3) * 480.0 * self.s;
            let dy = y as f32 + 0.5 - self.hpx as f32 / 2.0;
            let half = (r * r - dy * dy).max(0.0).sqrt();
            let mid = self.w as f32 / 2.0;
            let (a, b) = ((mid - half).max(0.0) as usize * 4, ((mid + half) as usize).min(self.w) * 4);
            if a >= b {
                return dst.fill(0);
            }
            self.paint_system(y, dst);
            dst[..a].fill(0);
            dst[b..].fill(0);
            dim(&mut dst[a..b], 1.0 - 0.6 * k);
            // Aro de luz: no bloqueio o meio é preto e o círculo mal se via
            let inner = (r - 2.0 * self.s).max(0.0);
            let hole = (inner * inner - dy * dy).max(0.0).sqrt();
            let glow = [0xd8, 0xe4, 0xe8].map(|v| (v as f32 * (k * 3.0).min(1.0)) as u8);
            for x in a / 4..b / 4 {
                if (x as f32 + 0.5 - mid).abs() >= hole {
                    dst[x * 4..x * 4 + 3].copy_from_slice(&glow);
                }
            }
            return;
        }
        if self.lit.is_some() {
            self.paint_system(y, dst);
            return dim(dst, ease(self.night));
        }
        if let Some(r) = self.splash.as_ref().and_then(Splash::iris) {
            return self.iris_row(y, dst, r * self.s);
        }
        let cover = self.splash.as_ref().map_or(0.0, Splash::alpha);
        if cover < 1.0 {
            self.paint_system(y, dst);
        }
        if let Some(l) = self.splash_l.as_ref().filter(|_| cover > 0.0) {
            let top = (self.hpx - l.height() as usize) / 2;
            let k = (cover * 256.0) as u32;
            let bg = BG.to_le_bytes();
            let src = y
                .checked_sub(top)
                .filter(|&r| r < l.height() as usize)
                .map(|r| &l.data()[r * dst.len()..(r + 1) * dst.len()]);
            if cover >= 1.0 {
                match src {
                    Some(s) => dst.copy_from_slice(s),
                    None => dst.chunks_exact_mut(4).for_each(|d| d.copy_from_slice(&bg)),
                }
                return;
            }
            match src {
                Some(s) => blend(dst, s, k as u16),
                // Fora da faixa da lua é só escurecer até à cor do fundo
                None => {
                    let (add, k) = (bg.map(|b| b as u16 * k as u16), 256 - k as u16);
                    for d in dst.chunks_exact_mut(4) {
                        for c in 0..4 {
                            d[c] = ((d[c] as u16 * k + add[c]) >> 8) as u8;
                        }
                    }
                }
            }
        }
    }

    /// Tudo menos o ecrã da lua.
    fn paint_system(&self, y: usize, dst: &mut [u8]) {
        self.paint_panels(y, dst);
        let [top, left, _] = self.bars.as_ref().expect("camada por preparar");
        if y < top.height() as usize {
            // A hora pequena só aparece fora do início e do bloqueio, que já
            // têm o relógio grande; acompanha o movimento do painel
            let show = match self.prefs.hour {
                settings::ALWAYS => 1.0 - self.lock.pos,
                settings::NEVER => 0.0,
                _ => self.drawer.pos.max(self.win.pos).max(self.rec.pos) * (1.0 - self.lock.pos),
            };
            let half = dst.len() / 8 * 4;
            let src = &top.data()[y * dst.len()..(y + 1) * dst.len()];
            // A bateria em barra ocupa a linha toda: não vai com a hora
            let line = self.prefs.battery == battery::BAR && y as f32 >= 38.0 * self.s;
            let k = if line { 1.0 } else { show.max(self.qs.pos) };
            over(&mut dst[..half], &src[..half], (k * 256.0) as u32);
            over(&mut dst[half..], &src[half..], 256);
            // Os avisos encostam à margem quando a hora não está lá
            let show = show.max(self.qs.pos).clamp(0.0, 1.0);
            let gap = if self.prefs.hour == settings::NEVER { 0.0 } else { CLOCK_W };
            let x = ((24.0 + gap * show) * self.s) as usize * 4;
            let n = left.width() as usize * 4;
            over(&mut dst[x..x + n], &left.data()[y * n..(y + 1) * n], ((1.0 - self.lock.pos).clamp(0.0, 1.0) * 256.0) as u32);
        }
        self.carry_row(y, dst);
        if let Some(b) = &self.bubble {
            // Sobe um nada enquanto aparece
            let top = b.y + ((1.0 - b.show.x) * 8.0 * self.s) as isize;
            let (r, n) = (y as isize - top, b.layer.width() as usize * 4);
            if r >= 0 && r < b.layer.height() as isize {
                let x = b.x as usize * 4;
                lay(&mut dst[x..x + n], &b.layer.data()[r as usize * n..(r as usize + 1) * n], (b.show.x.clamp(0.0, 1.0) * 256.0) as u16);
            }
        }
        self.back.paint(y, dst, self.s);
        if let Some(l) = self.island.layer.as_ref().filter(|l| y < l.height() as usize) {
            over(dst, &l.data()[y * dst.len()..(y + 1) * dst.len()], 256);
        }
        if self.menu.pos > 0.0 {
            let keep = 256 - (self.menu.pos * 0.75 * 256.0) as u16;
            for d in dst.iter_mut() {
                *d = ((*d as u16 * keep) >> 8) as u8;
            }
            // Só os botões têm conteúdo. Cada um surge a subir um pouco, logo a
            // seguir ao anterior
            const LATE: f32 = 0.18;
            let n = dst.len();
            for i in 0..EXITS.len() {
                let p = (self.menu.pos * (1.0 + LATE * (EXITS.len() - 1) as f32) - LATE * i as f32).clamp(0.0, 1.0);
                let k = p * p * (3.0 - 2.0 * p);
                let Some(from) = y.checked_sub(((1.0 - k) * 26.0 * self.s) as usize) else { continue };
                let (x, top, w, h) = self.menu_tile(i);
                let px = |v: f32| (v * self.s) as usize;
                if k <= 0.0 || !(px(top - 2.0)..px(top + h + 2.0)).contains(&from) {
                    continue;
                }
                let (a, b) = (px(x - 2.0) * 4, (px(x + w + 2.0) * 4).min(n));
                let row = from * n + a..from * n + b;
                let now = &self.menu_l.as_ref().expect("camada por preparar").data()[row.clone()];
                match &self.menu_was {
                    Some((was, _)) => {
                        let mut mid = spare(b - a);
                        mid.copy_from_slice(&was.data()[row]);
                        blend(&mut mid, now, (self.swap * 256.0) as u16);
                        lay(&mut dst[a..b], &mid, (k * 256.0) as u16);
                    }
                    None => lay(&mut dst[a..b], now, (k * 256.0) as u16),
                }
            }
        }
    }

    fn paint_win(&self, y: usize, dst: &mut [u8]) {
        if self.win.pos > 0.0 {
            self.win.paint(y, dst, self.win_l.as_ref().expect("camada por preparar"), self.s);
        }
    }

    fn pill_row(&self, y: usize, dst: &mut [u8]) {
        let [_, _, pill] = self.bars.as_ref().expect("camada por preparar");
        if let Some(r) = (y + pill.height() as usize).checked_sub(self.hpx) {
            over(dst, &pill.data()[r * dst.len()..(r + 1) * dst.len()], (self.pill.pos * 256.0) as u32);
        }
    }

    /// Linha do ecrã de bloqueio, com o teclado do PIN se estiver aberto.
    fn lock_row(&self, y: usize, dst: &mut [u8]) {
        let p = self.pad.pos.clamp(0.0, 1.0);
        if p <= 0.0 || matches!(self.prefs.gesture, 0 | TWICE) {
            return self.face_row(y, dst);
        }
        let pad = |y: usize, dst: &mut [u8]| {
            let n = dst.len();
            let at = y * n..(y + 1) * n;
            dst.copy_from_slice(&self.haze_l.as_ref().expect("camada por preparar").data()[at.clone()]);
            lay(dst, &self.pad_l.as_ref().expect("camada por preparar").data()[at], 256);
        };
        if p >= 1.0 {
            return pad(y, dst);
        }
        // Com código, a forma escolhida descobre o teclado como abriria o início
        self.reveal(y, dst, 1.0 - p, &|y, d| self.face_row(y, d), &pad);
    }

    /// Só o bloqueio. Ao subir e com dois toques, o teclado aparece por cima.
    fn face_row(&self, y: usize, dst: &mut [u8]) {
        let at = y * dst.len()..(y + 1) * dst.len();
        dst.copy_from_slice(&self.lock_l.as_ref().expect("camada por preparar").data()[at.clone()]);
        self.ring_row(y, dst);
        if self.prefs.gesture == WATER {
            self.spark.water_row(y, dst, self.lock_l.as_ref().expect("camada por preparar").data(), self.s);
        } else {
            self.spark.row(y, dst, self.s);
        }
        if self.prefs.gesture == AURORA {
            self.aurora.row(y, dst, self.s);
        }
        if matches!(self.prefs.gesture, MOON | CAT) {
            self.charm.row(y, dst, self.charm_at(), self.s);
        }
        if self.pad.pos > 0.0 && matches!(self.prefs.gesture, 0 | TWICE) {
            // Primeiro o fundo desfoca-se e leva o relógio, depois sobem as teclas
            let p = self.pad.pos;
            let k = (p / 0.55).min(1.0);
            blend(dst, &self.haze_l.as_ref().expect("camada por preparar").data()[at], (k * (2.0 - k) * 256.0) as u16);
            let show = ((p - 0.4) / 0.6).clamp(0.0, 1.0);
            let down = ((1.0 - p) * 70.0 * self.s) as usize;
            if let Some(from) = y.checked_sub(down).filter(|_| show > 0.0) {
                let l = self.pad_l.as_ref().expect("camada por preparar");
                lay(dst, &l.data()[from * dst.len()..(from + 1) * dst.len()], (show * 256.0) as u16);
            }
        }
    }

    /// A desbloquear: o relógio sobe e desvanece-se enquanto o que está por
    /// baixo cresce até ao lugar. Segue o dedo, porque só depende da posição.
    fn unlock_row(&self, y: usize, dst: &mut [u8], under: impl Fn(usize, &mut [u8])) {
        self.reveal(y, dst, self.lock.pos, &|y, d| self.lock_row(y, d), &under);
    }

    /// Tira `top` da frente de `under` à maneira da forma de desbloquear;
    /// `p` vai de 1, tudo tapado, a 0.
    fn reveal(&self, y: usize, dst: &mut [u8], p: f32, top: &dyn Fn(usize, &mut [u8]), under: &dyn Fn(usize, &mut [u8])) {
        if self.prefs.gesture > SIDE {
            return self.open_row(y, dst, 1.0 - p.clamp(0.0, 1.0), top, under);
        }
        let bg = theme::map(BG).to_le_bytes();
        let bg = [bg[0], bg[1], bg[2], 255];
        let clear = |d: &mut [u8]| d.chunks_exact_mut(4).for_each(|d| d.copy_from_slice(&bg));
        clear(dst);
        let mut src = spare(dst.len());

        let show = ((1.0 - p) * 1.7 - 0.25).clamp(0.0, 1.0);
        let zoom = 1.0 - 0.16 * p;
        let mid = self.hpx as f32 / 2.0;
        let sy = (y as f32 + 0.5 - mid) / zoom + mid;
        if show > 0.0 && sy >= 0.0 && (sy as usize) < self.hpx {
            under(sy as usize, &mut src);
            let mut big = spare(dst.len());
            clear(&mut big);
            stretch(&mut big, &src, zoom);
            blend(dst, &big, (show * 256.0) as u16);
        }

        let k = ((1.0 - (1.0 - p) * 2.0).clamp(0.0, 1.0) * 256.0) as u32;
        if k > 0 && self.side != 0.0 {
            // Para o lado, o bloqueio sai pela borda para onde o dedo vai
            top(y, &mut src);
            let by = (((1.0 - p) * self.w as f32) as usize).min(self.w) * 4;
            let n = dst.len() - by;
            let (to, from) = if self.side > 0.0 { (by, 0) } else { (0, by) };
            return blend(&mut dst[to..to + n], &src[from..from + n], k as u16);
        }
        let from = y + ((1.0 - p) * self.hpx as f32) as usize;
        if k > 0 {
            if from < self.hpx { top(from, &mut src) } else { clear(&mut src) }
            blend(dst, &src, k as u16);
        }
    }

    /// A saída própria de cada forma de desbloquear. `q` vai de 0, bloqueado, a 1.
    fn open_row(&self, y: usize, dst: &mut [u8], q: f32, top: &dyn Fn(usize, &mut [u8]), under: &dyn Fn(usize, &mut [u8])) {
        let (w, h) = (self.w as f32, self.hpx as f32);
        // Linhas todas tapadas ou todas abertas: basta pintar um dos lados
        let radial = matches!(self.prefs.gesture, HOLD | CIRCLE | CAT);
        if radial || matches!(self.prefs.gesture, RAYS | COLORS | MOON | WATER) {
            let far = self.eye.0.max(390.0 - self.eye.0).hypot(self.eye.1.max(self.h - self.eye.1));
            let (inner, outer) = if radial { (q * far - 2.0, q * far) } else { spark::edge(self.eye, q, 390.0, self.h) };
            let dy = (y as f32 + 0.5) / self.s - self.eye.1;
            if dy.abs() > outer + 1.0 {
                return top(y, dst);
            }
            if self.eye.0.max(390.0 - self.eye.0).hypot(dy) < inner - 1.0 {
                return under(y, dst);
            }
        }
        if self.prefs.gesture == AURORA {
            match aurora::Aurora::plain((y as f32 + 0.5) / self.s, self.eye.1, q, self.h) {
                Some(true) => return top(y, dst),
                Some(false) => return under(y, dst),
                None => {}
            }
            // Longe das bordas só há luz por cima de um dos dois ecrãs
            if let Some(shut) = aurora::Aurora::side((y as f32 + 0.5) / self.s, self.eye.1, q, self.h) {
                if shut { top(y, dst) } else { under(y, dst) }
                return self.aurora.glow_row(y, dst, self.eye.1, q, self.h, self.s);
            }
        }
        let mut lock = spare(dst.len());
        under(y, dst);
        match self.prefs.gesture {
            HOLD | CIRCLE | CAT => {
                // Raio até ao canto mais longe; a borda tem um fio de luz
                let (cx, cy) = (self.eye.0 * self.s, self.eye.1 * self.s);
                let far = cx.max(w - cx).hypot(cy.max(h - cy));
                let (r, dy) = (q * far, y as f32 + 0.5 - cy);
                let half = (r * r - dy * dy).max(0.0).sqrt();
                let (a, b) = ((cx - half).max(0.0) as usize * 4, ((cx + half).max(0.0) as usize).min(self.w) * 4);
                top(y, &mut lock);
                if a >= b {
                    return dst.copy_from_slice(&lock);
                }
                dst[..a].copy_from_slice(&lock[..a]);
                dst[b..].copy_from_slice(&lock[b..]);
                let thin = (r - 1.5 * self.s).max(0.0);
                let hole = (thin * thin - dy * dy).max(0.0).sqrt();
                let glow = ((1.0 - q) * 90.0) as u8;
                for x in (a / 4..b / 4).filter(|&x| (x as f32 + 0.5 - cx).abs() >= hole) {
                    dst[x * 4..x * 4 + 3].iter_mut().for_each(|c| *c = c.saturating_add(glow));
                }
            }
            NEARER => {
                let zoom = 1.0 + 0.5 * q;
                let sy = (y as f32 + 0.5 - h / 2.0) / zoom + h / 2.0;
                let k = (1.0 - q * 1.3).clamp(0.0, 1.0);
                if k > 0.0 {
                    let mut src = spare(dst.len());
                    top(sy as usize, &mut src);
                    stretch(&mut lock, &src, zoom);
                    blend(dst, &lock, (k * 256.0) as u16);
                }
            }
            ZIP => {
                top(y, &mut lock);
                // Posição do cursor do fecho; acima dele, o ecrã afasta-se
                let (py, at) = (y as f32 / self.s, q * (self.h + ZIP_MORE));
                let half = ((at - py).max(0.0) * 0.42).min(196.0);
                let (mid, by) = (self.w / 2, ((half * self.s) as usize).min(self.w / 2));
                dim(&mut dst[(mid - by) * 4..(mid + by) * 4], 0.55 + 0.45 * q.min(0.5) * 2.0);
                dst[..(mid - by) * 4].copy_from_slice(&lock[by * 4..mid * 4]);
                let n = self.w - mid - by;
                dst[(mid + by) * 4..].copy_from_slice(&lock[mid * 4..(mid + n) * 4]);
                // Dentes, desencontrados de um lado e do outro
                let show = (q * 25.0).min(1.0);
                let metal = |k: f32| {
                    let v = (150.0 + 80.0 * k) * show;
                    [v * 0.94, v * 0.98, v]
                };
                let mut bar = |a: f32, b: f32, k: f32| {
                    let px = |x: f32| ((x * self.s).max(0.0) as usize).min(self.w);
                    for p in dst[px(a) * 4..px(b).max(px(a)) * 4].chunks_exact_mut(4) {
                        for (d, m) in p.iter_mut().zip(metal(k)) {
                            *d = (*d as f32 * (1.0 - show) + m) as u8;
                        }
                    }
                };
                if half < 195.0 {
                    let step = (py / 5.0) as i32 % 2 == 0 && py % 5.0 < 4.0;
                    let other = (py / 5.0) as i32 % 2 != 0 && py % 5.0 < 4.0;
                    bar(195.0 - half - 3.0, 195.0 - half + if step { 5.0 } else { -1.0 }, 0.35);
                    bar(195.0 + half - if other { 5.0 } else { -1.0 }, 195.0 + half + 3.0, 0.35);
                }
                // O cursor e a pega
                let d = py - at;
                if (-6.0..16.0).contains(&d) {
                    let w = 11.0 - 0.25 * d.max(0.0);
                    bar(195.0 - w, 195.0 + w, 0.9);
                } else if (16.0..46.0).contains(&d) {
                    bar(190.0, 200.0, if (22.0..40.0).contains(&d) { 0.2 } else { 0.75 });
                }
            }
            AURORA => {
                top(y, &mut lock);
                self.aurora.open_row(y, dst, &lock, self.eye.1, q, self.h, self.s);
            }
            g @ (RAYS | COLORS | MOON | WATER) => {
                top(y, &mut lock);
                let kind = match g {
                    COLORS => spark::Kind::Colors,
                    WATER => spark::Kind::Water,
                    _ => spark::Kind::Rays,
                };
                spark::open_row(kind, y, dst, &lock, self.eye, q, self.h, self.s);
            }
            _ => {
                top(y, &mut lock);
                blend(dst, &lock, ((1.0 - q) * 256.0) as u16);
            }
        }
    }

    /// Só lê a camada que está à vista.
    fn paint_panels(&self, y: usize, dst: &mut [u8]) {
        let row = self.w * 4;
        fn at(l: &Option<Pixmap>, r: usize, row: usize) -> &[u8] {
            &l.as_ref().expect("camada por preparar").data()[r * row..(r + 1) * row]
        }
        // Bloqueio inteiro: nem é preciso ler o que está por baixo
        if self.lock.pos >= 1.0 {
            self.lock_row(y, dst);
            return self.pill_row(y, dst);
        }
        let under = |y: usize, dst: &mut [u8]| {
            if self.win.covers() {
                if let (Some(t), Some(l)) = (&self.turn, &self.win_l) {
                    return t.row(y, dst, l);
                }
                // As fotografias a passar vão por cima da página
                if self.app == GALLERY && self.gallery.row(y, dst) {
                    return;
                }
                return dst.copy_from_slice(at(&self.win_l, y, row));
            }
            if self.rec.pos >= 1.0 {
                dst.copy_from_slice(at(&self.rec_l, y, row));
                self.recents.paint(y, dst, self.s);
                return self.paint_win(y, dst);
            }
            if self.drawer_cover() < 1.0 {
                self.home_row(y, dst);
            }
            if self.drawer.pos > 0.0 {
                self.drawer_row(y, dst);
            }
            if self.rec.pos > 0.0 {
                let mut cards = spare(row);
                cards.copy_from_slice(at(&self.rec_l, y, row));
                self.recents.paint(y, &mut cards, self.s);
                blend(dst, &cards, (self.rec.pos * 256.0) as u16);
            }
            self.paint_win(y, dst);
        };
        if self.lock.pos > 0.0 {
            self.unlock_row(y, dst, under);
            return self.pill_row(y, dst);
        }
        if self.qs.pos <= 0.0 {
            under(y, dst);
            return self.pill_row(y, dst);
        }
        let qh = self.sheet_qs.as_ref().expect("camada por preparar").layer.height() as usize;
        let qs_at = |r: usize| &self.sheet_qs.as_ref().expect("camada por preparar").layer.data()[r * row..(r + 1) * row];
        let shown = ((self.qs.pos * qh as f32) as usize).min(qh);
        let radius = (32.0 * self.s).ceil() as usize;
        if y + radius < shown {
            return dst.copy_from_slice(qs_at(y + qh - shown));
        }
        // Escurece o que o painel não cobre
        let keep = 256 - (self.qs.pos * 0.6 * 256.0) as u16;
        under(y, dst);
        self.pill_row(y, dst);
        for d in dst.iter_mut() {
            *d = ((*d as u16 * keep) >> 8) as u8;
        }
        if y < shown {
            let src = qs_at(y + qh - shown);
            over(dst, src, 256);
        }
    }

    // --- Toque ----------------------------------------------------------

    fn hit(&self, p: (f32, f32)) -> Hit {
        let grid = |n: usize, h: f32, f: &dyn Fn(usize) -> (f32, f32, f32)| {
            (0..n).find(|&i| {
                let (x, y, w) = f(i);
                inside(p, x, y, w, h)
            })
        };
        if self.menu.open {
            let hit = (0..EXITS.len()).find(|&i| {
                let (x, y, w, h) = self.menu_tile(i);
                inside(p, x, y, w, h)
            });
            return hit.map_or(Hit::MenuScrim, Hit::Exit);
        }
        let zone = |z: &apps::Zones| z.iter().rev().find(|(r, _)| inside(p, r[0], r[1], r[2], r[3])).map(|z| z.1);
        if self.lock.open {
            return match zone(&self.pad_zones) {
                Some(Act::Digit(d)) if self.pad.open => Hit::Pad(d),
                Some(Act::Trace) if self.pad.open => Hit::Trace,
                _ => Hit::Lock,
            };
        }
        if self.qs.open {
            let high = panel::height(&self.prefs);
            if let Some((i, _)) = panel::sliders(&self.prefs).into_iter().find(|s| inside(p, 0.0, s.1 - 5.0, 390.0, SLIDER_H + 10.0)) {
                return Hit::Slider(i);
            }
            let places = panel::places(&self.prefs.panel, panel::tiles_top(&self.prefs));
            return match p.1 {
                y if y >= high => Hit::Scrim,
                y if y >= high - 40.0 => Hit::QsBar,
                _ if inside(p, EDIT_AT.0 - 4.0, EDIT_AT.1 - 4.0, 50.0, 50.0) => Hit::EditQs,
                _ if inside(p, GEAR_AT.0 - 4.0, GEAR_AT.1 - 4.0, 50.0, 50.0) => Hit::Gear,
                _ if inside(p, POWER_AT.0 - 4.0, POWER_AT.1 - 4.0, 54.0, 50.0) => Hit::Power,
                _ => grid(places.len(), panel::TILE, &|i| places[i]).map_or(Hit::Nothing, |i| Hit::Toggle(self.prefs.panel[i].0 as usize)),
            };
        }
        if self.preparing() && (p.1 < 44.0 || p.1 >= self.h - 40.0) {
            return Hit::Nothing;
        }
        if p.1 < 44.0 {
            return Hit::StatusBar;
        }
        if p.1 >= self.h - 40.0 {
            return Hit::Pill;
        }
        if self.win.open && self.app == TERMINAL {
            return self.term.hit(p).map_or(Hit::Nothing, Hit::Term);
        }
        if self.win.open && self.app != WIFI {
            return match zone(&self.zones) {
                Some(Act::Trace) => Hit::Trace,
                z => z.map_or(Hit::Nothing, Hit::App),
            };
        }
        if self.win.open {
            let key = (self.app == WIFI).then(|| self.wifi.hit(p, self.h)).flatten();
            return key.map_or(Hit::Nothing, Hit::Wifi);
        }
        if self.rec.open {
            return Hit::Recent(self.recents.hit(p, self.h));
        }
        if self.drawer.open {
            if p.0 > 322.0 && (50.0..110.0).contains(&p.1) {
                return Hit::Find;
            }
            if p.1 < 117.0 {
                return Hit::DrawerBar;
            }
            if let Some(k) = self.home.board.as_ref().and_then(|b| b.hit(p, self.h)) {
                return Hit::FindKey(k);
            }
            return grid(self.listed().len(), 96.0, &Self::drawer_app).map_or(Hit::Nothing, Hit::DrawerApp);
        }
        self.home_hit(p)
    }

    /// Hora ou estado da barra mudou: refaz só as camadas que os mostram.
    fn forget_layers(&mut self) {
        self.forget_home();
        (self.lock_l, self.bars) = (None, None);
    }

    /// Mudou o aspecto: refaz tudo.
    fn forget_all(&mut self) {
        wall::warm([self.prefs.wall_lock, self.prefs.wall_home], self.w, self.hpx, self.prefs.light);
        self.forget_layers();
        (self.sheet_l, self.haze_l) = (None, None);
        self.sheet_qs = None;
        (self.drawer_l, self.win_l, self.qs_l, self.menu_l, self.pad_l, self.rec_l) = (None, None, None, None, None, None);
        self.recents.forget_shots();
    }

    /// Lê o que está guardado, assim que a partição de dados abre.
    fn load(&mut self) {
        self.loaded = true;
        println!("[ui] dados lidos");
        // Se a interface recomeçou, começa bloqueada
        let _ = std::fs::remove_file("/run/aberto");
        self.prefs = settings::Settings::load();
        self.prefs.apply();
        self.on[PLANE] = self.prefs.plane != 0;
        self.plane_due = self.on[PLANE];
        self.bright = self.prefs.bright;
        self.volume = self.prefs.volume as i32;
        if !self.off {
            self.light.set(Some(self.bright));
        }
        self.clock = clock();
        if let Some(sp) = self.splash.as_mut().filter(|sp| sp.style == boot::BLANK) {
            // A preparação continua a partir da lua
            sp.style = if self.prefs.done { self.prefs.boot } else { 0 };
        }
        self.calendar.load();
        self.notes.load();
        wall::forget_photos();
        self.forget_all();
        // "lunar.setup=sim" mostra a preparação no QEMU; com "nao" nunca aparece
        let line = std::fs::read_to_string("/proc/cmdline").unwrap_or_default();
        let asked = |t: &str| line.split_whitespace().any(|w| w.strip_prefix("lunar.setup=") == Some(t));
        if asked("sim") || settings::storage() && !self.prefs.done && !asked("nao") {
            self.prefs.done = false;
            self.lock = Panel { up: true, ..Panel::default() };
            self.launch(SETTINGS, [0.0, 0.0, 390.0, self.h, 0.0]);
            self.win.show();
            self.prefs_app.welcome();
        }
    }

    /// Está na preparação da primeira vez, de onde ainda não se sai.
    fn preparing(&self) -> bool {
        self.win.open && self.app == SETTINGS && self.prefs_app.party() || self.prefs_app.guiding() && !self.prefs.done && self.win.open
    }

    /// Fim da festa: vai para o início e, se puxaram a barra, abre o menu.
    fn end_party(&mut self, menu: bool) {
        self.prefs_app.open();
        self.win_l = None;
        self.win.close(self.home_rect());
        self.recents.remove(SETTINGS);
        self.menu_due = menu.then(|| Instant::now() + Duration::from_millis(380));
    }

    /// Toque dentro de uma app.
    /// Se a página mudou, a antiga `was` fica para sair do ecrã.
    fn turn_page(&mut self, was: Option<Pixmap>, place: (u8, u8, bool)) {
        let now = self.prefs_app.place();
        let Some(old) = was.filter(|_| now != place && self.win.covers() && !self.off) else { return };
        let way = match () {
            _ if now.2 || place.2 => Way::Fade,
            _ if now > place => Way::Ahead,
            _ => Way::Back,
        };
        let depth = if self.prefs_app.guiding() { 1.0 } else { 0.3 };
        self.turn = Some(Turn::new(old, way, depth, self.app));
    }

    /// Passa das definições para o Wi-Fi ou o Bluetooth, ou de volta, como se
    /// fossem mais uma página.
    fn hop(&mut self, app: usize, was: Option<Pixmap>) {
        self.page_from = app != SETTINGS;
        (self.app, self.win_l) = (app, None);
        self.touched = Instant::now();
        if let Some(old) = was.filter(|_| self.win.covers() && !self.off) {
            let way = if self.page_from { Way::Ahead } else { Way::Back };
            self.turn = Some(Turn::new(old, way, 0.3, app));
        }
    }

    /// Quantas páginas para dentro da app está; 0 é a primeira.
    fn depth(&self) -> u8 {
        match self.app {
            WIFI => self.wifi.depth(),
            FILES => self.files.depth(),
            GALLERY => self.gallery.depth(),
            _ => self.zones.iter().any(|z| z.1 == Act::Back) as u8,
        }
    }

    /// O dedo entrou pelo lado: a página de trás aparece já, e segue-o. Sem
    /// página de trás é a janela que se encolhe. Largado a meio, desfaz-se.
    fn peek(&mut self) {
        if !self.win.open || !self.win.covers() || self.turn.is_some() || self.preparing() || self.prefs_app.changing() {
            return;
        }
        let undo = match self.app {
            SETTINGS => match self.prefs_app.peek() {
                Some(step) => {
                    let (was, place) = (self.win_l.take(), self.prefs_app.place());
                    self.prefs_app.act(Act::Back, &mut self.prefs);
                    self.turn_page(was, place);
                    Undo::Step(step)
                }
                None if self.depth() > 0 => return,
                None => return self.lean(),
            },
            WIFI | BT if self.page_from && (self.app == BT || self.wifi.top()) => {
                let (app, was) = (self.app, self.win_l.take());
                self.hop(SETTINGS, was);
                Undo::Hop(app)
            }
            WIFI if self.wifi.depth() > 0 => {
                let (was, place) = (self.win_l.take(), self.wifi.place());
                self.wifi.act(wifi::Key::Back, Duration::ZERO);
                self.turn = was.map(|old| Turn::new(old, Way::Back, 0.3, WIFI));
                Undo::Wifi(place)
            }
            FILES if self.files.choosing() => return,
            FILES if self.files.depth() > 0 => {
                let was = self.win_l.take();
                let Some(page) = self.files.peek() else { return };
                self.turn = was.map(|old| Turn::new(old, Way::Back, 0.3, FILES));
                Undo::Files(page)
            }
            _ if self.depth() > 0 => return,
            _ => return self.lean(),
        };
        match &mut self.turn {
            Some(t) => {
                (t.held, t.undo) = (true, Some(undo));
                t.flow.set(0.0);
            }
            None => self.restore(undo),
        }
    }

    fn lean(&mut self) {
        self.shoot();
        // Por trás só deve estar o início
        self.drawer.go(false);
        self.drawer.drag(0.0);
        self.leaning = true;
    }

    fn restore(&mut self, undo: Undo) {
        match undo {
            Undo::Step(s) => self.prefs_app.restore(s),
            Undo::Hop(app) => (self.app, self.page_from) = (app, true),
            Undo::Wifi(p) => self.wifi.restore(p),
            Undo::Files(p) => self.files.restore(p),
        }
        self.win_l = None;
    }

    /// O dedo largou a página ou a janela que espreitava. Devolve se havia
    /// alguma e já ficou tratada.
    fn unpeek(&mut self, back: bool) -> bool {
        if std::mem::take(&mut self.leaning) {
            if !back && self.win.open {
                self.win.open(self.home_rect());
            }
            return !back;
        }
        let Some(t) = self.turn.as_mut().filter(|t| t.held) else { return false };
        t.held = false;
        // Um puxão de volta também desiste
        let back = back && t.flow.speed() > -0.8;
        if back {
            t.undo = None;
        }
        t.flow.go(back as u8 as f32);
        true
    }

    /// Devolve se há uma troca de página a decorrer.
    fn tick_turn(&mut self) -> bool {
        // O toque pode perder-se, por exemplo ao apagar o ecrã
        if self.press.is_none() {
            self.unpeek(false);
        }
        let Some(t) = &mut self.turn else { return false };
        let moved = t.flow.tick(spring::dt());
        if !t.held && !t.flow.moving || self.app != t.app || !self.win.covers() || self.off {
            self.end_turn();
            return true;
        }
        moved
    }

    /// Acaba já a troca de página; se era só espreitar, volta atrás.
    fn end_turn(&mut self) {
        let Some(t) = self.turn.take() else { return };
        self.spare = Some(t.old);
        if let Some(u) = t.undo {
            self.restore(u);
        }
    }

    fn app_act(&mut self, a: Act, time: Duration, at: (f32, f32)) {
        let mut was = self.win_l.take();
        let had = self.depth();
        match self.app {
            CLOCK => self.clock_app.act(a),
            CALC => self.calc.act(a),
            FILES if a == Act::File(files::Do::Look) => {
                if let Some(p) = self.files.picture() {
                    self.win_l = was.take();
                    self.launch(GALLERY, [39.0, self.h * 0.1, 312.0, self.h * 0.8, 0.0]);
                    self.gallery.show(&p);
                    self.win_l = None;
                    return;
                }
            }
            FILES => self.files.act(a, time),
            GALLERY => self.gallery.act(a, time),
            SETTINGS if a == Act::Photos => {
                self.win_l = was.take();
                return self.launch(GALLERY, [39.0, self.h * 0.1, 312.0, self.h * 0.8, 0.0]);
            }
            NOTES => {
                let fonts = &self.fonts;
                self.notes.act(a, time, at, |c| fonts.width(c, 17.0));
            }
            CALENDAR => {
                self.calendar.act(a, time);
                self.forget_home();
            }
            SETTINGS if a == Act::Wifi => {
                self.wifi.open();
                self.hop(WIFI, was.take());
            }
            SETTINGS if a == Act::Bluetooth => {
                self.bt.open();
                self.hop(BT, was.take());
            }
            // Na preparação as redes estão na página; só a palavra-passe e as
            // informações é que precisam do ecrã todo
            SETTINGS if matches!(a, Act::Net(_) | Act::WifiOn) => {
                self.wifi.act(if let Act::Net(i) = a { wifi::Key::Net(i as usize) } else { wifi::Key::Switch }, time);
                (self.qs_l, self.bars) = (None, None);
                if !self.wifi.top() {
                    self.hop(WIFI, was.take());
                }
            }
            BT => match a {
                Act::Back => {
                    self.win_l = was.take();
                    self.leave_page();
                }
                Act::BtDevice(i) => self.bt.tap(i as usize),
                Act::Layout(k) => {
                    self.prefs.keys = k;
                    self.prefs.save();
                }
                Act::BtForget(i) => self.bt.forget(i as usize),
                _ => self.toggle_bt(),
            },
            SETTINGS => {
                let place = self.prefs_app.place();
                if let Act::Try(t) = a {
                    match t {
                        hardware::NET => self.restart_net(),
                        hardware::SPEAKER => self.play("ligar-cabo"),
                        hardware::BUZZ => self.buzz.play(250),
                        _ => {
                            self.on[TORCH] = !self.on[TORCH];
                            self.on[TORCH] &= hw::torch(self.on[TORCH]);
                            (self.qs_l, self.bars) = (None, None);
                        }
                    }
                }
                self.prefs_app.lamp = self.on[TORCH];
                // Ao escolher, ouve-se logo como fica
                match a {
                    Act::Gesture(i) => self.chime(0, &format!("abrir:{i}")),
                    Act::Mode(1) if self.prefs.mode != 1 => self.buzz.play(60),
                    _ => {}
                }
                // Só mudar de página não obriga a refazer tudo o resto
                let same = self.prefs.text();
                if self.prefs_app.act(a, &mut self.prefs) && self.prefs.text() != same {
                    self.prefs.save();
                    self.prefs.apply();
                    if matches!(a, Act::Lang(_) | Act::Zone(_)) {
                        self.clock = clock();
                    }
                    self.forget_all();
                }
                if std::mem::take(&mut self.prefs_app.wipe) {
                    // Quem apaga é o arranque seguinte, antes de abrir seja o que for
                    match std::fs::write("/data/.repor", unsafe { libc::time(std::ptr::null_mut()) }.to_string()) {
                        Ok(()) => self.leave(Exit::Restart),
                        Err(e) => eprintln!("[ui] repor: {e}"),
                    }
                }
                if a == Act::Next && self.prefs_app.party() {
                    self.chime(3, "ronrom");
                }
                self.turn_page(was.take(), place);
                if self.prefs_app.choosing_net() && place != self.prefs_app.place() {
                    self.wifi.open();
                }
            }
            _ => {}
        }
        if let Some(old) = was.filter(|_| self.app < WIFI && self.app != SETTINGS && self.before.is_none()) {
            self.before = Some((old, had));
        }
    }

    /// Tecla do PIN no bloqueio.
    fn unlock_key(&mut self, d: char) {
        self.pad_l = None;
        if let pin::Entry::Done(code) = self.pin.press(d) {
            self.try_code(&code);
        }
    }

    fn try_code(&mut self, code: &str) {
        let Some(h) = self.prefs.pin.clone() else { return };
        // O primeiro desbloqueio abre o cofre: demora, e noutro fio
        if h == pin::VAULT && lunar_vault::quick(code).is_none() {
            let code = code.to_string();
            (self.pin.busy, self.pin.message) = (true, "A abrir…".into());
            self.opening = Some(pin::job(move || lunar_vault::unlock(&code)));
            return;
        }
        let good = pin::right(&h, code);
        if good && h != pin::VAULT && lunar_vault::works() {
            // Código de antes de haver cofre: passa a fechá-lo, e o resumo sai
            // das definições
            let (code, pad) = (code.to_string(), (self.prefs.code, code.len() as u8));
            self.sealing = Some(pin::job(move || lunar_vault::set_code("", Some(&code), pad).map(|_| true)));
        }
        self.tried(good);
    }

    /// Há trabalho do cofre a decorrer?
    fn vault_busy(&self) -> bool {
        self.opening.is_some() || self.sealing.is_some() || self.prefs_app.changing()
    }

    /// Vê se o cofre já respondeu; devolve se há algo novo para mostrar.
    fn check_vault(&mut self) -> bool {
        let mut new = false;
        if let Some(r) = self.opening.as_ref().and_then(|j| j.poll()) {
            self.opening = None;
            self.pin.busy = false;
            self.pin.message.clear();
            self.pad_l = None;
            match r {
                Ok(good) => {
                    if good {
                        // O que é do utilizador só agora se consegue ler
                        self.calendar.load();
        self.notes.load();
        wall::forget_photos();
                        self.forget_all();
                    }
                    self.tried(good);
                }
                r => {
                    eprintln!("[ui] cofre: {r:?}");
                    self.pin.message = "Não consegui abrir os teus dados".into();
                }
            }
            new = true;
        }
        if let Some(r) = self.sealing.as_ref().and_then(|j| j.poll()) {
            self.sealing = None;
            match r {
                Ok(_) => {
                    self.prefs.pin = Some(pin::VAULT.into());
                    self.prefs.save();
                }
                r => eprintln!("[ui] fechar o cofre: {r:?}"),
            }
        }
        let (was, place) = (self.prefs_app.changing(), self.prefs_app.place());
        if let Some(saved) = self.prefs_app.changed(&mut self.prefs).filter(|_| was) {
            let old = self.win_l.take();
            if saved {
                self.prefs.save();
                self.forget_all();
            }
            self.turn_page(old, place);
            new = true;
        }
        new
    }

    /// O código foi confirmado, ou não.
    fn tried(&mut self, good: bool) {
        if self.pin.verdict(good) {
            self.pin.clear();
            if let Some(exit) = self.leaving.take() {
                return self.leave(exit);
            }
            // A abertura nasce onde o dedo acabou de escrever
            if let Some(p) = &self.press {
                self.eye = p.at;
            }
            self.lock.go(false);
            self.chime(0, &format!("abrir:{}", self.prefs.gesture));
        } else {
            self.vibrate(60);
        }
    }

    /// Dedo no quadro do desenho; `None` é o dedo a levantar.
    fn trace(&mut self, p: Option<(f32, f32)>) {
        if self.lock.open {
            self.pad_l = None;
            match p {
                Some(p) => self.pin.trace(p, self.h / 2.0 - 170.0),
                None => {
                    if let pin::Entry::Done(code) = self.pin.lift() {
                        self.try_code(&code);
                    }
                }
            }
            return;
        }
        self.win_l = None;
        if self.prefs_app.trace(p, self.h, &mut self.prefs) {
            self.prefs.save();
            self.forget_all();
        }
    }

    /// Prepara o teclado do código, já com a ordem em que vai aparecer.
    fn ready_pad(&mut self) {
        (self.pin.kind, self.pin.taps) = (self.prefs.code, self.prefs.taps);
        (self.pin.shuffle, self.pin.hide) = (self.prefs.shuffle, self.prefs.hide);
        self.pin.clear();
        self.pad_l = None;
    }

    /// O gesto do bloqueio está feito: pede o código ou abre.
    fn unlock(&mut self) {
        self.ring = None;
        self.spark.leave();
        self.aurora.leave();
        if let Some(p) = self.press.as_ref().filter(|_| !matches!(self.prefs.gesture, CIRCLE | MOON | CAT)) {
            self.eye = p.at;
        }
        if self.prefs.pin.is_some() {
            self.pad.go(true);
        } else {
            self.lock.go(false);
            self.chime(0, &format!("abrir:{}", self.prefs.gesture));
        }
    }

    /// Dedo parado no bloqueio, a encher o círculo?
    fn holding(&self) -> bool {
        self.prefs.gesture == HOLD && self.lock.open && !self.pad.open && self.loaded
            && self.press.as_ref().is_some_and(|p| p.hit == Hit::Lock)
    }

    /// Meio da lua ou do gatinho.
    fn charm_at(&self) -> (f32, f32) {
        charm::Charm::center(self.h, self.prefs.place == 2)
    }

    /// Lua cheia ou gatinho contente: abre sem esperar que o dedo levante.
    fn check_charm(&mut self) {
        if self.charm.k >= 1.0 && self.lock.open && !self.pad.open {
            self.press = None;
            self.eye = self.charm_at();
            self.charm.leave();
            self.vibrate(25);
            self.unlock();
        }
    }

    /// Nota leve por cada bocado que o dedo anda no bloqueio.
    fn rub(&mut self, p: (f32, f32)) {
        let ((x, y), at) = self.rubbed;
        if matches!(self.prefs.gesture, RAYS | COLORS | WATER) && (p.0 - x).hypot(p.1 - y) > 36.0 && at.elapsed() > Duration::from_millis(100) {
            self.rubbed = (p, Instant::now());
            self.chime(4, &format!("mexer:{}:{}", self.prefs.gesture, (p.0 / 78.0).clamp(0.0, 4.0) as u8));
        }
    }

    /// Nas formas com luz, acende-a debaixo do dedo.
    fn shine(&mut self, p: (f32, f32)) {
        match self.prefs.gesture {
            RAYS => self.spark.touch(spark::Kind::Rays, p),
            COLORS => self.spark.touch(spark::Kind::Colors, p),
            WATER => self.spark.touch(spark::Kind::Water, p),
            AURORA => self.aurora.touch(p),
            _ => {}
        }
    }

    /// Dedo a arrastar no bloqueio.
    fn drag_lock(&mut self, start: (f32, f32), dx: f32, dy: f32) {
        let far = dx.hypot(dy);
        self.eye = if self.prefs.gesture == CIRCLE { start } else { (start.0 + dx, start.1 + dy) };
        self.shine(self.eye);
        self.rub((start.0 + dx, start.1 + dy));
        let done = match self.prefs.gesture {
            0 => {
                self.side = 0.0;
                -dy / self.h
            }
            SIDE => {
                self.side = dx.signum();
                dx.abs() / 390.0
            }
            CIRCLE => {
                // O buraco tem o tamanho do arrasto
                far / start.0.max(390.0 - start.0).hypot(start.1.max(self.h - start.1))
            }
            NEARER => far / 420.0,
            ZIP => dy.max(0.0) / (self.h + ZIP_MORE),
            MOON | CAT => {
                let mid = self.charm_at();
                if self.charm.stroke(start, (start.0 + dx, start.1 + dy), mid) {
                    self.vibrate(12);
                    self.chime(3, "ronrom");
                }
                return;
            }
            _ => return,
        };
        if self.prefs.pin.is_some() {
            // Com código, por trás do bloqueio está o teclado. Ao subir não se
            // destapa nada: basta um arrasto curto
            let more = if self.prefs.gesture == 0 { self.h / 300.0 } else { 1.0 };
            self.pad.drag(done * more);
        } else {
            self.lock.drag(1.0 - done);
        }
    }

    /// Dedo levantado no bloqueio.
    fn drop_lock(&mut self, p: &Press, dx: f32, dy: f32, tap: bool) {
        if self.pad.open {
            return self.pad.go(dy < 60.0);
        }
        self.ring = None;
        self.spark.leave();
        self.aurora.leave();
        self.charm.leave();
        let done = match self.prefs.gesture {
            0 => dy < -60.0,
            SIDE => dx.abs() > 70.0,
            ZIP => dy > 140.0,
            CIRCLE | NEARER | RAYS | COLORS | WATER | AURORA => dx.hypot(dy) > 90.0,
            TWICE => {
                let near = |t: &(Instant, (f32, f32))| t.0.elapsed() < Duration::from_millis(450) && (t.1.0 - p.at.0).hypot(t.1.1 - p.at.1) < 70.0;
                let twice = tap && self.last_tap.as_ref().is_some_and(near);
                self.last_tap = (tap && !twice).then(|| (Instant::now(), p.at));
                twice
            }
            _ => false,
        };
        if done {
            self.unlock();
        } else if self.prefs.pin.is_some() {
            self.pad.go(false);
        } else if self.lock.pos < 1.0 {
            self.lock.go(true);
        }
    }

    /// Avança o círculo de pressionar; cheio, desbloqueia.
    fn check_hold(&mut self) -> bool {
        if !self.holding() {
            return false;
        }
        let p = self.press.as_ref().expect("holding");
        let (x, y) = p.start;
        if (p.at.0 - x).hypot(p.at.1 - y) > 40.0 {
            self.ring = None;
            return true;
        }
        let k = p.since.elapsed().as_secs_f32() / HOLD_TIME;
        self.ring = Some((x, y, 34.0 + 90.0 * k.min(1.0).powi(2), (k * 4.0).min(1.0)));
        if k >= 1.0 {
            self.press = None;
            self.vibrate(25);
            self.unlock();
        }
        true
    }

    fn ring_row(&self, y: usize, dst: &mut [u8]) {
        let Some((cx, cy, r, alpha)) = self.ring else { return };
        let (cx, cy, r) = (cx * self.s, cy * self.s, r * self.s);
        let dy = y as f32 + 0.5 - cy;
        if dy.abs() > r + 3.0 * self.s {
            return;
        }
        let ink = theme::map(FG).to_le_bytes();
        let half = (r + 3.0 * self.s).max(0.0);
        let (a, b) = ((cx - half).max(0.0) as usize, ((cx + half).max(0.0) as usize).min(self.w));
        for x in a..b {
            let d = (x as f32 + 0.5 - cx).hypot(dy);
            let line = (1.5 * self.s + 0.5 - (d - r).abs()).clamp(0.0, 1.0);
            let k = ((if d < r { line.max(0.13) } else { line }) * alpha * 256.0) as u32;
            for c in 0..3 {
                let o = x * 4 + c;
                dst[o] = ((ink[c] as u32 * k + dst[o] as u32 * (256 - k)) >> 8) as u8;
            }
        }
    }

    /// Desenha a app logo ao pousar o dedo, antes de a animação começar.
    fn preload(&mut self, app: usize) {
        if self.win.pos <= 0.0 && (self.app != app || self.win_l.is_none()) {
            self.app = app;
            self.win_l = Some(self.draw_win());
        }
    }

    /// Guarda a imagem da app aberta, para o cartão da multitarefa.
    fn shoot(&mut self) {
        if let Some(l) = self.win_l.as_ref().filter(|_| self.win.open && self.app < WIFI) {
            self.recents.front(self.app);
            self.recents.shoot(self.app, l, self.s);
        }
    }

    fn open_recents(&mut self) {
        self.press = None;
        self.recents.open();
        self.rec.go(true);
        if self.win.pos > 0.0 {
            // A janela em que se estava encolhe até ser o cartão
            let to = if self.app >= WIFI { self.home_rect() } else { self.recents.rect(self.app, self.h) };
            self.recents.set_ghost(Some(self.app));
            self.win.close(to);
        }
        self.drawer.go(false);
        self.set_edit(false);
    }

    /// Janela do tamanho de um ícone, ainda invisível.
    fn tile_rect((x, y, w): (f32, f32, f32)) -> window::Rect {
        [x, y, w, 96.0, 0.0]
    }

    /// A app volta ao princípio na próxima vez que abrir.
    fn reset_app(&mut self, app: usize) {
        match app {
            TERMINAL => self.term.close(),
            NOTES => {
                self.notes.save();
                self.notes = apps::Notes::default();
            }
            CALC => self.calc = apps::Calc::default(),
            FILES => self.files.reset(),
            GALLERY => self.gallery.reset(),
            // O relógio não: fechar a app não pára um temporizador
            _ => {}
        }
        if self.app == app {
            self.win_l = None;
        }
    }

    /// Fecha a app de vez.
    fn close_app(&mut self, app: usize) {
        self.reset_app(app);
        self.recents.remove(app);
        if self.recents.is_empty() {
            self.rec.go(false);
        }
    }

    /// Dedo parado a meio do gesto de início: quanto falta para a multitarefa.
    fn rest_left(&self) -> Option<Duration> {
        let p = self.press.as_ref()?;
        let up = p.start.1 - p.at.1;
        let room = if self.win.open { up > 60.0 } else { !self.drawer.open && (35.0..PULL).contains(&up) };
        let pulled = p.hit == Hit::Pill && room && !self.rec.open;
        pulled.then(|| REST.saturating_sub(p.rest.1.elapsed()))
    }

    fn speaker(&self) -> &'static str {
        match self.volume {
            0 => "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5z",
            v if v * 2 <= VOLUME_STEPS => "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.5 4.5 0 0 1 0 6",
            _ => "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11",
        }
    }

    fn change_volume(&mut self, up: bool) {
        self.volume = (self.volume + if up { 1 } else { -1 }).clamp(0, VOLUME_STEPS);
        self.tick_volume();
        if self.qs.open {
            // A barra já está à vista: a ilha só repetia
            self.qs_l = None;
            return;
        }
        let level = self.volume as f32 / VOLUME_STEPS as f32;
        self.island.show(island::Notice { icon: self.speaker(), name: "Volume".into(), kind: Kind::Level(level) });
    }

    /// Um toque curto para se ouvir o nível.
    fn tick_volume(&self) {
        self.play("volume");
    }

    /// Pede um som ao serviço; o silêncio e o volume a zero calam tudo.
    fn play(&self, name: &str) {
        if self.prefs.mode != 0 || self.volume == 0 {
            return;
        }
        *self.sounded.lock().unwrap() = Instant::now();
        let msg = format!("{} {name}", self.volume);
        let _ = std::os::unix::net::UnixDatagram::unbound().and_then(|s| {
            s.set_nonblocking(true)?;
            s.send_to(msg.as_bytes(), "/run/som.sock")
        });
    }

    /// Som do sistema, se o grupo dele (em settings::SOUNDS) estiver ligado.
    fn chime(&self, group: u8, name: &str) {
        if self.prefs.sounds >> group & 1 == 1 {
            self.play(name);
        }
    }

    fn save_volume(&mut self) {
        if self.prefs.volume as i32 != self.volume {
            self.prefs.volume = self.volume as u8;
            self.prefs.save();
        }
    }

    fn announce(&mut self, icon: &'static str, name: &str, kind: Kind) {
        self.island.show(island::Notice { icon, name: short(name, 18), kind });
    }

    fn set_battery(&mut self, b: Option<(u8, bool)>) {
        if let (Some((_, was)), Some((level, is))) = (self.battery, b) {
            if was != is {
                self.chime(1, if is { "ligar-cabo" } else { "tirar-cabo" });
                if self.prefs.mode == panel::VIBRATE {
                    self.vibrate(60);
                }
            }
            if was != is && self.prefs.mode != panel::MUTE {
                let icon = "M13 3L5 13.5h6L10 21l8-10.5h-6z";
                self.announce(icon, "Carregador", Kind::Short(format!("{level}%"), is));
            }
        }
        if let (Some((was, _)), Some((level, false))) = (self.battery, b) {
            if [15, 5].iter().any(|&n| was > n && level <= n) {
                self.announce("M7 6h10v15H7zM10 3h4v3h-4zM12 10v4M12 17v.1", "Bateria fraca", Kind::Text(format!("{level}%")));
                self.vibrate(120);
            }
            // Desligar em ordem antes que a energia falte a meio de uma escrita
            if level <= 2 && hw::empty() && self.splash.is_none() {
                self.leave(Exit::Off);
            }
        }
        self.battery = b;
        self.forget_layers();
    }

    /// Abre uma app; a janela cresce a partir de `from`.
    fn launch(&mut self, app: usize, from: window::Rect) {
        self.page_from = app >= WIFI && self.win.open && self.app == SETTINGS;
        if app != self.app {
            self.shoot();
            self.app = app;
            self.win_l = None;
        }
        let fresh = !self.recents.has(app);
        match app {
            TERMINAL => self.term.open(),
            NOTES => self.notes.load(),
            FILES => self.files.open(),
            GALLERY => self.gallery.open(),
            CALENDAR if fresh => self.calendar.open(),
            // A preparação foi só escolher a rede: continua onde estava
            SETTINGS if fresh && !self.prefs_app.guiding() => self.prefs_app.open(),
            _ => {}
        }
        if app != TERMINAL {
            self.win_l = None;
        }
        self.win.open(from);
        // À vista ao abrir, para se saber que lá está
        self.touched = Instant::now();
    }

    /// Teclas agem ao pousar o dedo, para se escrever depressa. Devolve se
    /// `hit` era uma.
    fn type_key(&mut self, hit: Hit, time: Duration) -> bool {
        let key = match hit {
            Hit::Wifi(w) if w.instant() => {
                self.wifi_key(w, time);
                let wifi::Key::Board(k) = w else { return true };
                k
            }
            Hit::Term(terminal::Zone::Key(k)) => {
                self.term.key(k, time);
                k
            }
            Hit::App(a @ Act::Key(k)) => {
                self.app_act(a, time, (0.0, 0.0));
                k
            }
            Hit::App(a @ (Act::Digit(_) | Act::Calc(_))) => {
                self.app_act(a, time, (0.0, 0.0));
                self.chime(2, "tecla");
                return true;
            }
            Hit::Pad(d) => {
                self.chime(2, "tecla");
                self.unlock_key(d);
                return true;
            }
            _ => return false,
        };
        self.chime(2, "tecla");
        self.vibrate(12);
        // A primeira repetição demora mais, para um toque ser só um toque
        let wait = if self.repeat.is_some() { 45 } else { 400 };
        self.repeat = key.repeats().then(|| (hit, Instant::now() + Duration::from_millis(wait)));
        true
    }

    /// Mostra a letra da tecla por cima do dedo.
    fn magnify(&mut self, hit: Hit, p: (f32, f32)) {
        use keyboard::Key;
        self.bubble = None;
        let Some(Key::Char(c) | Key::Accent(c)) = typed_key(hit).filter(|k| *k != Key::Char(' ')) else { return };
        let key = match hit {
            Hit::Wifi(_) => self.wifi.keyboard.spot(p, self.h),
            Hit::Term(_) => self.term.keyboard.spot(p, self.h),
            Hit::FindKey(_) => self.home.board.as_ref().and_then(|b| b.spot(p, self.h)),
            _ => self.zones.iter().find(|z| inside(p, z.0[0], z.0[1], z.0[2], z.0[3])).map(|z| z.0),
        };
        let Some([x, y, w, _]) = key else { return };
        let px = |v: f32| (v * self.s) as usize;
        let mut pen = Canvas::new(px(Bubble::W), px(Bubble::H), self.s, &self.fonts);
        pen.rect(0.0, 0.0, Bubble::W, Bubble::H, 16.0, 0x3a3b44);
        pen.raw(&c.to_string(), Bubble::W / 2.0, Bubble::H / 2.0, 0.5, 30.0, SemiBold, 0.0, FG);
        let mut show = Glide::new(45.0, 0.01);
        // Já quase à vista no primeiro quadro: a escrever depressa não se espera
        show.x = 0.4;
        show.go(1.0);
        self.bubble = Some(Bubble {
            layer: pen.pm,
            x: ((x + w / 2.0 - Bubble::W / 2.0).clamp(4.0, 386.0 - Bubble::W) * self.s) as isize,
            y: ((y - Bubble::H - 4.0) * self.s) as isize,
            show,
            since: Instant::now(),
            down: true,
        });
    }

    /// Lê os programas do terminal; devolve se há algo novo à vista.
    fn check_term(&mut self) -> bool {
        let (changed, ended) = self.term.pump();
        let visible = self.app == TERMINAL && self.win.pos > 0.0 && !self.off;
        if ended {
            self.recents.remove(TERMINAL);
        }
        if ended && visible && self.win.open {
            self.win.close(self.home_rect());
        }
        changed && visible
    }

    /// Um passo atrás: página anterior da app ou, na primeira, o início.
    fn go_back(&mut self, time: Duration) {
        if self.win.open && self.app == WIFI {
            self.wifi_key(wifi::Key::Back, time);
        } else if self.win.open && self.app != TERMINAL && self.zones.iter().any(|z| z.1 == Act::Back) {
            self.app_act(Act::Back, time, (0.0, 0.0));
        } else if self.preparing() {
            // Na primeira página da preparação não há para onde voltar
        } else if self.win.open {
            self.shoot();
            // Por trás só deve estar o início
            self.drawer.go(false);
            self.drawer.drag(0.0);
            self.win.close(self.home_rect());
        } else if self.rec.open {
            self.recents.release();
            self.rec.go(false);
        } else if self.home.fold.open {
            self.home.fold.go(false);
        } else {
            self.drawer.go(false);
        }
    }

    /// Sai do Wi-Fi ou do Bluetooth para onde se estava antes.
    fn leave_page(&mut self) {
        if self.page_from {
            let was = self.win_l.take();
            self.hop(SETTINGS, was);
        } else {
            self.drawer.go(false);
            self.drawer.drag(0.0);
            self.win.close(self.home_rect());
        }
    }

    fn toggle_bt(&mut self) {
        self.bt.set(!self.bt.on);
        self.on[BLUETOOTH] = self.bt.on;
        (self.win_l, self.qs_l, self.bars) = (None, None, None);
    }

    fn toggle_wifi(&mut self) {
        self.wifi.act(wifi::Key::Switch, Duration::ZERO);
        (self.win_l, self.qs_l, self.bars) = (None, None, None);
    }

    /// Modo de voo: cala os rádios e, ao sair, repõe os que estavam ligados.
    fn set_plane(&mut self, on: bool) {
        let (wifi, bt, cell) = (self.wifi.status.on, self.bt.on, self.prefs_app.cell.status.on);
        let back = std::mem::replace(&mut self.prefs.plane, if on { 1 | (wifi as u8) << 1 | (bt as u8) << 2 | (cell as u8) << 3 } else { 0 });
        if wifi && on || !wifi && !on && back & 2 != 0 {
            self.toggle_wifi();
        }
        if bt && on || !bt && !on && back & 4 != 0 {
            self.toggle_bt();
        }
        if cell && on || !cell && !on && back & 8 != 0 {
            self.prefs_app.cell.act(Act::Mobile);
        }
        self.plane_due = false;
        self.prefs.save();
    }

    /// Lê o estado da rede móvel; devolve se há algo novo a mostrar.
    fn check_cell(&mut self) -> bool {
        if self.press.is_some() {
            return false;
        }
        let cell = &mut self.prefs_app.cell;
        let (before, asked) = (cell.status.connected().map(String::from), cell.status.wants_pin());
        if !cell.refresh() {
            return false;
        }
        let (after, asks) = (cell.status.connected().map(String::from), cell.status.wants_pin());
        match (before, after) {
            _ if self.prefs.mode == panel::MUTE => {}
            (None, Some(n)) => self.announce(CELL_ICON, &n, Kind::Switch(true)),
            (Some(n), None) => self.announce(CELL_ICON, &n, Kind::Switch(false)),
            _ if asks && !asked => self.announce(CELL_ICON, "", Kind::Text("O cartão pede o PIN".into())),
            _ => {}
        }
        self.bars = None;
        if self.app == SETTINGS {
            self.win_l = None;
        }
        true
    }

    fn check_bt(&mut self) -> bool {
        let visible = self.app == BT && self.win.open && !self.off && !self.lock.open;
        let before = self.bt.connected().map(String::from);
        if self.press.is_some() || !self.bt.refresh(visible) {
            return false;
        }
        let after = self.bt.connected().map(String::from);
        match (before, after) {
            _ if self.prefs.mode == panel::MUTE => {}
            (a, Some(n)) if a.as_ref() != Some(&n) => self.announce(self.bt.connected_icon(), &n, Kind::Switch(true)),
            (Some(n), None) if self.bt.on => self.announce(TOGGLES[BLUETOOTH].2, &n, Kind::Switch(false)),
            _ => {}
        }
        self.on[BLUETOOTH] = self.bt.on;
        (self.qs_l, self.bars) = (None, None);
        if self.app == BT {
            self.win_l = None;
        }
        true
    }

    fn wifi_key(&mut self, k: wifi::Key, time: Duration) {
        if k == wifi::Key::Back && self.wifi.top() {
            return self.leave_page();
        }
        let had = self.depth();
        self.wifi.act(k, time);
        if self.wifi.top() && self.page_from && self.prefs_app.choosing_net() {
            return self.leave_page();
        }
        if let Some(old) = self.win_l.take().filter(|_| self.before.is_none()) {
            self.before = Some((old, had));
        }
        if k == wifi::Key::Switch {
            self.qs_l = None;
            self.bars = None;
        }
    }

    /// Lê o estado do Wi-Fi; devolve se há algo novo a mostrar.
    fn check_wifi(&mut self) -> bool {
        // A meio de um toque a lista não pode mudar debaixo do dedo
        let before = self.wifi.status.connected().map(String::from);
        if self.press.is_some() || !self.wifi.refresh(self.wifi_visible()) {
            return false;
        }
        if self.plane_due && self.wifi.status.on {
            self.plane_due = false;
            self.toggle_wifi();
        }
        let after = self.wifi.status.connected().map(String::from);
        match (before, after) {
            _ if self.prefs.mode == panel::MUTE => {}
            (a, Some(n)) if a.as_ref() != Some(&n) => self.announce(WIFI_ICON, &n, Kind::Switch(true)),
            (Some(_), None) => self.announce(WIFI_ICON, "Wi-Fi", Kind::Switch(false)),
            _ => {}
        }
        (self.qs_l, self.bars) = (None, None);
        if self.app == WIFI || self.app == SETTINGS && self.prefs_app.guiding() {
            self.win_l = None;
        }
        true
    }

    fn wifi_visible(&self) -> bool {
        (self.app == WIFI || self.app == SETTINGS && self.prefs_app.choosing_net()) && self.win.open && !self.off && !self.lock.open
    }

    /// Tecla de um teclado externo, para o que estiver à vista.
    fn typed(&mut self, k: input::Typed) {
        use input::Typed::*;
        use keyboard::Key;
        let time = Duration::ZERO;
        if self.lock.open {
            let digits = self.pad.open && self.pin.kind <= pin::PIN6;
            match k {
                Char(c) if digits && c.is_ascii_digit() => self.unlock_key(c),
                Delete if digits => self.unlock_key('<'),
                Enter if digits => self.unlock_key('k'),
                Esc => self.pad.go(false),
                Enter | Char(' ') if !self.pad.open && self.loaded => {
                    self.ready_pad();
                    self.unlock();
                }
                _ => {}
            }
            return;
        }
        if self.menu.open || self.qs.open {
            if k == Esc {
                self.menu.go(false);
                self.qs.go(false);
            }
            return;
        }
        let key = match k {
            Char(c) => Key::Char(c),
            Ctrl(c) if self.win.open && self.app == TERMINAL => {
                self.term.key(Key::Ctrl, time);
                Key::Char(c)
            }
            Ctrl(_) => return,
            Enter => Key::Enter,
            Delete => Key::Delete,
            Tab => Key::Tab,
            Esc => Key::Esc,
            Up => Key::Up,
            Down => Key::Down,
            Left => Key::Left,
            Right => Key::Right,
        };
        if self.win.open && self.app == TERMINAL {
            return self.term.key(key, time);
        }
        if self.drawer.open && !self.win.open && !self.rec.open && key != Key::Esc {
            // Na lista de apps, escrever é procurar
            if self.home.find.is_none() && matches!(key, Key::Char(_)) {
                self.set_find(true);
            }
            return self.find_key(key, time);
        }
        if key == Key::Esc || !self.win.open {
            return if k == Esc { self.go_back(time) };
        }
        match (self.app, key) {
            (WIFI, k @ (Key::Char(_) | Key::Delete | Key::Enter)) if !self.wifi.top() => self.wifi_key(wifi::Key::Board(k), time),
            (NOTES | CALENDAR | FILES, k @ (Key::Char(_) | Key::Delete | Key::Enter)) => self.app_act(Act::Key(k), time, (0.0, 0.0)),
            (CALC, k) => {
                let c = match k {
                    Key::Char(c @ ('0'..='9' | '+' | ',' | '%')) => c,
                    Key::Char('.') => ',',
                    Key::Char('-') => '−',
                    Key::Char('*') => '×',
                    Key::Char('/') => '÷',
                    Key::Char('=') | Key::Enter => '=',
                    Key::Delete => '<',
                    _ => return,
                };
                self.app_act(Act::Calc(c), time, (0.0, 0.0));
            }
            (SETTINGS, k) => {
                let c = match k {
                    Key::Char(c @ '0'..='9') => c,
                    Key::Delete => '<',
                    Key::Enter => 'k',
                    _ => return,
                };
                // Só se houver um teclado de números à vista
                if self.zones.iter().any(|z| z.1 == Act::Digit(c)) {
                    self.app_act(Act::Digit(c), time, (0.0, 0.0));
                }
            }
            _ => {}
        }
    }

    fn go_home(&mut self) {
        if self.lock.open || self.preparing() {
            return;
        }
        self.shoot();
        self.qs.go(false);
        self.menu.go(false);
        self.rec.go(false);
        self.drawer.go(false);
        self.home.fold.go(false);
        self.set_edit(false);
        if self.win.open {
            self.drawer.drag(0.0);
            self.win.close(self.home_rect());
        }
    }

    fn point(&mut self, dx: f32, dy: f32) {
        let (x, y) = self.cursor.map_or((195.0, self.h / 2.0), |c| c.0);
        self.cursor = Some((((x + dx).clamp(0.0, 389.0), (y + dy).clamp(0.0, self.h - 1.0)), Instant::now()));
    }

    /// Quanto falta para o cursor desaparecer.
    fn cursor_left(&self) -> Option<Duration> {
        self.cursor.filter(|_| !self.off).map(|c| CURSOR_STAY.saturating_sub(c.1.elapsed()))
    }

    /// Seta do rato: um triângulo claro com contorno escuro.
    fn cursor_row(&self, y: usize, dst: &mut [u8]) {
        let Some(((cx, cy), _)) = self.cursor else { return };
        let (cx, cy) = (cx * self.s, cy * self.s);
        let v = (y as f32 + 0.5 - cy) / self.s;
        if !(-1.5..21.5).contains(&v) {
            return;
        }
        // Lado esquerdo a direito; o direito abre até 14 e fecha para a base
        let edge = |v: f32| if v < 14.0 { v * 0.86 } else { 12.0 - (v - 14.0) * 1.9 };
        let outer = ((edge(v + 1.5).max(edge(v - 1.5)) + 1.5) * self.s, -1.5 * self.s);
        let inner = if (0.6..19.0).contains(&v) { edge(v) * self.s } else { -1.0 };
        let (a, b) = ((cx + outer.1).max(0.0) as usize, ((cx + outer.0).max(0.0) as usize).min(self.w));
        for x in a..b {
            let u = x as f32 + 0.5 - cx;
            dst[x * 4..x * 4 + 3].fill(if u >= 0.0 && u < inner { 0xf4 } else { 0x10 });
        }
    }

    fn slide(&mut self, which: usize, x: f32) {
        let level = ((x - 42.0) / 306.0).clamp(0.0, 1.0);
        self.qs_l = None;
        if which == 0 {
            self.bright = level;
            self.on[panel::SUN] = false;
            self.light.set(Some(level));
        } else {
            self.volume = (level * VOLUME_STEPS as f32).round() as i32;
        }
    }

    /// Botão de ligar: um toque apaga e bloqueia, ou acende; segurar abre o menu.
    /// Ligar e baixar o volume ao mesmo tempo: captura. Nenhum dos botões faz
    /// depois o que costuma fazer sozinho.
    fn both_keys(&mut self) {
        (self.power, self.volume_key) = (None, None);
        self.island.drop();
        self.shot = Some(Instant::now());
    }

    fn power_key(&mut self, down: bool, time: Duration) {
        if down {
            if self.off {
                self.wake();
            } else if self.volume_key.is_some_and(|k| !k.0) && self.closing.is_none() {
                // O volume chegou primeiro e já tinha baixado
                self.volume = self.volume_was;
                self.both_keys();
            } else if self.closing.is_none() {
                self.power = Some((Instant::now(), time));
            }
        } else if let Some((_, since)) = self.power.take() {
            if time.saturating_sub(since) >= POWER_HOLD {
                self.show_menu();
            } else if self.menu.open {
                self.menu.go(false);
            } else {
                self.drowsy = false;
                self.chime(0, &format!("fechar:{}", self.prefs.gesture));
                self.sleep();
            }
        }
    }

    fn show_menu(&mut self) {
        (self.armed, self.menu_l, self.menu_was) = (None, None, None);
        self.menu.go(true);
    }

    /// Sair do sistema pede dois toques, para não ser sem querer.
    fn confirm(&mut self, i: usize) {
        if self.armed == Some(i) {
            if self.lock.open && self.prefs.pin.is_some() {
                // Bloqueado, só quem sabe o código o tira de serviço
                self.menu.go(false);
                self.ready_pad();
                self.leaving = Some(EXITS[i].0);
                return self.pad.go(true);
            }
            return self.leave(EXITS[i].0);
        }
        self.armed = Some(i);
        self.menu_was = self.menu_l.take().map(|l| (l, Instant::now()));
    }

    fn wake(&mut self) {
        (self.off, self.dimmed, self.drowsy) = (false, false, false);
        (self.lit, self.active) = (Some(Instant::now()), Instant::now());
        self.light.set(Some(self.bright));
        if std::mem::take(&mut self.napped) {
            wifi::send("wake");
        }
        if self.lock_at.take().is_some_and(|t| Instant::now() >= t) {
            self.lock_now();
        }
    }

    /// Quanto falta para dormir. Só com o ecrã apagado, fora do cabo e sem nada
    /// a contar ou a correr.
    fn nap_left(&self) -> Option<Duration> {
        let quiet = self.off && self.splash.is_none() && self.press.is_none() && self.power.is_none();
        let idle = quiet && !self.clock_app.running() && !self.wifi.status.joining() && !self.bt.joining() && !self.term.busy() && !self.files.busy() && !self.gallery.busy();
        (idle && self.battery.is_some_and(|b| !b.1) && hw::plugged() == Some(false))
            .then(|| self.nap_at.max(*self.sounded.lock().unwrap() + SOUNDING).saturating_duration_since(Instant::now()))
    }

    /// Suspende o telemóvel até ao botão, ao cabo ou ao alarme.
    fn nap(&mut self) {
        let slept = hw::suspend(NAP_CHECK);
        // Os Instant não contam o tempo a dormir
        self.lock_at = self.lock_at.map(|t| t.checked_sub(slept).unwrap_or_else(Instant::now));
        let ok = slept > Duration::from_secs(1);
        self.napped |= ok;
        // Dormiu até ao alarme e está no fim: desliga em ordem e guarda o resto
        if slept.as_secs() + 60 > NAP_CHECK && hw::level().is_some_and(|l| l <= NAP_LOW) {
            self.leave(Exit::Off);
        }
        // Tempo para ler a bateria e receber o botão; se falhou, insiste menos
        self.nap_at = Instant::now() + Duration::from_secs(if ok { 5 } else { 30 });
    }

    fn lock_now(&mut self) {
        self.lock_at = None;
        self.pin.clear();
        self.pad.go(false);
        self.pad.drag(0.0);
        self.lock.go(true);
        self.lock.drag(1.0);
        self.charm.clear();
    }

    /// Quanto falta para o ecrã se apagar sozinho.
    fn idle_left(&self) -> Option<Duration> {
        if self.on[panel::AWAKE] && !self.lock.open {
            return None;
        }
        let limit = self.prefs.sleep_after()?;
        let busy = self.off || self.closing.is_some() || self.splash.is_some() || self.press.is_some();
        // No bloqueio não há nada para ler: apaga-se mais cedo
        let limit = if self.lock.open { limit.min(Duration::from_secs(if self.pad.open { 30 } else { 15 })) } else { limit };
        (!busy).then(|| limit.saturating_sub(self.active.elapsed()))
    }

    /// Escurece um pouco antes de apagar, para dar tempo de tocar.
    fn check_idle(&mut self) {
        if self.off || self.closing.is_some() {
            return;
        }
        let left = self.idle_left();
        let dim = left.is_some_and(|l| l <= DIM);
        if dim != self.dimmed {
            self.dimmed = dim;
            self.light.set(Some(if dim { self.bright * 0.3 } else { self.bright }));
        }
        if left == Some(Duration::ZERO) {
            self.drowsy = true;
            self.sleep();
        }
    }

    /// Fecha o ecrã em círculo; no fim, `tick` apaga-o.
    fn sleep(&mut self) {
        if self.closing.is_none() {
            (self.press, self.repeat, self.power) = (None, None, None);
            self.closing = Some(Closing { k: 0.0, last: Instant::now(), black: 0 });
        }
    }

    fn turn_off(&mut self) {
        (self.closing, self.lit) = (None, None);
        self.cancel_carry();
        self.off = true;
        self.nap_at = Instant::now() + NAP;
        (self.ring, self.side) = (None, 0.0);
        self.press = None;
        self.repeat = None;
        self.light.set(None);
        self.menu.go(false);
        self.menu.drag(0.0);
        self.set_edit(false);
        self.volume_key = None;
        self.qs.go(false);
        self.qs.drag(0.0);
        self.rec.go(false);
        self.rec.drag(0.0);
        self.notes.save();
        let delay = self.prefs.lock_after();
        if self.drowsy && !self.lock.open && !delay.is_zero() {
            self.lock_at = Some(Instant::now() + delay);
        } else {
            self.lock_now();
        }
        self.tell_lock();
    }

    /// Diz ao resto do sistema se está desbloqueado: só assim o cabo USB dá
    /// acesso, quando há código.
    fn tell_lock(&mut self) {
        let open = !self.off && !self.lock.open && self.loaded;
        if open == self.opened {
            return;
        }
        self.opened = open;
        let r = if open { std::fs::write("/run/aberto", "") } else { std::fs::remove_file("/run/aberto") };
        if let Err(e) = r {
            eprintln!("[ui] aviso do bloqueio: {e}");
        }
    }

    /// Mostra a lua a minguar; `halt` vem no fim.
    fn leave(&mut self, exit: Exit) {
        self.splash = Some(Splash::new(Some(exit)));
    }

    fn halt(&mut self, exit: Exit) {
        self.notes.save();
        self.files.halt();
        self.term.close();
        if exit == Exit::Interface {
            std::process::exit(0);
        }
        self.light.set(None);
        unsafe {
            libc::sync();
            // Fecha os dados em ordem; sem eles montados não faz nada
            let flags = libc::MS_REMOUNT | libc::MS_RDONLY;
            // Recusa enquanto alguém escreve: o registo do kernel é um instante
            for _ in 0..20 {
                if libc::mount(std::ptr::null(), c"/data".as_ptr(), std::ptr::null(), flags, std::ptr::null()) == 0
                    || std::io::Error::last_os_error().raw_os_error() != Some(libc::EBUSY)
                {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            match exit {
                Exit::Off => libc::reboot(libc::LINUX_REBOOT_CMD_POWER_OFF),
                // O bootloader lê o modo num registo do chip de energia. Onde
                // não o houver, reinicia como de costume
                Exit::Recovery | Exit::Fastboot => libc::syscall(
                    libc::SYS_reboot,
                    libc::LINUX_REBOOT_MAGIC1,
                    libc::LINUX_REBOOT_MAGIC2,
                    libc::LINUX_REBOOT_CMD_RESTART2,
                    if exit == Exit::Recovery { c"recovery" } else { c"bootloader" }.as_ptr(),
                ) as libc::c_int,
                Exit::Restart | Exit::Interface => libc::reboot(libc::LINUX_REBOOT_CMD_RESTART),
            };
        }
        eprintln!("[ui] não consegui desligar: {}", std::io::Error::last_os_error());
        self.light.set(Some(self.bright));
        self.menu.go(false);
    }

    fn event(&mut self, t: Event) {
        self.active = Instant::now();
        let t = match t {
            // Com o ecrã apagado, uma tecla ou um clique acende-o
            Event::Key(_) | Event::Click(true, _) if self.off => return self.wake(),
            Event::Click(down, time) => {
                self.point(0.0, 0.0);
                let ((x, y), _) = self.cursor.expect("acabado de pôr");
                if down { Event::Down(x / 390.0, y / self.h, time) } else { Event::Up(time) }
            }
            Event::Pointer(dx, dy) if !self.off => {
                self.point(dx, dy);
                let Some(((x, y), _)) = self.cursor.filter(|_| self.press.is_some()) else { return };
                Event::Move(x / 390.0, y / self.h, clock_now())
            }
            t => t,
        };
        if self.closing.is_some() && self.drowsy {
            // Ia apagar-se sozinho e afinal há alguém: volta atrás
            self.closing = None;
            return self.wake();
        }
        match t {
            Event::Power(down, time) => {
                if self.splash.is_none() {
                    self.power_key(down, time);
                }
            }
            _ if self.off || self.splash.is_some() || self.closing.is_some() => {}
            Event::Key(k) => self.typed(k),
            Event::Back if !self.lock.open => self.go_back(Duration::ZERO),
            Event::Home => self.go_home(),
            Event::Wheel(n) if self.win.open && self.app == TERMINAL => {
                self.term.grab();
                self.term.drag(n * 54.0);
            }
            Event::Pointer(..) | Event::Click(..) | Event::Wheel(_) | Event::Back => {}
            Event::Volume(false, true) if self.power.is_some() => self.both_keys(),
            Event::Volume(up, down) => {
                if down {
                    self.volume_was = self.volume;
                }
                self.volume_key = down.then(|| (up, Instant::now() + Duration::from_millis(450)));
                if down {
                    self.change_volume(up);
                } else {
                    self.save_volume();
                }
            }
            Event::Down(x, y, time) => {
                let p = (x * 390.0, y * self.h);
                // O que se espreitou e largou ainda ia a caminho de voltar atrás
                if self.turn.as_ref().is_some_and(|t| t.undo.is_some()) {
                    self.end_turn();
                    self.prepare();
                }
                let hit = self.hit(p);
                self.magnify(hit, p);
                // Junto à margem pode ser o gesto de voltar: a tecla só conta
                // se o dedo levantar ali
                let late = typed_key(hit).is_some() && !(EDGE..390.0 - EDGE).contains(&p.0);
                if let Hit::Slider(i) = hit {
                    self.slide(i, p.0);
                }
                if hit == Hit::Pill && self.win.open {
                    self.shoot();
                    // O gesto leva ao início: a lista não deve aparecer por trás
                    self.drawer.go(false);
                    self.drawer.drag(0.0);
                }
                match hit {
                    _ if late => {}
                    Hit::Trace => self.trace(Some(p)),
                    Hit::Lock if !self.pad.open => {
                        self.shine(p);
                        self.rub(p);
                        if matches!(self.prefs.gesture, MOON | CAT) {
                            self.charm.press(p);
                        }
                        self.ready_pad();
                    }
                    Hit::Item(_) | Hit::Ring(_) | Hit::Folded(_) => self.touch_home(hit),
                    Hit::DrawerApp(i) => self.preload(self.listed()[i]),
                    Hit::FindKey(k) => {
                        self.chime(2, "tecla");
                        self.find_key(k, time);
                        self.press = None;
                        return;
                    }
                    Hit::Term(terminal::Zone::Text) => self.term.grab(),
                    Hit::Recent(_) => self.recents.grab(),
                    Hit::Wifi(_) | Hit::Term(_) | Hit::App(_) | Hit::Pad(_) if self.type_key(hit, time) => {
                        // Já agiu: soltar o dedo não a repete
                        self.press = None;
                        return;
                    }
                    _ => {}
                }
                // Dentro das apps a barra de gestos só volta tocando no sítio dela
                self.pill_seen = self.pill.pos > 0.5;
                if hit == Hit::Pill {
                    self.touched = Instant::now();
                }
                // Um toque na lista a correr só a pára
                let long = matches!(hit, Hit::App(_)) && (self.app == FILES && self.files.grab() || self.app == GALLERY && self.gallery.grab());
                self.press = Some(Press { hit, start: p, at: p, since: Instant::now(), rest: (p, Instant::now(), time), time, long });
            }
            Event::Move(x, y, time) => {
                let p = (x * 390.0, y * self.h);
                self.late_press(time);
                if self.home.carry.is_some() {
                    return self.carry_to(p, time);
                }
                let turn = self.press.as_ref().filter(|q| !q.long).and_then(|q| self.turns_page(q.hit, q.start, p.0 - q.start.0, p.1 - q.start.1));
                let Some(press) = &mut self.press else { return };
                press.at = p;
                if let Some(to) = turn {
                    press.hit = to;
                }
                if (p.0 - press.rest.0.0).abs().max((p.1 - press.rest.0.1).abs()) > 4.0 {
                    press.rest = (p, Instant::now(), time);
                }
                let (dx, dy) = (p.0 - press.start.0, p.1 - press.start.1);
                let mut entered = false;
                // Um toque no lado do ecrã continua a ser um toque; só a puxar
                // para dentro passa a ser o gesto de voltar
                let side = match press.start.0 {
                    x if x < EDGE => Some(true),
                    x if x > 390.0 - EDGE => Some(false),
                    _ => None,
                };
                if let Some(left) = side.filter(|_| (self.win.open || self.drawer.open || self.home.fold.open) && !self.rec.open && !press.long) {
                    let free = !matches!(press.hit, Hit::Lock | Hit::Trace | Hit::Pill | Hit::StatusBar | Hit::Edge(_)) && !self.qs.open && !self.menu.open;
                    let inward = if left { dx } else { -dx };
                    if free && inward > 12.0 && inward > dy.abs() * 1.3 {
                        press.hit = Hit::Edge(left);
                        (self.back.left, self.back.y) = (left, press.start.1);
                        entered = true;
                        self.bubble = None;
                    }
                }
                // Arrastar e voltar ao mesmo sítio não é tocar
                if matches!(self.app, FILES | GALLERY) && matches!(press.hit, Hit::App(_)) && dx.abs().max(dy.abs()) > 14.0 {
                    press.long = true;
                }
                let (hit, start) = (press.hit, press.start);
                if entered {
                    self.peek();
                }
                match hit {
                    Hit::Lock if self.pad.open || !self.loaded => {}
                    Hit::Lock => {
                        self.drag_lock(start, dx, dy);
                    }
                    Hit::Trace => self.trace(Some(p)),
                    Hit::StatusBar => self.qs.drag(dy / panel::height(&self.prefs)),
                    Hit::QsBar => self.qs.drag(1.0 + dy / panel::height(&self.prefs)),
                    Hit::DrawerBar => {
                        self.drawer.up = false;
                        self.drawer.drag(1.0 - dy / self.h);
                    }
                    Hit::Pill if self.win.open => {
                        let card = self.recents.rect(usize::MAX, self.h);
                        self.win.drag(dx, dy, card);
                    }
                    Hit::Pill if self.drawer.open => {
                        self.drawer.up = true;
                        self.drawer.drag(1.0 + dy / self.h);
                    }
                    Hit::Pill if self.rec.open => {}
                    Hit::Recent(z) => self.recents.drag(z, dx, dy),
                    // No início, puxar a barra traz a lista de apps
                    Hit::Pill => {
                        self.drawer.up = false;
                        self.drawer.drag((-dy - PULL) / (self.h - PULL));
                    }
                    Hit::Edge(left) => {
                        let to = (if left { dx } else { -dx } / Back::PULL).clamp(0.0, 1.0);
                        if to >= 1.0 && self.back.out.to < 1.0 {
                            self.vibrate(15);
                        }
                        self.back.out.to = to;
                        let far = (if left { dx } else { -dx } - 12.0).max(0.0);
                        if let Some(t) = self.turn.as_mut().filter(|t| t.held) {
                            t.flow.hold((far / 390.0).min(0.98));
                        } else if self.leaning {
                            self.win.lean((far / 150.0).min(1.0), left);
                        }
                    }
                    Hit::Page | Hit::Spin => self.drag_home(hit, p, dx),
                    Hit::Pull => {
                        self.drawer.up = false;
                        self.drawer.drag((-dy - 12.0) / (self.h * 0.6));
                    }
                    Hit::Slider(i) => self.slide(i, p.0),
                    Hit::Term(_) => {
                        self.term.drag(dy);
                    }
                    Hit::App(_) if self.app == GALLERY => {
                        self.gallery.drag(dx, dy);
                    }
                    Hit::App(_) if self.app == FILES => {
                        self.files.drag(dy);
                        self.spare = self.win_l.take().or(self.spare.take());
                    }
                    _ => {}
                }
            }
            Event::Up(time) => {
                self.repeat = None;
                if let Some(b) = &mut self.bubble {
                    b.down = false;
                }
                if self.home.carry.is_some() {
                    self.late_edge(time);
                    return self.drop_carry();
                }
                self.late_press(time);
                // O mesmo para o dedo parado a meio do gesto de início
                if self.rest_left().is_some() && self.press.as_ref().is_some_and(|p| time.saturating_sub(p.rest.2) >= REST) {
                    self.open_recents();
                }
                // O toque longo atrasado pode ter acabado de pegar num ícone
                if self.home.carry.is_some() {
                    return self.drop_carry();
                }
                let Some(p) = self.press.take() else { return };
                if p.hit == Hit::Pill {
                    self.touched = Instant::now();
                }
                self.release(p);
            }
        }
    }

    fn release(&mut self, p: Press) {
        let dy = p.at.1 - p.start.1;
        let tap = dy.abs() < 10.0 && (p.at.0 - p.start.0).abs() < 10.0;
        match p.hit {
            Hit::Edge(left) => {
                self.back.out.to = 0.0;
                let dx = p.at.0 - p.start.0;
                let back = if left { dx } else { -dx } >= Back::PULL;
                if !self.unpeek(back) && back {
                    self.go_back(p.time);
                }
            }
            Hit::Nothing if dy < -60.0 && p.start.1 >= self.h - 60.0 && self.prefs_app.teaching() => self.end_party(true),
            Hit::Lock if !self.loaded => {}
            Hit::Lock => {
                let dx = p.at.0 - p.start.0;
                self.drop_lock(&p, dx, dy, tap);
            }
            Hit::Trace => self.trace(None),
            Hit::Slider(1) => {
                self.tick_volume();
                self.save_volume();
            }
            Hit::Slider(_) => {
                self.prefs.bright = self.bright;
                self.prefs.save();
            }
            Hit::StatusBar => {
                let open = tap || dy > 30.0;
                self.qs.go(open);
                if open {
                    self.set_edit(false);
                }
            }
            Hit::QsBar => self.qs.go(!(tap || dy < -30.0)),
            Hit::DrawerBar => self.drawer.go(dy <= 30.0),
            Hit::Page | Hit::Spin => self.release_home(p.hit, p.at.0 - p.start.0),
            Hit::Pull => self.drawer.go(dy < -45.0),
            Hit::Pill => {
                let swipe = dy < -30.0;
                if self.win.open {
                    if tap && self.pill_seen || swipe {
                        self.win.close(self.home_rect());
                    } else {
                        self.win.open(self.home_rect());
                    }
                } else if self.drawer.open {
                    self.drawer.up = true;
                    self.drawer.go(!(tap || swipe));
                } else if self.rec.open {
                    self.rec.go(!(tap || swipe));
                } else {
                    self.drawer.go(swipe);
                    if swipe {
                        self.home.fold.go(false);
                        self.set_edit(false);
                    }
                }
            }
            Hit::App(a) if matches!(self.app, FILES | GALLERY) && typed_key(p.hit).is_none() => {
                if self.app == FILES {
                    self.files.release();
                } else {
                    self.gallery.release();
                    // Largada já parada: os toques seguintes contam com a página
                    if !self.gallery.moving() {
                        self.win_l = None;
                    }
                }
                if tap && !p.long && self.hit(p.at) == p.hit {
                    self.app_act(a, p.time, p.at);
                }
            }
            Hit::Recent(_) if !tap => {
                self.recents.release();
            }
            Hit::FindKey(k) if self.hit(p.at) == p.hit => {
                self.chime(2, "tecla");
                self.find_key(k, p.time);
            }
            _ if typed_key(p.hit).is_some() => {
                if self.hit(p.at) == p.hit && !self.type_key(p.hit, p.time) {
                    // Confirmar não é tecla de repetir
                    if let Hit::Wifi(k) = p.hit {
                        self.wifi_key(k, p.time);
                    }
                }
                self.repeat = None;
            }
            // Botões só agem se o dedo sair sobre o mesmo botão
            hit if !p.long && self.hit(p.at) == hit => match hit {
                Hit::Home => self.set_edit(false),
                Hit::Item(_) | Hit::Ring(_) | Hit::Moon | Hit::Folded(_) | Hit::FoldName | Hit::FoldOut | Hit::EditHome(_) | Hit::Pick(_) => self.tap_home(hit, p.at, p.time),
                Hit::Find => self.set_find(self.home.find.is_none()),
                Hit::DrawerApp(i) => {
                    if let Some(&a) = self.listed().get(i) {
                        self.launch(a, Self::tile_rect(Self::drawer_app(i)));
                    }
                }
                Hit::Recent(recents::Zone::Card(i)) => {
                    self.recents.release();
                    if let Some(app) = self.recents.app(i) {
                        self.recents.set_ghost(Some(app));
                        self.launch(app, self.recents.rect(app, self.h));
                    }
                }
                Hit::Recent(recents::Zone::CloseAll) => {
                    for a in [TERMINAL, NOTES, CALC, FILES] {
                        self.reset_app(a);
                    }
                    self.recents.clear();
                    self.rec.go(false);
                }
                Hit::Recent(recents::Zone::Outside) => self.rec.go(false),
                Hit::Toggle(_) if p.long => {}
                Hit::Toggle(panel::MOBILE) => {}
                // No ícone liga e desliga; no resto do botão abre a lista
                Hit::Toggle(i @ (0 | BLUETOOTH)) if self.on_icon(i, p.at.0) => {
                    self.vibrate(20);
                    if i == 0 {
                        self.toggle_wifi();
                    } else {
                        self.toggle_bt();
                    }
                    let on = if i == 0 { self.wifi.status.on } else { self.bt.on };
                    self.look.pop[i].v = if on { 9.0 } else { -6.0 };
                }
                Hit::Toggle(BLUETOOTH) => {
                    self.shoot();
                    self.bt.open();
                    self.win_l = None;
                    self.qs.go(false);
                    self.launch(BT, [39.0, self.h * 0.1, 312.0, self.h * 0.8, 0.0]);
                }
                Hit::Toggle(0) => {
                    self.shoot();
                    self.wifi.open();
                    self.win_l = None;
                    self.qs.go(false);
                    self.launch(WIFI, [39.0, self.h * 0.1, 312.0, self.h * 0.8, 0.0]);
                }
                Hit::Wifi(k) => self.wifi_key(k, p.time),
                Hit::App(a) => self.app_act(a, p.time, p.at),
                Hit::Term(_) if tap => self.term.toggle_keyboard(),
                Hit::Toggle(i) => self.press_tile(i),
                Hit::EditQs => self.edit_qs(),
                Hit::Scrim => self.qs.go(false),
                Hit::MenuScrim => self.menu.go(false),
                Hit::Gear => {
                    self.shoot();
                    self.prefs_app.open();
                    self.win_l = None;
                    self.qs.go(false);
                    self.launch(SETTINGS, [GEAR_AT.0, GEAR_AT.1, GEAR_AT.2, GEAR_AT.3, 21.0]);
                }
                Hit::Exit(i) => self.confirm(i),
                Hit::Nothing => self.set_edit(false),
                Hit::Power => {
                    self.qs.go(false);
                    self.show_menu();
                }
                _ => {}
            },
            _ => {}
        }
    }

    /// Faz o que o botão `i` das definições rápidas, ou o widget igual, promete.
    fn press_tile(&mut self, i: usize) {
        match i {
            panel::SOUND => {
                self.prefs.mode = (self.prefs.mode + 1) % panel::MODES.len() as u8;
                self.prefs.save();
                // Cada modo apresenta-se à sua maneira
                match self.prefs.mode {
                    0 => self.play("volume"),
                    _ => self.vibrate(60),
                }
                self.look.pop[panel::SOUND].v = 9.0;
                let (name, icon) = panel::MODES[self.prefs.mode as usize];
                self.announce(icon, "Modo", Kind::Text(name.into()));
                return (self.qs_l, self.bars) = (None, None);
            }
            panel::LOCK => {
                self.vibrate(20);
                self.drowsy = false;
                self.chime(0, &format!("fechar:{}", self.prefs.gesture));
                return self.sleep();
            }
            BLUETOOTH => {
                self.vibrate(20);
                return self.toggle_bt();
            }
            panel::NET => {
                self.vibrate(20);
                self.look.pop[i].v = 9.0;
                return self.restart_net();
            }
            panel::SHOT => {
                // Só depois de o painel sair da frente
                self.qs.go(false);
                return self.shot = Some(Instant::now() + Duration::from_millis(700));
            }
            panel::POWER => {
                self.qs.go(false);
                return self.show_menu();
            }
            panel::BATTERY | panel::FILES | panel::CALC | panel::CLOCK | panel::NOTES => {
                let app = [SETTINGS, FILES, CALC, CLOCK, NOTES][i - panel::BATTERY];
                self.shoot();
                self.win_l = None;
                self.qs.go(false);
                self.launch(app, [39.0, self.h * 0.1, 312.0, self.h * 0.8, 0.0]);
                if app == SETTINGS {
                    self.prefs_app.open();
                    self.app_act(Act::BatteryPage, Duration::ZERO, (0.0, 0.0));
                }
                return;
            }
            _ => self.on[i] = !self.on[i],
        }
        self.vibrate(20);
        if i == TORCH && !hw::torch(self.on[i]) {
            self.on[i] = false;
            return self.announce(TOGGLES[i].2, TOGGLES[i].0, Kind::Text("Não disponível".into()));
        }
        match i {
            panel::LIGHT => {
                self.prefs.light = self.on[i];
                self.prefs.save();
                self.prefs.apply();
            }
            PLANE => self.set_plane(self.on[i]),
            panel::SUN => {
                // O brilho escolhido fica guardado, para voltar a ele
                self.bright = if self.on[i] { 1.0 } else { self.prefs.bright };
                self.light.set(Some(self.bright));
            }
            panel::BUZZ => {
                self.prefs.vibrate = self.on[i];
                self.prefs.save();
                self.vibrate(60);
            }
            _ => {}
        }
        self.look.pop[i].v = if self.on[i] { 9.0 } else { -6.0 };
        let (name, _, icon) = TOGGLES[i];
        self.announce(icon, name, Kind::Switch(self.on[i]));
        self.qs_l = None;
        self.bars = None;
        if i == panel::LIGHT {
            self.forget_all();
        }
    }

    /// Começa de novo os rádios que estiverem ligados, sem esquecer redes nem
    /// aparelhos.
    fn restart_net(&mut self) {
        let any = self.wifi.status.on || self.bt.on;
        if any {
            wifi::send("restart");
            bt::send("restart");
        }
        let text = if any { "A reiniciar…" } else { "Tudo desligado" };
        self.announce(TOGGLES[panel::NET].2, "Rede", Kind::Text(text.into()));
    }

    /// Guarda o que está no ecrã em Imagens, no tamanho verdadeiro.
    fn take_shot(&mut self) {
        let fail = |ui: &mut Self| ui.announce(TOGGLES[panel::SHOT].2, "Captura", Kind::Text("Não deu".into()));
        // Com o ecrã apagado não há nada para ver; com o código a meio, a captura
        // mostrava-o; antes do primeiro desbloqueio não há onde guardar
        if self.off || self.lock.open && self.pad.open || !lunar_vault::ready() {
            return fail(self);
        }
        self.prepare();
        let row = self.w * 4;
        let mut all = vec![0; row * self.hpx];
        for (y, line) in all.chunks_exact_mut(row).enumerate() {
            self.paint_row(y, line);
            for p in line.chunks_exact_mut(4) {
                p.swap(0, 2);
                p[3] = 255;
            }
        }
        let size = tiny_skia::IntSize::from_wh(self.w as u32, self.hpx as u32);
        let Some(pm) = size.and_then(|s| Pixmap::from_vec(all, s)) else { return fail(self) };
        // Comprimir leva quase um segundo: à parte
        std::thread::spawn(move || {
            let dir = settings::place("ficheiros/Pictures");
            let save = || -> Option<()> {
                std::fs::create_dir_all(&dir).ok()?;
                let data = pm.encode_png().ok()?;
                let tmp = settings::place("ficheiros/.a-capturar");
                std::fs::write(&tmp, data).ok()?;
                let name = lunar_vault::files::free_name(&dir, &stamp_name(), false);
                lunar_vault::files::shift(&tmp, &name).ok()
            };
            if save().is_none() {
                eprintln!("[ui] captura: não ficou guardada");
            }
        });
        self.chime(2, "tecla");
        self.announce(TOGGLES[panel::SHOT].2, "Captura", Kind::Text("Guardada".into()));
    }

    /// Tempo que falta para o toque longo, se houver um em curso.
    fn long_press_left(&self) -> Option<Duration> {
        let p = self.press.as_ref()?;
        let near = (p.at.0 - p.start.0).abs().max((p.at.1 - p.start.1).abs()) < 12.0;
        let on_slot = matches!(p.hit, Hit::Item(_) | Hit::Home | Hit::Folded(_) | Hit::DrawerApp(_) | Hit::Toggle(_)) && near && self.hit(p.at) == p.hit;
        let on_slot = on_slot || near && self.app == FILES && self.files.holds() && matches!(p.hit, Hit::App(Act::File(files::Do::Row(_))));
        (on_slot && !p.long).then(|| LONG_PRESS.saturating_sub(p.since.elapsed()))
    }

    fn vibrate(&mut self, ms: u16) {
        if self.prefs.vibrate && self.prefs.mode != panel::MUTE {
            self.buzz.play(ms);
        }
    }

    /// Tocou no símbolo do botão? Nos grandes, o resto abre a lista.
    fn on_icon(&self, id: usize, x: f32) -> bool {
        let mut all = self.prefs.panel.iter().zip(panel::places(&self.prefs.panel, panel::tiles_top(&self.prefs)));
        all.find(|(t, _)| t.0 as usize == id).is_none_or(|(_, p)| !panel::wide(p.2) || x < p.0 + 52.0)
    }

    /// Abre a página que arruma as definições rápidas.
    fn edit_qs(&mut self) {
        self.shoot();
        self.prefs_app.open();
        self.win_l = None;
        self.qs.go(false);
        self.launch(SETTINGS, [EDIT_AT.0, EDIT_AT.1, EDIT_AT.2, EDIT_AT.3, 21.0]);
        self.app_act(Act::PanelPage, Duration::ZERO, (0.0, 0.0));
    }

    /// Se a interface se atrasou, o toque longo ainda não foi tratado.
    fn late_press(&mut self, time: Duration) {
        let held = self.press.as_ref().map_or(Duration::ZERO, |p| time.saturating_sub(p.time));
        if held >= LONG_PRESS && self.long_press_left().is_some() {
            self.long_press();
        }
    }

    fn long_press(&mut self) {
        let Some(p) = &mut self.press else { return };
        p.long = true;
        if matches!(p.hit, Hit::Toggle(_)) {
            self.vibrate(30);
            return self.edit_qs();
        }
        if let Hit::App(a) = p.hit {
            if self.files.hold(a) {
                self.win_l = None;
                self.vibrate(30);
            }
            return;
        }
        let (hit, at, time) = (p.hit, p.at, p.time + p.since.elapsed());
        self.hint = false;
        self.vibrate(30);
        self.hold_home(hit, at, time);
    }

    /// Avança animações e temporizadores; devolve se há algo novo a mostrar.
    fn tick(&mut self) -> bool {
        if self.long_press_left() == Some(Duration::ZERO) {
            self.long_press();
        }
        if self.rest_left() == Some(Duration::ZERO) {
            self.open_recents();
        }
        let mut typed = false;
        if let Some((up, _)) = self.volume_key.filter(|(_, at)| *at <= Instant::now()) {
            self.change_volume(up);
            self.volume_key = Some((up, Instant::now() + Duration::from_millis(90)));
        }
        if let Some((hit, at)) = self.repeat {
            if at <= Instant::now() {
                typed = self.type_key(hit, Duration::ZERO);
            }
        }
        if self.power.is_some_and(|(at, _)| at.elapsed() >= POWER_HOLD) {
            self.power = None;
            self.press = None;
            self.show_menu();
        }
        let now = clock();
        let minute = now.time != self.clock.time;
        self.clock = now;
        if minute {
            self.forget_layers();
        }
        // Mais um quadro depois de acabar, para ficar tudo como deve ser
        self.check_idle();
        let gone = self.cursor_left() == Some(Duration::ZERO) && self.press.is_none();
        if gone {
            self.cursor = None;
        }
        let ring = self.check_hold();
        let glow = [self.pin.fade(), self.prefs_app.glow()].contains(&Some(Duration::ZERO));
        if glow {
            self.pin.faded();
            (self.pad_l, self.win_l) = (None, None);
        }
        let night = self.closing.is_some() || self.lit.is_some();
        self.lit = self.lit.filter(|t| t.elapsed().as_secs_f32() < WAKE);
        if let Some(c) = &mut self.closing {
            let dt = std::mem::replace(&mut c.last, Instant::now()).elapsed().as_secs_f32();
            c.k = (c.k + dt.min(0.034) / CLOSE).min(1.0);
            if c.k >= 1.0 {
                c.black += 1;
            }
            if c.black > BLACK {
                self.turn_off();
                return true;
            }
        }
        let mut splash = self.splash.is_some();
        if splash {
            self.prefs_app.hold();
        }
        self.tell_lock();
        let place = self.prefs_app.place();
        let (turned, over) = self.prefs_app.advance();
        if turned {
            let was = self.win_l.take();
            self.turn_page(was, place);
            splash = true;
        }
        if over {
            self.end_party(false);
        }
        if self.menu_due.take_if(|t| *t <= Instant::now()).is_some() {
            self.drawer.go(true);
        }
        let waiting = self.look.born.elapsed().as_secs_f32();
        if let Some(sp) = &mut self.splash {
            if sp.style == boot::BLANK && !self.loaded && waiting < 1.5 {
                // As definições dizem qual é a animação: espera um pouco por elas
                sp.last = Instant::now();
            } else {
                if sp.style == boot::BLANK {
                    sp.style = 0;
                }
                sp.step();
            }
        }
        // Antes de a lua se desfazer, com ela cheia e parada, desenha-se tudo
        // o que vem a seguir: assim o fade não tem de esperar por nada
        if let Some(t) = self.splash.as_ref().filter(|sp| sp.end.is_none()).map(|sp| sp.t) {
            let still = Splash::FULL..Splash::FULL + 0.3;
            let waited = self.look.born.elapsed().as_secs_f32() > 4.5;
            if still.contains(&t) && !waited && (!self.loaded || self.prepare_ahead()) {
                if let Some(sp) = &mut self.splash {
                    sp.t = Splash::FULL;
                }
            }
        }
        if let Some(sp) = self.splash.take_if(|sp| sp.t >= sp.length()) {
            splash = true;
            if let Some(exit) = sp.end {
                self.halt(exit);
            }
        }
        let a = self.drawer.tick() | self.tick_home();
        let b = self.win.tick();
        let c = self.qs.tick();
        let mut e = false;
        if !self.loaded && (settings::ready() || self.look.born.elapsed().as_secs() > 15) {
            self.load();
            e = true;
        }
        if self.clock_app.alarm() == Some(Duration::ZERO) {
            self.clock_app.finish();
            if self.off {
                self.wake();
            }
            self.announce(APPS[CLOCK].1, "Temporizador", Kind::Text("Terminou".into()));
            self.island.hold(Duration::from_secs(20));
            (self.win_l, e) = (None, true);
        }
        e |= self.tick_turn() | self.check_vault();
        if self.files.tick(spring::dt()) && self.app == FILES && self.win.pos > 0.0 && self.turn.is_none() {
            self.spare = self.win_l.take().or(self.spare.take());
            e = true;
        }
        let seen = self.app == GALLERY && self.win.pos > 0.0 && !self.off;
        let news = self.gallery.tick(spring::dt(), seen);
        if news != gallery::News::None && seen && self.turn.is_none() {
            if news == gallery::News::Page {
                self.spare = self.win_l.take().or(self.spare.take());
            }
            e = true;
        }
        if let Some((lock, home)) = self.gallery.hung() {
            if lock {
                self.prefs.wall_lock = wall::PHOTO_LOCK;
            }
            if home {
                self.prefs.wall_home = wall::PHOTO_HOME;
            }
            self.prefs.save();
            self.prefs.apply();
            wall::forget_photos();
            self.forget_all();
            e = true;
        }
        if seen && self.looked.elapsed() > Duration::from_secs(2) {
            self.looked = Instant::now();
            if self.gallery.look() {
                (self.win_l, e) = (None, true);
            }
        }
        if let Some(b) = &mut self.bubble {
            e |= b.tick();
            if b.over() || self.off || self.lock.open {
                (self.bubble, e) = (None, true);
            }
        }
        if self.clock_left() == Some(Duration::ZERO) {
            self.spare = self.win_l.take();
            e = true;
        }
        let wait = self.pin.wait().map(|d| d.as_secs());
        if wait != self.pin_wait {
            (self.pin_wait, self.pad_l, e) = (wait, None, true);
        }
        // Fechar o teclado, ou deixar apagar o ecrã, é desistir de sair
        if (!self.pad.open || self.off) && self.leaving.take().is_some() {
            self.pad_l = None;
        }
        if !self.lock.open && self.lock.pos <= 0.0 && self.pad.open {
            self.pad.go(false);
            self.pad.drag(0.0);
        }
        let show = self.press.as_ref().is_some_and(|p| p.hit == Hit::Pill) || self.pill_left() != Some(Duration::ZERO);
        if show != self.pill.open {
            self.pill.go(show);
        }
        if self.press.is_none() {
            // O toque pode perder-se, por exemplo ao apagar o ecrã
            self.spark.leave();
        self.aurora.leave();
            self.charm.leave();
        }
        self.check_charm();
        if let Some((_, since)) = &self.menu_was {
            self.swap = ease((since.elapsed().as_secs_f32() / SWAP).min(1.0));
            if self.swap >= 1.0 {
                self.menu_was = None;
            }
            e = true;
        }
        // Enquanto a aurora abre o ecrã, as ondas não param
        let waving = self.prefs.gesture == AURORA && (self.lock.anim.is_some() || self.pad.anim.is_some());
        let d = e | self.charm.tick() | self.spark.tick() | self.aurora.tick(waving) | self.pill.tick() | self.pad.tick() | self.lock.tick() | self.menu.tick() | self.rec.tick() | self.recents.tick() | self.island.tick() | self.back.tick();
        // Tapada pela app que se escolheu, a multitarefa já não faz falta
        if self.win.anim.is_none() && self.press.is_none() {
            self.recents.set_ghost(None);
        }
        if let Some(app) = self.recents.take_thrown() {
            self.close_app(app);
        }
        let icons = !self.off && self.animate_icons();
        if self.win.open && self.win.pos >= 1.0 && self.rec.open {
            self.rec.go(false);
            self.rec.drag(0.0);
        }
        !self.off && (ring || glow || gone || night || typed || icons || splash || a || b || c || d || minute || self.home.stale() && self.lock.pos < 1.0 && !self.win.covers())
    }

    /// Tempo até a barra de gestos se esconder; None fora das apps.
    fn pill_left(&self) -> Option<Duration> {
        let inside = self.win.open && !self.lock.open && !self.qs.open && !self.off;
        inside.then(|| PILL_STAY.saturating_sub(self.touched.elapsed()))
    }

    /// Captura do ecrã a um terço do tamanho, em PPM (comando "screen").
    fn capture(&mut self) -> std::io::Result<()> {
        self.prepare();
        save_shot(self.w, self.hpx, |y, row| self.paint_row(y, row))
    }

    /// Quando o relógio à vista precisa de novo desenho.
    fn clock_left(&self) -> Option<Duration> {
        let seen = self.win.open && self.win.anim.is_none() && self.turn.is_none() && !self.off && !self.lock.open;
        let every = match self.app {
            CLOCK => self.clock_app.refresh(),
            SETTINGS => self.prefs_app.refresh(),
            _ => None,
        };
        every.filter(|_| seen).map(|r| r.saturating_sub(self.clock_drawn.elapsed()))
    }

    /// Página animada à vista: cada quadro conta.
    fn telling(&self) -> bool {
        self.app == SETTINGS && self.prefs_app.moving() && self.clock_left().is_some()
    }

    /// Quanto falta para se adiantar trabalho escondido. Com uma app a tapar o
    /// ecrã nada disso se vê, e fazê-lo entre dois toques só os atrasava.
    fn settle(&self) -> Option<Duration> {
        Duration::from_millis(700).checked_sub(self.active.elapsed()).filter(|_| self.win.covers() && self.splash.is_none())
    }

    fn animating(&self) -> bool {
        self.telling() || self.vault_busy() || self.app == FILES && self.files.moving() || self.app == GALLERY && self.gallery.moving() || self.bubble.as_ref().is_some_and(|b| b.show.moving || !b.down) || self.turn.as_ref().is_some_and(|t| !t.held) || self.menu_due.is_some() || self.home_moving() || self.holding() || self.spark.moving() || self.aurora.moving() || self.charm.moving() || self.pad.anim.is_some() || self.pill.anim.is_some() || self.splash.is_some() || self.closing.is_some() || self.lit.is_some() || self.drawer.anim.is_some() || self.win.anim.is_some() || self.qs.anim.is_some() || self.lock.anim.is_some() || self.menu.anim.is_some() || self.menu_was.is_some()
            || self.rec.anim.is_some() || self.recents.moving() || self.look.moving || self.island.moving() || !self.back.out.still()
    }
}

static DEMO: AtomicBool = AtomicBool::new(false);
static CAPTURE: AtomicBool = AtomicBool::new(false);
extern "C" fn on_capture(_: libc::c_int) {
    CAPTURE.store(true, Ordering::Relaxed);
}
extern "C" fn on_demo(_: libc::c_int) {
    DEMO.store(true, Ordering::Relaxed);
}

/// Mede os quadros de uma sequência seguida e guarda o resumo em
/// /tmp/desempenho (comando "bench" do shell).
#[derive(Default)]
struct Stats {
    frames: Vec<f32>,
    summary: String,
}

impl Stats {
    fn finish(&mut self) {
        if self.frames.len() >= 5 {
            self.frames.sort_by(f32::total_cmp);
            let n = self.frames.len();
            let avg = self.frames.iter().sum::<f32>() / n as f32;
            self.summary += &format!(
                "{n} quadros: média {avg:.1} ms, 95% até {:.1} ms, pior {:.1} ms\n",
                self.frames[n * 95 / 100], self.frames[n - 1]
            );
            let lines: Vec<&str> = self.summary.lines().collect();
            self.summary = lines[lines.len().saturating_sub(12)..].join("\n") + "\n";
            let _ = std::fs::write("/tmp/desempenho", &self.summary);
        }
        self.frames.clear();
    }
}

/// Mede cada animação, quadro a quadro, sem mexer em nada do que está guardado.
fn bench(ui: &mut Ui, screen: &mut display::Display) {
    const N: usize = 20;
    let home = (ui.prefs.home.clone(), ui.prefs.launcher);
    let keep = (ui.prefs.gesture, ui.lock.pos, ui.lock.open, ui.drawer.pos, ui.qs.pos, ui.eye);
    let mut out = String::from("cena        pintar + mostrar, ms; pior\n");
    let scenes = ["ola", "festa", "opcao", "troca", "desfaz", "parado", "pagina", "orbita", "pasta", "arranque:1", "arranque:3", "arranque:8", "lista", "painel", "lua", "abre:0", "abre:3", "abre:5", "abre:6", "abre:10", "dedo:6", "dedo:7", "dedo:9", "dedo:11", "abre:12", "dedo:12", "foto:0", "foto:1", "grelha:0", "grelha:1", "janela", "botao", "menu", "cod:0", "cod:1", "cod:6", "cod:11"];
    for name in scenes {
        let mut line = format!("{name:9}");
        let (mut paint, mut show, mut worst) = (0.0, 0.0, 0f32);
        let mut still = 0;
        let (kind, g) = name.split_once(':').unwrap_or((name, "0"));
        ui.prefs.gesture = g.parse().unwrap_or(0);
        ui.lock_l = None;
        ui.demo_home(kind);
        let story = matches!(kind, "ola" | "festa" | "opcao" | "troca" | "desfaz");
        if story {
            ui.app = SETTINGS;
            ui.prefs_app.demo(kind);
            ui.win.show();
        }
        for i in 0..=N {
            let k = i as f32 / N as f32;
            (ui.lock.pos, ui.drawer.pos, ui.qs.pos, ui.pad.pos, ui.menu.pos) = (0.0, 0.0, 0.0, 0.0, 0.0);
            match kind {
                "lua" => {
                    let mut sp = Splash::new(None);
                    sp.t = sp.length() - 0.4 * (1.0 - k);
                    (ui.lock.pos, ui.splash) = (1.0, Some(sp));
                }
                "ola" | "festa" => ui.spare = ui.win_l.take(),
                "opcao" => ui.forget_all(),
                "troca" | "desfaz" => match &mut ui.turn {
                    Some(t) => t.flow.x = (t.flow.x + 0.04) % 1.0,
                    None => {
                        let old = Pixmap::new(ui.w as u32, ui.hpx as u32).expect("tamanho inválido");
                        let way = if kind == "troca" { Way::Ahead } else { Way::Fade };
                        ui.turn = Some(Turn::new(old, way, 0.3, SETTINGS));
                    }
                },
                "pagina" | "orbita" | "pasta" => ui.demo_step(kind, k),
                "arranque" => {
                    let mut sp = Splash::new(None);
                    (sp.t, sp.style) = (1.4 * k, g.parse().unwrap_or(0));
                    (ui.lock.pos, ui.splash) = (1.0, Some(sp));
                }
                "lista" => ui.drawer.pos = k,
                "painel" => ui.qs.pos = k,
                // 0 desenha a página inteira a cada passo; 1 é como se usa
                "foto" | "grelha" => {
                    if i == 0 {
                        ui.gallery.demo(kind == "foto");
                        (ui.app, ui.win_l) = (GALLERY, None);
                        ui.win.show();
                    }
                    ui.gallery.demo_step(k);
                    if g == "0" {
                        ui.spare = ui.win_l.take().or(ui.spare.take());
                    }
                }
                "janela" => {
                    ui.win.drag(0.0, -250.0 * k, [66.0, 100.0, 258.0, ui.h * 0.66, 1.0]);
                    ui.app = CLOCK;
                }
                "abre" => (ui.lock.pos, ui.eye) = (1.0 - k, (195.0, 500.0)),
                "menu" => ui.menu.pos = k,
                "botao" => (ui.qs.pos, ui.qs_l, ui.look.on[3].x) = (1.0, None, k),
                "cod" => (ui.lock.pos, ui.pad.pos, ui.eye) = (1.0, k, (195.0, 500.0)),
                "dedo" => {
                    ui.lock.pos = 1.0;
                    let p = (120.0 + 150.0 * k, 480.0 + 60.0 * k);
                    ui.shine(p);
                    ui.spark.tick();
                    ui.aurora.tick(false);
                    ui.charm.stroke((120.0, 480.0), p, p);
                }
                _ => {}
            }
            let t = Instant::now();
            ui.prepare();
            let ready = t.elapsed().as_secs_f32() * 1e3;
            if screen.present(|y, line| ui.paint_row(y, line)).is_err() {
                return;
            }
            // O primeiro só prepara as camadas
            if i > 0 {
                let (p, s) = (ready + screen.cost.0, screen.cost.1);
                still += (s == 0.0) as usize;
                (paint, show, worst) = (paint + p, show + s, worst.max(p + s));
            }
            std::thread::sleep(Duration::from_millis(4));
        }
        ui.gallery = gallery::Gallery::default();
        if story || matches!(kind, "janela" | "foto" | "grelha") {
            ui.turn = None;
            (ui.app, ui.win, ui.win_l) = (0, window::Window::new(ui.h), None);
            ui.prefs_app.open();
        }
        ui.spark.leave();
        ui.aurora = aurora::Aurora::new();
        ui.splash = None;
        line += &format!("  {:5.1} +{:4.1}; {:4.1}", paint / N as f32, show / N as f32, worst);
        // Sem nada de novo no ecrã, os tempos não medem nada
        if still >= N / 2 {
            line += &format!("  parada={still}/{N}");
        }
        out += &(line + "\n");
        for _ in 0..80 {
            ui.spark.tick();
            std::thread::sleep(Duration::from_millis(1));
        }
    }
    (ui.prefs.gesture, ui.lock.pos, ui.lock.open, ui.drawer.pos, ui.qs.pos, ui.eye) = keep;
    (ui.pad.pos, ui.menu.pos) = (0.0, 0.0);
    (ui.prefs.home, ui.prefs.launcher) = home;
    ui.demo_home("");
    ui.charm.clear();
    ui.lock_l = None;
    #[cfg(target_arch = "aarch64")]
    {
        // Uma soma por ciclo: dá a velocidade a que o processador corre
        let (t, mut n) = (Instant::now(), 50_000_000u64);
        unsafe { std::arch::asm!("2: subs {n}, {n}, #1", "b.ne 2b", n = inout(reg) n) };
        let _ = n;
        out += &format!("processador: {:.0} MHz\n", 50.0 / t.elapsed().as_secs_f32());
    }
    let _ = std::fs::write("/tmp/medidas", out);
}

fn main() {
    hw::use_fast_cores();
    unsafe { libc::signal(libc::SIGUSR1, on_demo as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    unsafe { libc::signal(libc::SIGUSR2, on_capture as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    // O init troca o controlador do ecrã ao arrancar: abri-lo antes disso era
    // ficar agarrado ao antigo
    let since = Instant::now();
    while !std::fs::exists("/run/ecra-pronto").unwrap_or(false) && since.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut screen = loop {
        match display::Display::open() {
            Ok(d) => break d,
            Err(e) => {
                eprintln!("[ui] sem tela: {e}");
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    };
    let mut ui = Ui::new(screen.w, screen.h);
    ui.battery = ui.meter.read();
    ui.check_wifi();
    ui.check_bt();
    let mut wifi_checked = Instant::now();
    let mut input = input::Input::default();
    input.scan();
    if charge::wanted() {
        charge::run(&mut ui, &mut screen, &mut input);
    }
    ui.light.set(Some(ui.bright));
    // Só no arranque: se a interface reiniciar, abre logo
    if std::fs::File::create_new("/run/lunar-ui").is_ok() {
        ui.splash = Some(Splash::new(None));
    }
    let mut stats = Stats::default();
    let mut scanned = Instant::now();
    let mut redraw = true;
    let mut first = true;
    let mut moving = false;
    loop {
        let started = Instant::now();
        // Sem ecrã a marcar o ritmo (emulador) cada quadro demora muito mais
        spring::beat(moving, if screen.paced() { 2.0 } else { 8.0 });
        // Troca a app aberta: só mede com todas fechadas
        if DEMO.swap(false, Ordering::Relaxed) && !ui.win.open {
            bench(&mut ui, &mut screen);
            redraw = true;
        }
        if screen.on == ui.off {
            screen.power(!ui.off);
            // A animação de acender conta a partir de se ver alguma coisa
            ui.lit = ui.lit.map(|_| Instant::now());
        }
        let shown = ui.tick() || redraw;
        if shown {
            ui.prepare();
            if let Err(e) = screen.present(|y, line| ui.paint_row(y, line)) {
                eprintln!("[ui] erro ao mostrar o quadro: {e}");
                std::process::exit(1);
            }
            if first {
                println!("[ui] pronta em {}x{}", screen.w, screen.h);
                first = false;
            }
            stats.frames.push(started.elapsed().as_secs_f32() * 1000.0);
        }
        if ui.shot.is_some_and(|t| t <= Instant::now()) {
            ui.shot = None;
            ui.take_shot();
        }
        if CAPTURE.swap(false, Ordering::Relaxed) {
            if let Err(e) = ui.capture() {
                eprintln!("[ui] captura: {e}");
            }
        }
        moving = ui.animating();
        // O ritmo é o do ecrã: espera que ele mostre este quadro e só depois
        // lê o dedo, para o seguinte sair com a posição mais recente
        let paced = (moving || ui.press.is_some()) && screen.settle();
        let wait = if paced && moving || screen.on == ui.off {
            // Mal a imagem fica preta, o painel desliga-se sem esperar por nada
            Duration::ZERO
        } else if moving || input.steering() {
            FRAME.saturating_sub(started.elapsed())
        } else if ui.press.is_none() && ui.settle().is_none() && ui.prepare_ahead() {
            stats.finish();
            Duration::ZERO
        } else {
            if ui.press.is_none() {
                stats.finish();
            }
            let w = ui.clock.next.min(if ui.off { RESCAN } else { WIFI_CHECK });
            let w = ui.power.map_or(w, |(at, _)| w.min(POWER_HOLD.saturating_sub(at.elapsed())));
            let w = ui.repeat.map_or(w, |(_, at)| w.min(at.saturating_duration_since(Instant::now())));
            let keys = ui.volume_key.map(|(_, at)| at.saturating_duration_since(Instant::now()));
            [ui.settle(), ui.long_press_left(), ui.nap_left(), ui.cursor_left().filter(|_| ui.press.is_none()), ui.pin.fade(), ui.prefs_app.glow(), ui.idle_left().map(|l| if l > DIM { l - DIM } else { l }), ui.rest_left(), ui.island.left(), keys, ui.clock_left(), ui.shot.map(|t| t.saturating_duration_since(Instant::now())), ui.clock_app.alarm(), ui.files.busy().then_some(Duration::from_millis(60)), ui.gallery.busy().then_some(Duration::from_millis(16)), ui.pill_left().filter(|l| !l.is_zero())].into_iter().flatten().fold(w, Duration::min)
        };
        if ui.nap_left() == Some(Duration::ZERO) {
            ui.nap();
        }
        let mut fds = input.fds();
        fds.extend(ui.term.fd());
        unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, wait.as_micros().div_ceil(1000) as i32) };
        input.layout = ui.prefs.keys;
        let events = input.read();
        redraw = !events.is_empty();
        for e in events {
            ui.event(e);
        }
        redraw |= ui.check_term();
        if wifi_checked.elapsed() >= WIFI_CHECK {
            wifi_checked = Instant::now();
            redraw |= ui.check_wifi();
            redraw |= ui.check_bt();
            redraw |= ui.check_cell();
            let b = ui.meter.read();
            if b != ui.battery {
                ui.set_battery(b);
                redraw = true;
            }
        }
        if scanned.elapsed() >= RESCAN {
            input.scan();
            scanned = Instant::now();
        }
    }
}
