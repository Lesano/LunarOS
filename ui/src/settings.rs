//! Definições guardadas em /data e a app que as muda.

use crate::apps::{title, Act, View};
use crate::draw::Weight::*;
use crate::cat::Cat;
use crate::pin::{Entry, Job, Pad, KINDS};
use crate::{boot, hardware, home, lang, panel, setup, story, about, battery, face, hw, look, theme, wall, BG, FG, MUTED, SURFACE};
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const PATH: &str = "/data/definicoes";
pub const ALWAYS: u8 = 1;
pub const NEVER: u8 = 2;
/// Altura de uma linha da página principal
const ROW: f32 = 63.0;
const READY: &str = "/run/dados";

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    /// Lugares em lang::NAMES e em lang::ZONES
    pub lang: u8,
    pub zone: u8,
    /// A preparação da primeira vez já foi feita
    pub done: bool,
    pub light: bool,
    pub icon: u8,
    pub clock: u8,
    pub shape: u8,
    pub accent: u8,
    /// Transparência dos ícones e dos menus
    pub tiles: u8,
    pub menu: u8,
    /// Fundos do bloqueio e do início
    pub wall_lock: u8,
    pub wall_home: u8,
    /// Relógio do bloqueio: estilo, tamanho e lugar
    pub face: u8,
    pub size: u8,
    pub place: u8,
    /// Estilo da bateria e se mostra o número
    pub battery: u8,
    pub percent: bool,
    /// Barra de estado: quando mostra a hora, o Wi-Fi, os avisos, e se usa a
    /// cor de destaque
    pub hour: u8,
    pub bar_wifi: bool,
    /// 4, 5… ao lado do ícone do Wi-Fi
    pub era: bool,
    pub notices: bool,
    pub tint: bool,
    /// Nomes por baixo dos ícones
    pub labels: bool,
    pub vibrate: bool,
    /// Um bit por grupo de SOUNDS
    pub sounds: u8,
    /// Lugar em panel::MODES: som, vibração ou silêncio
    pub mode: u8,
    /// Botões das definições rápidas, por ordem, e se são grandes
    pub panel: panel::Tiles,
    pub qs_sliders: u8,
    pub qs_shape: u8,
    pub qs_names: bool,
    /// Barras por cima dos botões
    pub qs_up: bool,
    /// Forma do código em `pin`, quantos toques tem, e se baralha os números
    pub code: u8,
    pub taps: u8,
    pub shuffle: bool,
    /// Não mostrar toques, números e desenho ao desbloquear
    pub hide: bool,
    /// Esquema do teclado externo
    pub keys: u8,
    /// Lugar em GESTURES
    pub gesture: u8,
    /// Lugar em SLEEP e em LOCK
    pub sleep: u8,
    pub lock: u8,
    /// Modo de voo: 0 desligado; senão 1, mais 2 se o Wi-Fi estava ligado e 4
    /// se era o Bluetooth
    pub plane: u8,
    /// Apps, pastas e widgets do início, e o estilo dele
    pub home: home::Grid,
    pub launcher: u8,
    /// Relógio do início: 0 o dele, 1 igual ao do bloqueio, daí para cima um estilo
    pub home_face: u8,
    /// Lugar em boot::STYLES
    pub boot: u8,
    pub bright: f32,
    /// Passo do volume, de 0 a 16
    pub volume: u8,
    /// Sal e resumo do PIN, nunca o próprio PIN
    pub pin: Option<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self { lang: 0, zone: 0, done: false, light: false, icon: 0, clock: 0, shape: 0, accent: 0, tiles: 0, menu: 0, wall_lock: 0, wall_home: 0, face: 0, size: 1, place: 0, battery: 0, percent: true, hour: 0, bar_wifi: true, era: true, notices: true, tint: false, labels: true, vibrate: true, sounds: 0b111011, mode: 0, panel: panel::default(), qs_sliders: 0, qs_shape: 0, qs_names: true, qs_up: false, code: 0, taps: 0, shuffle: false, hide: true, keys: 0, gesture: 0, sleep: 2, lock: 0, plane: 0, home: home::Grid::default(), launcher: 0, home_face: 0, boot: 0, bright: 0.7, volume: 8, pin: None }
    }
}

/// O serviço de dados já terminou de abrir a partição?
pub fn ready() -> bool {
    fs::exists(READY).unwrap_or(false)
}

/// A partição está aberta e aceita ficheiros.
pub fn storage() -> bool {
    fs::read_to_string(READY).is_ok_and(|t| t.trim() == "ok")
}

/// Onde fica uma coisa do utilizador. Sem armazenamento, em memória: perde-se
/// ao desligar, mas as apps funcionam.
pub fn place(name: &str) -> PathBuf {
    if storage() { lunar_vault::path(name).into() } else { PathBuf::from("/run").join(name) }
}

/// Grava de uma vez: um corte de energia deixa o ficheiro antigo ou o novo.
pub fn write(path: &str, text: &str) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = format!("{path}.novo");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    fs::rename(tmp, path)
}

/// Número menor que `end`; o resto, vindo de um ficheiro estragado, é `other`.
fn upto(v: &str, end: u8, other: u8) -> u8 {
    v.parse().ok().filter(|&n| n < end).unwrap_or(other)
}

/// Grupos de sons do sistema, pela ordem dos bits em `sounds`.
pub const SOUNDS: [(&str, &str); 6] = [
    ("Bloquear e desbloquear", "Cada forma de desbloquear tem o seu som"),
    ("Carregador", "Ao ligar e ao tirar o cabo"),
    ("Teclas", "Um toque leve ao escrever"),
    ("Gatinho", "Ronrona enquanto lhe fazes festas"),
    ("Mexer no bloqueio", "Na Água, nos Raios de luz e nas Cores"),
    ("Ao ligar", "A lua a nascer, quando o telemóvel arranca"),
];

