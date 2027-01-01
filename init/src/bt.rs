//! Bluetooth: liga o chip, procura aparelhos e emparelha, a falar com o kernel
//! pela interface de gestão (mgmt), a mesma que o BlueZ usa. O que cada
//! aparelho manda trata-se em `hid`.
//!
//! A interface manda ordens para `/run/bt.sock` (on, off, scan,
//! connect, disconnect, forget) e lê o
//! resultado em `/run/bt.status`.

use std::collections::{HashMap, VecDeque};
use lunar_device::device;
use std::fs;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixDatagram;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::{hid, part};

const SOCKET: &str = "/run/bt.sock";
const STATUS: &str = "/run/bt.status";
pub const LOG: &str = "/run/bt.log";
/// Ligado ou não, e o endereço deste telemóvel
const SAVED: &str = "bluetooth";
/// Chaves e nomes dos aparelhos emparelhados
const KNOWN: &str = "bluetooth-aparelhos";
const FIRMWARE: &str = "/lib/firmware/qca";
const DRIVER: &str = "/sys/bus/serial/drivers/hci_uart_qca";
/// Um aparelho que não se ouve há tanto tempo sai da lista
const GONE: Duration = Duration::from_secs(45);
const MAX: usize = 40;

const NONE: u16 = 0xffff;
const INDEX_LIST: u16 = 0x0003;
const SET_POWERED: u16 = 0x0005;
const SET_CONNECTABLE: u16 = 0x0007;
const SET_BONDABLE: u16 = 0x0009;
const SET_SSP: u16 = 0x000b;
const SET_LE: u16 = 0x000d;
const SET_NAME: u16 = 0x000f;
const LOAD_LINK_KEYS: u16 = 0x0012;
const LOAD_LTKS: u16 = 0x0013;
const DISCONNECT: u16 = 0x0014;
const PIN_REPLY: u16 = 0x0016;
const PIN_REFUSE: u16 = 0x0017;
const SET_IO: u16 = 0x0018;
const PAIR: u16 = 0x0019;
const UNPAIR: u16 = 0x001b;
const CONFIRM: u16 = 0x001c;
const REFUSE: u16 = 0x001d;
const START_DISCOVERY: u16 = 0x0023;
const STOP_DISCOVERY: u16 = 0x0024;
const CONFIRM_NAME: u16 = 0x0025;
const LOAD_IRKS: u16 = 0x0030;
const ADD_DEVICE: u16 = 0x0033;
const REMOVE_DEVICE: u16 = 0x0034;
const UNCONF_LIST: u16 = 0x0036;
const SET_ADDRESS: u16 = 0x0039;
const EV_COMPLETE: u16 = 0x0001;
const EV_STATUS: u16 = 0x0002;
const EV_LINK_KEY: u16 = 0x0009;
const EV_LTK: u16 = 0x000a;
const EV_CONNECTED: u16 = 0x000b;
const EV_PIN: u16 = 0x000e;
const EV_CONFIRM: u16 = 0x000f;
const EV_PASSKEY: u16 = 0x0017;
const EV_IRK: u16 = 0x0018;
const EV_FOUND: u16 = 0x0012;
const EV_DISCOVERING: u16 = 0x0013;

pub fn log(t: impl AsRef<str>) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let up = fs::read_to_string("/proc/uptime").unwrap_or_default();
        let _ = writeln!(f, "[{}] {}", up.split(' ').next().unwrap_or(""), t.as_ref());
    }
}

pub fn check(r: isize) -> io::Result<isize> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r) }
}

pub fn fail(t: impl Into<String>) -> io::Error {
    io::Error::other(t.into())
}

/// Endereço e tipo: 0 clássico, 1 e 2 baixo consumo.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Addr(pub [u8; 6], pub u8);

impl Addr {
    fn text(&self) -> String {
        let a: Vec<String> = self.0.iter().map(|b| format!("{b:02x}")).collect();
        format!("{}/{}", a.join(":"), self.1)
    }

