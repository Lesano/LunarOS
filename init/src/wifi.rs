//! Wi-Fi por nl80211 (netlink), sem programas externos.
//!
//! O serviço recebe ordens em SOCKET e publica o estado em STATUS, que a
//! interface lê. As palavras-passe das redes que já ligaram ficam em SAVED, se
//! houver espaço de dados; nunca vão para o registo.

use crate::net;
use crate::wpa::{self, Handshake, Step};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixDatagram;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub const STATUS: &str = "/run/wifi.status";
pub const LOG: &str = "/run/wifi.log";
const SOCKET: &str = "/run/wifi.sock";
const DEV: &str = "wlan0";
const SAVED: &str = "wifi";
/// Endereços escolhidos à mão: rede, tabulação, "ip máscara router dns"
const MANUAL: &str = "wifi.ip";

const NLM_REQUEST: u16 = 1;
const NLM_ACK: u16 = 4;
const NLM_DUMP: u16 = 0x300;
const GENL_CTRL: u16 = 16;

const CMD_NEW_KEY: u8 = 11;
const CMD_SET_STATION: u8 = 18;
const CMD_GET_STATION: u8 = 17;
const ATTR_STA_INFO: u16 = 21;
const CMD_CONNECT: u8 = 46;
const CMD_DISCONNECT: u8 = 48;
const CMD_GET_SCAN: u8 = 32;
const CMD_TRIGGER_SCAN: u8 = 33;
const CMD_NEW_SCAN_RESULTS: u8 = 34;
const CMD_SCAN_ABORTED: u8 = 35;
const ATTR_IFINDEX: u16 = 3;
const ATTR_SCAN_SSIDS: u16 = 45;
const ATTR_BSS: u16 = 47;
const ATTR_MAC: u16 = 6;
const ATTR_WIPHY_FREQ: u16 = 38;
const ATTR_IE: u16 = 42;
const ATTR_SSID: u16 = 52;
const ATTR_AUTH_TYPE: u16 = 53;
const ATTR_REASON: u16 = 54;
const ATTR_STA_FLAGS2: u16 = 67;
const ATTR_CONTROL_PORT: u16 = 68;
const ATTR_PRIVACY: u16 = 70;
const ATTR_TIMED_OUT: u16 = 65;
const ATTR_STATUS_CODE: u16 = 72;
const ATTR_PAIRWISE: u16 = 73;
const ATTR_GROUP: u16 = 74;
const ATTR_WPA_VERSIONS: u16 = 75;
const ATTR_AKM: u16 = 76;
const ATTR_KEY: u16 = 80;
/// Cifras e acordos escrevem-se 00-0F-AC:tipo
const SUITE: u32 = 0x000f_ac00;
const ETH_EAPOL: u16 = 0x888e;

#[derive(Clone)]
pub struct Network {
    pub ssid: String,
    pub dbm: i32,
    pub mhz: u32,
    pub secure: bool,
    /// Wi-Fi 4 ou 5; 0 se for mais antigo
    pub era: u8,
    /// A mesma rede na outra banda
    pub spare: Option<Box<Network>>,
    bssid: [u8; 6],
    rsn: Option<Vec<u8>>,
}

fn check(r: isize) -> io::Result<usize> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r as usize) }
}

fn attr(kind: u16, data: &[u8]) -> Vec<u8> {
    let mut v = ((data.len() + 4) as u16).to_le_bytes().to_vec();
    v.extend(kind.to_le_bytes());
    v.extend(data);
    v.resize(v.len().next_multiple_of(4), 0);
    v
}

fn attrs(mut b: &[u8]) -> Vec<(u16, &[u8])> {
    let mut v = Vec::new();
    while b.len() >= 4 {
        let n = u16::from_le_bytes([b[0], b[1]]) as usize;
        if n < 4 || n > b.len() {
            break;
        }
        // Os dois bits de cima são marcas (aninhado, ordem de rede)
        v.push((u16::from_le_bytes([b[2], b[3]]) & 0x3fff, &b[4..n]));
        b = &b[n.next_multiple_of(4).min(b.len())..];
    }
    v
}

fn find<'a>(b: &'a [u8], kind: u16) -> Option<&'a [u8]> {
    attrs(b).into_iter().find(|a| a.0 == kind).map(|a| a.1)
}

fn num(b: &[u8]) -> u32 {
    b.iter().take(4).rev().fold(0, |n, x| n << 8 | *x as u32)
}

struct Netlink {
    fd: OwnedFd,
    family: u16,
    groups: HashMap<String, u32>,
}

impl Netlink {
    fn open() -> io::Result<Self> {
        let kind = libc::SOCK_RAW | libc::SOCK_CLOEXEC;
        let fd = check(unsafe { libc::socket(libc::AF_NETLINK, kind, libc::NETLINK_GENERIC) } as isize)?;
        let mut n = Self { fd: unsafe { OwnedFd::from_raw_fd(fd as i32) }, family: GENL_CTRL, groups: HashMap::new() };
        let t = libc::timeval { tv_sec: 15, tv_usec: 0 };
        n.option(libc::SOL_SOCKET, libc::SO_RCVTIMEO, &t)?;
        let mut a: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
        a.nl_family = libc::AF_NETLINK as _;
        let len = std::mem::size_of_val(&a) as _;
        check(unsafe { libc::bind(n.fd.as_raw_fd(), (&a as *const libc::sockaddr_nl).cast(), len) } as isize)?;

        // CTRL_CMD_GETFAMILY pelo nome
        let r = n.request(3, 0, &attr(2, b"nl80211\0"))?;
        let info = r.first().map(|m| &m.1[..]).unwrap_or(&[]);
        let family = find(info, 1).ok_or_else(|| io::Error::other("kernel sem nl80211"))?;
        for (_, g) in attrs(find(info, 7).unwrap_or(&[])) {
            let name = String::from_utf8_lossy(find(g, 1).unwrap_or(&[])).trim_end_matches('\0').to_string();
            n.groups.insert(name, find(g, 2).map_or(0, num));
        }
        n.family = num(family) as u16;
        Ok(n)
    }

