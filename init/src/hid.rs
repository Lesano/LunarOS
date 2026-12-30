//! Teclados, ratos e comandos Bluetooth. Os clássicos entregam-se ao kernel
//! (hidp); nos de baixo consumo lê-se aqui o protocolo (HID sobre GATT) e
//! passam-se os dados ao kernel por /dev/uhid.

use std::fs;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

use crate::bt::{check, fail, log, wait, Addr};

const SOL_BLUETOOTH: i32 = 274;
const BT_SECURITY: i32 = 4;
const PSM_SDP: u16 = 1;
pub const PSM_CONTROL: u16 = 17;
pub const PSM_INTERRUPT: u16 = 19;
const CID_ATT: u16 = 4;
const HIDPCONNADD: u32 = 0x4004_48c8;
const HIDPCONNDEL: u32 = 0x4004_48c9;
/// Tamanho máximo da descrição de um aparelho no kernel
const DESC_MAX: usize = 4096;

/// Tomada L2CAP, o transporte de tudo o resto.
pub struct Link(OwnedFd);

/// struct sockaddr_l2: família, porta, endereço, canal e tipo de endereço.
fn place(psm: u16, a: &Addr, cid: u16) -> [u8; 14] {
    let mut s = [0; 14];
    s[..2].copy_from_slice(&(libc::AF_BLUETOOTH as u16).to_ne_bytes());
    s[2..4].copy_from_slice(&psm.to_le_bytes());
    s[4..10].copy_from_slice(&a.0);
    s[10..12].copy_from_slice(&cid.to_le_bytes());
    s[12] = a.1;
    s
}

impl Link {
    fn new(seconds: i64) -> io::Result<Self> {
        let kind = libc::SOCK_SEQPACKET | libc::SOCK_CLOEXEC;
        let fd = check(unsafe { libc::socket(libc::AF_BLUETOOTH, kind, 0) } as isize)?;
        let l = Self(unsafe { OwnedFd::from_raw_fd(fd as i32) });
        let t = libc::timeval { tv_sec: seconds, tv_usec: 0 };
        for o in [libc::SO_RCVTIMEO, libc::SO_SNDTIMEO] {
            l.option(libc::SOL_SOCKET, o, &t)?;
        }
        Ok(l)
    }

    fn option<T>(&self, level: i32, name: i32, v: &T) -> io::Result<()> {
        let (p, n) = ((v as *const T).cast(), std::mem::size_of::<T>() as _);
        check(unsafe { libc::setsockopt(self.fd(), level, name, p, n) } as isize).map(drop)
    }

    pub fn fd(&self) -> i32 {
        self.0.as_raw_fd()
    }

    fn bind(&self, at: [u8; 14]) -> io::Result<()> {
        check(unsafe { libc::bind(self.fd(), at.as_ptr().cast(), 14) } as isize).map(drop)
    }

    /// Liga ao aparelho; `safe` exige que a ligação seja cifrada.
    fn connect(to: &Addr, psm: u16, cid: u16, safe: bool) -> io::Result<Self> {
        let l = Self::new(12)?;
        l.bind(place(0, &Addr([0; 6], to.1.min(1)), cid))?;
        if safe {
            l.option(SOL_BLUETOOTH, BT_SECURITY, &[2u8, 0])?;
        }
        check(unsafe { libc::connect(l.fd(), place(psm, to, cid).as_ptr().cast(), 14) } as isize)?;
        Ok(l)
    }

    /// Fica à espera de aparelhos que voltam a ligar-se por si.
    pub fn listen(psm: u16) -> io::Result<Self> {
        let l = Self::new(0)?;
        l.option(SOL_BLUETOOTH, BT_SECURITY, &[2u8, 0])?;
        l.bind(place(psm, &Addr([0; 6], 0), 0))?;
        check(unsafe { libc::listen(l.fd(), 4) } as isize)?;
        Ok(l)
    }

    pub fn accept(&self) -> io::Result<(Self, [u8; 6])> {
        let (mut a, mut n) = ([0u8; 14], 14);
        let fd = check(unsafe { libc::accept4(self.fd(), a.as_mut_ptr().cast(), &mut n, libc::SOCK_CLOEXEC) } as isize)?;
        Ok((Self(unsafe { OwnedFd::from_raw_fd(fd as i32) }), a[4..10].try_into().unwrap()))
    }

    fn send(&self, b: &[u8]) -> io::Result<()> {
        check(unsafe { libc::send(self.fd(), b.as_ptr().cast(), b.len(), libc::MSG_NOSIGNAL) }).map(drop)
    }