/// Nome, explicação, frase no bloqueio e desenho.
pub const GESTURES: [(&str, &str, &str, &str); 13] = [
    ("Subir", "Desliza para cima: o relógio sobe com o dedo", "Desliza para cima para desbloquear", "M12 20V5M6 11l6-6 6 6"),
    ("Para o lado", "Desliza para a esquerda ou para a direita", "Desliza para o lado para desbloquear", "M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4"),
    ("Pressionar", "Segura o dedo até o círculo encher e abrir", "Mantém o dedo no ecrã para desbloquear", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 14a2 2 0 1 0 0-4 2 2 0 0 0 0 4z"),
    ("Círculo", "Arrasta e vês logo o que está por baixo", "Arrasta em qualquer direção", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM9 15l6-6M10.5 9H15v4.5"),
    ("Dois toques", "Toca duas vezes seguidas", "Toca duas vezes para desbloquear", "M9 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM15 8a4 4 0 0 1 0 8"),
    ("Aproximar", "O ecrã cresce com o dedo e desaparece", "Arrasta para aproximar", "M9 3H3v6M15 3h6v6M9 21H3v-6M15 21h6v-6"),
    ("Raios de luz", "Um sol segue o dedo e abre em luz", "Arrasta a luz para desbloquear", "M12 16a4 4 0 1 0 0-8 4 4 0 0 0 0 8zM12 2v2.5M12 19.5V22M2 12h2.5M19.5 12H22M5 5l1.7 1.7M17.3 17.3L19 19M19 5l-1.7 1.7M6.7 17.3L5 19"),
    ("Cores", "Bolhas de cor por onde o dedo passa", "Arrasta para espalhar as cores", "M9 13a5 5 0 1 0 0-10 5 5 0 0 0 0 10zM16.5 17a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM8.5 21a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5z"),
    ("Lua", "Arrasta e a lua enche; cheia, abre", "Enche a lua", "M20 14.5A8.5 8.5 0 0 1 9.5 4 8.5 8.5 0 1 0 20 14.5z"),
    ("Água", "O ecrã ondula debaixo do dedo", "Arrasta pela água", "M12 3c4 5 6 7.5 6 11a6 6 0 0 1-12 0c0-3.5 2-6 6-11z"),
    ("Fecho", "Puxa para baixo e o ecrã abre ao meio", "Puxa o fecho para baixo", "M5 3l7 9 7-9M12 12v9M10 15h4M10 18h4"),
    ("Gatinho", "Faz-lhe festas até ele te deixar entrar", "Faz festas ao gatinho", "M5 20V5l4 4h6l4-4v15zM9 13.5v.5M15 13.5v.5M10.5 17c.8.7 2.2.7 3 0"),
    ("Aurora", "Cortinas de luz do norte seguem o dedo", "Acende a aurora", "M4 19V9M8 17V5M12 19V8M16 16V4M20 18V9M3 21c4-2 6 1 9 0s6-2 9 0"),
];

/// Tempo sem tocar até o ecrã se apagar, e daí até bloquear, em segundos.
const SLEEP: [(&str, u64); 5] = [("15 s", 15), ("30 s", 30), ("1 min", 60), ("5 min", 300), ("Nunca", 0)];
const LOCK: [(&str, u64); 5] = [("Logo", 0), ("5 s", 5), ("30 s", 30), ("1 min", 60), ("5 min", 300)];

impl Settings {
    pub fn sleep_after(&self) -> Option<Duration> {
        Some(SLEEP[self.sleep as usize].1).filter(|&s| s > 0).map(Duration::from_secs)
    }

    pub fn lock_after(&self) -> Duration {
        Duration::from_secs(LOCK[self.lock as usize].1)
    }

    fn parse(t: &str) -> Self {
        let mut s = Self::default();
        // Quem já tinha definições não precisa da preparação
        s.done = t.contains("claro=");
        // De antes das páginas: a doca e os widgets passam para a grelha
        let (mut dock, mut list) = (vec![5, 6, 10, 9], vec![]);
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "idioma" => s.lang = upto(v, lang::NAMES.len() as u8, 0),
                "fuso" => s.zone = upto(v, lang::ZONES.len() as u8, 0),
                "preparado" => s.done = v == "1",
                "claro" => s.light = v == "1",
                "icones" => s.icon = v.parse().unwrap_or(0),
                "relogio" => s.clock = v.parse().unwrap_or(0),
                "forma" => s.shape = v.parse().unwrap_or(0),
                "destaque" => s.accent = upto(v, theme::AUTO + 1, 0),
                "fundo_bloqueio" => s.wall_lock = upto(v, wall::ALL.len() as u8, 0),
                "fundo_inicio" => s.wall_home = upto(v, wall::ALL.len() as u8, 0),
                "mostrador" => s.face = upto(v, face::STYLES.len() as u8, 0),
                "tamanho" => s.size = upto(v, 3, 1),
                "lugar" => s.place = upto(v, 3, 0),
                "mostrador_inicio" => s.home_face = upto(v, face::STYLES.len() as u8 + 2, 0),
                "bateria" => s.battery = v.parse().ok().filter(|&b| b < battery::STYLES.len() as u8).unwrap_or(0),
                "percentagem" => s.percent = v != "0",
                "fundo_icones" => s.tiles = upto(v, 3, 0),
                "menu" => s.menu = upto(v, 3, 0),
                "hora" => s.hour = upto(v, 3, 0),
                "wifi_na_barra" => s.bar_wifi = v != "0",
                "avisos" => s.notices = v != "0",
                "barra_com_cor" => s.tint = v == "1",
                "sons" => s.sounds = v.parse().unwrap_or(0b111011),
                "vibrar" => s.vibrate = v != "0",
                // Antes só havia ligado e desligado
                "silencio" => s.mode = if v == "1" { panel::MUTE } else { 0 },
                "modo" => s.mode = upto(v, panel::MODES.len() as u8, 0),
                "painel" => s.panel = panel::parse(v),
                "painel_barras" => s.qs_sliders = upto(v, panel::SLIDERS.len() as u8, 0),
                "painel_forma" => s.qs_shape = upto(v, panel::SHAPES.len() as u8, 0),
                "painel_barras_em_cima" => s.qs_up = v == "1",
                "painel_nomes" => s.qs_names = v != "0",
                "codigo" => s.code = upto(v, KINDS.len() as u8, 0),
                "toques" => s.taps = upto(v, 11, 0),
                "baralhar" => s.shuffle = v == "1",
                "teclado" => s.keys = v.parse().ok().filter(|&k| k < 3).unwrap_or(0),
                "volume" => s.volume = v.parse().unwrap_or(8u8).min(16),
                "geracao" => s.era = v == "1",
                "esconder" => s.hide = v == "1",
                "gesto" => s.gesture = upto(v, GESTURES.len() as u8, 0),
                "apagar" => s.sleep = upto(v, SLEEP.len() as u8, 2),
                "bloquear" => s.lock = upto(v, LOCK.len() as u8, 0),
                "voo" => s.plane = upto(v, 8, 0),
                "nomes" => s.labels = v != "0",
                "widgets" => list = v.split(',').filter_map(|n| n.parse().ok()).collect(),
                "brilho" => s.bright = v.parse().unwrap_or(0.7f32).clamp(0.0, 1.0),
                "atalhos" => dock = v.split(',').filter_map(|n| n.parse().ok()).collect(),
                "estilo_inicio" => s.launcher = upto(v, home::STYLES.len() as u8, 0),
                "arranque" => s.boot = upto(v, boot::STYLES.len() as u8, 0),
                "pin" => s.pin = Some(v.to_string()),
                _ => {}
            }
        }
        // Guardado antes de haver o som de mexer, que começa ligado
        if !t.contains("som_mexer=") {
            s.sounds |= 0b10000;
        }
        // O mesmo para o som de ligar
        if !t.contains("som_ligar=") {
            s.sounds |= 0b100000;
        }
        s.home = match t.lines().find_map(|l| l.strip_prefix("inicio=")) {
            Some(v) => home::Grid::parse(v),
            None => {
                // Lixo, ou só apps que ainda não funcionam: a doca de origem
                if dock.len() != 4 || !dock.iter().any(|a| home::LIVE.contains(a)) {
                    dock = vec![5, 6, 10, 9];
                }
                home::Grid::old(&dock, &list)
            }
        };
        s
    }

    pub fn text(&self) -> String {
        // "atalhos" e "widgets" são para uma versão anterior
        let list = |l: Vec<String>| l.join(",");
        let mut t = format!(
            "claro={}\nicones={}\nrelogio={}\nforma={}\nbateria={}\npercentagem={}\nnomes={}\nvibrar={}\nwidgets={}\nbrilho={}\natalhos={}\n",
            self.light as u8, self.icon, self.clock, self.shape, self.battery, self.percent as u8, self.labels as u8, self.vibrate as u8,
            list(self.home.widgets().iter().take(4).map(u8::to_string).collect()), self.bright, list(self.home.dock().iter().map(usize::to_string).collect())
        );
        t += &format!(
            "destaque={}\nfundo_bloqueio={}\nfundo_inicio={}\nmostrador={}\ntamanho={}\nlugar={}\nhora={}\nwifi_na_barra={}\navisos={}\nbarra_com_cor={}\nfundo_icones={}\nmenu={}\nmodo={}\nvoo={}\napagar={}\nbloquear={}\ncodigo={}\ntoques={}\nbaralhar={}\ngesto={}\nesconder={}\nteclado={}\ngeracao={}\nvolume={}\nsons={}\npainel={}\npainel_barras={}\npainel_forma={}\npainel_nomes={}\npainel_barras_em_cima={}\n",
            self.accent, self.wall_lock, self.wall_home, self.face, self.size, self.place,
            self.hour, self.bar_wifi as u8, self.notices as u8, self.tint as u8, self.tiles, self.menu, self.mode, self.plane, self.sleep, self.lock,
            self.code, self.taps, self.shuffle as u8, self.gesture, self.hide as u8, self.keys, self.era as u8, self.volume, self.sounds,
            panel::text(&self.panel), self.qs_sliders, self.qs_shape, self.qs_names as u8, self.qs_up as u8
        );
        t += "som_mexer=1\nsom_ligar=1\n"; // só diz que "sons" já os conta
        t += &format!("mostrador_inicio={}\n", self.home_face);
        t += &format!("inicio={}\nestilo_inicio={}\narranque={}\n", self.home.text(), self.launcher, self.boot);
        t += &format!("idioma={}\nfuso={}\npreparado={}\n", self.lang, self.zone, self.done as u8);
        if let Some(p) = &self.pin {
            t += &format!("pin={p}\n");
        }
        t
    }

    pub fn load() -> Self {
        if !storage() {
            return Self::default();
        }
        let mut s = Self::parse(&fs::read_to_string(PATH).unwrap_or_default());
        // Quem manda no código é o cofre, não o que aqui estiver escrito
        if let Some(pad) = lunar_vault::code() {
            (s.code, s.taps) = pad;
            s.pin = Some(crate::pin::VAULT.into());
        } else if s.pin.as_deref() == Some(crate::pin::VAULT) {
            s.pin = None;
        }
        s
    }

    pub fn save(&self) {
        if storage() {
            if let Err(e) = write(PATH, &self.text()) {
                eprintln!("[ui] definições: {e}");
            }
        }
    }

    /// Cor dos ícones da barra de estado.
    pub fn bar_ink(&self) -> u32 {
        if self.tint { theme::accent() } else { FG }
    }

    pub fn apply(&self) {
        theme::set(self);
    }
}

