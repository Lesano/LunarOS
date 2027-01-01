//! Registo do kernel guardado em /data, para se saber o que aconteceu depois
//! de um reinício forçado. Ficam este arranque e o anterior, com tamanho certo.

use crate::part;
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::time::Duration;

const PATH: &str = "/data/sistema.log";
const MOST: usize = 512 * 1024;

/// "6,339,5140900,-;texto" passa a "[5.140900] 6 texto".
fn tidy(raw: &str) -> Option<String> {
    let (head, text) = raw.split_once(';')?;
    let mut f = head.split(',');
    let (level, time) = (f.next()?.parse::<u32>().ok()? & 7, f.nth(1)?.parse::<u64>().ok()?);
    let text = text.lines().next().unwrap_or_default();
    Some(format!("[{}.{:06}] {level} {text}\n", time / 1_000_000, time % 1_000_000))
}

pub fn keep() {
    while !fs::exists(part::DATA_READY).unwrap_or(false) {
        std::thread::sleep(Duration::from_millis(200));
    }
    if fs::read_to_string(part::DATA_READY).is_ok_and(|t| t.trim() != "ok") {
        return;
    }
    let _ = fs::rename(PATH, format!("{PATH}.1"));
    let Ok(mut from) = File::open("/dev/kmsg") else { return };
    let (mut buf, mut size) = ([0; 8192], 0);
    while size < MOST {
        // Cada leitura traz uma mensagem, e espera se não houver; EPIPE é ter
        // perdido algumas por atraso
        let n = match from.read(&mut buf) {
            Ok(n) => n,
            Err(e) if e.raw_os_error() == Some(libc::EPIPE) => continue,
            Err(_) => return,
        };
        let Some(line) = tidy(&String::from_utf8_lossy(&buf[..n])) else { continue };
        size += line.len();
        // Aberto só enquanto escreve: um ficheiro aberto não deixa fechar a
        // partição ao desligar. Depois de ela fechar, abrir falha e acaba aqui
        let Ok(mut to) = OpenOptions::new().create(true).append(true).open(PATH) else { return };
        if to.write_all(line.as_bytes()).is_err() {
            return;
        }
        // Os avisos e erros vão logo para o cartão: o que vem a seguir pode ser
        // um bloqueio
        if line.split(' ').nth(1).is_some_and(|l| l <= "4") {
            let _ = to.sync_data();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn linha_do_kernel() {
        assert_eq!(super::tidy("6,339,5140900,-;NET: ligado\n SUBSYSTEM=x\n").unwrap(), "[5.140900] 6 NET: ligado\n");
        assert_eq!(super::tidy("30,1,7,-;[ui] ola").unwrap(), "[0.000007] 6 [ui] ola\n");
        assert!(super::tidy("sem nada").is_none());
    }
}
