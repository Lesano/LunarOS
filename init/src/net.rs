//! Endereço por DHCP, rota, DNS e hora pela internet.

use std::fs;
use std::io;
use std::net::{Ipv4Addr, UdpSocket};
use std::os::fd::AsRawFd;
use std::time::Duration;

#[derive(Clone)]
pub struct Lease {
    pub ip: Ipv4Addr,
    pub mask: Ipv4Addr,
    pub router: Option<Ipv4Addr>,
    pub dns: Vec<Ipv4Addr>,
    server: Option<Ipv4Addr>,
    pub seconds: u32,
}

#[repr(C)]
struct Route {
    pad1: libc::c_ulong,
    dst: libc::sockaddr_in,
    gateway: libc::sockaddr_in,
    mask: libc::sockaddr_in,
    flags: u16,
    pad2: i16,
    pad3: libc::c_ulong,
    pad4: *mut libc::c_void,
    metric: i16,
    dev: *mut libc::c_char,
    mtu: libc::c_ulong,
    window: libc::c_ulong,
    irtt: u16,
}

fn check(r: i32) -> io::Result<()> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

fn addr(ip: Ipv4Addr) -> libc::sockaddr_in {
    let mut a: libc::sockaddr_in = unsafe { std::mem::zeroed() };
    a.sin_family = libc::AF_INET as _;
    a.sin_addr.s_addr = u32::from(ip).to_be();
    a
}

fn set(sock: &UdpSocket, dev: &str, request: u32, ip: Ipv4Addr) -> io::Result<()> {
    let mut r: libc::ifreq = unsafe { std::mem::zeroed() };
    for (d, s) in r.ifr_name.iter_mut().zip(dev.bytes()) {
        *d = s as _;
    }
    let a = addr(ip);
    unsafe {
        r.ifr_ifru.ifru_addr = std::mem::transmute::<libc::sockaddr_in, libc::sockaddr>(a);
        check(libc::ioctl(sock.as_raw_fd(), request as _, &r))
    }
}

impl Lease {
    /// Escolhido à mão: "ip máscara router dns". Recusa o que não faz sentido.
    pub fn manual(t: &str) -> Option<Self> {
        let v: Vec<Ipv4Addr> = t.split(' ').map(|p| p.parse().ok()).collect::<Option<_>>()?;
        let &[ip, mask, router, dns] = v.as_slice() else { return None };
        let [i, m, g] = [ip, mask, router].map(u32::from);
        let solid = m.leading_ones() + m.trailing_zeros() == 32 && (8..=30).contains(&m.leading_ones());
        let host = |a: u32| a & !m != 0 && a & !m != !m;
        let good = solid && host(i) && host(g) && i & m == g & m && i != g && !ip.is_loopback() && !ip.is_multicast();
        (good && !dns.is_unspecified()).then(|| Self { ip, mask, router: Some(router), dns: vec![dns], server: None, seconds: 0 })
    }
}

/// Tira o endereço da interface; as rotas vão com ele.
pub fn clear(dev: &str) {
    if let Ok(s) = UdpSocket::bind("0.0.0.0:0") {
        let _ = set(&s, dev, libc::SIOCSIFADDR as _, Ipv4Addr::UNSPECIFIED);
    }
}

pub fn apply(dev: &str, l: &Lease) -> io::Result<()> {
    let s = UdpSocket::bind("0.0.0.0:0")?;
    set(&s, dev, libc::SIOCSIFADDR as _, l.ip)?;
    set(&s, dev, libc::SIOCSIFNETMASK as _, l.mask)?;
    if let Some(gw) = l.router {
        let mut r: Route = unsafe { std::mem::zeroed() };
        (r.dst, r.gateway, r.mask) = (addr(Ipv4Addr::UNSPECIFIED), addr(gw), addr(Ipv4Addr::UNSPECIFIED));
        r.flags = 3; // activa, por um router
        let e = check(unsafe { libc::ioctl(s.as_raw_fd(), libc::SIOCADDRT as _, &r) });
        if e.as_ref().is_err_and(|e| e.raw_os_error() != Some(libc::EEXIST)) {
            return e;
        }
    }
    let dns: String = l.dns.iter().map(|d| format!("nameserver {d}\n")).collect();
    fs::write("/run/resolv.conf", dns)
}

fn message(kind: u8, xid: u32, mac: [u8; 6], want: Option<&Lease>) -> Vec<u8> {
    let mut m = vec![1, 1, 6, 0];
    m.extend(xid.to_be_bytes());
    // Resposta em difusão: ainda não temos endereço para a receber
    m.extend([0, 0, 0x80, 0]);
    m.extend([0; 16]);
    m.extend(mac);
    m.resize(236, 0);
    m.extend([99, 130, 83, 99, 53, 1, kind]);
    if let Some(l) = want {
        m.extend([50, 4]);
        m.extend(l.ip.octets());
        if let Some(s) = l.server {
            m.extend([54, 4]);
            m.extend(s.octets());
        }
    }
    // Pede máscara, router e DNS
    m.extend([55, 3, 1, 3, 6, 255]);
    m.resize(m.len().max(300), 0);
    m
}