#[derive(Clone, PartialEq, Default)]
pub enum Step {
    #[default]
    None,
    Look,
    Wall,
    Face,
    Colors,
    Icons,
    Bar,
    Battery,
    Safe,
    About,
    Mobile,
    Cat,
    Code,
    Gesture,
    Sound,
    Hardware,
    Region,
    /// Página da preparação, entre a lua que recebe e o gatinho do fim
    Welcome,
    Setup(u8),
    Party,
    Panel,
    /// Confirma o código actual antes de o trocar por outra forma ou tirar
    Check(Option<u8>),
    New,
    Repeat(String),
    HomeFace,
    Launcher,
    Boot,
    /// O que a reposição apaga, e o código que a autoriza
    Reset,
    Prove,
}

#[derive(Default)]
pub struct App {
    step: Step,
    pad: Pad,
    editor: panel::Editor,
    /// A lanterna está acesa, para a página do hardware
    pub lamp: bool,
    /// Rede em uso, para a preparação
    pub network: Option<String>,
    /// Página da preparação a que se volta depois de pôr o código
    guide: Option<u8>,
    /// Onde pôr o fundo: 0 os dois, 1 bloqueio, 2 início
    target: u8,
    /// Toques seguidos no cartão do LunarOS
    knocks: u8,
    /// Já deu o código para repor o telemóvel
    proven: bool,
    /// Código atual, para o cofre o deixar trocar
    old: String,
    /// O cofre a trocar o código: o que fica nas definições se correr bem
    job: Option<(Job, Option<(u8, u8)>)>,
    /// Começo da amostra da animação ao ligar
    since: Option<Instant>,
    /// Primeiro toque em "Apagar tudo"
    armed: Option<Instant>,
    /// Segundo toque: é para apagar mesmo
    pub wipe: bool,
    pub cell: crate::cell::Page,
    cat: Option<Cat>,
    welcome: Option<story::Welcome>,
    party: Option<story::Party>,
}

impl App {
    pub fn open(&mut self) {
        (self.step, self.guide, self.welcome, self.party) = (Step::None, None, None, None);
    }

