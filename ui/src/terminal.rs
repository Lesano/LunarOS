//! App Terminal: uma shell num pseudo-terminal, desenhada linha a linha.

use crate::draw::Fonts;
use crate::keyboard::{Key, Keyboard};
use crate::term::{Cell, Term, DEFAULT};
use crate::{theme, BG, FG};
use ab_glyph::{point, Font, FontRef, PxScale, ScaleFont};
use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;
use tiny_skia::Pixmap;

const COLS: usize = 48;
const TOP: f32 = 46.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Zone {
    Key(Key),
    /// Tocar esconde ou mostra o teclado; arrastar percorre o histórico
    Text,
}

/// Texto lido à espera de ser desenhado; acima disto os programas esperam
const BACKLOG: usize = 256 * 1024;

#[derive(Default)]
struct Inbox {
    /// Texto por tratar, e se a shell terminou (ou a sessão foi fechada)
    data: Mutex<(Vec<u8>, bool)>,
    room: Condvar,
}

struct Session {
    pty: File,
    child: Child,
    inbox: Arc<Inbox>,
    /// Tem um byte quando há texto novo: acorda a interface
    bell: File,
}

/// Lê sem parar, para os programas não esperarem pelo desenho.
fn read_all(mut pty: File, inbox: Arc<Inbox>, mut bell: File) {
    let mut buf = [0; 16384];
    loop {
        let mut p = libc::pollfd { fd: pty.as_raw_fd(), events: libc::POLLIN, revents: 0 };
        unsafe { libc::poll(&mut p, 1, -1) };
        let n = match pty.read(&mut buf) {
            Ok(n) => n,
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted) => continue,
            // EIO: já ninguém tem o terminal aberto
            Err(_) => 0,
        };
        let Ok(d) = inbox.data.lock() else { return };
        let Ok(mut d) = inbox.room.wait_while(d, |d| d.0.len() > BACKLOG && !d.1) else { return };
        let quiet = d.0.is_empty();
        d.0.extend_from_slice(&buf[..n]);
        let closed = d.1;
        d.1 |= n == 0;
        if quiet || n == 0 {
            let _ = bell.write_all(&[1]);
        }
        if closed || n == 0 {
            return;
        }
    }
}

pub struct Terminal {
    term: Term,
    session: Option<Session>,
    pub keyboard: Keyboard,
    typing: bool,
    /// Linhas recuadas no histórico, e as que havia ao pousar o dedo
    back: usize,
    drag: usize,
    fonts: [FontRef<'static>; 2],
    glyphs: HashMap<(char, bool), Vec<u8>>,
    /// Célula em pixels: largura, altura, linha de base
    cell: (usize, usize, f32),
    scale: PxScale,
    /// O que está desenhado em cada linha, para só refazer as que mudam
    drawn: Vec<Vec<Cell>>,
    s: f32,
    h: f32,
}

impl Terminal {
    pub fn new(w: usize, s: f32, h: f32) -> Self {
        let font = |b: &'static [u8]| FontRef::try_from_slice(b).expect("fonte inválida");
        let fonts = [
            font(include_bytes!("../fonts/JetBrainsMonoNL-Regular.ttf")),
            font(include_bytes!("../fonts/JetBrainsMonoNL-Bold.ttf")),
        ];
        let cw = (w - (16.0 * s) as usize) / COLS;
        // Escolhe o tamanho para a largura da letra dar um número certo de pixels
        let f = &fonts[0];
        let units = f.h_advance_unscaled(f.glyph_id('0'));
        let scale = PxScale::from(cw as f32 * f.height_unscaled() / units);
        let sf = f.as_scaled(scale);
        let ch = (sf.height() * 0.98).round() as usize;
        let base = sf.ascent() - sf.height() * 0.01;
        let mut t = Self {
            term: Term::new(COLS, 2),
            session: None,
            keyboard: Keyboard::new("", crate::keyboard::Extras::Terminal),
            typing: true,
            back: 0,
            drag: 0,
            fonts,
            glyphs: HashMap::new(),
            cell: (cw, ch, base),
            scale,
            drawn: Vec::new(),
            s,
            h,
        };
        t.fit();
        t
    }

    fn rows(&self) -> usize {
        let bottom = if self.typing { self.keyboard.top(self.h) - 6.0 } else { self.h - 34.0 };
        ((bottom - TOP) * self.s) as usize / self.cell.1
    }

    /// Ajusta as linhas ao espaço livre e avisa o programa.
    fn fit(&mut self) {
        self.term.resize(self.rows());
        self.back = 0;
        self.drawn.clear();
        if let Some(Session { pty, .. }) = &self.session {
            let size = self.size();
            unsafe { libc::ioctl(pty.as_raw_fd(), libc::TIOCSWINSZ as _, &size) };
        }
    }

