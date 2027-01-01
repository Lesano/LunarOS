//! Liga o modem, onde corre o Wi-Fi do SDM660, e serve-lhe os ficheiros.
//!
//! O modem não tem armazenamento próprio: pede sectores (serviço RMTFS) e
//! ficheiros (serviço TFTP) por QRTR. Regra: nada é escrito no telemóvel. As
//! partições abrem só para leitura e o que o modem gravar fica em RAM.

use crate::part;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;

pub const LOG: &str = "/run/modem.log";
const MODEM: &str = "/mnt/modem";
const WRITABLE: &str = "/run/modem-rw";
const SECTOR: usize = 512;

fn log(t: impl AsRef<str>) {
    let up = fs::read_to_string("/proc/uptime").unwrap_or_default();
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(LOG) {
        let _ = writeln!(f, "[{}] {}", up.split(' ').next().unwrap_or(""), t.as_ref());
    }
}

// --- QRTR ---------------------------------------------------------------

const AF_QIPCRTR: libc::c_int = 42;
pub const PORT_CTRL: u32 = 0xffff_fffe;
const NEW_SERVER: u32 = 4;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Addr {
    pub family: u16,
    pub node: u32,
    pub port: u32,
}
const ADDR_LEN: libc::socklen_t = std::mem::size_of::<Addr>() as _;

pub struct Qrtr(OwnedFd);

fn check(r: isize) -> io::Result<usize> {
    if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r as usize) }
}

impl Qrtr {
    pub fn open() -> io::Result<Self> {
        let fd = check(unsafe { libc::socket(AF_QIPCRTR, libc::SOCK_DGRAM | libc::SOCK_CLOEXEC, 0) } as isize)?;
        Ok(Self(unsafe { OwnedFd::from_raw_fd(fd as i32) }))
    }

    /// O nosso endereço.
    pub fn name(&self) -> io::Result<Addr> {
        let mut a = Addr::default();
        let mut l = ADDR_LEN;
        check(unsafe { libc::getsockname(self.0.as_raw_fd(), (&mut a as *mut Addr).cast(), &mut l) } as isize)?;
        Ok(a)
    }

    fn publish(service: u32, instance: u32) -> io::Result<Self> {
        let q = Self::open()?;
        let mut a = q.name()?;
        a.port = PORT_CTRL;
        let pkt: Vec<u8> = [NEW_SERVER, service, instance, 0, 0].iter().flat_map(|v| v.to_le_bytes()).collect();
        q.send_to(&pkt, &a)?;
        Ok(q)
    }

    pub fn send_to(&self, b: &[u8], a: &Addr) -> io::Result<usize> {
        check(unsafe {
            libc::sendto(self.0.as_raw_fd(), b.as_ptr().cast(), b.len(), 0, (a as *const Addr).cast(), ADDR_LEN)
        })
    }

    pub fn recv(&self, b: &mut [u8]) -> io::Result<(usize, Addr)> {
        let mut a = Addr::default();
        let mut l = ADDR_LEN;
        let n = check(unsafe {
            libc::recvfrom(self.0.as_raw_fd(), b.as_mut_ptr().cast(), b.len(), 0, (&mut a as *mut Addr).cast(), &mut l)
        })?;
        Ok((n, a))
    }

    pub fn timeout(&self, sec: i64) {
        let t = libc::timeval { tv_sec: sec, tv_usec: 0 };
        unsafe {
            libc::setsockopt(
                self.0.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_RCVTIMEO,
                (&t as *const libc::timeval).cast(),
                std::mem::size_of::<libc::timeval>() as _,
            );
        }
    }
}

/// Publica o serviço e volta a publicá-lo se o modem reiniciar (ENETRESET).
fn serve(name: &str, service: u32, instance: u32, mut handle: impl FnMut(&Qrtr, &[u8], Addr)) {
    let mut buf = vec![0; 8192];
    loop {
        match Qrtr::publish(service, instance) {
            Ok(q) => {
                log(format!("{name}: pronto"));
                loop {
                    match q.recv(&mut buf) {
                        Ok((_, a)) if a.port == PORT_CTRL => {}
                        Ok((n, a)) => handle(&q, &buf[..n], a),
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                        Err(e) => {
                            log(format!("{name}: {e}"));
                            break;
                        }
                    }
                }
            }
            Err(e) => log(format!("{name}: não publicado: {e}")),
        }
        thread::sleep(Duration::from_secs(1));
    }
}

