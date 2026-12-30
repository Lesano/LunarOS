//! Bluetooth: liga o chip e procura aparelhos, a falar com o kernel pela
//! interface de gestão (mgmt), a mesma que o BlueZ usa.
//!
//! A interface manda ordens para `/run/bt.sock` (on, off, scan) e lê o
//! resultado em `/run/bt.status`.

use std::collections::VecDeque;
use std::fs;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixDatagram;
use std::time::{Duration, Instant};

use crate::part;

const SOCKET: &str = "/run/bt.sock";
const STATUS: &str = "/run/bt.status";
pub const LOG: &str = "/run/bt.log";
/// Ligado ou não, e o endereço deste telemóvel
const SAVED: &str = "/data/bluetooth";
const FIRMWARE: &str = "/lib/firmware/qca";
const DRIVER: &str = "/sys/bus/serial/drivers/hci_uart_qca";
/// Um aparelho que não se ouve há tanto tempo sai da lista
const GONE: Duration = Duration::from_secs(45);
const MAX: usize = 40;

const NONE: u16 = 0xffff;
const INDEX_LIST: u16 = 0x0003;
const SET_POWERED: u16 = 0x0005;
const SET_SSP: u16 = 0x000b;
const SET_LE: u16 = 0x000d;
const SET_NAME: u16 = 0x000f;
const START_DISCOVERY: u16 = 0x0023;
const CONFIRM_NAME: u16 = 0x0025;
const UNCONF_LIST: u16 = 0x0036;
const SET_ADDRESS: u16 = 0x0039;
const EV_COMPLETE: u16 = 0x0001;
const EV_STATUS: u16 = 0x0002;
const EV_FOUND: u16 = 0x0012;
const EV_DISCOVERING: u16 = 0x0013;

fn log(t: impl AsRef<str>) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let up = fs::read_to_string("/proc/uptime").unwrap_or_default();
        let _ = writeln!(f, "[{}] {}", up.split(' ').next().unwrap_or(""), t.as_ref());
    }
}

fn check(r: isize) -> io::Result<isize> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

fn fail(t: impl Into<String>) -> io::Error {
    io::Error::other(t.into())
}

type Event = (u16, Vec<u8>);

struct Mgmt {
    fd: OwnedFd,
    /// Avisos que chegaram enquanto se esperava por uma resposta
    late: VecDeque<Event>,
}

impl Mgmt {
    fn open() -> io::Result<Self> {
        let kind = libc::SOCK_RAW | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
        let fd = check(unsafe { libc::socket(libc::AF_BLUETOOTH, kind, 1) } as isize)?;
        let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
        // sockaddr_hci: família, aparelho (nenhum), canal de controlo
        let a = [libc::AF_BLUETOOTH as u16, NONE, 3];
        check(unsafe { libc::bind(fd.as_raw_fd(), a.as_ptr().cast(), 6) } as isize)?;
        Ok(Self { fd, late: VecDeque::new() })
    }

    fn read(&self) -> Option<Event> {
        let mut b = [0u8; 2048];
        let n = unsafe { libc::recv(self.fd.as_raw_fd(), b.as_mut_ptr().cast(), b.len(), 0) };
        (n >= 6).then(|| (u16::from_le_bytes([b[0], b[1]]), b[6..n as usize].to_vec()))
    }

    fn next(&mut self) -> Option<Event> {
        self.late.pop_front().or_else(|| self.read())
    }

    /// Manda uma ordem e espera pela resposta dela.
    fn ask(&mut self, op: u16, index: u16, data: &[u8], limit: u64) -> io::Result<Vec<u8>> {
        let mut m = Vec::new();
        for v in [op, index, data.len() as u16] {
            m.extend(v.to_le_bytes());
        }
        m.extend(data);
        check(unsafe { libc::send(self.fd.as_raw_fd(), m.as_ptr().cast(), m.len(), 0) })?;
        let end = Instant::now() + Duration::from_secs(limit);
        while Instant::now() < end {
            match self.read() {
                Some((EV_COMPLETE | EV_STATUS, d)) if d.len() >= 3 && d[..2] == op.to_le_bytes() => {
                    return if d[2] == 0 { Ok(d[3..].to_vec()) } else { Err(fail(format!("ordem {op:#x}: erro {:#x}", d[2]))) };
                }
                Some(e) => self.late.push_back(e),
                None => wait(&[self.fd.as_raw_fd()], 200),
            }
        }
        Err(fail(format!("ordem {op:#x}: sem resposta")))
    }