    /// Primeiro arranque: começa pela lua.
    pub fn welcome(&mut self) {
        self.guide(0);
        self.welcome = Some(story::Welcome::new());
        self.go(Step::Welcome);
    }

    /// A lua do logótipo ainda está no ecrã.
    pub fn hold(&mut self) {
        if let Some(w) = &mut self.welcome {
            w.hold();
        }
    }

    /// O gatinho do fim está no ecrã?
    pub fn party(&self) -> bool {
        self.step == Step::Party
    }

    /// Já pediu para puxar a barra?
    pub fn teaching(&self) -> bool {
        self.party() && self.party.as_ref().is_some_and(|p| p.teaching())
    }

    /// Passa à página seguinte quando a história acaba; devolve se há
    /// página nova, e se a festa acabou por falta de resposta.
    pub fn advance(&mut self) -> (bool, bool) {
        let turned = self.step == Step::Welcome && self.welcome.as_ref().is_none_or(|w| w.over());
        if turned {
            self.welcome = None;
            self.guide(0);
        }
        (turned, self.party() && self.party.as_ref().is_none_or(|p| p.over()))
    }

    /// Abre a preparação numa página.
    pub fn guide(&mut self, page: u8) {
        self.guide = Some(page);
        self.go(Step::Setup(page));
    }

    pub fn guiding(&self) -> bool {
        self.guide.is_some()
    }

    /// Está na página das redes da preparação?
    pub fn choosing_net(&self) -> bool {
        self.step == Step::Setup(setup::WIFI)
    }

    #[cfg(test)]
    fn page(&self) -> Option<u8> {
        if let Step::Setup(p) = self.step { Some(p) } else { None }
    }

    /// Para onde se vai depois de mexer no código.
    fn code_page(&self) -> Step {
        self.guide.map_or(Step::Code, Step::Setup)
    }

    /// Lugar da página: as mais fundas entram pela direita. O último é o das
    /// histórias, que não deslizam.
    pub fn place(&self) -> (u8, u8, bool) {
        match &self.step {
            Step::None => (0, 0, false),
            Step::Welcome => (0, 1, true),
            Step::Look | Step::Battery | Step::Safe | Step::Sound | Step::Hardware | Step::Region | Step::About | Step::Mobile => (1, 0, false),
            Step::Setup(p) => (2, *p, false),
            Step::Cat => (3, 0, true),
            Step::Party => (3, 1, true),
            Step::Check(_) | Step::Prove | Step::HomeFace => (4, 0, false),
            Step::New => (4, 1, false),
            Step::Repeat(_) => (4, 2, false),
            _ => (3, 2, false),
        }
    }

    /// A página onde está, se voltar dela for só navegar e se puder desfazer.
    pub fn peek(&self) -> Option<Step> {
        let plain = matches!(
            self.step,
            Step::Look | Step::Battery | Step::Safe | Step::Sound | Step::Hardware | Step::Region | Step::About | Step::Mobile | Step::Wall | Step::Face
                | Step::Colors | Step::Icons | Step::Bar | Step::Panel | Step::Launcher | Step::HomeFace | Step::Boot | Step::Code | Step::Gesture | Step::Reset
        );
        plain.then(|| self.step.clone())
    }

    pub fn restore(&mut self, step: Step) {
        self.step = step;
    }

    /// Página animada, que muda a cada quadro.
    pub fn moving(&self) -> bool {
        self.fills() || self.step == Step::Boot
    }

    /// A página enche o fundo por si?
    pub fn fills(&self) -> bool {
        matches!(self.step, Step::Cat | Step::Welcome | Step::Party)
    }

    /// Põe à vista a cena `kind` da medição da fluidez.
    pub fn demo(&mut self, kind: &str) {
        match kind {
            "ola" => self.welcome(),
            "festa" => {
                self.party = Some(story::Party::new());
                self.go(Step::Party);
            }
            _ => self.guide(0),
        }
    }

    /// De quanto em quanto tempo a página se redesenha sozinha.
    pub fn refresh(&self) -> Option<Duration> {
        match self.step {
            Step::About | Step::Hardware | Step::Reset => Some(Duration::from_secs(1)),
            Step::Setup(1) => Some(Duration::from_secs(10)),
            Step::Battery => Some(Duration::from_secs(2)),
            _ if self.moving() => Some(Duration::from_millis(12)),
            _ => None,
        }
    }

    fn go(&mut self, step: Step) {
        self.pad.clear();
        self.step = step;
    }