// --- RMTFS: sectores das partições do modem -------------------------------

pub fn tlvs(mut b: &[u8]) -> HashMap<u8, &[u8]> {
    let mut m = HashMap::new();
    while b.len() >= 3 {
        let n = u16::from_le_bytes([b[1], b[2]]) as usize;
        if b.len() < 3 + n {
            break;
        }
        m.insert(b[0], &b[3..3 + n]);
        b = &b[3 + n..];
    }
    m
}

fn u32_at(b: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(i..i + 4)?.try_into().ok()?))
}

struct Rmtfs {
    mem: File,
    base: u64,
    size: u64,
    /// Cópias em RAM; o índice é o identificador dado ao modem
    files: Vec<(String, Vec<u8>)>,
}

impl Rmtfs {
    fn new() -> io::Result<Self> {
        let hex = |f: &str| -> io::Result<u64> {
            let t = fs::read_to_string(format!("/sys/class/rmtfs/qcom_rmtfs_mem1/{f}"))?;
            u64::from_str_radix(t.trim().trim_start_matches("0x"), 16).map_err(io::Error::other)
        };
        Ok(Self {
            mem: OpenOptions::new().read(true).write(true).open("/dev/qcom_rmtfs_mem1")?,
            base: hex("phys_addr")?,
            size: hex("size")?,
            files: Vec::new(),
        })
    }

    fn open(&mut self, path: &str) -> Option<u32> {
        let name = match path {
            "/boot/modem_fs1" => "modemst1",
            "/boot/modem_fs2" => "modemst2",
            "/boot/modem_fsc" => "fsc",
            "/boot/modem_fsg" => "fsg",
            _ => return None,
        };
        if let Some(i) = self.files.iter().position(|f| f.0 == name) {
            return Some(i as u32);
        }
        let dev = part::list().into_iter().find(|p| p.0 == name)?.1;
        let mut data = Vec::new();
        File::open(dev).ok()?.read_to_end(&mut data).ok()?;
        self.files.push((name.to_string(), data));
        Some(self.files.len() as u32 - 1)
    }

    fn copy(&mut self, t: &HashMap<u8, &[u8]>) -> Option<()> {
        let id = u32_at(t.get(&1)?, 0)? as usize;
        let write = *t.get(&2)?.first()? != 0;
        let list = t.get(&3)?;
        // Contagem de 1 byte antes das entradas de 12
        for e in list.get(1..)?.chunks_exact(12) {
            let (sector, phys, count) = (u32_at(e, 0)?, u32_at(e, 4)?, u32_at(e, 8)?);
            let len = count as usize * SECTOR;
            let off = (phys as u64).checked_sub(self.base)?;
            if off + len as u64 > self.size {
                return None;
            }
            let (name, data) = self.files.get_mut(id)?;
            if write {
                log(format!("rmtfs: gravar {name} (só em RAM), sector {sector}, {count}"));
            }
            let at = sector as usize * SECTOR;
            let mut buf = vec![0; len];
            if write {
                if at + len > 32 << 20 {
                    return None;
                }
                self.mem.read_exact_at(&mut buf, off).ok()?;
                if data.len() < at + len {
                    data.resize(at + len, 0);
                }
                data[at..at + len].copy_from_slice(&buf);
            } else {
                let have = data.len().saturating_sub(at).min(len);
                if have > 0 {
                    buf[..have].copy_from_slice(&data[at..at + have]);
                }
                self.mem.write_all_at(&buf, off).ok()?;
            }
        }
        Some(())
    }