    fn subscribe(&self, group: &str) -> io::Result<()> {
        let id = self.groups.get(group).ok_or_else(|| io::Error::other("grupo nl80211 em falta"))?;
        self.option(libc::SOL_NETLINK, libc::NETLINK_ADD_MEMBERSHIP, id)
    }

    fn option<T>(&self, level: i32, name: i32, v: &T) -> io::Result<()> {
        let len = std::mem::size_of::<T>() as _;
        check(unsafe { libc::setsockopt(self.fd.as_raw_fd(), level, name, (v as *const T).cast(), len) } as isize)?;
        Ok(())
    }

    /// Um pacote pode trazer várias mensagens: (tipo, conteúdo).
    fn recv(&self) -> io::Result<Vec<(u16, Vec<u8>)>> {
        let mut buf = vec![0u8; 65536];
        let n = check(unsafe { libc::recv(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), 0) })?;
        let mut b = &buf[..n];
        let mut v = Vec::new();
        while b.len() >= 16 {
            let len = num(b) as usize;
            if len < 16 || len > b.len() {
                break;
            }
            v.push((u16::from_le_bytes([b[4], b[5]]), b[16..len].to_vec()));
            b = &b[len.next_multiple_of(4).min(b.len())..];
        }
        Ok(v)
    }

    /// Envia e junta as respostas (comando, atributos) até à confirmação.
    fn request(&self, cmd: u8, flags: u16, body: &[u8]) -> io::Result<Vec<(u8, Vec<u8>)>> {
        let mut m = ((20 + body.len()) as u32).to_le_bytes().to_vec();
        m.extend(self.family.to_le_bytes());
        m.extend((NLM_REQUEST | NLM_ACK | flags).to_le_bytes());
        m.extend([0; 8]);
        m.extend([cmd, 1, 0, 0]);
        m.extend(body);
        check(unsafe { libc::send(self.fd.as_raw_fd(), m.as_ptr().cast(), m.len(), 0) })?;
        let mut out = Vec::new();
        loop {
            for (kind, data) in self.recv()? {
                match kind {
                    2 | 3 => {
                        let e = num(&data) as i32;
                        return if e == 0 { Ok(out) } else { Err(io::Error::from_raw_os_error(-e)) };
                    }
                    _ if data.len() >= 4 => out.push((data[0], data[4..].to_vec())),
                    _ => {}
                }
            }
        }
    }
}

/// Liga a interface de rede (o ath10k só arranca o rádio aqui).
fn up(name: &str) -> io::Result<()> {
    flag(name, true)
}

/// Liga ou desliga a interface de rede.
fn flag(name: &str, on: bool) -> io::Result<()> {
    let fd = check(unsafe { libc::socket(libc::AF_INET, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) } as isize)?;
    let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let mut r: libc::ifreq = unsafe { std::mem::zeroed() };
    for (d, s) in r.ifr_name.iter_mut().zip(name.bytes()) {
        *d = s as _;
    }
    unsafe {
        check(libc::ioctl(fd.as_raw_fd(), libc::SIOCGIFFLAGS as _, &mut r) as isize)?;
        r.ifr_ifru.ifru_flags &= !(libc::IFF_UP as i16);
        r.ifr_ifru.ifru_flags |= if on { libc::IFF_UP as i16 } else { 0 };
        check(libc::ioctl(fd.as_raw_fd(), libc::SIOCSIFFLAGS as _, &r) as isize)?;
    }
    Ok(())
}

fn ifindex() -> io::Result<u32> {
    let t = fs::read_to_string(format!("/sys/class/net/{DEV}/ifindex")).map_err(|_| io::Error::other("não há Wi-Fi"))?;
    t.trim().parse().map_err(io::Error::other)
}

fn own_mac() -> io::Result<[u8; 6]> {
    let t = fs::read_to_string(format!("/sys/class/net/{DEV}/address"))?;
    let v: Vec<u8> = t.trim().split(':').filter_map(|b| u8::from_str_radix(b, 16).ok()).collect();
    v.try_into().map_err(|_| io::Error::other("endereço MAC inválido"))
}

