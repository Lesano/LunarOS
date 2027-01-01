//! Rede móvel: fala com o modem por QMI, o protocolo da Qualcomm, sobre QRTR.
//!
//! Recebe ordens em SOCKET e publica o estado em STATUS, como o Wi-Fi. O PIN e
//! os números do cartão e do aparelho nunca se escrevem em lado nenhum.

use crate::modem::{tlvs, Addr, Qrtr, PORT_CTRL};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::os::unix::net::UnixDatagram;
use std::time::{Duration, Instant};

pub const LOG: &str = "/run/cell.log";
const SOCKET: &str = "/run/cell.sock";
const STATUS: &str = "/run/cell.status";
/// Existe quando a pessoa desligou a rede móvel
const OFF: &str = "/data/rede-movel-desligada";

const NEW_LOOKUP: u32 = 10;
const NEW_SERVER: u32 = 4;

pub const WDS: u32 = 1;
pub const DMS: u32 = 2;
pub const NAS: u32 = 3;
pub const UIM: u32 = 11;

/// Lê um corpo de mensagem campo a campo; `None` se acabar antes do tempo.
struct Fields<'a>(&'a [u8]);

impl<'a> Fields<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
}

/// Serviços que o modem oferece, e onde.
pub fn services() -> io::Result<HashMap<u32, Addr>> {
    let q = Qrtr::open()?;
    q.timeout(2);
    let mut to = q.name()?;
    to.port = PORT_CTRL;
    let ask: Vec<u8> = [NEW_LOOKUP, 0, 0, 0, 0].iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
    q.send_to(&ask, &to)?;
    let (mut all, mut b) = (HashMap::new(), [0; 64]);
    while let Ok((n, from)) = q.recv(&mut b) {
        let w: Vec<u32> = b[..n].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if from.port != PORT_CTRL || w.len() < 5 || w[0] != NEW_SERVER {
            continue;
        }
        // Uma resposta vazia é o fim da lista
        if w[1..5] == [0; 4] {
            break;
        }
        // Os nossos serviços também vêm; o modem é o nó 0
        if w[3] == 0 {
            all.insert(w[1], Addr { node: w[3], port: w[4], ..to });
        }
    }
    Ok(all)
}

/// Ligação a um serviço do modem.
pub struct Client {
    q: Qrtr,
    to: Addr,
    txn: u16,
}

impl Client {
    pub fn open(to: Addr) -> io::Result<Self> {
        let q = Qrtr::open()?;
        q.timeout(5);
        Ok(Self { q, to, txn: 0 })
    }

