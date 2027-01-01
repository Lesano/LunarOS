//! lunar-init: o PID 1 do LunarOS.
//!
//! Monta os sistemas de arquivos virtuais, inicia o shell e o reinicia se ele
//! sair, e recolhe processos órfãos. O PID 1 nunca pode terminar: se isso
//! acontecer, o kernel entra em pânico.

mod alpine;
mod cell;
mod charge;
mod clock;
mod finger;
mod modem;
mod mtp;
mod net;
mod part;
mod screen;
mod shell;
mod sound;
mod touch;
mod usb;
mod wifi;
mod bt;
mod hid;
mod journal;
mod wpa;

use std::ffi::CString;
use std::fs;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::Duration;

fn mount(src: &str, target: &str, fstype: &str, flags: libc::c_ulong) {
    let _ = fs::create_dir_all(target);
    let (s, t, f) = (
        CString::new(src).unwrap(),
        CString::new(target).unwrap(),
        CString::new(fstype).unwrap(),
    );
    let r = unsafe { libc::mount(s.as_ptr(), t.as_ptr(), f.as_ptr(), flags, std::ptr::null()) };
    if r != 0 {
        let e = std::io::Error::last_os_error();
        // EBUSY: o kernel já montou (devtmpfs, por exemplo)
        if e.raw_os_error() != Some(libc::EBUSY) {
            eprintln!("[init] falha ao montar {target}: {e}");
        }
    }
}

fn read(path: &str) -> String {
    // O device tree termina as strings com NUL
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim_matches(|c: char| c == '\0' || c.is_whitespace())
        .to_string()
}

/// Nome do aparelho; o QEMU só informa "compatible", sem "model".
pub fn model() -> String {
    let m = read("/proc/device-tree/model");
    if !m.is_empty() {
        return m;
    }
    let c = read("/proc/device-tree/compatible");
    c.split('\0').next().filter(|s| !s.is_empty()).unwrap_or("desconhecido").to_string()
}

fn banner() {
    println!("\n   LunarOS {}", env!("CARGO_PKG_VERSION"));
    println!("   kernel  {}", read("/proc/sys/kernel/osrelease"));
    println!("   modelo  {}\n", model());
}

/// Um programa que o init mantém sempre rodando.
struct Service {
    name: &'static str,
    path: &'static str,
    arg: Option<&'static str>,
    /// Recebe o terminal como terminal de controle
    tty: bool,
    pid: i32,
}

impl Service {
    fn start(&mut self) {
        let mut cmd = Command::new(self.path);
        cmd.args(self.arg);
        // Fuso de Lisboa em formato POSIX: dispensa a base de dados de fusos
        cmd.env("TZ", "WET0WEST,M3.5.0/1,M10.5.0");
        let tty = self.tty;
        unsafe {
            cmd.pre_exec(move || {
                libc::setsid();
                if tty {
                    libc::ioctl(0, libc::TIOCSCTTY as _, 0);
                }
                Ok(())
            });
        }
        match cmd.spawn() {
            Ok(c) => self.pid = c.id() as i32,
            Err(e) => {
                eprintln!("[init] não consegui iniciar {}: {e}", self.name);
                self.pid = 0;
            }
        }
    }
}

/// Comandos do BusyBox em /bin e os ficheiros que a shell do terminal lê.
fn setup_shell() {
    let _ = Command::new("/bin/busybox").args(["--install", "-s", "/bin"]).status();
    // Os destes nomes no BusyBox falam com outro init: aponta-os ao nosso
    let _ = std::os::unix::fs::symlink("/init", "/bin/lunar");
    for (name, cmd) in [("reboot", "reboot"), ("poweroff", "poweroff"), ("halt", "poweroff")] {
        use std::os::unix::fs::PermissionsExt;
        let path = format!("/bin/{name}");
        // Apaga a ligação primeiro, senão escrevia por cima do BusyBox
        let _ = fs::remove_file(&path);
        let _ = fs::write(&path, format!("#!/bin/sh\nexec lunar {cmd}\n"));
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o755));
    }
    let _ = fs::create_dir_all("/etc");
    let _ = std::os::unix::fs::symlink("/run/resolv.conf", "/etc/resolv.conf");
    let _ = fs::write("/etc/passwd", "root:x:0:0:root:/data/cofre/home:/bin/sh\n");
    let _ = fs::write("/etc/group", "root:x:0:\n");
    let _ = fs::write(
        "/run/shrc",
        r#"PS1='\[\e[38;5;179m\]\w\[\e[0m\] $ '
alias ll='ls -l'
if [ -z "$LUNAR_OLA" ]; then
  export LUNAR_OLA=1
  printf '\033[1mLunarOS\033[0m  \033[90mlunar help · apk add nome\033[0m\n\n'
fi
"#,
    );
}

/// Existe enquanto o telemóvel só está a carregar; a interface apaga-a ao ligar.
const ONLY_CHARGE: &str = "/run/so-carga";

/// O chip de energia guarda o que o ligou (registo 0x8c0): bit 4 é o cabo, 7 o
/// botão, 0 um reinício. Só conta se tiver sido o cabo e mais nada.
fn woken_by_cable() -> bool {
    use std::os::unix::fs::FileExt;
    if lunar_device::device().get("pmic") != Some("pm660") {
        return false;
    }
    let mut line = [0; 9];
    let ok = fs::File::open("/sys/kernel/debug/regmap/0-00/registers")
        .and_then(|f| f.read_exact_at(&mut line, 0x8c0 * 9));
    ok.is_ok() && line.starts_with(b"08c0: 10")
}