pub fn scan() -> io::Result<Vec<Network>> {
    let index = ifindex()?;
    up(DEV)?;
    let nl = Netlink::open()?;
    // Outro socket só para os avisos, senão misturam-se com as respostas
    let events = Netlink::open()?;
    events.subscribe("scan")?;

    let ifindex = attr(ATTR_IFINDEX, &index.to_le_bytes());
    let mut body = ifindex.clone();
    body.extend(attr(ATTR_SCAN_SSIDS, &attr(1, &[])));
    nl.request(CMD_TRIGGER_SCAN, 0, &body)?;
    'wait: loop {
        for (kind, data) in events.recv()? {
            if kind == events.family && data.len() > 4 {
                match data[0] {
                    CMD_NEW_SCAN_RESULTS => break 'wait,
                    CMD_SCAN_ABORTED => return Err(io::Error::other("procura interrompida")),
                    _ => {}
                }
            }
        }
    }

    let mut v: Vec<Network> = Vec::new();
    for (_, m) in nl.request(CMD_GET_SCAN, NLM_DUMP, &ifindex)? {
        let Some(bss) = find(&m, ATTR_BSS) else { continue };
        let mut n = Network { ssid: String::new(), dbm: -100, mhz: find(bss, 2).map_or(0, num), secure: false, era: 0, spare: None, bssid: [0; 6], rsn: None };
        if let Some(b) = find(bss, 1).and_then(|b| b.try_into().ok()) {
            n.bssid = b;
        }
        // Bit 4: a rede pede alguma chave
        n.secure = find(bss, 5).is_some_and(|c| num(c) & 0x10 != 0);
        if let Some(s) = find(bss, 7) {
            n.dbm = num(s) as i32 / 100;
        }
        let mut ies = find(bss, 6).unwrap_or(&[]);
        while ies.len() >= 2 && ies.len() >= 2 + ies[1] as usize {
            let (id, d) = (ies[0], &ies[2..2 + ies[1] as usize]);
            match id {
                0 => n.ssid = String::from_utf8_lossy(d).trim_matches('\0').to_string(),
                45 => n.era = n.era.max(4),
                // O 5 só existe nos 5 GHz. O rádio do telemóvel pára aqui: numa
                // rede Wi-Fi 6 a ligação é na mesma Wi-Fi 5
                191 if n.mhz > 4900 => n.era = 5,
                48 => (n.secure, n.rsn) = (true, Some(d.to_vec())),
                221 if d.starts_with(&[0, 0x50, 0xf2, 1]) => n.secure = true,
                _ => {}
            }
            ies = &ies[2 + d.len()..];
        }
        if !n.ssid.is_empty() {
            v.push(n);
        }
    }
    Ok(pick(v))
}

/// A mesma rede aparece uma vez por antena: fica a melhor. Os 5 GHz são bem
/// mais rápidos, por isso ganham aos 2,4 desde que o sinal chegue. A melhor da
/// outra banda fica de reserva.
fn pick(mut v: Vec<Network>) -> Vec<Network> {
    v.sort_by_key(|n| -(n.dbm + if n.mhz > 4900 && n.dbm > -72 { 30 } else { 0 }));
    let mut out: Vec<Network> = Vec::new();
    for n in v {
        match out.iter_mut().find(|o| o.ssid == n.ssid) {
            Some(o) if o.spare.is_none() && (o.mhz > 4900) != (n.mhz > 4900) => o.spare = Some(Box::new(n)),
            Some(_) => {}
            None => out.push(n),
        }
    }
    out.sort_by_key(|n| -n.dbm);
    out
}

// --- Ligação ---------------------------------------------------------------

/// Ninguém respondeu, o que é diferente de ser recusado
const SILENT: &str = "A rede não respondeu";

/// Pacotes EAPOL (acordo de chaves) da interface.
struct Eapol(OwnedFd, libc::sockaddr_ll);

impl Eapol {
    fn open(index: u32, ap: [u8; 6]) -> io::Result<Self> {
        let proto = ETH_EAPOL.to_be();
        let kind = libc::SOCK_DGRAM | libc::SOCK_CLOEXEC;
        let fd = check(unsafe { libc::socket(libc::AF_PACKET, kind, proto as i32) } as isize)?;
        let fd = unsafe { OwnedFd::from_raw_fd(fd as i32) };
        let mut a: libc::sockaddr_ll = unsafe { std::mem::zeroed() };
        (a.sll_family, a.sll_protocol, a.sll_ifindex, a.sll_halen) = (libc::AF_PACKET as _, proto, index as _, 6);
        a.sll_addr[..6].copy_from_slice(&ap);
        let len = std::mem::size_of_val(&a) as _;
        check(unsafe { libc::bind(fd.as_raw_fd(), (&a as *const libc::sockaddr_ll).cast(), len) } as isize)?;
        Ok(Self(fd, a))
    }

    fn recv(&self) -> io::Result<Vec<u8>> {
        let mut b = vec![0; 2048];
        let n = check(unsafe { libc::recv(self.0.as_raw_fd(), b.as_mut_ptr().cast(), b.len(), 0) })?;
        b.truncate(n);
        Ok(b)
    }

    fn send(&self, b: &[u8]) -> io::Result<()> {
        let (a, len) = (&self.1 as *const libc::sockaddr_ll, std::mem::size_of::<libc::sockaddr_ll>() as _);
        check(unsafe { libc::sendto(self.0.as_raw_fd(), b.as_ptr().cast(), b.len(), 0, a.cast(), len) })?;
        Ok(())
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Starting,
    Idle,
    Connecting,
    Connected,
    Failed,
}

struct State {
    on: bool,
    phase: Phase,
    ssid: String,
    note: String,
    /// Geração da antena a que se ligou
    era: u8,
    mhz: u32,
    /// Velocidade, em Mb/s; só se mede com a página à vista
    speed: u32,
    look: Option<Instant>,
    lease: Option<net::Lease>,
    /// A última palavra-passe tentada, para recomeçar sem a voltar a pedir
    tried: Option<(String, String)>,
    manual: HashMap<String, String>,
    nets: Vec<Network>,
    /// Palavras-passe das redes que já ligaram
    saved: HashMap<String, String>,
}

struct Shared {
    state: Mutex<State>,
    /// Muda a cada ordem; uma ligação com número antigo desiste
    turn: AtomicU32,
}

fn log(t: impl AsRef<str>) {
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let up = fs::read_to_string("/proc/uptime").unwrap_or_default();
        let _ = writeln!(f, "[{}] {}", up.split(' ').next().unwrap_or(""), t.as_ref());
    }
}