    fn recv(&self) -> io::Result<Vec<u8>> {
        let mut b = [0u8; 4096];
        match check(unsafe { libc::recv(self.fd(), b.as_mut_ptr().cast(), b.len(), 0) })? {
            0 => Err(fail("o aparelho desligou-se")),
            n => Ok(b[..n as usize].to_vec()),
        }
    }
}

// --- Clássico ---------------------------------------------------------------

/// Um elemento do SDP: (tipo, conteúdo, o que vem a seguir).
fn element(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&head, rest) = b.split_first()?;
    let (kind, size) = (head >> 3, head & 7);
    let (n, rest) = match size {
        0 if kind == 0 => (0, rest),
        0..=4 => (1 << size, rest),
        _ => {
            let w = 1 << (size - 5);
            let n = rest.get(..w)?.iter().fold(0usize, |n, &b| n << 8 | b as usize);
            (n, &rest[w..])
        }
    };
    (n <= rest.len()).then(|| (kind, &rest[..n], &rest[n..]))
}

/// Descrição HID (atributo 0x0206) dentro da resposta do SDP.
fn find_descriptor(b: &[u8]) -> Option<Vec<u8>> {
    let (_, mut records, _) = element(b)?;
    while let Some((6, mut record, next)) = element(records) {
        while let Some((1, id, rest)) = element(record) {
            let (_, value, rest) = element(rest)?;
            if id == [0x02, 0x06] {
                let mut lists = value;
                while let Some((6, one, more)) = element(lists) {
                    let (_, what, text) = element(one)?;
                    if what == [0x22] {
                        return element(text).map(|t| t.1.to_vec());
                    }
                    lists = more;
                }
            }
            record = rest;
        }
        records = next;
    }
    None
}

/// Pergunta ao aparelho como são os dados que ele manda.
pub fn describe(to: &Addr) -> io::Result<Vec<u8>> {
    let l = Link::connect(to, PSM_SDP, 0, false)?;
    let (mut all, mut more) = (Vec::new(), vec![0u8]);
    for turn in 1..=64u16 {
        // Serviço HID (0x1124), todos os atributos
        let mut ask = vec![0x35, 0x03, 0x19, 0x11, 0x24, 0xff, 0xff, 0x35, 0x05, 0x0a, 0, 0, 0xff, 0xff];
        ask.extend(&more);
        let mut m = vec![0x06];
        m.extend(turn.to_be_bytes());
        m.extend((ask.len() as u16).to_be_bytes());
        m.extend(ask);
        l.send(&m)?;
        let r = l.recv()?;
        if r.len() < 8 || r[0] != 0x07 {
            return Err(fail("o aparelho não respondeu ao SDP"));
        }
        let end = 7 + u16::from_be_bytes([r[5], r[6]]) as usize;
        let (part, rest) = r[7..].split_at_checked(end - 7).ok_or_else(|| fail("resposta SDP cortada"))?;
        all.extend(part);
        if rest.first().is_none_or(|&n| n == 0) || all.len() > 65_536 {
            break;
        }
        more = rest.to_vec();
    }
    find_descriptor(&all).filter(|d| !d.is_empty() && d.len() <= DESC_MAX).ok_or_else(|| fail("não é um teclado, rato ou comando"))
}

/// struct hidp_connadd_req do kernel.
#[repr(C)]
struct Request {
    control: i32,
    interrupt: i32,
    parser: u16,
    size: u16,
    data: *const u8,
    country: u8,
    subclass: u8,
    vendor: u16,
    product: u16,
    version: u16,
    flags: u32,
    idle: u32,
    name: [u8; 128],
}

fn hidp() -> io::Result<OwnedFd> {
    let kind = libc::SOCK_RAW | libc::SOCK_CLOEXEC;
    let fd = check(unsafe { libc::socket(libc::AF_BLUETOOTH, kind, 6) } as isize)?;
    Ok(unsafe { OwnedFd::from_raw_fd(fd as i32) })
}

pub fn open(to: &Addr) -> io::Result<(Link, Link)> {
    let control = Link::connect(to, PSM_CONTROL, 0, true)?;
    Ok((control, Link::connect(to, PSM_INTERRUPT, 0, true)?))
}