    fn size(&self) -> libc::winsize {
        libc::winsize { ws_row: self.term.rows as _, ws_col: COLS as _, ws_xpixel: 0, ws_ypixel: 0 }
    }

    /// Ao abrir a app: retoma a sessão, ou começa uma.
    pub fn open(&mut self) {
        self.typing = true;
        self.keyboard.reset();
        if self.session.is_none() {
            self.term = Term::new(COLS, 2);
        }
        self.fit();
        if self.session.is_none() {
            match self.spawn() {
                Ok(s) => self.session = Some(s),
                Err(e) => self.term.feed(format!("não consegui abrir a shell: {e}\r\n").as_bytes()),
            }
        }
    }

    fn spawn(&self) -> io::Result<Session> {
        let (mut master, mut slave) = (0, 0);
        let size = self.size();
        let null = std::ptr::null_mut();
        if unsafe { libc::openpty(&mut master, &mut slave, null, std::ptr::null_mut(), &size as *const _ as *mut _) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let (master, slave) = unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(slave)) };
        unsafe {
            libc::fcntl(master.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(slave.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK);
        }
        // O init prepara o ambiente e troca-se pela shell
        let mut cmd = Command::new("/init");
        cmd.arg("enter")
            .env("TERM", "xterm-256color")
            .env("LANG", "C.UTF-8")
            .env("ENV", "/run/shrc")
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave));
        unsafe {
            cmd.pre_exec(|| {
                libc::setsid();
                libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                // A interface prende-se aos núcleos rápidos; os programas não
                let mut all: libc::cpu_set_t = std::mem::zeroed();
                (0..8).for_each(|i| libc::CPU_SET(i, &mut all));
                libc::sched_setaffinity(0, std::mem::size_of_val(&all), &all);
                Ok(())
            });
        }
        let child = cmd.spawn()?;
        let mut pipe = [0; 2];
        if unsafe { libc::pipe2(pipe.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let [bell, ring] = pipe.map(|fd| unsafe { File::from_raw_fd(fd) });
        let pty = File::from(master);
        let inbox = Arc::new(Inbox::default());
        let (reader, shared) = (pty.try_clone()?, inbox.clone());
        std::thread::spawn(move || read_all(reader, shared, ring));
        Ok(Session { pty, child, inbox, bell })
    }

    /// Há um programa a correr, além da linha de comandos?
    pub fn busy(&self) -> bool {
        self.session.as_ref().is_some_and(|s| unsafe { libc::tcgetpgrp(s.pty.as_raw_fd()) } != s.child.id() as i32)
    }

    pub fn fd(&self) -> Option<libc::pollfd> {
        self.session.as_ref().map(|s| libc::pollfd { fd: s.bell.as_raw_fd(), events: libc::POLLIN, revents: 0 })
    }

    /// Lê o que os programas escreveram: (mudou, a shell terminou).
    pub fn pump(&mut self) -> (bool, bool) {
        let Some(s) = &mut self.session else { return (false, false) };
        let _ = s.bell.read(&mut [0; 64]);
        let (text, ended) = match s.inbox.data.lock() {
            Ok(mut d) => (std::mem::take(&mut d.0), d.1),
            Err(_) => (Vec::new(), true),
        };
        s.inbox.room.notify_one();
        let before = self.term.history.len();
        self.term.feed(&text);
        // Quem está a ler o histórico fica onde estava
        if self.back > 0 {
            let len = self.term.history.len();
            self.back = (self.back + len.saturating_sub(before)).min(len);
        }
        let reply = std::mem::take(&mut self.term.reply);
        if !reply.is_empty() {
            let _ = s.pty.write_all(&reply);
        }
        if ended {
            self.close();
        }
        (ended || !text.is_empty(), ended)
    }

    /// Termina a sessão; o kernel avisa os programas que lá corriam.
    pub fn close(&mut self) {
        if let Some(mut s) = self.session.take() {
            let _ = s.child.kill();
            let _ = s.child.wait();
            if let Ok(mut d) = s.inbox.data.lock() {
                d.1 = true;
            }
            s.inbox.room.notify_one();
        }
    }

    // --- Toque ------------------------------------------------------------

    pub fn hit(&self, p: (f32, f32)) -> Option<Zone> {
        if self.typing && p.1 >= self.keyboard.top(self.h) - 4.0 {
            return self.keyboard.hit(p, self.h).map(Zone::Key);
        }
        Some(Zone::Text)
    }

    pub fn grab(&mut self) {
        self.drag = self.back;
    }

    /// Dedo arrastado `dy` desde que pousou; devolve se o texto andou.
    pub fn drag(&mut self, dy: f32) -> bool {
        if self.term.alternate() {
            return false;
        }
        let rows = (dy * self.s / self.cell.1 as f32) as isize;
        let back = (self.drag as isize + rows).clamp(0, self.term.history.len() as isize) as usize;
        std::mem::replace(&mut self.back, back) != back
    }

    pub fn toggle_keyboard(&mut self) {
        self.typing = !self.typing;
        self.fit();
    }

    pub fn key(&mut self, key: Key, time: Duration) {
        let Some((key, ctrl)) = self.keyboard.press(key, time) else { return };
        let arrow = |c: char| if self.term.app_keys { format!("\x1bO{c}") } else { format!("\x1b[{c}") };
        let bytes = match key {
            Key::Char(c) if ctrl && c.is_ascii() => ((c.to_ascii_uppercase() as u8 & 0x1f) as char).to_string(),
            Key::Char(c) => c.to_string(),
            Key::Delete => "\x7f".into(),
            Key::Enter => "\r".into(),
            Key::Esc => "\x1b".into(),
            Key::Tab => "\t".into(),
            Key::Up => arrow('A'),
            Key::Down => arrow('B'),
            Key::Right => arrow('C'),
            Key::Left => arrow('D'),
            _ => return,
        };
        self.back = 0;
        if let Some(Session { pty, .. }) = &mut self.session {
            let _ = pty.write_all(bytes.as_bytes());
        }
    }

    // --- Desenho ----------------------------------------------------------

    /// Actualiza a camada; `fresh` diz que ela acabou de ser criada.
    pub fn render(&mut self, pm: &mut Pixmap, fresh: bool, fonts: &Fonts) {
        if fresh || self.drawn.len() != self.term.rows {
            let [b, g, r, _] = theme::map(BG).to_le_bytes();
            let bg = [b, g, r, 255];
            pm.data_mut().chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&bg));
            self.drawn = vec![Vec::new(); self.term.rows];
        }
        for y in 0..self.term.rows {
            let mut line = self.term.line(y, self.back).to_vec();
            let (cx, cy) = self.term.cursor;
            if self.term.show_cursor && self.back == 0 && cy == y && self.session.is_some() {
                line[cx].inverse = !line[cx].inverse;
            }
            if self.drawn[y] != line {
                self.draw_line(pm, y, &line);
                self.drawn[y] = line;
            }
        }
        if self.typing {
            self.keyboard.paint(pm, self.s, fonts);
        }
    }

    fn draw_line(&mut self, pm: &mut Pixmap, row: usize, line: &[Cell]) {
        let (cw, ch, base) = self.cell;
        let stride = pm.width() as usize * 4;
        let left = (pm.width() as usize - cw * COLS) / 2;
        let top = (TOP * self.s) as usize + row * ch;
        let data = pm.data_mut();
        for (i, c) in line.iter().enumerate() {
            let (mut fg, mut bg) = (
                match c.fg {
                    DEFAULT => theme::map(FG),
                    c if theme::light() => theme::deepen(c),
                    c => c,
                },
                if c.bg == DEFAULT { theme::map(BG) } else { c.bg },
            );
            if c.inverse {
                (fg, bg) = (bg, fg);
            }
            let (f, b) = (fg.to_le_bytes(), bg.to_le_bytes());
            let glyph = (c.ch != ' ').then(|| {
                let (fonts, scale) = (&self.fonts, self.scale);
                &*self.glyphs.entry((c.ch, c.bold)).or_insert_with(|| {
                    let mut a = vec![0u8; cw * ch];
                    let font = &fonts[c.bold as usize];
                    let g = font.glyph_id(c.ch).with_scale_and_position(scale, point(0.0, base));
                    if let Some(o) = font.outline_glyph(g) {
                        let r = o.px_bounds();
                        let (gx, gy) = (r.min.x as i32, r.min.y as i32);
                        o.draw(|x, y, v| {
                            let (x, y) = (gx + x as i32, gy + y as i32);
                            if (0..cw as i32).contains(&x) && (0..ch as i32).contains(&y) {
                                a[y as usize * cw + x as usize] = (v.clamp(0.0, 1.0) * 255.0) as u8;
                            }
                        });
                    }
                    a
                })
            });
            for y in 0..ch {
                let at = (top + y) * stride + (left + i * cw) * 4;
                let under = c.underline && y + 3 >= ch && y + 1 < ch;
                for (x, d) in data[at..at + cw * 4].chunks_exact_mut(4).enumerate() {
                    let a = if under { 255 } else { glyph.map_or(0, |g| g[y * cw + x]) } as u32;
                    for k in 0..3 {
                        d[k] = ((f[k] as u32 * a + b[k] as u32 * (255 - a) + 127) / 255) as u8;
                    }
                }
            }
        }
    }
}