impl Shared {
    /// Altera o estado e publica-o; a troca do ficheiro é atómica.
    fn update(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.state.lock().unwrap();
        f(&mut s);
        let phase = match s.phase {
            Phase::Starting => "a-iniciar",
            Phase::Idle => "parado",
            Phase::Connecting => "a-ligar",
            Phase::Connected => "ligado",
            Phase::Failed => "falhou",
        };
        // Tabulações e mudanças de linha separam os campos
        let safe = |t: &str| t.replace(|c: char| c.is_control(), " ");
        let on = s.phase == Phase::Connected;
        let mac = fs::read_to_string(format!("/sys/class/net/{DEV}/address")).unwrap_or_default();
        let link = s.lease.as_ref().filter(|_| on).map_or("\t\t\t".into(), |l| {
            let [router, dns] = [l.router, l.dns.first().copied()].map(|a| a.map_or(String::new(), |a| a.to_string()));
            format!("{}\t{}\t{router}\t{dns}", l.ip, l.mask)
        });
        let speed = if on { s.speed } else { 0 };
        let state = if s.on { "on" } else { "off" };
        let mut t = format!("{state}\t{phase}\t{}\t{}\t{link}\t{}\t{speed}\n", safe(&s.ssid), safe(&s.note), mac.trim());
        for n in &s.nets {
            let saved = s.saved.contains_key(&n.ssid);
            // A mesma rede pode ter várias antenas: conta aquela em que se está
            let mine = s.phase == Phase::Connected && s.ssid == n.ssid && s.era > 0;
            let (era, mhz) = if mine { (s.era, s.mhz) } else { (n.era, n.mhz) };
            // 0 aberta, 1 WPA2, 2 segurança antiga
            let lock = if !n.secure { 0 } else if n.rsn.is_some() { 1 } else { 2 };
            let manual = s.manual.get(&n.ssid).map_or("", String::as_str);
            t += &format!("{}\t{lock}\t{}\t{era}\t{mhz}\t{manual}\t{}\n", n.dbm, saved as u8, safe(&n.ssid));
        }
        let tmp = format!("{STATUS}.novo");
        let _ = fs::write(&tmp, t).and_then(|_| fs::rename(&tmp, STATUS));
    }

    /// Lê as redes guardadas assim que o espaço de dados estiver pronto.
    fn load(&self) {
        let read = |path| -> Vec<(String, String)> {
            let t = fs::read_to_string(lunar_vault::path(path)).unwrap_or_default();
            t.lines().filter_map(|l| l.split_once('\t')).map(|(s, p)| (s.to_string(), p.to_string())).collect()
        };
        self.update(|s| {
            s.saved.extend(read(SAVED));
            s.manual.extend(read(MANUAL).into_iter().filter(|(_, m)| net::Lease::manual(m).is_some()));
        });
    }

    /// Altera o que está guardado e escreve-o.
    fn keep(&self, change: impl FnOnce(&mut State)) {
        let text = |m: &HashMap<String, String>| -> String {
            m.iter().filter(|(n, _)| !n.contains(char::is_control)).map(|(n, p)| format!("{n}\t{p}\n")).collect()
        };
        let (mut saved, mut manual) = (String::new(), String::new());
        self.update(|s| {
            change(s);
            (saved, manual) = (text(&s.saved), text(&s.manual));
        });
        if lunar_vault::ready() && fs::read_to_string(crate::part::DATA_READY).is_ok_and(|t| t.trim() == "ok") {
            for (name, t) in [(SAVED, saved), (MANUAL, manual)] {
                let path = &lunar_vault::path(name);
                if fs::read_to_string(path).unwrap_or_default() == t {
                    continue;
                }
                if let Err(e) = write_private(path, &t) {
                    log(format!("guardar redes: {e}"));
                }
            }
        }
    }

    fn remember(&self, ssid: &str, pass: &str) {
        self.keep(|s| {
            s.saved.insert(ssid.to_string(), pass.to_string());
        });
    }

    /// Esquece a rede; devolve se era a que estava em uso.
    fn forget(&self, ssid: &str) -> bool {
        let mut mine = false;
        self.keep(|s| {
            s.saved.remove(ssid);
            s.manual.remove(ssid);
            s.tried.take_if(|t| t.0 == ssid);
            mine = s.ssid == ssid;
            if mine {
                (s.phase, s.ssid, s.note, s.lease) = (Phase::Idle, String::new(), String::new(), None);
            }
        });
        log("rede esquecida");
        mine
    }

    /// Endereço à mão, ou automático com texto vazio. Devolve se há que
    /// recomeçar a ligação em uso.
    fn address(&self, ssid: &str, text: &str) -> bool {
        if !text.is_empty() && net::Lease::manual(text).is_none() {
            log("endereço à mão recusado");
            return false;
        }
        let mut mine = false;
        self.keep(|s| {
            let old = if text.is_empty() { s.manual.remove(ssid) } else { s.manual.insert(ssid.into(), text.into()) };
            mine = s.ssid == ssid && s.phase != Phase::Idle && old.as_deref().unwrap_or("") != text;
        });
        mine
    }

    fn current(&self, turn: u32) -> bool {
        self.turn.load(Ordering::SeqCst) == turn
    }

    /// Só altera se a ordem ainda for a mais recente.
    fn report(&self, turn: u32, phase: Phase, note: &str) {
        if self.current(turn) {
            log(note);
            self.update(|s| (s.phase, s.note) = (phase, note.to_string()));
        }
    }
}

/// Só o sistema lê; a troca é atómica, para não perder nada a meio.
pub fn write_private(path: &str, text: &str) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let tmp = format!("{path}.novo");
    let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    fs::rename(tmp, path)
}

/// Só uma ligação mexe no rádio de cada vez: duas ao mesmo tempo cortam-se uma à
/// outra, e um pedido cortado a meio pode deixar o rádio sem falar com ninguém.
static RADIO: Mutex<()> = Mutex::new(());

/// O rádio pede e ninguém responde: começa-o de novo.
fn restart() {
    log("reinicia o rádio");
    if let Err(e) = flag(DEV, false).and_then(|_| {
        thread::sleep(Duration::from_millis(500));
        flag(DEV, true)
    }) {
        log(format!("rádio: {e}"));
    }
}