/// Entrega a ligação ao kernel e fica até o aparelho se desligar.
pub fn classic(links: (Link, Link), desc: &[u8], name: &str) -> io::Result<()> {
    let mut label = [0; 128];
    let n = name.len().min(127);
    label[..n].copy_from_slice(&name.as_bytes()[..n]);
    let r = Request {
        control: links.0.fd(),
        interrupt: links.1.fd(),
        parser: 0x0111,
        size: desc.len() as u16,
        data: desc.as_ptr(),
        country: 0,
        subclass: 0,
        vendor: 0,
        product: 0,
        version: 0,
        flags: 0,
        idle: 0,
        name: label,
    };
    check(unsafe { libc::ioctl(hidp()?.as_raw_fd(), HIDPCONNADD as _, &r) } as isize)?;
    // O kernel lê os dados; aqui só se espera pelo fim
    loop {
        let mut p = libc::pollfd { fd: links.1.fd(), events: 0, revents: 0 };
        unsafe { libc::poll(&mut p, 1, -1) };
        if p.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL) != 0 {
            return Ok(());
        }
    }
}

pub fn drop_classic(a: &Addr) {
    let mut r = [0u8; 12];
    r[..6].copy_from_slice(&a.0);
    if let Ok(s) = hidp() {
        unsafe { libc::ioctl(s.as_raw_fd(), HIDPCONNDEL as _, r.as_ptr()) };
    }
}

// --- Baixo consumo ------------------------------------------------------------

struct Att {
    link: Link,
    mtu: usize,
    /// Dados que chegaram enquanto se esperava por uma resposta
    late: Vec<Vec<u8>>,
}

fn pair(a: u8, b: u8) -> u16 {
    u16::from_le_bytes([a, b])
}

impl Att {
    /// Manda um pedido e espera pela resposta. `None`: o aparelho recusou.
    fn ask(&mut self, m: &[u8]) -> io::Result<Option<Vec<u8>>> {
        self.link.send(m)?;
        loop {
            let r = self.link.recv()?;
            match r[0] {
                0x01 if r.len() >= 5 && r[1] == m[0] => return Ok(None),
                op if op == m[0] + 1 => return Ok(Some(r)),
                _ => self.other(r)?,
            }
        }
    }

    /// O que não é resposta: avisos ficam guardados, perguntas respondem-se.
    fn other(&mut self, r: Vec<u8>) -> io::Result<()> {
        match r[0] {
            0x1b => self.late.push(r),
            0x1d => {
                self.link.send(&[0x1e])?;
                self.late.push(r);
            }
            0x02 => self.link.send(&[0x03, 185, 0])?,
            // Pedidos têm número par; não temos nada para mostrar
            op if op & 1 == 0 && op < 0x40 && op != 0x1e => {
                let h = [r.get(1).copied().unwrap_or(0), r.get(2).copied().unwrap_or(0)];
                self.link.send(&[0x01, op, h[0], h[1], 0x06])?;
            }
            _ => {}
        }
        Ok(())
    }

    fn value(&mut self, handle: u16) -> io::Result<Vec<u8>> {
        let h = handle.to_le_bytes();
        let Some(r) = self.ask(&[0x0a, h[0], h[1]])? else { return Ok(Vec::new()) };
        let mut all = r[1..].to_vec();
        let mut part = r.len() - 1;
        while part == self.mtu - 1 && all.len() < DESC_MAX {
            let o = (all.len() as u16).to_le_bytes();
            let Some(r) = self.ask(&[0x0c, h[0], h[1], o[0], o[1]])? else { break };
            part = r.len() - 1;
            all.extend(&r[1..]);
        }
        Ok(all)
    }

    /// Entradas de um tipo entre dois lugares: (lugar, conteúdo).
    fn by_type(&mut self, mut from: u16, to: u16, kind: u16) -> io::Result<Vec<(u16, Vec<u8>)>> {
        let mut out: Vec<(u16, Vec<u8>)> = Vec::new();
        while from <= to {
            let (a, b, k) = (from.to_le_bytes(), to.to_le_bytes(), kind.to_le_bytes());
            let Some(r) = self.ask(&[0x08, a[0], a[1], b[0], b[1], k[0], k[1]])? else { break };
            let n = r.get(1).copied().unwrap_or(0) as usize;
            if n < 2 {
                break;
            }
            out.extend(r[2..].chunks_exact(n).map(|c| (pair(c[0], c[1]), c[2..].to_vec())));
            match out.last().map(|l| l.0) {
                Some(last) if last >= from && last < u16::MAX => from = last + 1,
                _ => break,
            }
        }
        Ok(out)
    }

    /// Descritores entre dois lugares: (lugar, tipo).
    fn details(&mut self, mut from: u16, to: u16) -> io::Result<Vec<(u16, u16)>> {
        let mut out = Vec::new();
        while from <= to {
            let (a, b) = (from.to_le_bytes(), to.to_le_bytes());
            let Some(r) = self.ask(&[0x04, a[0], a[1], b[0], b[1]])? else { break };
            // Formato 1: tipos curtos, os únicos que interessam
            if r.get(1) != Some(&1) {
                break;
            }
            out.extend(r[2..].chunks_exact(4).map(|c| (pair(c[0], c[1]), pair(c[2], c[3]))));
            match out.last() {
                Some(&(last, _)) if last >= from && last < u16::MAX => from = last + 1,
                _ => break,
            }
        }
        Ok(out)
    }
}