    /// Pede `msg`, com os campos já em TLV, e devolve os da resposta.
    pub fn call(&mut self, msg: u16, body: &[u8]) -> io::Result<HashMap<u8, Vec<u8>>> {
        self.txn = self.txn.wrapping_add(1).max(1);
        let mut b = vec![0];
        for v in [self.txn, msg, body.len() as u16] {
            b.extend(v.to_le_bytes());
        }
        b.extend(body);
        self.q.send_to(&b, &self.to)?;
        let (mut r, end) = (vec![0; 16384], Instant::now() + Duration::from_secs(8));
        while Instant::now() < end {
            let (n, from) = self.q.recv(&mut r)?;
            if from != self.to || n < 7 || r[0] != 2 || r[1..3] != self.txn.to_le_bytes() {
                continue;
            }
            let all: HashMap<u8, Vec<u8>> = tlvs(&r[7..n]).into_iter().map(|(k, v)| (k, v.to_vec())).collect();
            return match all.get(&2).map(|v| &v[..]) {
                Some([0, 0, ..]) => Ok(all),
                Some([_, _, a, b]) => Err(io::Error::other(format!("o modem recusou ({})", u16::from_le_bytes([*a, *b])))),
                _ => Err(io::Error::other("resposta estragada do modem")),
            };
        }
        Err(io::ErrorKind::TimedOut.into())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sim {
    Absent,
    /// Está lá mas não se consegue ler
    Broken,
    /// A arrancar
    Starting,
    /// Pede o PIN; quantas tentativas sobram
    Pin(u8),
    /// Bloqueado; quantas tentativas de PUK sobram
    Puk(u8),
    Ready,
}

/// O que há numa ranhura.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub sim: Sim,
    /// Nome da aplicação SIM do cartão, preciso para o modem a usar
    aid: Vec<u8>,
}

/// Cada ranhura, da resposta 0x2f do serviço UIM, e se o modem já usa alguma.
fn cards(b: &[u8]) -> Option<(Vec<Card>, bool)> {
    let mut f = Fields(b);
    let active = f.u16()? != 0xffff;
    f.take(6)?;
    let mut all = vec![];
    for _ in 0..f.u8()? {
        let state = f.u8()?;
        f.take(4)?;
        let mut name = vec![];
        let mut sim = match state {
            0 => Sim::Absent,
            1 => Sim::Starting,
            _ => Sim::Broken,
        };
        for _ in 0..f.u8()? {
            let (kind, app) = (f.u8()?, f.u8()?);
            f.take(4)?;
            let n = f.u8()? as usize;
            let aid = f.take(n)?;
            f.take(2)?;
            let (pin, puk) = (f.u8()?, f.u8()?);
            f.take(3)?;
            // SIM ou USIM; as outras aplicações do cartão não interessam
            if state == 1 && matches!(kind, 1 | 2) {
                name = aid.to_vec();
                sim = match app {
                    2 => Sim::Pin(pin),
                    3 => Sim::Puk(puk),
                    7 => Sim::Ready,
                    5 | 6 => Sim::Broken,
                    _ => Sim::Starting,
                };
            }
        }
        all.push(Card { sim, aid: name });
    }
    Some((all, active))
}

/// O que se sabe da rede, para a interface.
#[derive(Clone, Debug, Default, PartialEq)]
struct Net {
    /// Registado, à procura ou recusado
    state: u8,
    roaming: bool,
    tech: &'static str,
    name: String,
    /// 1 a 4; 0 sem sinal
    bars: u8,
}
const HOME: u8 = 1;
const DENIED: u8 = 3;

/// Nome da rede: ou letras normais, ou o alfabeto GSM com 7 bits por letra, tudo
/// encostado. Aqui só interessa a parte desse alfabeto igual ao ASCII.
fn operator(b: &[u8]) -> String {
    let plain = |t: &[u8]| t.iter().all(|c| (32..127).contains(c)).then(|| String::from_utf8_lossy(t).trim().to_string());
    let bit = |i: usize| (b[i / 8] >> (i % 8) & 1) << (i % 7);
    let wide: Vec<u8> = (0..b.len() * 8 / 7).map(|k| (k * 7..k * 7 + 7).map(bit).sum()).collect();
    let end = wide.iter().rposition(|&c| c != 0 && c != 13).map_or(0, |i| i + 1);
    plain(b).or_else(|| plain(&wide[..end])).unwrap_or_default()
}

/// Registo e operadora, da resposta 0x24 do serviço NAS.
fn serving(r: &HashMap<u8, Vec<u8>>) -> Option<Net> {
    let mut f = Fields(r.get(&1)?);
    let (state, _voice, _data, _net, n) = (f.u8()?, f.u8()?, f.u8()?, f.u8()?, f.u8()?);
    let radio = f.take(n as usize)?;
    // HSDPA, HSUPA, HSDPA+ e DC-HSDPA+: o 3G mais rápido
    let fast = r.get(&0x11).is_some_and(|v| v.iter().skip(1).any(|c| matches!(c, 3 | 4 | 12 | 13)));
    let tech = if radio.contains(&8) { "4G" } else if radio.contains(&5) && fast { "3G+" } else if radio.contains(&5) { "3G" } else if radio.contains(&4) { "2G" } else { "" };
    let name = r.get(&0x12).and_then(|b| {
        let mut f = Fields(b);
        let (mcc, mnc, n) = (f.u16()?, f.u16()?, f.u8()?);
        let t = operator(f.take(n as usize)?);
        Some(if t.is_empty() { format!("{mcc} {mnc:02}") } else { t })
    });
    Some(Net { state, tech, roaming: r.get(&0x10) == Some(&vec![0]), name: name.unwrap_or_default(), bars: 0 })
}

/// O 4G junta mais do que uma antena (4G+)? Da resposta 0xac do serviço NAS.
fn joined(r: &HashMap<u8, Vec<u8>>) -> bool {
    // Antena principal à parte, a segunda traz o estado: 1 pronta, 2 em uso
    r.get(&0x12).and_then(|b| b.get(10..14)).is_some_and(|s| matches!(s, [1 | 2, 0, 0, 0]))
}

/// Barras do sinal, da resposta 0x4f do serviço NAS.
fn bars(r: &HashMap<u8, Vec<u8>>) -> u8 {
    let level = |dbm: i32, steps: [i32; 3]| 1 + steps.iter().filter(|&&s| dbm >= s).count() as u8;
    if let Some([_, _, a, b, ..]) = r.get(&0x14).map(|v| &v[..]) {
        return level(i16::from_le_bytes([*a, *b]) as i32, [-112, -102, -92]);
    }
    let rssi = [0x13, 0x12].iter().find_map(|k| r.get(k)?.first().copied());
    rssi.map_or(0, |v| level(v as i8 as i32, [-101, -91, -81]))
}

/// Nome da operadora escrito no cartão (EF SPN): é a marca de quem o vende, e
/// não a da rede que ela usa.
fn brand(b: &[u8]) -> Option<String> {
    let t: Vec<u8> = b.get(1..)?.iter().copied().take_while(|&c| c != 0xff).collect();
    let t = String::from_utf8(t).ok()?;
    let t = t.trim();
    (!t.is_empty() && t.chars().all(|c| c.is_ascii_graphic() || c == ' ')).then(|| t.to_string())
}

struct Modem {
    uim: Client,
    nas: Client,
    dms: Client,
}

impl Modem {
    fn open() -> io::Result<Self> {
        let all = services()?;
        let get = |id: u32| Client::open(*all.get(&id).ok_or_else(|| io::Error::other(format!("o modem não tem o serviço {id}")))?);
        Ok(Self { uim: get(UIM)?, nas: get(NAS)?, dms: get(DMS)? })
    }