/// Larga a rede depois de a ligação em curso sair do caminho.
fn leave(sh: &Arc<Shared>) {
    let (sh, turn) = (sh.clone(), sh.turn.fetch_add(1, Ordering::SeqCst) + 1);
    thread::spawn(move || {
        let _alone = RADIO.lock().unwrap_or_else(|e| e.into_inner());
        // Entretanto pediu-se outra: é ela que larga esta
        if sh.current(turn) {
            disconnect();
        }
    });
}

fn disconnect() {
    if let (Ok(nl), Ok(i)) = (Netlink::open(), ifindex()) {
        let _ = nl.request(CMD_DISCONNECT, 0, &attr(ATTR_IFINDEX, &i.to_le_bytes()));
    }
    net::clear(DEV);
}

fn install(nl: &Netlink, index: u32, mac: Option<[u8; 6]>, idx: u8, cipher: u8, key: &[u8], seq: Option<&[u8]>) -> io::Result<()> {
    let mut k = attr(1, key);
    k.extend(attr(2, &[idx]));
    k.extend(attr(3, &(SUITE | cipher as u32).to_le_bytes()));
    if let Some(s) = seq {
        k.extend(attr(4, s));
    }
    let mut b = attr(ATTR_IFINDEX, &index.to_le_bytes());
    if let Some(m) = mac {
        b.extend(attr(ATTR_MAC, &m));
    }
    b.extend(attr(ATTR_KEY | 0x8000, &k));
    nl.request(CMD_NEW_KEY, 0, &b).map(|_| ())
}

/// Força do sinal da ligação em uso, em dBm, e velocidade em Mb/s (0 se o
/// rádio não a disser).
fn signal(nl: &Netlink, index: u32, bssid: [u8; 6]) -> Option<(i32, u32)> {
    let mut b = attr(ATTR_IFINDEX, &index.to_le_bytes());
    b.extend(attr(ATTR_MAC, &bssid));
    let r = nl.request(CMD_GET_STATION, 0, &b).ok()?;
    let info = r.iter().find_map(|(_, m)| find(m, ATTR_STA_INFO))?;
    // Média, ou só o último pacote
    let s = find(info, 13).or_else(|| find(info, 7))?;
    // Receber ou enviar, o que for maior; vem em centenas de kb/s
    let rate = |k| find(info, k).and_then(|r| find(r, 5)).map_or(0, num);
    let speed = rate(14).max(rate(8)) / 10;
    Some((*s.first()? as i8 as i32, speed)).filter(|(d, _)| (-120..0).contains(d))
}