struct Report {
    handle: u16,
    id: u8,
    /// 1 entrada, 2 saída, 3 configuração
    kind: u8,
}

/// Aparelho visto pelo kernel; desaparece ao fechar.
struct Uhid(fs::File);

impl Uhid {
    fn create(name: &str, desc: &[u8], ids: [u16; 3]) -> io::Result<Self> {
        let mut f = fs::OpenOptions::new().read(true).write(true).open("/dev/uhid")?;
        let mut m = vec![0u8; 4 + 280 + DESC_MAX];
        m[..4].copy_from_slice(&11u32.to_ne_bytes());
        let n = name.len().min(127);
        m[4..4 + n].copy_from_slice(&name.as_bytes()[..n]);
        m[260..262].copy_from_slice(&(desc.len() as u16).to_ne_bytes());
        m[262..264].copy_from_slice(&5u16.to_ne_bytes()); // BUS_BLUETOOTH
        for (i, v) in ids.iter().enumerate() {
            m[264 + i * 4..268 + i * 4].copy_from_slice(&(*v as u32).to_ne_bytes());
        }
        m[280..280 + desc.len()].copy_from_slice(desc);
        f.write_all(&m)?;
        Ok(Self(f))
    }

    fn input(&mut self, id: u8, data: &[u8]) -> io::Result<()> {
        let mut m = 12u32.to_ne_bytes().to_vec();
        let n = data.len() + (id != 0) as usize;
        m.extend((n as u16).to_ne_bytes());
        m.extend((id != 0).then_some(id));
        m.extend(data);
        self.0.write_all(&m)
    }
}

/// Liga a um aparelho de baixo consumo e fica até ele se desligar.
/// `ready` corre quando já se pode usar.
pub fn low(to: &Addr, name: &str, ready: impl FnOnce()) -> io::Result<()> {
    let link = Link::connect(to, 0, CID_ATT, true)?;
    let mut a = Att { link, mtu: 23, late: Vec::new() };
    if let Some(r) = a.ask(&[0x02, 185, 0])? {
        a.mtu = (pair(r[1], *r.get(2).unwrap_or(&0)) as usize).clamp(23, 185);
    }
    let (mut desc, mut reports) = (Vec::new(), Vec::<Report>::new());
    // Serviços HID (0x1812)
    let mut from = 1u16;
    let mut services = Vec::new();
    while let Some(r) = a.ask(&[0x06, from as u8, (from >> 8) as u8, 0xff, 0xff, 0x00, 0x28, 0x12, 0x18])? {
        services.extend(r[1..].chunks_exact(4).map(|c| (pair(c[0], c[1]), pair(c[2], c[3]))));
        match services.last() {
            Some(&(_, end)) if end >= from && end < u16::MAX => from = end + 1,
            _ => break,
        }
    }
    for (start, end) in services {
        let chars = a.by_type(start, end, 0x2803)?;
        for (i, (_, c)) in chars.iter().enumerate().filter(|(_, c)| c.1.len() == 5) {
            let (props, handle, kind) = (c[0], pair(c[1], c[2]), pair(c[3], c[4]));
            match kind {
                // Só o primeiro: juntar dois baralhava os números dos relatórios
                0x2a4b if desc.is_empty() => desc = a.value(handle)?,
                0x2a4d => {
                    let last = chars.get(i + 1).map_or(end, |n| n.0 - 1);
                    let mut rep = Report { handle, id: 0, kind: 1 };
                    let mut notify = None;
                    for (h, k) in if handle < last { a.details(handle + 1, last)? } else { Vec::new() } {
                        match k {
                            0x2908 => {
                                if let [id, kind, ..] = a.value(h)?[..] {
                                    (rep.id, rep.kind) = (id, kind);
                                }
                            }
                            0x2902 => notify = Some(h),
                            _ => {}
                        }
                    }
                    if let Some(h) = notify.filter(|_| rep.kind == 1 && props & 0x10 != 0) {
                        a.ask(&[0x12, h as u8, (h >> 8) as u8, 1, 0])?;
                    }
                    reports.push(rep);
                }
                _ => {}
            }
        }
    }
    if desc.is_empty() || desc.len() > DESC_MAX {
        return Err(fail("não é um teclado, rato ou comando"));
    }
    // Marca e modelo, para o kernel aplicar as correcções que conhece
    let id = a.by_type(1, u16::MAX, 0x2a50)?;
    let ids = match id.first().map(|i| &i.1[..]) {
        Some(&[_, a, b, c, d, e, f]) => [pair(a, b), pair(c, d), pair(e, f)],
        _ => [0; 3],
    };
    let mut u = Uhid::create(name, &desc, ids)?;
    ready();
    let mut b = vec![0u8; 4 + 4376];
    loop {
        for m in std::mem::take(&mut a.late).into_iter().filter(|m| m.len() >= 3) {
            if let Some(r) = reports.iter().find(|r| r.handle == pair(m[1], m[2])) {
                u.input(r.id, &m[3..])?;
            }
        }
        wait(&[a.link.fd(), u.0.as_raw_fd()], 5000);
        let has = |fd: i32| {
            let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
            unsafe { libc::poll(&mut p, 1, 0) > 0 }
        };
        if has(a.link.fd()) {
            match a.link.recv() {
                Ok(r) => a.other(r)?,
                Err(_) => return Ok(()),
            }
        }
        if has(u.0.as_raw_fd()) {
            let n = u.0.read(&mut b)?;
            match u32::from_ne_bytes(b[..4].try_into().unwrap()) {
                // Luzes do teclado e vibração do comando
                6 if n >= 4103 => {
                    let size = (pair(b[4100], b[4101]) as usize).min(DESC_MAX);
                    let numbered = reports.iter().any(|r| r.id != 0);
                    let (id, data) = if numbered { (b[4], &b[5..4 + size.max(1)]) } else { (0, &b[4..4 + size]) };
                    if let Some(r) = reports.iter().find(|r| r.kind == 2 && r.id == id) {
                        let mut m = vec![0x52, r.handle as u8, (r.handle >> 8) as u8];
                        m.extend(data);
                        a.link.send(&m)?;
                    }
                }
                // Perguntas do kernel: recusa logo, senão ele espera 5 segundos
                k @ (9 | 13) => {
                    let mut m = (k + 1).to_ne_bytes().to_vec();
                    m.extend(&b[4..8]);
                    m.extend(5u16.to_ne_bytes());
                    m.extend([0, 0]);
                    u.0.write_all(&m)?;
                }
                _ => {}
            }
        }
    }
}