    fn parse(t: &str) -> Option<Self> {
        let (a, kind) = t.split_once('/')?;
        let a: Vec<u8> = a.split(':').filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
        Some(Self(a.try_into().ok()?, kind.parse().ok().filter(|&k| k <= 2)?))
    }

    fn bytes(&self) -> [u8; 7] {
        let mut b = [0; 7];
        b[..6].copy_from_slice(&self.0);
        b[6] = self.1;
        b
    }

    fn read(b: &[u8]) -> Self {
        Self(b[..6].try_into().unwrap(), b[6])
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(t: &str) -> Option<Vec<u8>> {
    (t.len() % 2 == 0 && t.is_ascii()).then(|| (0..t.len()).step_by(2).map_while(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect())
}

/// Aparelho emparelhado, como fica em `KNOWN`.
#[derive(Default, Clone)]
struct Friend {
    kind: String,
    name: String,
    link: Vec<u8>,
    ltk: Vec<Vec<u8>>,
    irk: Vec<u8>,
    /// Descrição HID dos clássicos, para não a pedir de novo
    desc: Vec<u8>,
}

/// O que os fios das ligações partilham com o principal.
#[derive(Default)]
struct Shared {
    friends: HashMap<Addr, Friend>,
    /// a-ligar, ligado
    live: HashMap<Addr, &'static str>,
    note: String,
}

type Common = Arc<Mutex<Shared>>;

impl Shared {
    fn load(&mut self) {
        for l in fs::read_to_string(lunar_vault::path(KNOWN)).unwrap_or_default().lines() {
            let f: Vec<&str> = l.splitn(4, '\t').collect();
            let Some(a) = f.get(1).and_then(|a| Addr::parse(a)) else { continue };
            let e = self.friends.entry(a).or_default();
            match (f[0], f.get(2), f.get(3)) {
                ("nome", Some(kind), Some(name)) => (e.kind, e.name) = (kind.to_string(), name.to_string()),
                ("link", Some(v), _) => e.link = unhex(v).filter(|v| v.len() == 25).unwrap_or_default(),
                ("ltk", Some(v), _) => e.ltk.extend(unhex(v).filter(|v| v.len() == 36)),
                ("irk", Some(v), _) => e.irk = unhex(v).filter(|v| v.len() == 23).unwrap_or_default(),
                ("hid", Some(v), _) => e.desc = unhex(v).unwrap_or_default(),
                _ => {}
            }
        }
    }

    fn save(&self) {
        use std::os::unix::fs::OpenOptionsExt;
        let mut t = String::new();
        for (a, f) in &self.friends {
            let a = a.text();
            t += &format!("nome\t{a}\t{}\t{}\n", f.kind, f.name);
            let keys = [("link", &f.link), ("irk", &f.irk), ("hid", &f.desc)];
            for (k, v) in keys.into_iter().chain(f.ltk.iter().map(|v| ("ltk", v))).filter(|k| !k.1.is_empty()) {
                t += &format!("{k}\t{a}\t{}\n", hex(v));
            }
        }
        // Tem as chaves: só o sistema as pode ler
        let path = lunar_vault::path(KNOWN);
        let tmp = format!("{path}.novo");
        let _ = fs::remove_file(&tmp);
        let r = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)
            .and_then(|mut f| f.write_all(t.as_bytes()).and_then(|_| f.sync_all()))
            .and_then(|_| fs::rename(&tmp, &path));
        if let Err(e) = r {
            log(format!("{KNOWN}: {e}"));
        }
    }
}

/// Acorda o ciclo principal, para publicar o que mudou.
fn nudge() {
    let _ = UnixDatagram::unbound().and_then(|s| s.send_to(b"look", SOCKET));
}

/// Trata de um aparelho noutro fio, até ele se desligar.
fn serve(common: &Common, a: Addr, links: Option<(hid::Link, hid::Link)>) {
    let friend = {
        let mut c = common.lock().unwrap();
        if c.live.contains_key(&a) {
            return;
        }
        c.live.insert(a, "a-ligar");
        c.friends.get(&a).cloned().unwrap_or_default()
    };
    nudge();
    let common = common.clone();
    std::thread::spawn(move || {
        let ready = || {
            let mut c = common.lock().unwrap();
            c.live.insert(a, "ligado");
            c.note.clear();
            drop(c);
            log("aparelho ligado");
            nudge();
        };
        let r = if a.1 != 0 {
            hid::low(&a, &friend.name, ready)
        } else {
            let desc = if friend.desc.is_empty() { hid::describe(&a) } else { Ok(friend.desc.clone()) };
            desc.and_then(|d| {
                let links = links.map_or_else(|| hid::open(&a), Ok)?;
                if friend.desc.is_empty() {
                    let mut c = common.lock().unwrap();
                    if let Some(f) = c.friends.get_mut(&a) {
                        f.desc = d.clone();
                        c.save();
                    }
                }
                ready();
                hid::classic(links, &d, &friend.name)
            })
        };
        let mut c = common.lock().unwrap();
        c.live.remove(&a);
        match r {
            Ok(()) => log("aparelho desligado"),
            Err(e) => {
                log(format!("aparelho: {e}"));
                c.note = format!("{} não ligou. Está ligado e por perto?", if friend.name.is_empty() { "O aparelho" } else { &friend.name });
            }
        }
        drop(c);
        nudge();
    });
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
        self.tell(op, index, data)?;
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

    /// Manda uma ordem sem esperar; a resposta chega com os avisos.
    fn tell(&mut self, op: u16, index: u16, data: &[u8]) -> io::Result<()> {
        let mut m = Vec::new();
        for v in [op, index, data.len() as u16] {
            m.extend(v.to_le_bytes());
        }
        m.extend(data);
        check(unsafe { libc::send(self.fd.as_raw_fd(), m.as_ptr().cast(), m.len(), 0) }).map(drop)
    }

    fn first(&mut self, list: u16) -> io::Result<Option<u16>> {
        let d = self.ask(list, NONE, &[], 3)?;
        Ok((d.len() >= 4).then(|| u16::from_le_bytes([d[2], d[3]])))
    }
}

pub fn wait(fds: &[i32], ms: i32) {
    let mut p: Vec<_> = fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
    unsafe { libc::poll(p.as_mut_ptr(), p.len() as _, ms) };
}

struct Device {
    addr: Addr,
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
    common: Common,
    /// Aparelho a emparelhar
    pairing: Option<Addr>,
}

impl Radio {
    fn publish(&self) {
        let c = self.common.lock().unwrap();
        let mut t = format!("{}\t{}\t{}\n", if self.on { "on" } else { "off" }, self.phase, c.note);
        // Os emparelhados primeiro, mesmo que não estejam por perto
        let mut friends: Vec<_> = c.friends.iter().filter(|f| !f.1.name.is_empty()).collect();
        friends.sort_by(|a, b| a.1.name.cmp(&b.1.name));
        for (a, f) in friends {
            t += &format!("{}\t{}\t{}\t{}\n", c.live.get(a).unwrap_or(&"guardado"), a.text(), f.kind, f.name);
        }
        for d in self.devices.iter().filter(|d| !d.name.is_empty() && c.friends.get(&d.addr).is_none_or(|f| f.name.is_empty())) {
            let state = if self.pairing == Some(d.addr) { "a-ligar" } else { "novo" };
            t += &format!("{state}\t{}\t{}\t{}\n", d.addr.text(), d.kind, d.name);
        }
        let tmp = format!("{STATUS}.novo");
        let _ = fs::write(&tmp, t).and_then(|_| fs::rename(&tmp, STATUS));
    }

    fn save(&self) {
        let a: Vec<String> = self.addr.iter().map(|b| format!("{b:02x}")).collect();
        let path = lunar_vault::path(SAVED);
        let tmp = format!("{path}.novo");
        let r = fs::write(&tmp, format!("ligado={}\nendereco={}\n", self.on as u8, a.join(":")));
        if let Err(e) = r.and_then(|_| fs::rename(&tmp, &path)) {
            log(format!("{SAVED}: {e}"));
        }
    }

    fn load(&mut self) {
        let t = fs::read_to_string(lunar_vault::path(SAVED)).unwrap_or_default();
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
                let own = device().get("name").unwrap_or("LunarOS").as_bytes();
                let n = own.len().min(248);
                name[..n].copy_from_slice(&own[..n]);
                let (links, ltks, irks) = self.keys();
                let all = [
                    (SET_NAME, &name[..]), (SET_SSP, &[1][..]), (SET_LE, &[1]), (SET_BONDABLE, &[1]), (SET_CONNECTABLE, &[1]),
                    // Mostra um código e confirma: é o que faz um ecrã táctil
                    (SET_IO, &[1]), (LOAD_LINK_KEYS, &links), (LOAD_LTKS, &ltks), (LOAD_IRKS, &irks),
                ];
                for (op, data) in all {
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

    /// Chaves guardadas, no formato das ordens que as carregam.
    fn keys(&self) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
        let c = self.common.lock().unwrap();
        let pack = |head: &[u8], all: Vec<&Vec<u8>>| {
            let all: Vec<_> = all.into_iter().filter(|k| !k.is_empty()).collect();
            let mut b = head.to_vec();
            b.extend((all.len() as u16).to_le_bytes());
            all.iter().for_each(|k| b.extend(*k));
            b
        };
        let f = || c.friends.values();
        (pack(&[0], f().map(|f| &f.link).collect()), pack(&[], f().flat_map(|f| &f.ltk).collect()), pack(&[], f().map(|f| &f.irk).collect()))
    }

    /// Pede ao kernel que se ligue sozinho aos de baixo consumo conhecidos.
    fn watch_friends(&mut self) {
        let all: Vec<Addr> = self.common.lock().unwrap().friends.keys().filter(|a| a.1 != 0).copied().collect();
        for a in all {
            self.order(ADD_DEVICE, &[&a.bytes()[..], &[2]].concat());
        }
    }

    fn order(&mut self, op: u16, data: &[u8]) -> bool {
        let Some((m, index)) = &mut self.mgmt else { return false };
        m.ask(op, *index, data, 5).inspect_err(|e| log(e.to_string())).is_ok()
    }

    fn note(&self, t: impl Into<String>) {
        self.common.lock().unwrap().note = t.into();
    }

    /// Toque num aparelho da lista.
    fn connect(&mut self, a: Addr) {
        if !self.on || self.pairing.is_some() {
            return;
        }
        self.note("");
        if self.common.lock().unwrap().friends.contains_key(&a) {
            if a.1 != 0 {
                self.order(ADD_DEVICE, &[&a.bytes()[..], &[2]].concat());
            }
            return serve(&self.common, a, None);
        }
        // Com a procura a meio, emparelhar falha muitas vezes
        if self.phase == "a-procurar" {
            self.order(STOP_DISCOVERY, &[7]);
            self.phase = "parado";
        }
        self.pairing = Some(a);
        let Some((m, index)) = &mut self.mgmt else { return };
        log("a emparelhar");
        if let Err(e) = m.tell(PAIR, *index, &[&a.bytes()[..], &[1]].concat()) {
            log(format!("emparelhar: {e}"));
            self.pairing = None;
        }
    }

    fn disconnect(&mut self, a: Addr) {
        if a.1 == 0 {
            hid::drop_classic(&a);
        } else {
            // Senão o kernel voltava a ligá-lo logo a seguir
            self.order(REMOVE_DEVICE, &a.bytes());
        }
        self.order(DISCONNECT, &a.bytes());
    }

    fn forget(&mut self, a: Addr) {
        self.disconnect(a);
        self.order(UNPAIR, &[&a.bytes()[..], &[1]].concat());
        let mut c = self.common.lock().unwrap();
        c.friends.remove(&a);
        c.note.clear();
        c.save();
    }

    fn paired(&mut self, status: u8) {
        let Some(a) = self.pairing.take() else { return };
        // 0x13: já estava emparelhado
        if status != 0 && status != 0x13 {
            log(format!("emparelhar: erro {status:#x}"));
            let mut c = self.common.lock().unwrap();
            c.friends.remove(&a);
            c.note = "Não emparelhou. Põe o aparelho em modo de emparelhar e tenta outra vez".into();
            return;
        }
        log("emparelhado");
        let seen = self.devices.iter().find(|d| d.addr == a).map(|d| (d.kind.to_string(), d.name.clone()));
        {
            let mut c = self.common.lock().unwrap();
            let f = c.friends.entry(a).or_default();
            if let Some(s) = seen {
                (f.kind, f.name) = s;
            }
            c.note.clear();
            c.save();
        }
        serve(&self.common, a, None);
        if a.1 != 0 {
            self.order(ADD_DEVICE, &[&a.bytes()[..], &[2]].concat());
        }
    }

    /// Chaves e perguntas do emparelhamento.
    fn security(&mut self, code: u16, d: &[u8]) {
        let friend = |r: &Self, a: Addr, f: &dyn Fn(&mut Friend)| {
            let mut c = r.common.lock().unwrap();
            // Só se guardam chaves de quem se escolheu
            if r.pairing == Some(a) || c.friends.contains_key(&a) {
                f(c.friends.entry(a).or_default());
                if r.pairing.is_none() {
                    c.save();
                }
            }
        };
        match code {
            EV_LINK_KEY if d.len() >= 26 && d[0] != 0 => friend(self, Addr::read(&d[1..8]), &|f| f.link = d[1..26].to_vec()),
            EV_LTK if d.len() >= 37 && d[0] != 0 => friend(self, Addr::read(&d[1..8]), &|f| {
                // Uma chave por sentido: a nova substitui a antiga
                f.ltk.retain(|k| k[7..9] != d[8..10]);
                f.ltk.push(d[1..37].to_vec());
            }),
            EV_IRK if d.len() >= 30 && d[0] != 0 => {
                let me = Addr::read(&d[7..14]);
                // O aparelho esconde o endereço: daqui em diante usa-se o verdadeiro
                if let Some(old) = self.pairing.filter(|p| p.0 == d[1..7] && *p != me) {
                    self.pairing = Some(me);
                    self.devices.iter_mut().filter(|x| x.addr == old).for_each(|x| x.addr = me);
                }
                friend(self, me, &|f| f.irk = d[7..30].to_vec());
            }
            // Só responde a quem se tocou na lista
            EV_CONFIRM if d.len() >= 12 => {
                let ok = self.pairing == Some(Addr::read(d));
                self.order(if ok { CONFIRM } else { REFUSE }, &d[..7]);
            }
            EV_PIN if d.len() >= 8 => {
                let a = Addr::read(d);
                if self.pairing != Some(a) {
                    self.order(PIN_REFUSE, &d[..7]);
                    return;
                }
                let kind = self.devices.iter().find(|x| x.addr == a).map_or("", |x| x.kind);
                let mut pin = [0u8; 16];
                pin[..4].copy_from_slice(b"0000");
                // Um rato não tem como o escrever: usa sempre 0000
                if kind == "teclado" {
                    let mut dice = [0u8; 4];
                    let _ = fs::File::open("/dev/urandom").and_then(|mut f| io::Read::read_exact(&mut f, &mut dice));
                    (0..4).for_each(|i| pin[i] = b'0' + dice[i] % 10);
                    self.note(format!("Escreve {} no teclado e carrega em Enter", String::from_utf8_lossy(&pin[..4])));
                }
                self.order(PIN_REPLY, &[&d[..7], &[4], &pin].concat());
            }
            EV_PASSKEY if d.len() >= 12 => {
                let key = u32::from_le_bytes(d[7..11].try_into().unwrap());
                self.note(format!("Escreve {key:06} no teclado e carrega em Enter"));
            }
            EV_CONNECTED if d.len() >= 7 => {
                let a = Addr::read(d);
                if a.1 != 0 && self.pairing.is_none() && self.common.lock().unwrap().friends.contains_key(&a) {
                    serve(&self.common, a, None);
                }
            }
            _ => {}
        }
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
            self.watch_friends();
            self.scan();
        }
        self.publish();
    }

    /// Procura uns 10 segundos, aparelhos clássicos e de baixo consumo.
    fn scan(&mut self) {
        let Some((m, index)) = self.mgmt.as_mut().filter(|_| self.on && self.phase == "parado" && self.pairing.is_none()) else { return };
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
                EV_COMPLETE | EV_STATUS if d.len() >= 3 && d[..2] == PAIR.to_le_bytes() => {
                    self.paired(d[2]);
                    changed = true;
                }
                EV_LINK_KEY | EV_LTK | EV_IRK | EV_CONFIRM | EV_PIN | EV_PASSKEY | EV_CONNECTED => {
                    self.security(code, &d);
                    changed = true;
                }
                _ => {}
            }
        }
        let before = self.devices.len();
        self.devices.retain(|d| d.seen.elapsed() < GONE || self.pairing == Some(d.addr));
        changed || before != self.devices.len()
    }