/// Modem e Wi-Fi só arrancam com o sistema ligado a sério.
fn wait_start() {
    while fs::exists(ONLY_CHARGE).unwrap_or(false) {
        std::thread::sleep(Duration::from_millis(300));
    }
}

/// Com o sistema acordado, os processadores parados não levam o chip inteiro a
/// dormir: o ecrã e o USB ficavam sem relógio a meio do trabalho. Ao suspender,
/// o kernel não olha para este limite e dorme fundo na mesma.
fn stay_shallow() {
    let Some(us) = lunar_device::device().get("awake_latency_us") else { return };
    for n in 0.. {
        let cpu = format!("/sys/devices/system/cpu/cpu{n}");
        if !std::path::Path::new(&cpu).exists() {
            break;
        }
        if let Err(e) = std::fs::write(format!("{cpu}/power/pm_qos_resume_latency_us"), us) {
            eprintln!("[init] sono do cpu{n}: {e}");
        }
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args[0].rsplit('/').next() == Some("lunar") {
        return shell::command(&args[1..]);
    }
    if args.get(1).is_some_and(|a| a == "enter") {
        alpine::enter();
    }
    match std::env::args().nth(1).as_deref() {
        Some("shell") => return shell::run(),
        Some("usb") => return usb::run(),
        Some("modem") => {
            wait_start();
            return modem::run();
        }
        Some("wifi") => {
            wait_start();
            return wifi::run();
        }
        Some("cell") => {
            wait_start();
            return cell::run();
        }
        Some("bluetooth") => {
            wait_start();
            return bt::run();
        }
        Some("som") => {
            wait_start();
            return sound::run();
        }
        _ => {}
    }
    if std::process::id() != 1 {
        eprintln!("lunar-init precisa ser o PID 1");
        std::process::exit(1);
    }

    let safe = libc::MS_NOSUID | libc::MS_NODEV | libc::MS_NOEXEC;
    mount("proc", "/proc", "proc", safe);
    mount("sysfs", "/sys", "sysfs", safe);
    mount("configfs", "/sys/kernel/config", "configfs", safe);
    mount("devtmpfs", "/dev", "devtmpfs", libc::MS_NOSUID);
    mount("devpts", "/dev/pts", "devpts", libc::MS_NOSUID | libc::MS_NOEXEC);
    mount("debugfs", "/sys/kernel/debug", "debugfs", libc::MS_NOSUID | libc::MS_NOEXEC);
    mount("tmpfs", "/run", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV);
    mount("tmpfs", "/tmp", "tmpfs", libc::MS_NOSUID | libc::MS_NODEV);
    if let Err(e) = fs::write("/proc/sys/kernel/hostname", "lunar") {
        eprintln!("[init] hostname: {e}");
    }
    setup_shell();
    // No telemóvel o ecrã é só da interface: sem texto nem terminal nele.
    // O diagnóstico faz-se pelo terminal USB.
    let quiet = read("/proc/cmdline").split_whitespace().any(|w| w == "lunar.silencio");
    if !quiet {
        banner();
    }

    // Ligou-se só porque puseram o cabo: fica no ecrã de carga
    if read("/proc/cmdline").split_whitespace().any(|w| w == "androidboot.mode=charger") || woken_by_cable() {
        let _ = fs::write(ONLY_CHARGE, "");
    }

    // Noutro fio: o arranque não espera pelo armazenamento
    std::thread::spawn(|| {
        part::mount_data();
        alpine::setup();
    });

    stay_shallow();
    std::thread::spawn(charge::watch);
    std::thread::spawn(screen::start);
    std::thread::spawn(journal::keep);

    let mut services = vec![
        Service { name: "interface", path: "/bin/lunar-ui", arg: None, tty: false, pid: 0 },
        Service { name: "shell", path: "/proc/self/exe", arg: Some("shell"), tty: true, pid: 0 },
        Service { name: "terminal USB", path: "/proc/self/exe", arg: Some("usb"), tty: false, pid: 0 },
    ];
    services.push(Service { name: "modem", path: "/proc/self/exe", arg: Some("modem"), tty: false, pid: 0 });
    services.push(Service { name: "wifi", path: "/proc/self/exe", arg: Some("wifi"), tty: false, pid: 0 });
    services.push(Service { name: "bluetooth", path: "/proc/self/exe", arg: Some("bluetooth"), tty: false, pid: 0 });
    services.push(Service { name: "rede móvel", path: "/proc/self/exe", arg: Some("cell"), tty: false, pid: 0 });
    services.push(Service { name: "som", path: "/proc/self/exe", arg: Some("som"), tty: false, pid: 0 });
    if quiet {
        services.retain(|s| s.name != "shell");
    }
    loop {
        for s in services.iter_mut().filter(|s| s.pid == 0) {
            s.start();
        }
        // wait() também recolhe os órfãos herdados pelo PID 1
        let mut status = 0;
        let pid = unsafe { libc::wait(&mut status) };
        if let Some(s) = services.iter_mut().find(|s| pid > 0 && s.pid == pid) {
            println!("[init] {} encerrado, reiniciando", s.name);
            s.pid = 0;
        }
        // Só espera quando há algo a reiniciar, para não entrar em laço rápido
        if services.iter().any(|s| s.pid == 0) {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
}