    /// Devolve se as definições mudaram.
    pub fn act(&mut self, a: Act, s: &mut Settings) -> bool {
        if self.changing() {
            // São um ou dois segundos: sair a meio era ficar sem saber se pegou
            return false;
        }
        match a {
            Act::Light => s.light = !s.light,
            Act::Icon(i) => s.icon = i,
            Act::Clock(i) => s.clock = i,
            Act::Shape(i) => s.shape = i,
            Act::LookPage => self.go(Step::Look),
            Act::WallPage => self.go(Step::Wall),
            Act::FacePage => self.go(Step::Face),
            Act::ColorPage => self.go(Step::Colors),
            Act::Tiles(i) => s.tiles = i,
            Act::Menu(i) => s.menu = i,
            Act::BarPage => self.go(Step::Bar),
            Act::Hour(i) => s.hour = i,
            Act::BarWifi(i) => (s.bar_wifi, s.era) = (i < 2, i == 0),
            Act::Notices => s.notices = !s.notices,
            Act::Tint => s.tint = !s.tint,
            Act::IconPage => self.go(Step::Icons),
            Act::Target(i) => self.target = i,
            Act::Wall(i) => {
                if self.target != 2 {
                    s.wall_lock = i;
                }
                if self.target != 1 {
                    s.wall_home = i;
                }
            }
            // O interruptor "igual ao fundo" volta à cor normal ao desligar
            Act::Accent(theme::AUTO) if s.accent == theme::AUTO => s.accent = 0,
            Act::Accent(i) => s.accent = i,
            Act::Face(i) => s.face = i,
            Act::HomeFacePage => self.go(Step::HomeFace),
            Act::HomeFace(i) => s.home_face = i,
            Act::Size(i) => s.size = i,
            Act::Place(i) => s.place = i,
            Act::AboutPage => {
                self.knocks = 0;
                self.go(Step::About);
            }
            Act::Secret => {
                self.knocks += 1;
                if self.knocks >= 7 {
                    self.cat = Some(Cat::new());
                    self.knocks = 0;
                    self.go(Step::Cat);
                }
                return false;
            }
            Act::Pet => {
                if let Some(p) = &mut self.party {
                    p.pet();
                }
                if let Some(c) = &mut self.cat {
                    c.pet();
                }
                return false;
            }
            Act::Sleep(i) => s.sleep = i,
            Act::LockAfter(i) => s.lock = i,
            Act::SafePage => self.go(Step::Safe),
            Act::BatteryPage => self.go(Step::Battery),
            Act::Battery(i) => s.battery = i,
            Act::Vibrate => s.vibrate = !s.vibrate,
            Act::PanelPage => {
                self.editor.clear();
                self.go(Step::Panel);
            }
            Act::TilePick(_) | Act::TileAdd(_) | Act::TileMore | Act::TileSize | Act::TileOut | Act::TileReset | Act::QsSliders(_) | Act::QsShape(_) | Act::QsNames | Act::QsUp => {
                return self.editor.act(a, s);
            }
            Act::Mode(i) => s.mode = i,
            Act::HardwarePage => self.go(Step::Hardware),
            Act::MobilePage => {
                self.cell.open();
                self.go(Step::Mobile);
            }
            Act::Mobile => {
                self.cell.act(a);
                return false;
            }
            Act::Digit(_) if self.step == Step::Mobile => {
                self.cell.act(a);
                return false;
            }
            Act::SoundPage => self.go(Step::Sound),
            Act::Sound(i) => s.sounds ^= 1 << i,
            Act::Labels => s.labels = !s.labels,
            Act::Percent => s.percent = !s.percent,
            Act::RegionPage => self.go(Step::Region),
            Act::Lang(i) => {
                s.lang = i;
                if !s.done {
                    s.zone = lang::likely_zone(i);
                }
            }
            Act::Zone(i) => s.zone = i,
            Act::LauncherPage => self.go(Step::Launcher),
            Act::Launcher(i) => s.launcher = i,
            Act::BootPage => {
                self.since = Some(Instant::now());
                self.go(Step::Boot);
            }
            Act::Boot(i) => {
                self.since = Some(Instant::now());
                s.boot = i;
            }
            Act::ResetPage => {
                (self.proven, self.armed) = (false, None);
                self.go(Step::Reset);
            }
            // Com código, só quem o sabe pode apagar o telemóvel
            Act::Reset if !self.proven && s.pin.is_some() => {
                (self.pad.kind, self.pad.taps, self.pad.shuffle, self.pad.hide) = (s.code, s.taps, s.shuffle, s.hide);
                self.go(Step::Prove);
            }
            Act::Reset => {
                self.wipe = self.armed();
                self.armed = Some(Instant::now());
                return false;
            }
            Act::Next => match self.step {
                Step::Welcome => {
                    if let Some(w) = &mut self.welcome {
                        w.leave();
                    }
                    return false;
                }
                Step::Setup(p) if p + 1 < setup::PAGES => self.guide(p + 1),
                _ => {
                    s.done = true;
                    self.open();
                    self.party = Some(story::Party::new());
                    self.go(Step::Party);
                }
            },
            Act::Back if matches!(self.step, Step::Welcome | Step::Party) => return false,
            Act::Back if matches!(self.step, Step::Setup(_)) => match self.step {
                Step::Setup(p @ 1..) => self.guide(p - 1),
                // Da primeira vez não há para onde voltar
                _ if s.done => {
                    self.guide = None;
                    self.go(Step::Region);
                }
                _ => return false,
            },
            Act::Back => self.go(match self.step {
                Step::Look | Step::Battery | Step::Safe | Step::Sound | Step::Hardware | Step::Region | Step::About | Step::Mobile => Step::None,
                Step::Cat | Step::Reset => Step::About,
                Step::Prove => Step::Reset,
                Step::Wall | Step::Face | Step::Colors | Step::Icons | Step::Bar | Step::Panel | Step::Launcher | Step::Boot => Step::Look,
                Step::Code | Step::Gesture => Step::Safe,
                Step::HomeFace => Step::Launcher,
                _ => self.code_page(),
            }),
            Act::CodePage => self.go(Step::Code),
            Act::GesturePage => self.go(Step::Gesture),
            Act::Gesture(i) => s.gesture = i,
            Act::Shuffle => s.shuffle = !s.shuffle,
            Act::HideCode => s.hide = !s.hide,
            Act::PinSet(k) => self.ask(Some(k), s),
            Act::PinRemove => self.ask(None, s),
            Act::Digit(d) => {
                let Entry::Done(code) = self.pad.press(d) else { return false };
                return self.entered(code, s);
            }
            _ => return false,
        }
        true
    }

    /// O primeiro toque só vale durante uns segundos.
    fn armed(&self) -> bool {
        self.armed.is_some_and(|t| t.elapsed() < Duration::from_secs(5))
    }

    /// Muda o código para outra forma, ou tira-o; primeiro confirma o actual.
    fn ask(&mut self, new: Option<u8>, s: &Settings) {
        if s.pin.is_some() {
            (self.pad.kind, self.pad.taps, self.pad.shuffle, self.pad.hide) = (s.code, s.taps, s.shuffle, s.hide);
            self.go(Step::Check(new));
        } else if let Some(k) = new {
            self.fresh(k);
        }
    }

    fn fresh(&mut self, kind: u8) {
        // A escolher um código novo é preciso ver o que se faz
        (self.pad.kind, self.pad.taps, self.pad.shuffle, self.pad.hide) = (kind, 0, false, false);
        self.go(Step::New);
    }

    /// Dedo no quadro do desenho; `None` é o dedo a levantar.
    pub fn trace(&mut self, p: Option<(f32, f32)>, h: f32, s: &mut Settings) -> bool {
        match p {
            Some(p) => self.pad.trace(p, Self::pad_top(h)),
            None => {
                if let Entry::Done(code) = self.pad.lift() {
                    return self.entered(code, s);
                }
            }
        }
        false
    }

    /// Tempo até o canto tocado se apagar; a zero, apaga-o.
    pub fn glow(&mut self) -> Option<Duration> {
        let left = self.pad.fade();
        if left == Some(Duration::ZERO) {
            self.pad.faded();
        }
        left
    }

    fn pad_top(h: f32) -> f32 {
        h / 2.0 - 190.0
    }

    /// Pede ao cofre para trocar ou tirar o código.
    fn change(&mut self, new: Option<(String, (u8, u8))>) {
        let (old, pad) = (std::mem::take(&mut self.old), new.as_ref().map(|n| n.1));
        self.pad.busy = true;
        self.pad.message = "A guardar…".into();
        let work = move || lunar_vault::set_code(&old, new.as_ref().map(|n| n.0.as_str()), pad.unwrap_or_default()).map(|_| true);
        self.job = Some((crate::pin::job(work), pad));
    }