    fn first(&mut self, list: u16) -> io::Result<Option<u16>> {
        let d = self.ask(list, NONE, &[], 3)?;
        Ok((d.len() >= 4).then(|| u16::from_le_bytes([d[2], d[3]])))
    }
}

fn wait(fds: &[i32], ms: i32) {
    let mut p: Vec<_> = fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as _, ms) };
}

struct Device {
    addr: [u8; 6],
    rssi: i8,
    kind: &'static str,
    name: String,
    seen: Instant,
}

/// Nome e tipo, dos campos que o aparelho anuncia.
fn describe(mut eir: &[u8]) -> (String, &'static str) {
    let (mut name, mut kind) = (String::new(), "outro");
    while eir.len() >= 2 && eir[0] > 0 && eir.len() > eir[0] as usize {
        let (field, rest) = eir[1..].split_at(eir[0] as usize);
        eir = rest;
        let d = &field[1..];
        match field[0] {
            9 => name = String::from_utf8_lossy(d).into(),
            8 if name.is_empty() => name = String::from_utf8_lossy(d).into(),
            // Classe do aparelho (clássico): categoria nos bits 8 a 12
            0x0d if d.len() == 3 => {
                kind = match (d[1] & 0x1f, d[0] >> 6) {
                    (1, _) => "computador",
                    (2, _) => "telefone",
                    (4, _) => "som",
                    (5, 1 | 3) => "teclado",
                    (5, 2) => "rato",
                    (5, _) => "comando",
                    (7, _) => "relogio",
                    _ => kind,
                }
            }
            // Aparência (de baixo consumo): categoria nos 10 bits de cima
            0x19 if d.len() == 2 => {
                let a = u16::from_le_bytes([d[0], d[1]]);
                kind = match (a >> 6, a & 0x3f) {
                    (1, _) => "telefone",
                    (2, _) => "computador",
                    (3, _) => "relogio",
                    (15, 1) => "teclado",
                    (15, 2) => "rato",
                    (15, _) => "comando",
                    (33 | 37, _) => "som",
                    _ => kind,
                }
            }
            _ => {}
        }
    }
    // Tabulações e mudanças de linha separam os campos no ficheiro
    let name = name.trim_end_matches('\0').replace(|c: char| c.is_control(), " ");
    (name.trim().to_string(), kind)
}

struct Radio {
    mgmt: Option<(Mgmt, u16)>,
    on: bool,
    /// a-iniciar, parado, a-procurar, falhou, sem-radio
    phase: &'static str,
    devices: Vec<Device>,
    addr: [u8; 6],
}

impl Radio {
    fn publish(&self) {
        let mut t = format!("{}\t{}\n", if self.on { "on" } else { "off" }, self.phase);
        for d in self.devices.iter().filter(|d| !d.name.is_empty()) {
            t += &format!("{}\t{}\t{}\n", d.rssi, d.kind, d.name);
        }
        let tmp = format!("{STATUS}.novo");
        let _ = fs::write(&tmp, t).and_then(|_| fs::rename(&tmp, STATUS));
    }

    fn save(&self) {
        let a: Vec<String> = self.addr.iter().map(|b| format!("{b:02x}")).collect();
        let tmp = format!("{SAVED}.novo");
        let r = fs::write(&tmp, format!("ligado={}\nendereco={}\n", self.on as u8, a.join(":")));
        if let Err(e) = r.and_then(|_| fs::rename(&tmp, SAVED)) {
            log(format!("{SAVED}: {e}"));
        }
    }

    fn load(&mut self) {
        let t = fs::read_to_string(SAVED).unwrap_or_default();
        for (k, v) in t.lines().filter_map(|l| l.split_once('=')) {
            match k {
                "ligado" => self.on = v == "1",
                "endereco" => {
                    let a: Vec<u8> = v.split(':').filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
                    self.addr = a.try_into().unwrap_or([0; 6]);
                }
                _ => {}
            }
        }
        if self.addr == [0; 6] {
            // O chip não traz endereço: fica um ao acaso, sempre o mesmo daqui em
            // diante. O último octeto é o primeiro a ler-se: local e individual.
            let r = fs::File::open("/dev/urandom").and_then(|mut f| io::Read::read_exact(&mut f, &mut self.addr));
            if let Err(e) = r {
                log(format!("endereço: {e}"));
            }
            self.addr[5] = self.addr[5] & 0xfc | 2;
            self.save();
        }
    }

