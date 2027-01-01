//! Shell mínimo de diagnóstico, até existir a interface gráfica.

use std::fs;
use std::io::{self, BufRead, Write};
use std::process::Command;

const HELP: &str = "\
help             mostra esta lista
info             modelo, kernel, memória e tempo ligado
ls [pasta]       lista uma pasta
cat <ficheiro>   mostra um ficheiro
input            lista os dispositivos de entrada (toque, botões)
display          lista as saídas de vídeo
tap <x> <y>      toca no ecrã (390 de largura)
swipe <x1 y1 x2 y2> [ms]  desliza, e segura no fim
key <nome>       carrega em power, up ou down
screen           captura do ecrã, em base64
log [texto]      mensagens do kernel, só as que têm o texto
partitions       lista as partições do aparelho
mount <nome>     abre uma partição em /mnt/<nome>, só para leitura
storage          espaço para guardar ficheiros
charge           bateria, corrente e carregador
modem            o que o modem fez desde o arranque
cell             cartão SIM, operadora e sinal
wifi             o que o Wi-Fi fez desde o arranque
scan             procura redes Wi-Fi
sound [start]    placa de som; com start, liga o processador de áudio
beep [1 a 5]     tom de um segundo no altifalante, sempre baixo
finger [seg]     vê se o leitor de impressões responde
naps             quanto dormiu com o ecrã apagado
bluetooth        o que o Bluetooth fez desde o arranque
time <segundos>  acerta o relógio (segundos desde 1970, UTC)
bench            mede a fluidez da interface
fastboot         reinicia no modo FASTBOOT
reboot           reinicia o aparelho
poweroff         desliga o aparelho
/caminho [args]  executa um programa";

fn power(cmd: libc::c_int) {
    unsafe {
        crate::part::close_data();
        libc::reboot(cmd);
    }
    eprintln!("falhou: {}", io::Error::last_os_error());
}

fn set_clock(arg: Option<&&str>) -> io::Result<()> {
    let Some(sec) = arg.and_then(|a| a.parse::<i64>().ok()) else {
        println!("uso: time <segundos>");
        return Ok(());
    };
    crate::clock::set(sec)?;
    println!("relógio acertado");
    Ok(())
}

/// Pede à interface que se anime sozinha e mostra os tempos.
fn benchmark() -> io::Result<()> {
    for e in fs::read_dir("/proc")?.flatten() {
        let Ok(pid) = e.file_name().to_string_lossy().parse::<libc::pid_t>() else { continue };
        if fs::read_to_string(e.path().join("comm")).is_ok_and(|c| c.trim() == "lunar-ui") {
            let _ = fs::remove_file("/tmp/desempenho");
            unsafe { libc::kill(pid, libc::SIGUSR1) };
            for _ in 0..80 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                if let Ok(t) = fs::read_to_string("/tmp/desempenho") {
                    print!("{t}");
                    return Ok(());
                }
            }
        }
    }
    println!("sem resposta da interface");
    Ok(())
}

/// Reinicia num modo especial do bootloader.
fn reboot_to(mode: &str) -> io::Result<()> {
    let mode = std::ffi::CString::new(mode)?;
    unsafe {
        crate::part::close_data();
        libc::syscall(
            libc::SYS_reboot,
            libc::LINUX_REBOOT_MAGIC1,
            libc::LINUX_REBOOT_MAGIC2,
            libc::LINUX_REBOOT_CMD_RESTART2,
            mode.as_ptr(),
        );
    }
    Err(io::Error::last_os_error())
}

fn list(path: &str) -> io::Result<()> {
    let mut names: Vec<String> = fs::read_dir(path)?
        .flatten()
        .map(|e| {
            let dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            format!("{}{}", e.file_name().to_string_lossy(), if dir { "/" } else { "" })
        })
        .collect();
    names.sort();
    println!("{}", names.join("  "));
    Ok(())
}

fn cat(path: &str) -> io::Result<()> {
    let mut out = io::stdout();
    io::copy(&mut fs::File::open(path)?, &mut out)?;
    out.write_all(b"\n")
}

fn info() -> io::Result<()> {
    println!("modelo   {}", crate::model());
    println!("kernel   {}", fs::read_to_string("/proc/sys/kernel/osrelease")?.trim());
    for l in fs::read_to_string("/proc/meminfo")?.lines().take(3) {
        println!("{l}");
    }
    let up = fs::read_to_string("/proc/uptime")?;
    println!("ligado   {} s", up.split('.').next().unwrap_or("?"));
    Ok(())
}

fn inputs() -> io::Result<()> {
    for l in fs::read_to_string("/proc/bus/input/devices")?.lines() {
        if l.starts_with("N:") || l.starts_with("H:") {
            println!("{}", &l[3..]);
        }
    }
    Ok(())
}