    fn found(&mut self, d: &[u8]) {
        let addr = Addr::read(d);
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
        "scan" if r.on => {
            let all = [(48, "som", "Auscultadores"), (61, "teclado", "Teclado"), (80, "telefone", "Telemóvel")];
            r.devices = all.iter().map(|&(n8, kind, n)| Device { addr: Addr([n8; 6], 1), rssi: -(n8 as i8), kind, name: n.into(), seen: Instant::now() }).collect();
        }
        _ => {
            // Emparelha a fingir, para se verem os estados
            let mut c = r.common.lock().unwrap();
            match order.split_once('\t').and_then(|(o, a)| Some((o, Addr::parse(a)?))) {
                Some(("connect", a)) => {
                    if let Some(d) = r.devices.iter().find(|d| d.addr == a) {
                        c.friends.insert(a, Friend { kind: d.kind.into(), name: d.name.clone(), ..Default::default() });
                    }
                    c.live.insert(a, "a-ligar");
                    drop(c);
                    r.publish();
                    std::thread::sleep(Duration::from_secs(3));
                    r.common.lock().unwrap().live.insert(a, "ligado");
                }
                Some(("disconnect", a)) => drop(c.live.remove(&a)),
                Some(("forget", a)) => {
                    c.live.remove(&a);
                    c.friends.remove(&a);
                }
                _ => {}
            }
        }
    }
    r.publish();
}