    fn handle(&mut self, q: &Qrtr, b: &[u8], from: Addr) {
        // Cabeçalho QMI: tipo, transacção, mensagem, tamanho
        if b.len() < 7 || b[0] != 0 {
            return;
        }
        let msg = u16::from_le_bytes([b[3], b[4]]);
        let t = tlvs(&b[7..]);
        let mut extra: Vec<u8> = Vec::new();
        let ok = match msg {
            1 => {
                let path = String::from_utf8_lossy(t.get(&1).copied().unwrap_or(&[])).trim_end_matches('\0').to_string();
                let id = self.open(&path);
                log(format!("rmtfs: abrir {path} -> {id:?}"));
                extra.extend(id.unwrap_or(0).to_le_bytes());
                id.is_some()
            }
            2 => true,
            3 => {
                let r = self.copy(&t);
                if r.is_none() {
                    log("rmtfs: pedido de sectores recusado");
                }
                r.is_some()
            }
            4 => {
                let size = t.get(&2).and_then(|v| u32_at(v, 0)).unwrap_or(u32::MAX);
                extra.extend(self.base.to_le_bytes());
                size as u64 <= self.size
            }
            5 => {
                extra.push(0);
                true
            }
            _ => {
                log(format!("rmtfs: mensagem {msg} desconhecida"));
                return;
            }
        };
        let mut body = vec![2, 4, 0];
        body.extend(if ok { [0u8; 4] } else { [1, 0, 1, 0] });
        if ok && !extra.is_empty() {
            body.extend([16, extra.len() as u8, 0]);
            body.extend(extra);
        }
        let mut r = vec![2, b[1], b[2], b[3], b[4]];
        r.extend((body.len() as u16).to_le_bytes());
        r.extend(body);
        if let Err(e) = q.send_to(&r, &from) {
            log(format!("rmtfs: resposta: {e}"));
        }
    }
}

// --- TFTP: ficheiros ------------------------------------------------------

fn translate(path: &str) -> Option<(PathBuf, bool)> {
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.contains(&"..") || parts.contains(&".") {
        return None;
    }
    let (root, rest, rw) = match parts.as_slice() {
        ["readwrite", r @ ..] => (WRITABLE.to_string(), r, true),
        ["readonly", "firmware", "image", r @ ..]
        | ["readonly", "vendor", "firmware_mnt", "image", r @ ..]
        | ["readonly", "vendor", "firmware", r @ ..]
        | ["readonly", "firmware", r @ ..] => (format!("{MODEM}/image"), r, false),
        _ => return None,
    };
    if rest.is_empty() {
        return None;
    }
    Some((PathBuf::from(root).join(rest.join("/")), rw))
}

fn tftp_error(q: &Qrtr, to: &Addr, code: u8, msg: &str) {
    let mut b = vec![0, 5, 0, code];
    b.extend(msg.as_bytes());
    b.push(0);
    let _ = q.send_to(&b, to);
}