    /// Liga ou desliga o rádio, só se for preciso.
    fn radio(&mut self, on: bool) -> io::Result<()> {
        let want = if on { 0 } else { 1 };
        let now = self.dms.call(0x2d, &[])?.get(&1).and_then(|v| v.first().copied());
        if now != Some(want) {
            log(if on { "a ligar o rádio" } else { "a desligar o rádio" });
            self.dms.call(0x2e, &[1, 1, 0, want])?;
        }
        Ok(())
    }

    /// Número do cartão, só para saber se é o mesmo. Não sai daqui.
    fn serial(&mut self) -> Option<Vec<u8>> {
        // Sessão principal; ficheiro 2FE2, na raiz; 10 bytes
        let b = [1, 2, 0, 0, 0, 2, 5, 0, 0xe2, 0x2f, 2, 0x00, 0x3f, 3, 4, 0, 0, 0, 10, 0];
        self.uim.call(0x20, &b).ok()?.remove(&0x11).filter(|v| v.len() >= 12)
    }

    /// Estado do cartão em uso. Se o modem ainda não usa nenhum, diz-lhe para
    /// usar o primeiro; isso não toca no PIN.
    fn sim(&mut self) -> io::Result<Sim> {
        let r = self.uim.call(0x2f, &[])?;
        let (list, active) = r.get(&0x10).and_then(|b| cards(b)).ok_or_else(|| io::Error::other("resposta estragada do modem"))?;
        let Some((i, card)) = list.iter().enumerate().find(|(_, c)| !c.aid.is_empty()) else {
            return Ok(if list.iter().any(|c| c.sim == Sim::Starting) { Sim::Starting } else { Sim::Absent });
        };
        if !active {
            // Sessão principal da rede GSM/LTE, ligada
            let mut b = vec![1, 2, 0, 0, 1, 0x10, card.aid.len() as u8 + 2, 0, i as u8 + 1, card.aid.len() as u8];
            b.extend(&card.aid);
            log(format!("a usar o cartão da ranhura {}", i + 1));
            self.uim.call(0x38, &b)?;
            return Ok(Sim::Starting);
        }
        Ok(card.sim)
    }

