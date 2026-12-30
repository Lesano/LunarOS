//! Emulador de terminal: transforma a saída dos programas numa grelha de
//! letras. Entende o essencial do xterm (cores, cursor, ecrã alternativo).

use std::collections::VecDeque;

const HISTORY: usize = 2000;
/// Cor por omissão; quem desenha decide qual é
pub const DEFAULT: u32 = u32::MAX;

const PALETTE: [u32; 16] = [
    0x24252c, 0xe07a5f, 0x8fbf8a, 0xe3c078, 0x7fa6d6, 0xb99ad8, 0x7cc0bd, 0xcfcbbf,
    0x6b6c75, 0xf0937a, 0xa9d6a3, 0xf2d597, 0x9cbfe8, 0xd0b5ec, 0x9bd8d5, 0xf5f2e8,
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cell {
    pub ch: char,
    pub fg: u32,
    pub bg: u32,
    pub bold: bool,
    pub underline: bool,
    pub inverse: bool,
}

const BLANK: Cell = Cell { ch: ' ', fg: DEFAULT, bg: DEFAULT, bold: false, underline: false, inverse: false };

type Line = Vec<Cell>;

enum State {
    Ground,
    Escape,
    Csi,
    /// Título da janela e afins: ignora-se até ao fim
    Text { escape: bool },
    /// Escolha de alfabeto: ignora-se a letra seguinte
    Skip,
}

pub struct Term {
    pub cols: usize,
    pub rows: usize,
    grid: Vec<Line>,
    pub history: VecDeque<Line>,
    /// Ecrã normal guardado enquanto um programa (vi, less) usa o alternativo
    main: Option<(Vec<Line>, (usize, usize))>,
    pub cursor: (usize, usize),
    saved: (usize, usize),
    pen: Cell,
    region: (usize, usize),
    /// A última coluna foi escrita: a próxima letra é que muda de linha
    pending: bool,
    wrap: bool,
    pub show_cursor: bool,
    pub app_keys: bool,
    state: State,
    params: String,
    utf8: Vec<u8>,
    /// Respostas a enviar ao programa
    pub reply: Vec<u8>,
}

fn indexed(n: u32) -> u32 {
    match n {
        0..=15 => PALETTE[n as usize],
        16..=231 => {
            let level = |v: u32| if v == 0 { 0 } else { 55 + 40 * v };
            let n = n - 16;
            level(n / 36) << 16 | level(n / 6 % 6) << 8 | level(n % 6)
        }
        _ => (8 + 10 * (n.min(255) - 232)) * 0x010101,
    }
}

impl Term {
    pub fn new(cols: usize, rows: usize) -> Self {
        Self {
            cols,
            rows,
            grid: vec![vec![BLANK; cols]; rows],
            history: VecDeque::new(),
            main: None,
            cursor: (0, 0),
            saved: (0, 0),
            pen: BLANK,
            region: (0, rows - 1),
            pending: false,
            wrap: true,
            show_cursor: true,
            app_keys: false,
            state: State::Ground,
            params: String::new(),
            utf8: Vec::new(),
            reply: Vec::new(),
        }
    }

    /// Linha visível `y` com o ecrã recuado `back` linhas no histórico.
    pub fn line(&self, y: usize, back: usize) -> &[Cell] {
        match y.checked_sub(back) {
            Some(r) => &self.grid[r],
            None => &self.history[self.history.len() + y - back],
        }
    }

    pub fn alternate(&self) -> bool {
        self.main.is_some()
    }

    /// Muda o número de linhas, sem perder texto (abrir ou fechar o teclado).
    pub fn resize(&mut self, rows: usize) {
        let rows = rows.max(2);
        let keep = self.main.is_none();
        while self.grid.len() > rows {
            if self.cursor.1 + 1 < self.grid.len() {
                self.grid.pop();
            } else {
                let l = self.grid.remove(0);
                if keep {
                    self.push_history(l);
                }
                self.cursor.1 -= 1;
            }
        }
        while self.grid.len() < rows {
            match self.history.pop_back().filter(|_| keep) {
                Some(l) => {
                    self.grid.insert(0, l);
                    self.cursor.1 += 1;
                }
                None => self.grid.push(vec![BLANK; self.cols]),
            }
        }
        if let Some((g, c)) = &mut self.main {
            // O ecrã guardado acompanha
            while g.len() > rows {
                // Primeiro o espaço livre por baixo do cursor
                if c.1 + 1 < g.len() {
                    g.pop();
                } else {
                    g.remove(0);
                    c.1 = c.1.saturating_sub(1);
                }
            }
            g.resize(rows, vec![BLANK; self.cols]);
        }
        self.rows = rows;
        self.region = (0, rows - 1);
        self.saved.1 = self.saved.1.min(rows - 1);
    }

    fn push_history(&mut self, l: Line) {
        self.history.push_back(l);
        if self.history.len() > HISTORY {
            self.history.pop_front();
        }
    }

    fn blank(&self) -> Cell {
        Cell { bg: self.pen.bg, ..BLANK }
    }

    fn scroll_up(&mut self, top: usize, n: usize) {
        let bottom = self.region.1;
        for _ in 0..n.min(bottom + 1 - top) {
            let l = self.grid.remove(top);
            if top == 0 && self.main.is_none() {
                self.push_history(l);
            }
            self.grid.insert(bottom, vec![self.blank(); self.cols]);
        }
    }

    fn scroll_down(&mut self, top: usize, n: usize) {
        let bottom = self.region.1;
        for _ in 0..n.min(bottom + 1 - top) {
            self.grid.remove(bottom);
            self.grid.insert(top, vec![self.blank(); self.cols]);
        }
    }

    fn line_feed(&mut self) {
        self.pending = false;
        if self.cursor.1 == self.region.1 {
            self.scroll_up(self.region.0, 1);
        } else if self.cursor.1 + 1 < self.rows {
            self.cursor.1 += 1;
        }
    }

    fn go(&mut self, x: usize, y: usize) {
        self.cursor = (x.min(self.cols - 1), y.min(self.rows - 1));
        self.pending = false;
    }

    fn put(&mut self, ch: char) {
        // Acentos soltos (combinantes) não ocupam lugar
        if ('\u{300}'..='\u{36f}').contains(&ch) || ch == '\u{200d}' || ch == '\u{fe0f}' {
            return;
        }
        if self.pending && self.wrap {
            self.cursor.0 = 0;
            self.line_feed();
        }
        let (x, y) = self.cursor;
        self.grid[y][x] = Cell { ch, ..self.pen };
        if x + 1 == self.cols {
            self.pending = true;
        } else {
            self.cursor.0 += 1;
        }
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.byte(b);
        }
    }

    fn byte(&mut self, b: u8) {
        match self.state {
            State::Text { escape } => {
                if b == 7 || escape && b == b'\\' {
                    self.state = State::Ground;
                } else {
                    self.state = State::Text { escape: b == 27 };
                }
                return;
            }
            // Os códigos de controlo valem mesmo a meio de uma sequência
            _ if b < 32 => return self.control(b),
            State::Skip => self.state = State::Ground,
            State::Escape => self.escape(b),
            State::Csi => match b {
                0x40..=0x7e => {
                    self.state = State::Ground;
                    let p = std::mem::take(&mut self.params);
                    self.csi(b, &p);
                }
                _ if self.params.len() < 256 => self.params.push(b as char),
                _ => {}
            },
            State::Ground => self.text(b),
        }
    }

    fn text(&mut self, b: u8) {
        if b < 0x80 {
            self.utf8.clear();
            if b != 127 {
                self.put(b as char);
            }
            return;
        }
        if b >= 0xc0 {
            self.utf8.clear();
        }
        self.utf8.push(b);
        match std::str::from_utf8(&self.utf8) {
            Ok(s) => {
                let c = s.chars().next();
                self.utf8.clear();
                c.into_iter().for_each(|c| self.put(c));
            }
            // Ainda incompleta: espera pelo resto
            Err(e) if e.error_len().is_none() => {}
            Err(_) => {
                self.utf8.clear();
                self.put('\u{fffd}');
            }
        }
    }

    fn control(&mut self, b: u8) {
        match b {
            8 => {
                self.cursor.0 = self.cursor.0.saturating_sub(1);
                self.pending = false;
            }
            9 => self.go((self.cursor.0 / 8 + 1) * 8, self.cursor.1),
            10..=12 => self.line_feed(),
            13 => self.go(0, self.cursor.1),
            24 | 26 => self.state = State::Ground,
            27 => {
                self.params.clear();
                self.state = State::Escape;
            }
            _ => {}
        }
    }

    fn escape(&mut self, b: u8) {
        self.state = State::Ground;
        match b {
            b'[' => self.state = State::Csi,
            b']' | b'P' | b'^' | b'_' => self.state = State::Text { escape: false },
            b'(' | b')' | b'*' | b'+' | b'#' | b'%' => self.state = State::Skip,
            b'7' => self.saved = self.cursor,
            b'8' => self.go(self.saved.0, self.saved.1),
            b'D' => self.line_feed(),
            b'E' => {
                self.cursor.0 = 0;
                self.line_feed();
            }
            b'M' => {
                if self.cursor.1 == self.region.0 {
                    self.scroll_down(self.region.0, 1);
                } else {
                    self.go(self.cursor.0, self.cursor.1.saturating_sub(1));
                }
            }
            b'c' => {
                let history = std::mem::take(&mut self.history);
                *self = Self { history, ..Self::new(self.cols, self.rows) };
            }
            _ => {}
        }
    }

    fn csi(&mut self, cmd: u8, raw: &str) {
        let private = raw.starts_with('?');
        if raw.starts_with(['>', '=', '<']) || raw.contains([' ', '!', '$', '"', '\'']) {
            return;
        }
        let p: Vec<usize> =
            raw.trim_start_matches('?').split([';', ':']).map(|n| n.parse().unwrap_or(0).min(9999)).collect();
        let arg = |i: usize| p.get(i).copied().unwrap_or(0);
        let n = arg(0).max(1);
        let (x, y) = self.cursor;
        let blank = self.blank();
        match cmd {
            b'A' => {
                // Só pára no topo da região se partir de dentro dela
                let top = if y >= self.region.0 { self.region.0 } else { 0 };
                self.go(x, y.saturating_sub(n).max(top));
            }
            b'B' | b'e' => {
                let bottom = if y <= self.region.1 { self.region.1 } else { self.rows - 1 };
                self.go(x, (y + n).min(bottom));
            }
            b'C' | b'a' => self.go(x + n, y),
            b'D' => self.go(x.saturating_sub(n), y),
            b'E' => self.go(0, y + n),
            b'F' => self.go(0, y.saturating_sub(n)),
            b'G' | b'`' => self.go(n - 1, y),
            b'd' => self.go(x, n - 1),
            b'H' | b'f' => self.go(arg(1).max(1) - 1, n - 1),
            b'J' => match arg(0) {
                0 => {
                    self.grid[y][x..].fill(blank);
                    self.grid[y + 1..].iter_mut().for_each(|l| l.fill(blank));
                }
                1 => {
                    self.grid[y][..=x].fill(blank);
                    self.grid[..y].iter_mut().for_each(|l| l.fill(blank));
                }
                3 => self.history.clear(),
                _ => self.grid.iter_mut().for_each(|l| l.fill(blank)),
            },
            b'K' => match arg(0) {
                0 => self.grid[y][x..].fill(blank),
                1 => self.grid[y][..=x].fill(blank),
                _ => self.grid[y].fill(blank),
            },
            b'L' if (self.region.0..=self.region.1).contains(&y) => self.scroll_down(y, n),
            b'M' if (self.region.0..=self.region.1).contains(&y) => {
                // Linhas apagadas a meio do ecrã não vão para o histórico
                for _ in 0..n.min(self.region.1 + 1 - y) {
                    self.grid.remove(y);
                    self.grid.insert(self.region.1, vec![blank; self.cols]);
                }
            }
            b'S' => self.scroll_up(self.region.0, n),
            b'T' => self.scroll_down(self.region.0, n),
            b'@' => {
                let n = n.min(self.cols - x);
                self.grid[y][x..].rotate_right(n);
                self.grid[y][x..x + n].fill(blank);
            }
            b'P' => {
                let n = n.min(self.cols - x);
                self.grid[y][x..].rotate_left(n);
                let end = self.cols - n;
                self.grid[y][end..].fill(blank);
            }
            b'X' => {
                let end = (x + n).min(self.cols);
                self.grid[y][x..end].fill(blank);
            }
            b'r' => {
                let bottom = if arg(1) == 0 { self.rows } else { arg(1).min(self.rows) };
                if n < bottom {
                    self.region = (n - 1, bottom - 1);
                    self.go(0, 0);
                }
            }
            b's' => self.saved = self.cursor,
            b'u' => self.go(self.saved.0, self.saved.1),
            b'n' if arg(0) == 6 => self.reply.extend(format!("\x1b[{};{}R", y + 1, x + 1).bytes()),
            b'n' if arg(0) == 5 => self.reply.extend(b"\x1b[0n"),
            b'c' => self.reply.extend(b"\x1b[?6c"),
            b'h' | b'l' if private => p.iter().for_each(|&m| self.mode(m, cmd == b'h')),
            b'm' if !private => self.style(&p),
            _ => {}
        }
    }

    fn mode(&mut self, mode: usize, on: bool) {
        match mode {
            1 => self.app_keys = on,
            7 => self.wrap = on,
            25 => self.show_cursor = on,
            47 | 1047 | 1049 => {
                if on && self.main.is_none() {
                    let empty = vec![vec![BLANK; self.cols]; self.rows];
                    self.main = Some((std::mem::replace(&mut self.grid, empty), self.cursor));
                } else if !on {
                    if let Some((g, c)) = self.main.take() {
                        self.grid = g;
                        self.go(c.0, c.1);
                    }
                }
                self.region = (0, self.rows - 1);
            }
            _ => {}
        }
    }

    fn style(&mut self, p: &[usize]) {
        let mut i = 0;
        while i < p.len() {
            let v = p[i];
            i += 1;
            match v {
                0 => self.pen = BLANK,
                1 => self.pen.bold = true,
                4 => self.pen.underline = true,
                7 => self.pen.inverse = true,
                22 => self.pen.bold = false,
                24 => self.pen.underline = false,
                27 => self.pen.inverse = false,
                30..=37 => self.pen.fg = PALETTE[v - 30],
                90..=97 => self.pen.fg = PALETTE[v - 82],
                40..=47 => self.pen.bg = PALETTE[v - 40],
                100..=107 => self.pen.bg = PALETTE[v - 92],
                39 => self.pen.fg = DEFAULT,
                49 => self.pen.bg = DEFAULT,
                38 | 48 => {
                    let c = match p[i..] {
                        [5, n, ..] => {
                            i += 2;
                            indexed(n as u32)
                        }
                        [2, r, g, b, ..] => {
                            i += 4;
                            (r.min(255) << 16 | g.min(255) << 8 | b.min(255)) as u32
                        }
                        _ => return,
                    };
                    if v == 38 { self.pen.fg = c } else { self.pen.bg = c }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(t: &Term) -> Vec<String> {
        (0..t.rows).map(|y| t.line(y, 0).iter().map(|c| c.ch).collect::<String>().trim_end().to_string()).collect()
    }

    #[test]
    fn letras_acentos_e_mudanca_de_linha() {
        let mut t = Term::new(5, 3);
        t.feed("olá".as_bytes());
        assert_eq!(t.cursor, (3, 0));
        // Cheia a linha, o cursor só passa à seguinte com a próxima letra
        t.feed(b"xy");
        assert_eq!((t.cursor, t.pending), ((4, 0), true));
        t.feed(b"z\r\nfim");
        assert_eq!(text(&t), ["oláxy", "z", "fim"]);
        // Uma letra UTF-8 partida em duas leituras
        t.feed(&[0xc3]);
        t.feed(&[0xa9]);
        assert_eq!(text(&t)[2], "fimé");
    }

    #[test]
    fn historico_e_mudanca_de_tamanho() {
        let mut t = Term::new(10, 3);
        t.feed(b"1\r\n2\r\n3\r\n4\r\n5");
        assert_eq!(text(&t), ["3", "4", "5"]);
        assert_eq!((t.history.len(), t.line(0, 2)[0].ch, t.line(2, 2)[0].ch), (2, '1', '3'));
        t.resize(5);
        assert_eq!((text(&t), t.cursor), (["1", "2", "3", "4", "5"].map(String::from).to_vec(), (1, 4)));
        t.resize(2);
        assert_eq!((text(&t), t.history.len()), (vec!["4".to_string(), "5".into()], 3));
        // Com espaço livre em baixo, encolher não empurra texto
        let mut t = Term::new(10, 6);
        t.feed(b"a\r\nb");
        t.resize(3);
        assert_eq!((text(&t)[0].as_str(), t.history.len()), ("a", 0));
    }

    #[test]
    fn cores() {
        let mut t = Term::new(20, 2);
        t.feed(b"\x1b[1;31mA\x1b[0mB\x1b[38;5;196mC\x1b[48;2;1;2;3mD\x1b[7mE");
        let l = t.line(0, 0);
        assert_eq!((l[0].fg, l[0].bold), (PALETTE[1], true));
        assert_eq!(l[1], Cell { ch: 'B', ..BLANK });
        assert_eq!((l[2].fg, l[3].bg, l[4].inverse), (0xff0000, 0x010203, true));
    }

    #[test]
    fn apagar_inserir_e_regiao() {
        let mut t = Term::new(6, 4);
        t.feed(b"abcdef\x1b[1;3H\x1b[2P\x1b[1;1H\x1b[@");
        assert_eq!(text(&t)[0], " abef");
        t.feed(b"\x1b[2J\x1b[H1\r\n2\r\n3\r\n4\x1b[2;3r\x1b[3;1H\n");
        assert_eq!(text(&t), ["1", "3", "", "4"]);
        t.feed(b"\x1b[2;1H\x1bM");
        assert_eq!(text(&t), ["1", "", "3", "4"]);
    }

    #[test]
    fn ecra_alternativo_devolve_o_normal() {
        let mut t = Term::new(8, 3);
        t.feed(b"antes\x1b[?1049h\x1b[Hvi\x1b[6n");
        assert_eq!((text(&t)[0].as_str(), t.reply.as_slice()), ("vi", &b"\x1b[1;3R"[..]));
        t.resize(2);
        t.feed(b"\x1b[?1049l");
        assert_eq!((text(&t)[0].as_str(), t.cursor), ("antes", (5, 0)));
    }

    /// Medida, não verificação: cargo test --release -- --ignored --nocapture
    #[test]
    #[ignore]
    fn velocidade() {
        let text: String = (0..1_000_000).map(|n| format!("{n}\r\n")).collect();
        let mut t = Term::new(48, 24);
        let start = std::time::Instant::now();
        t.feed(text.as_bytes());
        println!("1 milhão de linhas em {:?}", start.elapsed());
    }

    #[test]
    fn lixo_nao_rebenta() {
        let mut t = Term::new(7, 4);
        let mut n = 12345u32;
        for i in 0..300_000 {
            n = n.wrapping_mul(1664525).wrapping_add(1013904223);
            let b = (n >> 16) as u8;
            // Muitas sequências de escape, com números e comandos ao acaso
            t.feed(match b % 6 {
                0 => b"\x1b[",
                1 => b"\x1b",
                2 => b"999;0",
                _ => std::slice::from_ref(&b),
            });
            if i % 997 == 0 {
                t.resize(2 + (b as usize) % 9);
            }
            assert!(t.cursor.0 < t.cols && t.cursor.1 < t.rows && t.grid.len() == t.rows);
            t.reply.clear();
        }
        assert!(t.grid.iter().all(|l| l.len() == 7));
    }
}