    pub fn changing(&self) -> bool {
        self.job.is_some()
    }

    /// O cofre já acabou? Devolve se as definições mudaram.
    pub fn changed(&mut self, s: &mut Settings) -> Option<bool> {
        let r = self.job.as_ref()?.0.poll()?;
        let (_, pad) = self.job.take()?;
        self.pad.busy = false;
        if let Err(e) = r {
            eprintln!("[ui] código: {e}");
            self.pad.message = "Não consegui guardar o código".into();
            return Some(false);
        }
        // Quem já podia repor o telemóvel sem código deixa de poder
        self.proven = false;
        (s.code, s.taps) = pad.unwrap_or((s.code, s.taps));
        s.pin = pad.map(|_| crate::pin::VAULT.into());
        // Quem entretanto saiu da página não é puxado de volta
        if matches!(self.step, Step::Check(_) | Step::Repeat(_)) {
            self.go(self.code_page());
        }
        Some(true)
    }

    /// Código completo; devolve se as definições mudaram.
    fn entered(&mut self, code: String, s: &mut Settings) -> bool {
        match self.step.clone() {
            Step::Check(new) => {
                if !s.pin.as_deref().is_some_and(|h| self.pad.check(h, &code)) {
                    return false;
                }
                self.old = code;
                if let Some(k) = new {
                    self.fresh(k);
                    return false;
                }
                if s.pin.as_deref() == Some(crate::pin::VAULT) {
                    self.change(None);
                    return false;
                }
                s.pin = None;
                self.go(self.code_page());
                true
            }
            Step::Prove => {
                if s.pin.as_deref().is_some_and(|h| self.pad.check(h, &code)) {
                    self.proven = true;
                    self.go(Step::Reset);
                }
                false
            }
            Step::New => {
                self.go(Step::Repeat(code));
                false
            }
            Step::Repeat(first) if first != code => {
                self.go(Step::New);
                self.pad.message = "Não são iguais. Começa outra vez".into();
                false
            }
            Step::Repeat(_) => {
                if lunar_vault::works() {
                    self.change(Some((code.clone(), (self.pad.kind, code.len() as u8))));
                    return false;
                }
                (s.code, s.taps) = (self.pad.kind, code.len() as u8);
                s.pin = Some(crate::pin::hash(&code));
                self.go(self.code_page());
                true
            }
            _ => false,
        }
    }

    fn draw_code(v: &mut View, s: &Settings) {
        v.back("Código");
        let row = 66.0;
        card(v, 120.0, row * KINDS.len() as f32);
        for (i, (name, about)) in KINDS.iter().enumerate() {
            let (y, on) = (120.0 + i as f32 * row, s.pin.is_some() && s.code == i as u8);
            v.c.text(name, 34.0, y + 23.0, 0.0, 15.5, SemiBold, 0.0, FG);
            v.c.text(about, 34.0, y + 44.0, 0.0, 12.5, Regular, 0.0, MUTED);
            mark(v, y + row / 2.0, on);
            v.zone([16.0, y, 358.0, row], Act::PinSet(i as u8));
        }
        let y = 120.0 + row * KINDS.len() as f32 + 8.0;
        switch(v, y, "Baralhar os números", s.shuffle, Act::Shuffle);
        switch(v, y + 68.0, "Esconder o que toco", s.hide, Act::HideCode);
        let y = y + 68.0;
        v.c.text("O ecrã não mostra o código que estás a pôr", 34.0, y + 76.0, 0.0, 12.5, Regular, 0.0, MUTED);
        if s.pin.is_some() {
            card(v, y + 98.0, 56.0);
            v.c.text("Tirar o código", 34.0, y + 126.0, 0.0, 16.0, SemiBold, 0.0, 0xf0876a);
            v.zone([16.0, y + 98.0, 358.0, 56.0], Act::PinRemove);
        }
    }

    fn draw_gesture(v: &mut View, s: &Settings) {
        v.back("Forma de desbloquear");
        const W: f32 = 114.0;
        for (i, (name, _, _, icon)) in GESTURES.iter().enumerate() {
            let (x, y) = (16.0 + (i % 3) as f32 * (W + 8.0), 120.0 + (i / 3) as f32 * 96.0);
            // A que sobra na última fila fica ao meio
            let x = if i == GESTURES.len() - 1 && i % 3 == 0 { 138.0 } else { x };
            let on = s.gesture == i as u8;
            v.c.rect(x, y, W, 88.0, 24.0, SURFACE);
            if on {
                v.c.outline(x, y, W, 88.0, 24.0, 2.0, theme::accent());
            }
            v.c.icon(icon, x + W / 2.0 - 16.0, y + 14.0, 32.0, if on { theme::accent() } else { FG });
            v.c.text(name, x + W / 2.0, y + 66.0, 0.5, 13.0, SemiBold, 0.0, FG);
            v.zone([x, y, W, 92.0], Act::Gesture(i as u8));
        }
        v.c.text(GESTURES[s.gesture as usize].1, 195.0, 620.0, 0.5, 14.0, Regular, 0.0, FG);
        v.c.text("Com código, o gesto abre primeiro o código", 195.0, 646.0, 0.5, 12.5, Regular, 0.0, MUTED);
    }

    fn draw_battery(v: &mut View, power: Option<(u8, bool)>) {
        v.back("Bateria");
        let (level, cable) = power.unwrap_or((0, false));
        let (state, left) = hw::state(power);
        let color = match (state, level) {
            ("A carregar" | "Carregada", _) => 0x7fc08a,
            (_, 0..=15) => 0xf0876a,
            _ => FG,
        };
        card(v, 128.0, 268.0);
        v.c.ring(195.0, 232.0, 78.0, 9.0, 1.0, 0x24252c);
        v.c.ring(195.0, 232.0, 78.0, 9.0, level as f32 / 100.0, color);
        v.c.text(&power.map_or("?".into(), |p| format!("{}%", p.0)), 195.0, 232.0, 0.5, 40.0, Light, 0.0, FG);
        if cable {
            v.c.bolt(189.0, 264.0, 17.0, color);
        }
        v.c.text(state, 195.0, 342.0, 0.5, 17.0, SemiBold, 0.0, FG);
        let about = left.unwrap_or_else(|| match (cable, state) {
            (true, "Carregada") => "Já podes tirar o cabo".into(),
            (true, _) => "Usa um carregador de parede".into(),
            _ => "Fora do carregador".into(),
        });
        v.c.text(&about, 195.0, 366.0, 0.5, 14.0, Regular, 0.0, MUTED);
        let rows = hw::details(cable);
        card(v, 408.0, 48.0 * rows.len() as f32 + 8.0);
        for (i, (name, value)) in rows.iter().enumerate() {
            let y = 436.0 + 48.0 * i as f32;
            v.c.text(name, 34.0, y, 0.0, 15.0, SemiBold, 0.0, FG);
            v.c.text(value, 356.0, y, 1.0, 15.0, Regular, 0.0, MUTED);
        }
    }