/// Mensagens do kernel (como o dmesg), opcionalmente filtradas.
fn kernel_log(filter: &str) -> io::Result<()> {
    const READ_ALL: libc::c_int = 3;
    let mut buf = vec![0u8; 1 << 20];
    let n = unsafe { libc::klogctl(READ_ALL, buf.as_mut_ptr().cast(), buf.len() as libc::c_int) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    let text = String::from_utf8_lossy(&buf[..n as usize]);
    let filter = filter.to_lowercase();
    for l in text.lines().filter(|l| l.to_lowercase().contains(&filter)) {
        println!("{l}");
    }
    Ok(())
}

pub fn run() {
    println!("Escreve \"help\" para ver os comandos.");
    let mut lines = io::stdin().lock().lines();
    loop {
        print!("lunar> ");
        let _ = io::stdout().flush();
        let Some(Ok(line)) = lines.next() else { return };
        let mut words = line.split_whitespace();
        let Some(cmd) = words.next() else { continue };
        let args: Vec<&str> = words.collect();
        let result = execute(cmd, &args);
        if let Err(e) = result {
            println!("erro: {e}");
        }
    }
}

/// `lunar <comando>` no terminal; sem nada, abre esta shell.
pub fn command(args: &[String]) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.split_first() {
        None => run(),
        Some((cmd, rest)) => {
            if let Err(e) = execute(cmd, rest) {
                println!("erro: {e}");
                std::process::exit(1);
            }
        }
    }
}

fn execute(cmd: &str, args: &[&str]) -> io::Result<()> {
    match cmd {
        "help" => {
            println!("{HELP}");
            Ok(())
        }
        "info" => info(),
        "ls" => list(args.first().unwrap_or(&"/")),
        "cat" => match args.first() {
            Some(p) => cat(p),
            None => {
                println!("uso: cat <ficheiro>");
                Ok(())
            }
        },
        "tap" | "swipe" => {
            let n: Vec<f32> = args.iter().filter_map(|a| a.parse().ok()).collect();
            match (cmd, n.as_slice()) {
                ("tap", &[x, y]) => crate::touch::swipe((x, y), (x, y), 50),
                ("tap", &[x, y, ms]) => crate::touch::swipe((x, y), (x, y), ms as u64),
                ("swipe", &[a, b, c, d]) => crate::touch::swipe((a, b), (c, d), 0),
                ("swipe", &[a, b, c, d, ms]) => crate::touch::swipe((a, b), (c, d), ms as u64),
                _ => Err(io::Error::other("uso: tap x y [ms]  ou  swipe x1 y1 x2 y2 [ms]")),
            }
        }
        "key" => crate::touch::key(args.first().unwrap_or(&"")),
        // Não está na ajuda: é segredo
        "meow" => {
            println!("    /\\_/\\      *\n   ( o.o )  .     )\n    > ^ <        *\n  miau! a lua manda festinhas :3");
            Ok(())
        }
        "charge" => {
            println!("{}", crate::charge::status());
            Ok(())
        }
        "screen" => crate::touch::screen(),
        "input" => inputs(),
        "log" => kernel_log(&args.join(" ")),
        "display" => list("/sys/class/drm"),
        "reboot" => {
            power(libc::LINUX_REBOOT_CMD_RESTART);
            Ok(())
        }
        "modem" => fs::read_to_string(crate::modem::LOG).map(|t| print!("{t}")),
        "cell" => {
            print!("{}", fs::read_to_string(crate::cell::LOG).unwrap_or_default());
            crate::cell::report()
        }
        "wifi" => fs::read_to_string(crate::wifi::LOG).map(|t| print!("{t}")),
        "sound" => {
            let r = if args.first() == Some(&"start") { crate::sound::start() } else { Ok(()) };
            print!("{}", crate::sound::report());
            r
        }
        "formats" => crate::sound::formats(),
        "finger" => crate::finger::probe(args.first().and_then(|a| a.parse().ok()).unwrap_or(3)),
        "beep" => crate::sound::beep(args.first().and_then(|a| a.parse().ok()).unwrap_or(1)),
        "naps" => {
            // O de antes, se já houve mudança de ficheiro, e o atual
            let old = fs::read_to_string("/data/sono.log.1").unwrap_or_default();
            let now = fs::read_to_string("/data/sono.log").or_else(|_| fs::read_to_string("/run/sono.log"));
            now.map(|t| print!("{old}{t}"))
        }
        "bluetooth" => fs::read_to_string(crate::bt::LOG).map(|t| print!("{t}")),
        "scan" => crate::wifi::scan().map(|v| {
            for n in v {
                if let Some(o) = &n.spare {
                    println!("{:>4} dBm  {} MHz  a mesma, na outra banda:", o.dbm, o.mhz);
                }
                println!("{:>4} dBm  {} MHz  {}  {}", n.dbm, n.mhz, if n.secure { "WPA   " } else { "aberta" }, n.ssid);
            }
        }),
        "partitions" => {
            for (name, dev, mb) in crate::part::list() {
                println!("{name}  {dev}  {mb} MB");
            }
            Ok(())
        }
        "storage" => {
            match crate::part::space() {
                Some((total, free)) => println!("{free} MB livres de {total} MB em /data"),
                None => print!("{}", fs::read_to_string(crate::part::DATA_READY).unwrap_or_default()),
            }
            Ok(())
        }
        "mount" => match args.first() {
            Some(n) => crate::part::mount_ro(n, &format!("/mnt/{n}")),
            None => {
                println!("uso: mount <nome>");
                Ok(())
            }
        },
        "time" => set_clock(args.first()),
        "bench" => benchmark(),
        "fastboot" => reboot_to("bootloader"),
        "poweroff" => {
            power(libc::LINUX_REBOOT_CMD_POWER_OFF);
            Ok(())
        }
        p if p.starts_with('/') => Command::new(p).args(args).status().map(|s| {
            if !s.success() {
                println!("{s}");
            }
        }),
        _ => {
            println!("comando desconhecido: {cmd}");
            Ok(())
        }
    }
}