    /// Arranja o rádio: firmware no sítio, controlador do kernel e endereço.
    fn find(&mut self) -> io::Result<()> {
        firmware()?;
        // O kernel arrancou o chip antes de haver firmware, e o que leu dele
        // não vale: começa de novo
        rebind()?;
        let mut m = Mgmt::open()?;
        for _ in 0..100 {
            if let Some(index) = m.first(INDEX_LIST)? {
                let mut name = [0u8; 260];
                name[..12].copy_from_slice(b"Mi 8 Lite\0\0\0");
                for (op, data) in [(SET_NAME, &name[..]), (SET_SSP, &[1][..]), (SET_LE, &[1][..])] {
                    if let Err(e) = m.ask(op, index, data, 5) {
                        log(e.to_string());
                    }
                }
                self.mgmt = Some((m, index));
                return Ok(());
            }
            if let Some(index) = m.first(UNCONF_LIST)? {
                m.ask(SET_ADDRESS, index, &self.addr, 20)?;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Err(fail("o rádio não respondeu"))
    }

    fn power(&mut self, on: bool) {
        self.on = on;
        self.devices.clear();
        self.phase = if on { "a-iniciar" } else { "parado" };
        self.publish();
        if on && self.mgmt.is_none() {
            if let Err(e) = self.find() {
                log(format!("rádio: {e}"));
                self.phase = "falhou";
                return self.publish();
            }
        }
        let Some((m, index)) = &mut self.mgmt else { return };
        match m.ask(SET_POWERED, *index, &[on as u8], 25) {
            Ok(_) => log(if on { "ligado" } else { "desligado" }),
            Err(e) => {
                log(format!("ligar={on}: {e}"));
                if on {
                    (self.phase, self.mgmt) = ("falhou", None);
                }
            }
        }
        if on && self.phase != "falhou" {
            self.phase = "parado";
            self.scan();
        }
        self.publish();
    }

    /// Procura uns 10 segundos, aparelhos clássicos e de baixo consumo.
    fn scan(&mut self) {
        let Some((m, index)) = self.mgmt.as_mut().filter(|_| self.on && self.phase == "parado") else { return };
        match m.ask(START_DISCOVERY, *index, &[7], 5) {
            Ok(_) => self.phase = "a-procurar",
            Err(e) => log(format!("procura: {e}")),
        }
    }

    /// Trata os avisos do kernel; devolve se a lista mudou.
    fn events(&mut self) -> bool {
        let mut changed = false;
        while let Some((code, d)) = self.mgmt.as_mut().and_then(|m| m.0.next()) {
            match code {
                EV_DISCOVERING if d.len() >= 2 && d[1] == 0 && self.phase == "a-procurar" => {
                    self.phase = "parado";
                    let n = self.devices.iter().filter(|d| !d.name.is_empty()).count();
                    log(format!("{} aparelhos, {n} com nome", self.devices.len()));
                    changed = true;
                }
                EV_FOUND if d.len() >= 14 => {
                    self.found(&d);
                    changed = true;
                }
                _ => {}
            }
        }
        let before = self.devices.len();
        self.devices.retain(|d| d.seen.elapsed() < GONE);
        changed || before != self.devices.len()
    }

    fn found(&mut self, d: &[u8]) {
        let addr: [u8; 6] = d[..6].try_into().unwrap();
        let (name, kind) = describe(&d[14..]);
        // O kernel pergunta se já se sabe o nome; se não, vai pedi-lo
        if d[8] & 1 != 0 {
            let known = self.devices.iter().any(|x| x.addr == addr && !x.name.is_empty());
            if let Some((m, index)) = &mut self.mgmt {
                let mut b = d[..7].to_vec();
                b.push(known as u8);
                let _ = m.ask(CONFIRM_NAME, *index, &b, 2);
            }
        }
        let (rssi, seen) = (d[7] as i8, Instant::now());
        if let Some(x) = self.devices.iter_mut().find(|x| x.addr == addr) {
            (x.rssi, x.seen) = (rssi, seen);
            if !name.is_empty() {
                x.name = name;
            }
            if kind != "outro" {
                x.kind = kind;
            }
        } else if self.devices.len() < MAX * 4 {
            self.devices.push(Device { addr, rssi, kind, name, seen });
        }
    }
}

/// O firmware deste telemóvel está numa partição só dele: copia-o para onde o
/// kernel o procura. A partição só se abre para leitura.
fn firmware() -> io::Result<()> {
    if fs::exists(format!("{FIRMWARE}/crbtfw21.tlv"))? {
        return Ok(());
    }
    let at = "/mnt/bluetooth";
    if !fs::exists(format!("{at}/image"))? {
        part::mount_ro("bluetooth", at)?;
    }
    fs::create_dir_all(FIRMWARE)?;
    for f in ["crnv21.bin", "crbtfw21.tlv"] {
        fs::copy(format!("{at}/image/{f}"), format!("{FIRMWARE}/{f}"))?;
    }
    Ok(())
}

fn rebind() -> io::Result<()> {
    let dev = fs::read_dir(DRIVER)?
        .flatten()
        .map(|e| e.file_name())
        .find(|n| n.to_string_lossy().starts_with("serial"))
        .ok_or_else(|| fail("o kernel não encontrou o chip"))?;
    log("a reiniciar o controlador");
    fs::write(format!("{DRIVER}/unbind"), dev.as_encoded_bytes())?;
    fs::write(format!("{DRIVER}/bind"), dev.as_encoded_bytes())
}

/// Aparelhos a fingir, para experimentar o ecrã no emulador.
fn demo(r: &mut Radio, order: &str) {
    match order {
        "on" | "off" => {
            (r.on, r.phase) = (order == "on", "parado");
            r.devices.clear();
        }
        _ if r.on => {
            let all = [(-48, "som", "Auscultadores"), (-61, "teclado", "Teclado"), (-80, "telefone", "Telemóvel")];
            r.devices = all.iter().map(|&(rssi, kind, n)| Device { addr: [0; 6], rssi, kind, name: n.into(), seen: Instant::now() }).collect();
        }
        _ => {}
    }
    r.publish();
}

pub fn run() {
    let _ = fs::remove_file(SOCKET);
    let sock = match UnixDatagram::bind(SOCKET) {
        Ok(s) => s,
        Err(e) => return log(format!("{SOCKET}: {e}")),
    };
    let mut r = Radio { mgmt: None, on: false, phase: "parado", devices: Vec::new(), addr: [0; 6] };
    r.publish();
    let fake = fs::read_to_string("/proc/cmdline").is_ok_and(|c| c.split_whitespace().any(|w| w == "lunar.wifi=demo"));
    if !fake {
        while !fs::exists(part::DATA_READY).unwrap_or(false) {
            std::thread::sleep(Duration::from_millis(200));
        }
        r.load();
        if !fs::exists(DRIVER).unwrap_or(false) {
            (r.on, r.phase) = (false, "sem-radio");
            r.publish();
        } else if r.on {
            r.power(true);
        }
    }
    let _ = sock.set_nonblocking(true);
    let mut buf = [0; 64];
    let mut shown = Instant::now();
    let mut due = false;
    loop {
        let mut fds = vec![sock.as_raw_fd()];
        fds.extend(r.mgmt.as_ref().map(|m| m.0.fd.as_raw_fd()));
        // Desligado não há nada a vigiar: dorme até à próxima ordem
        wait(&fds, if due { 300 } else if r.on { 5000 } else { -1 });
        while let Ok(n) = sock.recv(&mut buf) {
            let order = String::from_utf8_lossy(&buf[..n]).to_string();
            if fake {
                demo(&mut r, &order);
                continue;
            }
            match order.as_str() {
                _ if r.phase == "sem-radio" => {}
                "on" | "off" => {
                    let on = order == "on";
                    if on != r.on || r.phase == "falhou" {
                        r.power(on);
                        r.save();
                    }
                }
                "scan" => {
                    r.scan();
                    due = true;
                }
                _ => {}
            }
        }
        if fake {
            continue;
        }
        due |= r.events();
        // Os anúncios chegam às dezenas por segundo: publica com calma
        if due && shown.elapsed() >= Duration::from_millis(300) {
            r.devices.sort_by_key(|d| -(d.rssi as i32));
            r.publish();
            (shown, due) = (Instant::now(), false);
        }
    }
}