/// Liga e fica a manter a ligação. O erro é o texto a mostrar.
fn session(sh: &Arc<Shared>, turn: u32, n: &Network, pass: &str) -> Result<(), String> {
    let sys = |what: &'static str| move |e: io::Error| format!("{what}: {e}");
    let index = ifindex().map_err(|e| e.to_string())?;
    let own = own_mac().map_err(|e| e.to_string())?;
    let nl = Netlink::open().map_err(sys("nl80211"))?;
    let events = Netlink::open().map_err(sys("nl80211"))?;
    events.subscribe("mlme").map_err(sys("nl80211"))?;
    let eapol = Eapol::open(index, n.bssid).map_err(sys("EAPOL"))?;

    let mut b = attr(ATTR_IFINDEX, &index.to_le_bytes());
    b.extend(attr(ATTR_SSID, n.ssid.as_bytes()));
    b.extend(attr(ATTR_MAC, &n.bssid));
    b.extend(attr(ATTR_WIPHY_FREQ, &n.mhz.to_le_bytes()));
    b.extend(attr(ATTR_AUTH_TYPE, &0u32.to_le_bytes()));
    let mut group = 0;
    let mut hs = None;
    if n.secure {
        let rsn = n.rsn.as_ref().ok_or("Segurança antiga (WEP ou WPA) não suportada")?;
        let (g, ie) = wpa::choose(rsn)?;
        group = g;
        let suite = |t: u8| (SUITE | t as u32).to_le_bytes();
        b.extend(attr(ATTR_PRIVACY, &[]));
        b.extend(attr(ATTR_CONTROL_PORT, &[]));
        b.extend(attr(ATTR_WPA_VERSIONS, &2u32.to_le_bytes()));
        b.extend(attr(ATTR_PAIRWISE, &suite(4)));
        b.extend(attr(ATTR_GROUP, &suite(g)));
        b.extend(attr(ATTR_AKM, &suite(2)));
        b.extend(attr(ATTR_IE, &ie));
        hs = Some(Handshake::new(wpa::pmk(pass, n.ssid.as_bytes()), own, n.bssid, net::random(), ie));
    }
    nl.request(CMD_CONNECT, 0, &b).map_err(sys("Não foi possível ligar"))?;

    let limit = Instant::now() + Duration::from_secs(15);
    let (mut joined, mut ready, mut replied, mut keyed) = (false, false, false, hs.is_none());
    let mut answered = false;
    let mut heard = Instant::now();
    // Mesmo que já se queira outra, espera pela resposta ao pedido que saiu
    while sh.current(turn) || !answered && Instant::now() < limit {
        if ready && heard.elapsed() >= Duration::from_secs(2) {
            heard = Instant::now();
            if let Some((d, speed)) = signal(&nl, index, n.bssid) {
                let watched = |s: &State| s.speed != speed && s.look.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
                if watched(&sh.state.lock().unwrap()) {
                    sh.update(|s| s.speed = speed);
                }
                let old = sh.state.lock().unwrap().nets.iter().find(|x| x.ssid == n.ssid).map(|x| x.dbm);
                // Oscila sempre um pouco: só interessa o que se nota
                if old.is_some_and(|o| (o - d).abs() >= 3) {
                    sh.update(|s| s.nets.iter_mut().filter(|x| x.ssid == n.ssid).for_each(|x| x.dbm = d));
                }
            }
        }
        if !ready && Instant::now() > limit {
            return Err(if replied { "Palavra-passe errada" } else { SILENT }.into());
        }
        let mut fds = [events.fd.as_raw_fd(), eapol.0.as_raw_fd()].map(|fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 });
        unsafe { libc::poll(fds.as_mut_ptr(), 2, 300) };
        if fds[0].revents != 0 {
            for (kind, m) in events.recv().unwrap_or_default() {
                if kind != events.family || m.len() < 4 {
                    continue;
                }
                match m[0] {
                    CMD_CONNECT => {
                        answered = true;
                        let code = find(&m[4..], ATTR_STATUS_CODE).map_or(1, num) & 0xffff;
                        if find(&m[4..], ATTR_TIMED_OUT).is_some() {
                            return Err(SILENT.into());
                        }
                        if code != 0 {
                            log(format!("associação recusada, código {code}"));
                            return Err("A rede recusou a ligação".into());
                        }
                        log("associado");
                        joined = true;
                    }
                    CMD_DISCONNECT if joined => {
                        let why = find(&m[4..], ATTR_REASON).map_or(0, num) & 0xffff;
                        log(format!("desligado pela rede, motivo {why}"));
                        // Sem a mensagem 3, o ponto de acesso não aceitou a nossa chave
                        return Err(if replied && !ready { "Palavra-passe errada" } else { "Ligação perdida" }.into());
                    }
                    _ => {}
                }
            }
        }
        if fds[1].revents != 0 {
            if let (Some(h), Ok(frame)) = (&mut hs, eapol.recv()) {
                match h.receive(&frame) {
                    Step::Ignore => {}
                    Step::Reply(m) => {
                        replied = true;
                        eapol.send(&m).map_err(sys("EAPOL"))?;
                    }
                    Step::Install(m, pair, mut g) => {
                        eapol.send(&m).map_err(sys("EAPOL"))?;
                        // A resposta tem de sair antes de haver chave
                        thread::sleep(Duration::from_millis(20));
                        if let Some(tk) = pair {
                            install(&nl, index, Some(n.bssid), 0, 4, &tk, None).map_err(sys("chave"))?;
                        }
                        if group == 2 && g.key.len() == 32 {
                            // O kernel quer as chaves MIC do TKIP pela ordem inversa
                            g.key[16..].rotate_left(8);
                        }
                        install(&nl, index, None, g.index, group, &g.key, Some(&g.seq)).map_err(sys("chave de grupo"))?;
                        if pair.is_some() {
                            let mut b = attr(ATTR_IFINDEX, &index.to_le_bytes());
                            b.extend(attr(ATTR_MAC, &n.bssid));
                            // Máscara e valor: estação autorizada
                            b.extend(attr(ATTR_STA_FLAGS2, &[2, 0, 0, 0, 2, 0, 0, 0]));
                            nl.request(CMD_SET_STATION, 0, &b).map_err(sys("autorização"))?;
                        }
                        keyed = true;
                        log("chaves instaladas");
                    }
                }
            }
        }
        if joined && !ready && keyed {
            ready = true;
            let (sh, ssid, pass) = (sh.clone(), n.ssid.clone(), pass.to_string());
            thread::spawn(move || addresses(&sh, turn, own, ssid, pass));
        }
    }
    Ok(())
}

/// Endereço e hora; depois renova o endereço enquanto a ligação durar.
fn addresses(sh: &Shared, turn: u32, mac: [u8; 6], ssid: String, pass: String) {
    let (mut clock, mut first) = (false, true);
    while sh.current(turn) {
        let mut wait = 10;
        let manual = sh.state.lock().unwrap().manual.get(&ssid).and_then(|m| net::Lease::manual(m));
        let by_hand = manual.is_some();
        let got = match manual {
            Some(l) => net::apply(DEV, &l).map(|_| l),
            None => net::dhcp(DEV, mac),
        };
        match got {
            Ok(l) if sh.current(turn) => {
                log(format!("endereço {} por {} s, router {:?}", l.ip, l.seconds, l.router));
                sh.remember(&ssid, &pass);
                sh.update(|s| s.lease = Some(l.clone()));
                if clock || !by_hand || first {
                    sh.report(turn, Phase::Connected, "Ligado");
                }
                first = false;
                if !clock {
                    match net::clock() {
                        Ok(()) => {
                            clock = true;
                            log("internet a funcionar, relógio acertado");
                            sh.report(turn, Phase::Connected, "Ligado");
                        }
                        Err(e) => {
                            log(format!("relógio por acertar: {e}"));
                            // À mão, o mais certo é haver um número trocado
                            if by_hand {
                                sh.report(turn, Phase::Connected, "Ligado, sem internet");
                            }
                        }
                    }
                }
                wait = if clock && by_hand { 86_400 } else if clock { (l.seconds / 2).clamp(60, 86_400) } else { 60 };
            }
            Ok(_) => return,
            Err(e) => {
                log(format!("endereço: {e}"));
                sh.report(turn, Phase::Connecting, "O router não dá endereço");
            }
        }
        let end = Instant::now() + Duration::from_secs(wait as u64);
        while Instant::now() < end && sh.current(turn) {
            thread::sleep(Duration::from_millis(500));
        }
    }
}