fn transfer(req: Vec<u8>, peer: Addr) -> io::Result<()> {
    let q = Qrtr::open()?;
    q.timeout(30);
    let write = req[1] == 2;
    let mut fields = req[2..].split(|b| *b == 0).map(|f| String::from_utf8_lossy(f).to_string());
    let path = fields.next().unwrap_or_default();
    let _mode = fields.next();
    let mut opt: HashMap<String, usize> = HashMap::new();
    while let (Some(k), Some(v)) = (fields.next(), fields.next()) {
        if let Ok(v) = v.parse() {
            opt.insert(k, v);
        }
    }
    let has_options = !opt.is_empty();
    let blk = opt.get("blksize").copied().unwrap_or(512).clamp(8, 65464);
    let window = opt.get("wsize").copied().unwrap_or(1).clamp(1, 1024);
    let seek = opt.get("seek").copied().unwrap_or(0);

    let file = translate(&path).ok_or(io::ErrorKind::PermissionDenied.into()).and_then(|(p, rw)| {
        if !write {
            return File::open(p);
        }
        if !rw {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        if let Some(d) = p.parent() {
            fs::create_dir_all(d)?;
        }
        OpenOptions::new().write(true).create(true).truncate(false).open(p)
    });
    if let (true, Some(v), Ok(_)) = (write, opt.get("unlink"), &file) {
        // Pedido para apagar: basta confirmar a opção
        let done = translate(&path).is_some_and(|(p, _)| fs::remove_file(p).is_ok());
        log(format!("tftp: apagar {path}: {done}"));
        q.send_to(format!("\0\x06unlink\0{v}\0").as_bytes(), &peer)?;
        return Ok(());
    }
    let mut file = match file {
        Ok(f) => f,
        Err(e) => {
            log(format!("tftp: {} {path}: {e}", if write { "gravar" } else { "ler" }));
            tftp_error(&q, &peer, if write { 2 } else { 1 }, "not available");
            return Ok(());
        }
    };
    let size = file.metadata()?.len() as usize;
    log(format!("tftp: {} {path} ({size} bytes)", if write { "gravar" } else { "ler" }));

    if has_options {
        let mut b = vec![0, 6];
        let mut add = |k: &str, v: usize| b.extend(format!("{k}\0{v}\0").bytes());
        add("blksize", blk);
        add("timeoutms", opt.get("timeoutms").copied().unwrap_or(1000));
        if let Some(t) = opt.get("tsize") {
            add("tsize", if write { *t } else { size });
        }
        add("wsize", window);
        for k in ["rsize", "seek"] {
            if let Some(v) = opt.get(k) {
                add(k, *v);
            }
        }
        q.send_to(&b, &peer)?;
    } else if write {
        q.send_to(&[0, 4, 0, 0], &peer)?;
    }

    let mut buf = vec![0; blk + 4];
    if write {
        file.seek(SeekFrom::Start(seek as u64))?;
        let mut next = 1u16;
        loop {
            let (n, a) = q.recv(&mut buf).inspect_err(|e| log(format!("tftp: {path}: {e}")))?;
            if a != peer {
                continue;
            }
            if n < 4 || buf[1] != 3 || u16::from_be_bytes([buf[2], buf[3]]) != next {
                tftp_error(&q, &peer, 4, "unexpected packet");
                return Ok(());
            }
            file.write_all(&buf[4..n])?;
            let last = n - 4 < blk;
            if last || next as usize % window == 0 {
                q.send_to(&[0, 4, buf[2], buf[3]], &peer)?;
            }
            if last {
                return Ok(());
            }
            next = next.wrapping_add(1);
        }
    }

    let rest = size.saturating_sub(seek);
    let total = opt.get("rsize").map_or(rest, |r| rest.min(*r));
    // O último bloco é sempre mais curto que os outros, mesmo que vazio
    let blocks = total / blk + 1;
    let mut acked = 0usize;
    let mut wait = has_options;
    loop {
        if wait {
            let (n, a) = q.recv(&mut buf).inspect_err(|e| log(format!("tftp: {path}: {e}")))?;
            if a != peer {
                continue;
            }
            // Erro inclui o "fim de transferência" com que o modem só lê o tamanho
            if n < 4 || buf[1] != 4 {
                return Ok(());
            }
            let step = u16::from_be_bytes([buf[2], buf[3]]).wrapping_sub(acked as u16) as usize;
            if step > window {
                continue;
            }
            acked += step;
        }
        wait = true;
        if acked >= blocks {
            return Ok(());
        }
        for i in acked..(acked + window).min(blocks) {
            let len = (total - i * blk).min(blk);
            let mut d = vec![0; 4 + len];
            d[1] = 3;
            d[2..4].copy_from_slice(&((i + 1) as u16).to_be_bytes());
            file.read_exact_at(&mut d[4..], (seek + i * blk) as u64)?;
            q.send_to(&d, &peer)?;
        }
    }
}

// --- Ficheiros que o controlador ath10k espera ------------------------------

fn ie(id: u32, data: &[u8]) -> Vec<u8> {
    let mut v = id.to_le_bytes().to_vec();
    v.extend((data.len() as u32).to_le_bytes());
    v.extend(data);
    v.resize(v.len().next_multiple_of(4), 0);
    v
}

/// No WCN3990 o firmware vem pelo modem; este ficheiro só declara funções.
fn firmware_file() -> Vec<u8> {
    let mut features = [0u8; 3];
    // wowlan, no-nwifi-decap-4addr-padding, allows-mesh-bcast,
    // mgmt-tx-by-ref, non-bmi, single-chan-info-per-channel
    for bit in [6, 8, 16, 18, 19, 20] {
        features[bit / 8] |= 1 << (bit % 8);
    }
    let mut v = b"QCA-ATH10K\0\0".to_vec();
    v.extend(ie(2, &features));
    v.extend(ie(5, &4u32.to_le_bytes())); // WMI TLV
    v.extend(ie(6, &3u32.to_le_bytes())); // HTT TLV
    v
}

/// Junta as calibrações da partição do modem, cada uma com o seu número de placa.
fn board_file() -> io::Result<Vec<u8>> {
    let mut v = b"QCA-ATH10K-BOARD\0\0\0\0".to_vec();
    for e in fs::read_dir(format!("{MODEM}/image"))?.flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Some(ext) = name.strip_prefix("bdwlan.") else { continue };
        let Ok(id) = u32::from_str_radix(ext.strip_prefix('b').unwrap_or(ext), 16) else { continue };
        let mut b = ie(0, format!("bus=snoc,qmi-board-id={id:x}").as_bytes());
        b.extend(ie(1, &fs::read(e.path())?));
        v.extend(ie(0, &b));
    }
    Ok(v)
}