    pub fn draw(&self, v: &mut View, s: &Settings, power: Option<(u8, bool)>) {
        match self.step {
            Step::None => return Self::draw_main(v, s, power, &self.cell),
            Step::Mobile => return self.cell.draw(v),
            Step::Look => return look::main(v, s),
            Step::Wall => return look::walls(v, s, self.target),
            Step::Face => return look::faces(v, s),
            Step::Colors => return look::colors(v, s),
            Step::Icons => return look::icons(v, s),
            Step::Bar => return look::bar(v, s, power),
            Step::Battery => return Self::draw_battery(v, power),
            Step::Safe => return Self::draw_safe(v, s),
            Step::Code => return Self::draw_code(v, s),
            Step::Gesture => return Self::draw_gesture(v, s),
            Step::Panel => return self.editor.draw(v, s),
            Step::Welcome => {
                if let Some(w) = &self.welcome {
                    w.draw(v);
                }
                return;
            }
            Step::Party => {
                if let Some(p) = &self.party {
                    p.draw(v);
                }
                return;
            }
            Step::Setup(p) => return setup::draw(v, p, s, self.network.as_deref()),
            Step::Region => return Self::draw_region(v, s),
            Step::Hardware => return hardware::draw(v, self.lamp),
            Step::Sound => return Self::draw_sound(v, s),
            Step::About => return about::draw(v),
            Step::Launcher => return look::launcher(v, s),
            Step::HomeFace => return look::home_faces(v, s),
            Step::Boot => return look::boot(v, s, self.since.map_or(0.0, |t| t.elapsed().as_secs_f32())),
            Step::Reset => return about::reset(v, self.armed()),
            Step::Cat => {
                if let Some(c) = &self.cat {
                    c.draw(v);
                }
                return;
            }
            _ => {}
        }
        v.back(match self.step {
            Step::Check(_) | Step::Prove => "Código actual",
            Step::New => KINDS[self.pad.kind as usize].0,
            _ => "Repete",
        });
        self.pad.draw(v, Self::pad_top(v.h));
    }

    fn draw_main(v: &mut View, s: &Settings, power: Option<(u8, bool)>, cell: &crate::cell::Page) {
        title(v, "Definições");
        let pin = if s.pin.is_some() { KINDS[s.code as usize].0 } else { "Sem código" };
        let region = format!("{} · {}", lang::NAMES[s.lang as usize], lang::ZONES[s.zone as usize].0);
        let rows = [
            ("Wi-Fi", "Redes e palavras-passe", "M2.5 9a14 14 0 0 1 19 0M5.8 12.6a9 9 0 0 1 12.4 0M9 16a4.5 4.5 0 0 1 6 0M12 19.4v.1", Act::Wifi),
            ("Rede móvel", cell.status.summary(), crate::CELL_ICON, Act::MobilePage),
            ("Bluetooth", "Aparelhos por perto", "M7 7.5l10 9L12 21V3l5 4.5-10 9", Act::Bluetooth),
            ("Personalização", "Fundos, cores, relógio e barra", "M12 3a9 9 0 1 0 0 18c1.6 0 2-1 1.6-2.2c-.5-1.5.4-2.8 2-2.8H18a3 3 0 0 0 3-3C21 7 17 3 12 3zM7.5 11.5v.1M10.5 7.5v.1M15 7.8v.1", Act::LookPage),
            ("Bateria", hw::state(power).0, "M4 7.5h13a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2zM22 11v2M5.5 11v2M9 11v2", Act::BatteryPage),
            ("Ecrã e bloqueio", pin, "M6 11h12v9H6zM8.5 11V7.5a3.5 3.5 0 0 1 7 0V11", Act::SafePage),
            ("Som e vibração", "Sons do sistema e das teclas", "M4 9.5v5h3.5L12 18.5v-13L7.5 9.5zM15.5 9a4.5 4.5 0 0 1 0 6M18 6.5a8 8 0 0 1 0 11", Act::SoundPage),
            ("Idioma e hora", &region, "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM3 12h18M12 3c3 2.500 4 5.500 4 9s-1 6.500-4 9c-3-2.500-4-5.500-4-9s1-6.500 4-9z", Act::RegionPage),
            ("Hardware", "Experimentar cada peça", "M7 7h10v10H7zM10 10h4v4h-4zM9.500 3v4M14.500 3v4M9.500 17v4M14.500 17v4M3 9.500h4M3 14.500h4M17 9.500h4M17 14.500h4", Act::HardwarePage),
            ("Sobre", "Sistema e aparelho", "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18zM12 11v5.5M12 7.6v.1", Act::AboutPage),
        ];
        let mut y = 114.0;
        for (name, about, icon, act) in rows {
            card(v, y, ROW - 6.0);
            v.c.icon(icon, 34.0, y + 16.5, 24.0, FG);
            v.c.text(name, 74.0, y + 19.0, 0.0, 16.0, SemiBold, 0.0, FG);
            v.c.text(about, 74.0, y + 39.5, 0.0, 13.0, Regular, 0.0, MUTED);
            v.c.icon("M9 5l7 7-7 7", 336.0, y + 18.5, 20.0, MUTED);
            v.zone([16.0, y, 358.0, ROW - 6.0], act);
            y += ROW;
        }
        let space = if storage() { free("/data") } else { "Sem armazenamento: nada fica guardado".into() };
        v.c.text(&space, 195.0, y + 9.0, 0.5, 13.0, Regular, 0.0, MUTED);
    }

    fn draw_region(v: &mut View, s: &Settings) {
        v.back("Idioma e hora");
        setup::languages(v, 116.0, 48.0, s);
        v.c.text("Fuso horário", 24.0, 282.0, 0.0, 14.0, SemiBold, 0.0, MUTED);
        setup::zones(v, 298.0, 40.0, s);
    }