    /// Experimenta o PIN, uma só vez: à terceira errada o cartão bloqueia.
    fn unlock(&mut self, pin: &str) -> io::Result<()> {
        let mut b = vec![1, 2, 0, 0, 0, 2, pin.len() as u8 + 2, 0, 1, pin.len() as u8];
        b.extend(pin.as_bytes());
        self.uim.call(0x26, &b).map(|_| ())
    }

    fn brand(&mut self) -> Option<String> {
        // Sessão principal; ficheiro 6F46, na pasta da aplicação; 17 bytes
        let b = [1, 2, 0, 0, 0, 2, 7, 0, 0x46, 0x6f, 4, 0x00, 0x3f, 0xff, 0x7f, 3, 4, 0, 0, 0, 17, 0];
        let r = self.uim.call(0x20, &b).ok()?;
        brand(r.get(&0x11)?.get(2..)?)
    }

    fn net(&mut self) -> io::Result<Net> {
        let mut n = serving(&self.nas.call(0x24, &[])?).ok_or_else(|| io::Error::other("resposta estragada do modem"))?;
        // Nem todos os modems respondem a isto; sem resposta é 4G normal
        if n.tech == "4G" && self.nas.call(0xac, &[]).is_ok_and(|r| joined(&r)) {
            n.tech = "4G+";
        }
        n.bars = self.nas.call(0x4f, &[]).map_or(0, |r| bars(&r));
        Ok(n)
    }
}

fn log(t: impl AsRef<str>) {
    let up = fs::read_to_string("/proc/uptime").unwrap_or_default();
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(LOG) {
        let _ = writeln!(f, "[{}] {}", up.split(' ').next().unwrap_or(""), t.as_ref());
    }
}

/// O que a interface lê, e o que se sabe entre duas perguntas.
#[derive(Default)]
struct Seen {
    on: bool,
    sim: Option<Sim>,
    net: Net,
    brand: Option<String>,
    /// Respostas a PIN dadas até agora, e se a última serviu
    answers: u32,
    good: bool,
    /// Cartão e PIN que ele aceitou, só na memória deste serviço: ao desligar o
    /// rádio o cartão tranca-se, e a pessoa não tem de o escrever outra vez
    known: Option<(Vec<u8>, String)>,
    last: String,
}

impl Seen {
    /// Uma linha: ligado, estado, tentativas, operadora, tecnologia, barras,
    /// fora do país, respostas ao PIN, e se a última foi boa.
    fn line(&self) -> String {
        let (state, left) = match self.sim {
            _ if !self.on => ("desligado", 0),
            None => ("sem-modem", 0),
            Some(Sim::Absent) => ("sem-cartao", 0),
            Some(Sim::Broken) => ("estragado", 0),
            Some(Sim::Starting) => ("a-ler", 0),
            Some(Sim::Pin(n)) => ("pin", n),
            Some(Sim::Puk(n)) => ("puk", n),
            Some(Sim::Ready) if self.net.state == HOME => ("ligado", 0),
            Some(Sim::Ready) if self.net.state == DENIED => ("recusado", 0),
            Some(Sim::Ready) => ("procura", 0),
        };
        let n = &self.net;
        // Em casa vale a marca do cartão; fora, o nome da rede estrangeira
        let name = self.brand.as_ref().filter(|_| !n.roaming).unwrap_or(&n.name).replace(|c: char| c.is_control(), " ");
        let on = if self.on { "on" } else { "off" };
        format!("{on}\t{state}\t{left}\t{name}\t{}\t{}\t{}\t{}\t{}\n", n.tech, n.bars, n.roaming as u8, self.answers, self.good as u8)
    }