/// (tipo da mensagem, dados), se for uma resposta para nós.
fn parse(b: &[u8], xid: u32, mac: [u8; 6]) -> Option<(u8, Lease)> {
    if b.len() < 240 || b[0] != 2 || b[4..8] != xid.to_be_bytes() || b[28..34] != mac || b[236..240] != [99, 130, 83, 99] {
        return None;
    }
    let ip = |d: &[u8]| Some(Ipv4Addr::from(<[u8; 4]>::try_from(d.get(..4)?).ok()?));
    let mut l = Lease {
        ip: ip(&b[16..20])?,
        mask: Ipv4Addr::new(255, 255, 255, 0),
        router: None,
        dns: Vec::new(),
        server: None,
        seconds: 3600,
    };
    let (mut kind, mut o) = (0, &b[240..]);
    while let Some(&code) = o.first() {
        if code == 0 {
            o = &o[1..];
            continue;
        }
        if code == 255 {
            break;
        }
        let n = *o.get(1)? as usize;
        let d = o.get(2..2 + n)?;
        match code {
            1 => l.mask = ip(d)?,
            3 => l.router = ip(d),
            6 => l.dns = d.chunks_exact(4).filter_map(ip).collect(),
            51 => l.seconds = u32::from_be_bytes(d.get(..4)?.try_into().ok()?),
            53 => kind = *d.first()?,
            54 => l.server = ip(d),
            _ => {}
        }
        o = &o[2 + n..];
    }
    Some((kind, l))
}

pub fn random<const N: usize>() -> [u8; N] {
    use std::io::Read;
    let mut b = [0; N];
    fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).expect("sem /dev/urandom");
    b
}

/// Pede um endereço ao router e configura a interface.
pub fn dhcp(dev: &str, mac: [u8; 6]) -> io::Result<Lease> {
    let s = UdpSocket::bind("0.0.0.0:68")?;
    s.set_broadcast(true)?;
    check(unsafe {
        libc::setsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_BINDTODEVICE, dev.as_ptr().cast(), dev.len() as _)
    })?;
    let xid = u32::from_ne_bytes(random());
    let ask = |kind: u8, want: Option<&Lease>, expect: u8| -> io::Result<Lease> {
        let msg = message(kind, xid, mac, want);
        let mut buf = [0; 1500];
        for wait in [1, 2, 3, 4] {
            s.send_to(&msg, "255.255.255.255:67")?;
            let end = std::time::Instant::now() + Duration::from_secs(wait);
            while let Some(left) = end.checked_duration_since(std::time::Instant::now()).filter(|d| !d.is_zero()) {
                s.set_read_timeout(Some(left))?;
                let Ok(n) = s.recv(&mut buf) else { continue };
                match parse(&buf[..n], xid, mac) {
                    Some((k, l)) if k == expect => return Ok(l),
                    Some((6, _)) => return Err(io::Error::other("endereço recusado")),
                    _ => {}
                }
            }
        }
        Err(io::ErrorKind::TimedOut.into())
    };
    let offer = ask(1, None, 2)?;
    let lease = ask(3, Some(&offer), 5)?;
    apply(dev, &lease)?;
    Ok(lease)
}

/// Acerta o relógio por NTP.
pub fn clock() -> io::Result<()> {
    let s = UdpSocket::bind("0.0.0.0:0")?;
    s.set_read_timeout(Some(Duration::from_secs(3)))?;
    let mut last = io::Error::other("sem resposta");
    for host in ["pool.ntp.org:123", "time.cloudflare.com:123"] {
        let mut b = [0u8; 48];
        b[0] = 0x23;
        match s.send_to(&b, host).and_then(|_| s.recv(&mut b)) {
            Ok(48) if b[0] & 7 == 4 && b[1] != 0 => {
                // Segundos desde 1900
                let sec = u32::from_be_bytes([b[40], b[41], b[42], b[43]]) as i64 - 2_208_988_800;
                return crate::clock::set(sec);
            }
            Ok(_) => {}
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn endereco_a_mao() {
        let ok = |t: &str| Lease::manual(t).is_some();
        assert!(ok("192.168.1.50 255.255.255.0 192.168.1.1 1.1.1.1"));
        assert!(ok("10.2.3.4 255.0.0.0 10.0.0.1 10.0.0.1"));
        for bad in [
            "192.168.1.50 255.255.255.0 192.168.2.1 1.1.1.1", // router de outra rede
            "192.168.1.255 255.255.255.0 192.168.1.1 1.1.1.1",
            "192.168.1.1 255.255.255.0 192.168.1.1 1.1.1.1",
            "192.168.1.50 255.0.255.0 192.168.1.1 1.1.1.1",
            "192.168.1.50 255.255.255.0 192.168.1.1",
            "192.168.1 255.255.255.0 192.168.1.1 1.1.1.1",
        ] {
            assert!(!ok(bad), "{bad}");
        }
    }

    #[test]
    fn dhcp_ida_e_volta() {
        let mac = [2, 0, 0, 0, 0, 9];
        let mut m = message(1, 0x1234, mac, None);
        assert_eq!(m.len(), 300);
        assert!(parse(&m, 0x1234, mac).is_none());
        m[0] = 2;
        m[16..20].copy_from_slice(&[192, 168, 1, 20]);
        m.truncate(240);
        m.extend([53, 1, 5, 1, 4, 255, 255, 255, 0, 3, 4, 192, 168, 1, 1, 0, 6, 8, 1, 1, 1, 1, 8, 8, 8, 8]);
        m.extend([51, 4, 0, 0, 14, 16, 54, 4, 192, 168, 1, 1, 255]);
        let (k, l) = parse(&m, 0x1234, mac).unwrap();
        assert_eq!((k, l.ip, l.seconds, l.dns.len()), (5, Ipv4Addr::new(192, 168, 1, 20), 3600, 2));
        assert_eq!(l.router, l.server);
        assert!(parse(&m, 0x1235, mac).is_none());
        // Opção cortada a meio não rebenta
        m.truncate(m.len() - 3);
        assert!(parse(&m, 0x1234, mac).is_none());
    }
}