    fn draw_sound(v: &mut View, s: &Settings) {
        v.back("Som e vibração");
        look::choice(v, 116.0, "Modo", &panel::MODES.map(|m| m.0), s.mode, Act::Mode);
        let mut y = 224.0;
        for (i, (name, about)) in SOUNDS.iter().enumerate() {
            switch(v, y, "", s.sounds >> i & 1 == 1, Act::Sound(i as u8));
            v.c.text(name, 34.0, y + 21.0, 0.0, 15.5, SemiBold, 0.0, FG);
            v.c.text(about, 34.0, y + 42.0, 0.0, 12.0, Regular, 0.0, MUTED);
            y += 70.0;
        }
        switch(v, y + 4.0, "Vibrar ao tocar", s.vibrate, Act::Vibrate);
        v.c.text("O volume e o silêncio também mandam nestes sons", 195.0, y + 84.0, 0.5, 12.5, Regular, 0.0, MUTED);
    }

    fn draw_safe(v: &mut View, s: &Settings) {
        v.back("Ecrã e bloqueio");
        crate::look::choice(v, 128.0, "Apagar o ecrã", &SLEEP.map(|s| s.0), s.sleep, Act::Sleep);
        crate::look::choice(v, 228.0, "Bloquear depois de se apagar", &LOCK.map(|s| s.0), s.lock, Act::LockAfter);
        v.c.text("O botão de ligar bloqueia sempre logo", 24.0, 340.0, 0.0, 13.0, Regular, 0.0, MUTED);
        let code = if s.pin.is_some() { KINDS[s.code as usize].0 } else { "Nenhum" };
        let rows = [("Código", code, Act::CodePage), ("Forma de desbloquear", GESTURES[s.gesture as usize].0, Act::GesturePage)];
        for (i, (name, now, act)) in rows.into_iter().enumerate() {
            let y = 364.0 + i as f32 * 84.0;
            card(v, y, 76.0);
            v.c.text(name, 34.0, y + 28.0, 0.0, 16.0, SemiBold, 0.0, FG);
            v.c.text(now, 34.0, y + 50.0, 0.0, 13.0, Regular, 0.0, MUTED);
            v.c.icon("M9 5l7 7-7 7", 336.0, y + 28.0, 20.0, MUTED);
            v.zone([16.0, y, 358.0, 76.0], act);
        }
    }
}

/// Marca de escolhido, à direita de uma linha.
pub fn mark(v: &mut View, cy: f32, on: bool) {
    v.c.rect(330.0, cy - 11.0, 22.0, 22.0, 11.0, if on { theme::accent() } else { 0x3a3b44 });
    if on {
        v.c.icon("M5 12.5l5 5L19 7.5", 333.0, cy - 8.0, 16.0, BG);
    } else {
        v.c.rect(332.0, cy - 9.0, 18.0, 18.0, 9.0, SURFACE);
    }
}

pub fn switch(v: &mut View, y: f32, name: &str, on: bool, act: Act) {
    v.c.rect(16.0, y, 358.0, 60.0, 22.0, SURFACE);
    v.c.text(name, 34.0, y + 30.0, 0.0, 16.0, SemiBold, 0.0, FG);
    v.c.rect(304.0, y + 15.0, 52.0, 30.0, 15.0, if on { theme::accent() } else { 0x3a3b44 });
    v.c.rect(if on { 329.0 } else { 307.0 }, y + 18.0, 24.0, 24.0, 12.0, if on { BG } else { FG });
    v.zone([16.0, y, 358.0, 60.0], act);
}

pub fn card(v: &mut View, y: f32, h: f32) {
    v.c.rect(16.0, y, 358.0, h, 22.0, SURFACE);
}

/// Espaço livre e total, em GB.
pub fn space(path: &str) -> Option<(f32, f32)> {
    let p = std::ffi::CString::new(path).ok()?;
    unsafe {
        let mut s: libc::statvfs = std::mem::zeroed();
        let ok = libc::statvfs(p.as_ptr(), &mut s) == 0;
        let gb = |n: u64| (n as f64 * s.f_frsize as f64 / 1e9) as f32;
        ok.then(|| (gb(s.f_bavail as u64), gb(s.f_blocks as u64)))
    }
}

fn free(path: &str) -> String {
    space(path).map_or(String::new(), |(f, t)| format!("LunarOS · {f:.0} GB livres de {t:.0} GB"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preparacao() {
        // Quem já usava o sistema não volta a passar pela preparação
        assert!(!Settings::parse("").done);
        assert!(Settings::parse("claro=0\n").done);
        assert!(!Settings::parse(&Settings::default().text()).done);
        let (mut a, mut s) = (App::default(), Settings::default());
        a.guide(0);
        a.act(Act::Back, &mut s);
        assert_eq!(a.page(), Some(0));
        a.act(Act::Lang(1), &mut s);
        assert_eq!(lang::ZONES[s.zone as usize].0, "São Paulo");
        (0..setup::PAGES - 1).for_each(|_| { a.act(Act::Next, &mut s); });
        a.act(Act::Back, &mut s);
        // Um código a meio volta à preparação, e não às definições
        a.act(Act::PinSet(0), &mut s);
        assert_eq!(a.page(), None);
        a.act(Act::Back, &mut s);
        assert_eq!(a.page(), Some(setup::PAGES - 2));
        a.act(Act::Next, &mut s);
        assert!(!s.done);
        a.act(Act::Next, &mut s);
        assert!(s.done && a.party() && !a.guiding() && !a.teaching());
    }

    #[test]
    fn guarda_e_le() {
        let s = Settings { home_face: 9, lang: 2, zone: 4, done: true, light: true, icon: 3, clock: 5, shape: 1, accent: 8, tiles: 2, menu: 1, wall_lock: 7, wall_home: 2, face: 4, size: 0, place: 2, battery: 2, percent: false, hour: 2, bar_wifi: false, era: false, notices: false, tint: true, labels: false, vibrate: false, sounds: 0b0100, mode: 2, panel: vec![(8, false), (4, true)], qs_sliders: 2, qs_shape: 1, qs_names: false, qs_up: true, code: 3, taps: 7, shuffle: true, hide: false, keys: 2, gesture: 7, sleep: 4, lock: 3, plane: 5, home: home::Grid::old(&[9, 8, 5, 11], &[3, 0]), launcher: 1, boot: 3, bright: 0.25, volume: 3, pin: Some("aa:bb".into()) };
        assert_eq!(Settings::parse(&s.text()), s);
        assert_eq!(Settings::parse("lixo\nforma=x\natalhos=1,2\natalhos=99,1,2,3\n"), Settings::default());
    }
}