    fn publish(&mut self) {
        let t = self.line();
        if t != self.last {
            let tmp = format!("{STATUS}.novo");
            let _ = fs::write(&tmp, &t).and_then(|_| fs::rename(&tmp, STATUS));
            self.last = t;
        }
    }
}

/// PIN aceitável para o cartão: nada que não o seja lhe chega, para não gastar
/// tentativas.
fn valid(pin: &str) -> bool {
    (4..=8).contains(&pin.len()) && pin.bytes().all(|b| b.is_ascii_digit())
}

pub fn run() {
    let _ = fs::remove_file(SOCKET);
    let sock = match UnixDatagram::bind(SOCKET) {
        Ok(s) => s,
        Err(e) => return log(format!("{SOCKET}: {e}")),
    };
    let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
    let demo = cmdline.split_whitespace().any(|w| w == "lunar.cell=demo");
    // Só depois de /data abrir se sabe se a pessoa a desligou
    while !fs::exists("/run/dados").unwrap_or(false) {
        std::thread::sleep(Duration::from_millis(500));
    }
    let mut seen = Seen { on: !fs::exists(OFF).unwrap_or(false), ..Default::default() };
    let mut modem: Option<Modem> = None;
    // A fingir: cartão com o PIN 1234
    let mut fake = Sim::Pin(3);
    let (mut buf, mut told) = ([0; 64], String::new());
    // A primeira volta não espera por ordens
    let _ = sock.set_read_timeout(Some(Duration::from_millis(10)));
    loop {
        let order = match sock.recv(&mut buf) {
            Ok(n) => String::from_utf8_lossy(&buf[..n]).to_string(),
            Err(_) => String::new(),
        };
        buf.fill(0);
        let mut pin = None;
        match order.split_once('\n').unwrap_or((&order, "")) {
            ("on", _) => {
                seen.on = true;
                let _ = fs::remove_file(OFF);
            }
            ("off", _) => {
                seen.on = false;
                let _ = fs::write(OFF, "");
            }
            ("pin", p) => pin = Some(p.to_string()),
            _ => {}
        }
        if demo {
            if let (Some(p), Sim::Pin(n)) = (&pin, fake) {
                fake = if p == "1234" { Sim::Ready } else if n > 1 { Sim::Pin(n - 1) } else { Sim::Puk(10) };
                (seen.answers, seen.good) = (seen.answers + 1, fake == Sim::Ready);
            }
            seen.sim = Some(fake);
            seen.net = if fake == Sim::Ready { Net { state: HOME, tech: "4G+", name: "Lua Móvel".into(), bars: 3, roaming: false } } else { Net::default() };
        } else if let Err(e) = step(&mut modem, &mut seen, pin.as_deref()) {
            if e.to_string() != told {
                told = e.to_string();
                log(&told);
            }
            // O modem pode ter reiniciado: procura-o outra vez
            (modem, seen.sim, seen.net) = (None, None, Net::default());
        }
        if pin.is_some() && !demo && seen.sim.is_none() {
            (seen.answers, seen.good) = (seen.answers + 1, false);
        }
        seen.publish();
        // Cada pergunta acorda o modem: com tudo assente, pergunta-se menos
        let wait = match seen.sim {
            _ if demo => 1,
            _ if !seen.on => 60,
            Some(Sim::Ready) if seen.net.state == HOME => 10,
            Some(Sim::Pin(_) | Sim::Puk(_)) => 5,
            Some(Sim::Absent) => 15,
            _ => 3,
        };
        let _ = sock.set_read_timeout(Some(Duration::from_secs(wait)));
    }
}

fn step(modem: &mut Option<Modem>, seen: &mut Seen, pin: Option<&str>) -> io::Result<()> {
    if !crate::modem::running() {
        return Err(io::Error::other("o modem está desligado"));
    }
    if modem.is_none() {
        *modem = Some(Modem::open()?);
    }
    let Some(m) = modem else { return Ok(()) };
    if !seen.on {
        (seen.net, seen.sim) = (Net::default(), None);
        return m.radio(false);
    }
    let mut sim = m.sim()?;
    // Só com todas as tentativas, só no mesmo cartão, e se falhar esquece-se
    if sim == Sim::Pin(3) && pin.is_none() {
        if let Some((card, p)) = seen.known.take() {
            if m.serial().as_ref() == Some(&card) {
                let r = m.unlock(&p);
                log(format!("PIN lembrado: {}", if r.is_ok() { "aceite" } else { "recusado" }));
                if r.is_ok() {
                    (seen.known, sim) = (Some((card, p)), Sim::Starting);
                }
            }
        }
    }
    if let Some(p) = pin {
        let good = matches!(sim, Sim::Pin(_)) && valid(p) && {
            let r = m.unlock(p);
            log(format!("PIN: {}", if r.is_ok() { "aceite" } else { "recusado" }));
            r.is_ok()
        };
        seen.known = if good { m.serial().map(|c| (c, p.to_string())) } else { None };
        sim = m.sim()?;
        // O cartão ainda pode dizer que pede o PIN logo a seguir a aceitá-lo
        if good && matches!(sim, Sim::Pin(_)) {
            sim = Sim::Starting;
        }
        (seen.answers, seen.good) = (seen.answers + 1, good);
    }
    if seen.sim != Some(sim) {
        log(format!("cartão: {sim:?}"));
    }
    seen.sim = Some(sim);
    // Sem cartão, o rádio a procurar rede só gastava bateria
    m.radio(!matches!(sim, Sim::Absent | Sim::Broken))?;
    if sim != Sim::Ready {
        (seen.net, seen.brand) = (Net::default(), None);
        return Ok(());
    }
    if seen.brand.is_none() {
        seen.brand = m.brand();
    }
    let net = m.net()?;
    if (net.state, net.tech) != (seen.net.state, seen.net.tech) {
        log(format!("rede: estado {}, {}", net.state, net.tech));
    }
    seen.net = net;
    Ok(())
}

/// Mostra o que o modem diz, para diagnóstico.
pub fn report() -> io::Result<()> {
    let all = services()?;
    let mut ids: Vec<_> = all.keys().collect();
    ids.sort();
    println!("serviços: {ids:?}");
    let get = |id: u32| all.get(&id).ok_or_else(|| io::Error::other(format!("o modem não tem o serviço {id}"))).and_then(|a| Client::open(*a));
    match get(DMS).and_then(|mut c| c.call(0x2d, &[])) {
        Ok(mut r) => {
            r.remove(&2);
            println!("modo: {r:?}");
        }
        Err(e) => println!("modo: {e}"),
    }
    match get(UIM).and_then(|mut c| c.call(0x2f, &[])) {
        Ok(r) => println!(
            "cartões: {:?}",
            r.get(&0x10).and_then(|b| cards(b)).map(|(c, on)| (c.iter().map(|c| c.sim).collect::<Vec<_>>(), on))
        ),
        Err(e) => println!("cartões: {e}"),
    }
    match get(NAS).and_then(|mut c| {
        println!("registo: {:?}", c.call(0x24, &[]).map(|r| (r.get(&1).cloned(), r.get(&0x12).cloned())));
        c.call(0x4f, &[])
    }) {
        Ok(mut r) => {
            r.remove(&2);
            println!("sinal: {r:?}");
        }
        Err(e) => println!("sinal: {e}"),
    }
    // Redes que o modem pode usar: 4 é 2G, 8 é 3G, 16 é 4G
    let show = |k: &[u8], r: io::Result<HashMap<u8, Vec<u8>>>| r.map(|r| k.iter().filter_map(|k| Some((format!("{k:#x}"), r.get(k)?.clone()))).collect::<Vec<_>>());
    let mut nas = get(NAS)?;
    println!("preferência: {:?}", show(&[0x11, 0x12, 0x15, 0x16, 0x18, 0x1e], nas.call(0x34, &[])));
    println!("4G+: {:?}", nas.call(0xac, &[]).map(|r| joined(&r)));
    // Do 4G só os dois últimos: se há recusa e por que causa. O meio diz onde
    // a pessoa está, e não se mostra
    println!(
        "sistemas: {:?}",
        nas.call(0x4d, &[]).map(|r| {
            let refused = r.get(&0x19).and_then(|v| v.get(13..16).map(|v| v.to_vec()));
            (r.get(&0x12).cloned(), r.get(&0x14).cloned(), refused)
        })
    );
    let wds = get(WDS).and_then(|mut c| {
        println!("ligação do 4G: {:?}", show(&[0x10, 0x11], c.call(0x85, &[])));
        c.call(0x2b, &[1, 2, 0, 0, 1])
    });
    println!("perfil 1: {:?}", show(&[0x10, 0x11, 0x14, 0xe0], wds).map(|v| v.into_iter().map(|(k, b)| (k, String::from_utf8_lossy(&b).to_string())).collect::<Vec<_>>()));
    let mut dms = get(DMS)?;
    println!("capacidades: {:?}", show(&[1], dms.call(0x20, &[])));
    println!("bandas: {:?}", show(&[1, 0x10, 0x12], dms.call(0x45, &[])));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rede_e_sinal() {
        let map = |v: &[(u8, &[u8])]| v.iter().map(|(k, b)| (*k, b.to_vec())).collect::<HashMap<_, _>>();
        let n = serving(&map(&[(1, &[1, 1, 1, 2, 1, 8]), (0x10, &[1]), (0x12, &[12, 1, 3, 0, 3, b'N', b'O', b'S'])])).unwrap();
        assert_eq!((n.state, n.tech, n.name.as_str(), n.roaming), (HOME, "4G", "NOS", false));
        let n = serving(&map(&[(1, &[2, 2, 2, 2, 1, 4]), (0x12, &[12, 1, 3, 0, 0])])).unwrap();
        assert_eq!((n.state, n.tech, n.name.as_str()), (2, "2G", "268 03"));
        assert_eq!(serving(&map(&[(1, &[1, 1, 1, 2, 9, 8])])), None);
        let fast = |caps: &[u8]| serving(&map(&[(1, &[1, 1, 1, 2, 1, 5]), (0x11, caps)])).unwrap().tech;
        assert_eq!((fast(&[1, 5]), fast(&[2, 3, 12])), ("3G", "3G+"));
        let second = |state: u8| joined(&map(&[(0x12, &[1, 0, 2, 0, 3, 0, 0, 0, 120, 0, state, 0, 0, 0])]));
        assert_eq!((second(0), second(1), second(2), joined(&map(&[]))), (false, true, true, false));
        assert_eq!((operator(&[215, 231, 19]), operator(b"NOS")), ("WOO".into(), "NOS".into()));
        let lte = |rsrp: i16| bars(&map(&[(0x14, &[&[0, 0][..], &rsrp.to_le_bytes(), &[0, 0]].concat())]));
        assert_eq!([-120, -110, -95, -80].map(lte), [1, 2, 3, 4]);
        assert_eq!((bars(&map(&[(0x12, &[177])])), bars(&map(&[]))), (4, 0));
        assert_eq!(brand(&[1, b'W', b'O', b'O', 0xff, 0xff]), Some("WOO".into()));
        assert_eq!(brand(&[1, 0xff]), None);
    }

    #[test]
    fn so_chega_ao_cartao_um_pin_possivel() {
        assert!(valid("0000") && valid("12345678"));
        for bad in ["", "123", "123456789", "12a4", "12 4", "1234\n"] {
            assert!(!valid(bad), "{bad:?}");
        }
    }

    #[test]
    fn estado_dos_cartoes() {
        let app = |kind: u8, state: u8, pin: u8, puk: u8| [&[kind, state, 0, 0, 0, 0, 2, 0xa0, 0, 0, 1, pin, puk, 1, 3, 10][..]].concat();
        let card = |state: u8, apps: &[Vec<u8>]| [&[state, 0, 0, 0, 0, apps.len() as u8][..], &apps.concat()].concat();
        let all = |c: &[Vec<u8>]| [&[0; 8][..], &[c.len() as u8], &c.concat()].concat();
        let b = all(&[card(1, &[app(2, 2, 3, 10), app(5, 1, 0, 0)]), card(0, &[])]);
        let sims = |b: &[u8]| cards(b).map(|(c, _)| c.iter().map(|c| c.sim).collect::<Vec<_>>());
        assert_eq!(sims(&b), Some(vec![Sim::Pin(3), Sim::Absent]));
        assert_eq!(sims(&all(&[card(1, &[app(2, 7, 3, 10)])])), Some(vec![Sim::Ready]));
        assert_eq!(sims(&all(&[card(1, &[app(1, 3, 0, 9)])])), Some(vec![Sim::Puk(9)]));
        assert_eq!(cards(&b).unwrap().0[0].aid, [0xa0, 0]);
        assert_eq!(cards(&b[..b.len() - 1]), None, "cortada não se adivinha");
    }
}