/// Aceita aparelhos clássicos já conhecidos que voltam a ligar-se.
pub fn listen(found: impl Fn([u8; 6], (Link, Link))) {
    let (control, interrupt) = match (Link::listen(PSM_CONTROL), Link::listen(PSM_INTERRUPT)) {
        (Ok(a), Ok(b)) => (a, b),
        (a, b) => return log(format!("à espera de aparelhos: {:?} {:?}", a.err(), b.err())),
    };
    let mut waiting: Option<(Link, [u8; 6])> = None;
    loop {
        let Ok((c, who)) = control.accept() else { std::thread::sleep(std::time::Duration::from_secs(1)); continue };
        waiting.replace((c, who));
        wait(&[interrupt.fd()], 4000);
        let mut p = libc::pollfd { fd: interrupt.fd(), events: libc::POLLIN, revents: 0 };
        if unsafe { libc::poll(&mut p, 1, 0) } <= 0 {
            waiting = None;
            continue;
        }
        if let (Ok((i, other)), Some((c, who))) = (interrupt.accept(), waiting.take()) {
            if other == who {
                found(who, (c, i));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descricao_no_sdp() {
        // { { 0x0001: seq{}, 0x0206: { { 0x22, "\x05\x01\x09\x06" } } } }
        let desc = [0x05, 0x01, 0x09, 0x06];
        let mut inner = vec![0x08, 0x22, 0x25, 4];
        inner.extend(desc);
        let mut list = vec![0x35, inner.len() as u8];
        list.extend(&inner);
        let mut record = vec![0x09, 0, 1, 0x35, 0, 0x09, 2, 6, 0x35, list.len() as u8];
        record.extend(&list);
        let mut one = vec![0x35, record.len() as u8];
        one.extend(&record);
        let mut all = vec![0x36, 0, one.len() as u8];
        all.extend(&one);
        assert_eq!(find_descriptor(&all).unwrap(), desc);
        assert!(find_descriptor(&all[..all.len() - 2]).is_none());
        assert!(find_descriptor(&[0x35, 0]).is_none());
    }

    #[test]
    fn pedido_ao_kernel() {
        assert_eq!(std::mem::size_of::<Request>(), 168);
        assert_eq!(std::mem::offset_of!(Request, flags), 32);
    }
}