fn connect(sh: &Arc<Shared>, ssid: &str, pass: Option<String>) {
    // O mesmo pedido outra vez, a meio do primeiro, não traz nada
    let same = |s: &State| s.phase == Phase::Connecting && s.ssid == ssid;
    if pass.is_none() && same(&sh.state.lock().unwrap()) {
        return;
    }
    let turn = sh.turn.fetch_add(1, Ordering::SeqCst) + 1;
    let (net, known) = {
        let s = sh.state.lock().unwrap();
        let tried = s.tried.as_ref().filter(|t| t.0 == ssid).map(|t| t.1.clone());
        (s.nets.iter().find(|n| n.ssid == ssid).cloned(), s.saved.get(ssid).cloned().or(tried))
    };
    let (era, mhz) = net.as_ref().map_or((0, 0), |n| (n.era, n.mhz));
    sh.update(|s| (s.ssid, s.era, s.mhz, s.lease, s.speed) = (ssid.to_string(), era, mhz, None, 0));
    let Some(n) = net else {
        return sh.report(turn, Phase::Failed, "A rede já não está ao alcance");
    };
    let pass = pass.or(known).unwrap_or_default();
    if n.secure && !(8..=63).contains(&pass.len()) {
        return sh.report(turn, Phase::Failed, "A palavra-passe tem 8 a 63 caracteres");
    }
    sh.update(|s| s.tried = Some((ssid.to_string(), pass.clone())));
    sh.report(turn, Phase::Connecting, "A ligar…");
    let sh = sh.clone();
    thread::spawn(move || {
        let _alone = RADIO.lock().unwrap_or_else(|e| e.into_inner());
        if !sh.current(turn) {
            return;
        }
        disconnect();
        let mut r = session(&sh, turn, &n, &pass);
        // Os 5 GHz falharam: tenta a outra banda, se a culpa não for da chave
        if let (Err(e), Some(other)) = (&r, &n.spare) {
            if sh.current(turn) && !e.contains("alavra-passe") {
                log(format!("{} MHz: {e}; tenta {} MHz", n.mhz, other.mhz));
                disconnect();
                sh.update(|s| (s.era, s.mhz) = (other.era, other.mhz));
                r = session(&sh, turn, other, &pass);
            }
        }
        if sh.current(turn) && matches!(&r, Err(e) if e == SILENT) {
            disconnect();
            restart();
            r = session(&sh, turn, n.spare.as_deref().unwrap_or(&n), &pass);
        }
        if let Err(e) = r {
            if sh.current(turn) {
                disconnect();
                sh.report(turn, Phase::Failed, &e);
                // Termina também a renovação do endereço
                let _ = sh.turn.compare_exchange(turn, turn + 1, Ordering::SeqCst, Ordering::SeqCst);
            }
        }
    });
}

/// Redes a fingir, para experimentar a interface no QEMU.
fn demo(sh: &Shared, sock: &UnixDatagram) {
    while !fs::exists(crate::part::DATA_READY).unwrap_or(false) {
        thread::sleep(Duration::from_millis(100));
    }
    if lunar_vault::ready() {
        sh.load();
    }
    let net = |ssid: &str, dbm, secure, era| Network { ssid: ssid.into(), dbm, mhz: 2412, secure, era, spare: None, bssid: [0; 6], rsn: secure.then(Vec::new) };
    sh.update(|s| {
        s.phase = Phase::Idle;
        s.nets = vec![net("Casa", -45, true, 5), net("Café aberto", -62, false, 4), net("Vizinho", -83, true, 0)];
    });
    let given = |s: &State, ssid: &str| {
        net::Lease::manual(s.manual.get(ssid).map_or("192.168.1.20 255.255.255.0 192.168.1.1 192.168.1.1", String::as_str))
    };
    let mut buf = [0; 512];
    while let Ok(n) = sock.recv(&mut buf) {
        let t = String::from_utf8_lossy(&buf[..n]).to_string();
        let mut l = t.split('\n');
        match l.next() {
            Some("on") => sh.update(|s| (s.on, s.phase) = (true, Phase::Idle)),
            Some("off") => sh.update(|s| (s.on, s.phase) = (false, Phase::Idle)),
            Some("connect") => {
                let (ssid, pass) = (l.next().unwrap_or("").to_string(), l.next());
                sh.update(|s| (s.phase, s.ssid, s.note) = (Phase::Connecting, ssid.clone(), "A ligar…".into()));
                thread::sleep(Duration::from_secs(1));
                let mut good = false;
                sh.update(|s| {
                    let open = s.nets.iter().any(|n| n.ssid == ssid && !n.secure);
                    if open || pass == Some("Lunar123") || s.saved.contains_key(&ssid) {
                        good = true;
                        (s.phase, s.note, s.era, s.mhz, s.speed) = (Phase::Connected, "Ligado".into(), 5, 5180, 433);
                        s.lease = given(s, &ssid);
                    } else {
                        (s.phase, s.note) = (Phase::Failed, "Palavra-passe errada".into());
                    }
                });
                if good {
                    sh.remember(&ssid, pass.unwrap_or(""));
                }
            }
            Some("forget") => {
                sh.forget(l.next().unwrap_or(""));
            }
            Some("ip") => {
                let ssid = l.next().unwrap_or("");
                if sh.address(ssid, l.next().unwrap_or("")) {
                    sh.update(|s| s.lease = given(s, ssid));
                }
            }
            _ => {}
        }
    }
}