pub fn run() {
    let _ = fs::remove_file(SOCKET);
    let sock = match UnixDatagram::bind(SOCKET) {
        Ok(s) => s,
        Err(e) => return log(format!("{SOCKET}: {e}")),
    };
    let mut r = Radio { mgmt: None, on: false, phase: "parado", devices: Vec::new(), addr: [0; 6], common: Common::default(), pairing: None };
    r.publish();
    let fake = fs::read_to_string("/proc/cmdline").is_ok_and(|c| c.split_whitespace().any(|w| w == "lunar.wifi=demo"));
    if !fake {
        // As chaves dos aparelhos estão no cofre
        while !lunar_vault::ready() {
            std::thread::sleep(Duration::from_millis(200));
        }
        r.load();
        r.common.lock().unwrap().load();
        if device().get("radio") != Some("wcn3990") || !fs::exists(DRIVER).unwrap_or(false) {
            (r.on, r.phase) = (false, "sem-radio");
            r.publish();
        } else if r.on {
            r.power(true);
        }
    }
    if !fake && r.phase != "sem-radio" {
        let common = r.common.clone();
        std::thread::spawn(move || {
            hid::listen(|who, links| {
                let a = Addr(who, 0);
                let known = common.lock().unwrap().friends.contains_key(&a);
                if known {
                    serve(&common, a, Some(links));
                }
            })
        });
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
                // Sem ligação ao controlador, ligar começa-o do princípio
                "restart" if r.on => {
                    r.power(false);
                    r.mgmt = None;
                    r.power(true);
                }
                "restart" => {}
                "scan" => {
                    r.scan();
                    due = true;
                }
                "look" => due = true,
                _ => {
                    match order.split_once('\t').and_then(|(o, a)| Some((o, Addr::parse(a)?))) {
                        Some(("connect", a)) => r.connect(a),
                        Some(("disconnect", a)) => r.disconnect(a),
                        Some(("forget", a)) => r.forget(a),
                        _ => {}
                    }
                    due = true;
                }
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