fn prepare() -> io::Result<()> {
    if !fs::exists(format!("{MODEM}/image"))? {
        part::mount_ro("modem", MODEM)?;
    }
    fs::write("/sys/module/firmware_class/parameters/path", format!("{MODEM}/image"))?;
    let dir = "/lib/firmware/ath10k/WCN3990/hw1.0";
    fs::create_dir_all(dir)?;
    fs::create_dir_all(WRITABLE)?;
    fs::write(format!("{dir}/firmware-5.bin"), firmware_file())?;
    fs::write(format!("{dir}/board-2.bin"), board_file()?)?;
    fs::write(format!("{dir}/board.bin"), fs::read(format!("{MODEM}/image/bdwlan.bin"))?)
}

/// Pasta do modem em /sys/class/remoteproc (há outros: áudio, sensores).
fn remoteproc() -> Option<PathBuf> {
    processor("-mss-pil")
}

/// O modem já acabou de arrancar?
pub fn running() -> bool {
    remoteproc().is_some_and(|p| fs::read_to_string(p.join("state")).is_ok_and(|s| s.trim() == "running"))
}

fn processor(kind: &str) -> Option<PathBuf> {
    fs::read_dir("/sys/class/remoteproc").ok()?.flatten().map(|e| e.path()).find(|p| {
        fs::read_to_string(p.join("device/modalias")).is_ok_and(|m| m.contains(kind))
    })
}

/// O coprocessador de cálculo não faz nada por nós, mas parado conta como
/// acordado e o chip nunca chega ao sono profundo.
fn start_cdsp() {
    let Some(p) = processor("-cdsp-pas") else { return };
    if let Err(e) = fs::write(p.join("state"), "start") {
        log(format!("cdsp: {e}"));
    }
}

/// Endereço do rádio (MAC). O telemóvel não o dá, e um novo em cada arranque
/// gasta os endereços do router, que os guarda um dia inteiro. Sorteia-se um
/// só vez e fica guardado.
fn radio_address() -> io::Result<()> {
    const KEPT: &str = "/data/wifi.mac";
    // O armazenamento abre ao mesmo tempo; sem ele fica o sorteio do kernel
    let ready = (0..50).any(|_| {
        fs::read_to_string(part::DATA_READY).map(|t| t.trim() == "ok").unwrap_or_else(|_| {
            thread::sleep(Duration::from_millis(100));
            false
        })
    });
    if !ready {
        return Err(io::Error::other("sem espaço de dados"));
    }
    let kept = fs::read_to_string(KEPT).ok().filter(|t| valid_address(t.trim()));
    let mac = match kept {
        Some(t) => t.trim().to_string(),
        None => {
            let mut b: [u8; 6] = crate::net::random();
            // Local e de um só aparelho
            b[0] = b[0] & 0xfc | 2;
            let t = b.map(|x| format!("{x:02x}")).join(":");
            crate::wifi::write_private(KEPT, &t)?;
            t
        }
    };
    fs::write("/sys/module/ath10k_core/parameters/mac", mac)
}