pub fn run() {
    let _ = fs::remove_file(SOCKET);
    let sock = match UnixDatagram::bind(SOCKET) {
        Ok(s) => s,
        Err(e) => return log(format!("{SOCKET}: {e}")),
    };
    let sh = Arc::new(Shared {
        state: Mutex::new(State {
            on: true,
            phase: Phase::Starting,
            ssid: String::new(),
            note: String::new(),
            era: 0,
            mhz: 0,
            speed: 0,
            look: None,
            lease: None,
            tried: None,
            manual: HashMap::new(),
            nets: Vec::new(),
            saved: HashMap::new(),
        }),
        turn: AtomicU32::new(0),
    });
    sh.update(|_| {});
    if fs::read_to_string("/proc/cmdline").is_ok_and(|c| c.split_whitespace().any(|w| w == "lunar.wifi=demo")) {
        return demo(&sh, &sock);
    }
    let _ = sock.set_read_timeout(Some(Duration::from_secs(1)));
    let mut next_scan = Instant::now();
    let mut loaded = false;
    let mut buf = [0; 512];
    loop {
        if let Ok(n) = sock.recv(&mut buf) {
            let t = String::from_utf8_lossy(&buf[..n]).to_string();
            let mut l = t.split('\n');
            match l.next() {
                Some("on") => {
                    sh.update(|s| (s.on, s.phase) = (true, Phase::Idle));
                    next_scan = Instant::now();
                }
                Some("off") => {
                    leave(&sh);
                    sh.update(|s| (s.on, s.phase, s.ssid, s.nets) = (false, Phase::Idle, String::new(), Vec::new()));
                }
                // O telemóvel esteve a dormir e a rede caiu: liga-se já
                Some("wake") => {
                    sh.turn.fetch_add(1, Ordering::SeqCst);
                    sh.update(|s| {
                        if s.on && s.phase != Phase::Starting {
                            (s.phase, s.note) = (Phase::Idle, String::new());
                        }
                    });
                    next_scan = Instant::now();
                }
                Some("restart") if sh.state.lock().unwrap().on => {
                    let turn = sh.turn.fetch_add(1, Ordering::SeqCst) + 1;
                    sh.update(|s| (s.phase, s.ssid, s.note, s.lease, s.nets) = (Phase::Starting, String::new(), String::new(), None, Vec::new()));
                    next_scan = Instant::now() + Duration::from_secs(20);
                    let (sh, sock) = (sh.clone(), SOCKET);
                    thread::spawn(move || {
                        let _alone = RADIO.lock().unwrap_or_else(|e| e.into_inner());
                        if sh.current(turn) {
                            disconnect();
                            restart();
                            // Procura logo que o rádio volte
                            let _ = UnixDatagram::unbound().and_then(|s| s.send_to(b"scan", sock));
                        }
                    });
                }
                // A interface pede enquanto a lista está à vista
                Some("scan") => next_scan = next_scan.min(Instant::now() + Duration::from_secs(1)),
                Some("connect") => {
                    let ssid = l.next().unwrap_or("").to_string();
                    connect(&sh, &ssid, l.next().map(str::to_string));
                }
                Some("look") => sh.state.lock().unwrap().look = Some(Instant::now()),
                Some("forget") => {
                    if sh.forget(l.next().unwrap_or("")) {
                        leave(&sh);
                    }
                }
                Some("ip") => {
                    let ssid = l.next().unwrap_or("").to_string();
                    if sh.address(&ssid, l.next().unwrap_or("")) {
                        connect(&sh, &ssid, None);
                    }
                }
                _ => {}
            }
        }
        // Com código, só depois do primeiro desbloqueio
        if !loaded && lunar_vault::ready() {
            loaded = true;
            sh.load();
            // As redes vistas ao arrancar ainda lá devem estar: liga-se já, e se
            // falhar procura-se de novo
            next_scan = Instant::now();
            let known = {
                let s = sh.state.lock().unwrap();
                s.nets.iter().find(|n| s.on && s.saved.contains_key(&n.ssid)).map(|n| n.ssid.clone())
            };
            if let Some(ssid) = known {
                connect(&sh, &ssid, None);
            }
        }
        let (on, phase) = {
            let s = sh.state.lock().unwrap();
            (s.on, s.phase)
        };
        // Procurar a meio de uma ligação atrapalha-a
        if !on || phase == Phase::Connecting || Instant::now() < next_scan {
            continue;
        }
        if ifindex().is_err() {
            next_scan = Instant::now() + Duration::from_secs(1);
            continue;
        }
        next_scan = Instant::now() + Duration::from_secs(60);
        log("a procurar");
        match scan() {
            Ok(nets) => {
                log(format!("{} redes", nets.len()));
                sh.update(|s| {
                    s.nets = nets;
                    if s.phase == Phase::Starting {
                        s.phase = Phase::Idle;
                    }
                });
                // Volta sozinho a uma rede que já ligou
                let again = {
                    let s = sh.state.lock().unwrap();
                    let lost = matches!(s.phase, Phase::Idle | Phase::Failed);
                    s.nets.iter().find(|n| lost && s.saved.contains_key(&n.ssid)).map(|n| n.ssid.clone())
                };
                if let Some(ssid) = again {
                    connect(&sh, &ssid, None);
                }
            }
            Err(e) => {
                log(format!("procura: {e}"));
                next_scan = Instant::now() + Duration::from_secs(5);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escolhe_a_banda() {
        let n = |ssid: &str, dbm, mhz| Network { ssid: ssid.into(), dbm, mhz, secure: true, era: 0, spare: None, bssid: [0; 6], rsn: None };
        let v = pick(vec![n("a", -40, 2412), n("a", -60, 5180), n("a", -50, 2437), n("b", -45, 2412), n("b", -80, 5180), n("c", -70, 2412)]);
        let seen: Vec<_> = v.iter().map(|n| (n.ssid.as_str(), n.mhz, n.spare.as_ref().map(|s| (s.dbm, s.mhz)))).collect();
        // Sinal bom: 5 GHz com a melhor de 2,4 de reserva. Fraco: ao contrário
        assert_eq!(seen, [("b", 2412, Some((-80, 5180))), ("a", 5180, Some((-40, 2412))), ("c", 2412, None)]);
    }
}