fn valid_address(t: &str) -> bool {
    let b: Vec<_> = t.split(':').filter(|p| p.len() == 2).filter_map(|p| u8::from_str_radix(p, 16).ok()).collect();
    t.len() == 17 && b.len() == 6 && b[0] & 1 == 0 && b.iter().any(|&x| x != 0)
}

pub fn run() {
    // Sem modem (QEMU) o serviço fica parado, para o init não o reiniciar
    let mut found = false;
    let known = lunar_device::device().get("radio") == Some("wcn3990");
    for _ in 0..if known { 30 } else { 0 } {
        found = remoteproc().is_some() && part::list().iter().any(|p| p.0 == "modem");
        if found {
            break;
        }
        thread::sleep(Duration::from_secs(1));
    }
    let ready = if !found {
        Err(io::Error::other("este aparelho não tem modem"))
    } else {
        if let Err(e) = radio_address() {
            log(format!("endereço do rádio: {e}"));
        }
        prepare().inspect(|_| start_cdsp()).and_then(|_| Rmtfs::new())
    };
    let mut rmtfs = match ready {
        Ok(r) => r,
        Err(e) => {
            log(format!("não arranca: {e}"));
            loop {
                unsafe { libc::pause() };
            }
        }
    };
    // Instância << 8 | versão
    thread::spawn(move || serve("rmtfs", 14, 1, |q, b, a| rmtfs.handle(q, b, a)));
    thread::spawn(|| {
        serve("tftp", 4096, 1, |_, b, a| {
            if b.len() > 4 && b[0] == 0 && (b[1] == 1 || b[1] == 2) {
                let req = b.to_vec();
                thread::spawn(move || {
                    if let Err(e) = transfer(req, a) {
                        log(format!("tftp: {e}"));
                    }
                });
            }
        })
    });
    // Diagnóstico: a tarefa "diag" do modem espera que alguém receba o que ela
    // produz. Sem isto o vigia dele reinicia-o ("Task starvation: diag") e o
    // Wi-Fi cai com ele. Só lemos e deitamos fora. O número é a instância:
    // 0 controlo, 2 dados, 4 DCI.
    for channel in [0, 2, 4] {
        thread::spawn(move || {
            let mut first = true;
            serve(&format!("diag {channel}"), 4097, channel, |_, b, _| {
                if std::mem::take(&mut first) {
                    log(format!("diag {channel}: primeira mensagem, {} bytes {:?}", b.len(), &b[..b.len().min(24)]));
                }
            })
        });
    }
    thread::sleep(Duration::from_millis(300));

    let mut last = String::new();
    let state = remoteproc().map(|p| p.join("state")).unwrap_or_default();
    if fs::read_to_string(&state).is_ok_and(|s| s.trim() == "offline") {
        log("a ligar o modem");
        if let Err(e) = fs::write(&state, "start") {
            log(format!("o modem não ligou: {e}"));
        }
    }
    loop {
        let wifi = fs::exists("/sys/class/net/wlan0").unwrap_or(false);
        let now = format!(
            "modem {}, Wi-Fi {}",
            fs::read_to_string(&state).unwrap_or_default().trim(),
            if wifi { "presente" } else { "ausente" }
        );
        if now != last {
            log(&now);
            last = now;
        }
        thread::sleep(Duration::from_secs(2));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn endereco_do_radio() {
        assert!(super::valid_address("02:aa:bb:cc:dd:01"));
        for bad in ["", "03:aa:bb:cc:dd:01", "00:00:00:00:00:00", "02:aa:bb:cc:dd", "02:aa:bb:cc:dd:zz"] {
            assert!(!super::valid_address(bad), "{bad}");
        }
    }
}
