//! Saída de vídeo por DRM/KMS, com uma imagem em memória, ou duas que se alternam.

use drm::buffer::{Buffer, DrmFourcc};
use drm::control::{connector, crtc, framebuffer, ClipRect, Device as _, Mode, PageFlipFlags};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Linhas que cada núcleo leva de cada vez
const BAND: usize = 24;

struct Card(File);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl drm::control::Device for Card {}

/// Uma imagem em memória de vídeo.
struct Page {
    // Fica mapeada para sempre: abri-la a cada quadro custava milhares de
    // faltas de página
    map: &'static mut [u8],
    pitch: usize,
    fb: framebuffer::Handle,
    /// Faixas que mudaram no quadro anterior, desenhado na outra imagem
    behind: Vec<bool>,
}

pub struct Display {
    card: Card,
    /// Uma só ou, com o controlador a sério, duas que se alternam: desenha-se
    /// na que não está à vista, e o painel nunca apanha um quadro a meio
    pages: Vec<Page>,
    /// A que está à vista
    front: usize,
    /// Pediu-se uma troca que o painel ainda não fez
    pending: bool,
    /// Saída e modo, para o painel se desligar e voltar a ligar
    crtc: crtc::Handle,
    con: connector::Handle,
    mode: Mode,
    pub on: bool,
    pool: crate::pool::Pool,
    /// O que está no ecrã, em memória rápida, para só copiar o que muda
    shown: Vec<u8>,
    /// Milissegundos a pintar e a mostrar o último quadro
    pub cost: (f32, f32),
    pub w: usize,
    pub h: usize,
}

/// Diz se duas linhas diferem. A comparação da musl vai byte a byte e
/// demorava mais do que pintar; em blocos, o processador faz 16 de cada vez.
fn differ(a: &[u8], b: &[u8]) -> bool {
    let (x, y) = (a.chunks_exact(240), b.chunks_exact(240));
    let rest = x.remainder() != y.remainder();
    rest || x.zip(y).any(|(x, y)| x.iter().zip(y).fold(0, |o, (p, q)| o | (p ^ q)) != 0)
}

impl Display {
    /// Abre a primeira placa que tenha uma tela conectada.
    pub fn open() -> Result<Self, String> {
        let mut last = "nenhuma placa de vídeo em /dev/dri".to_string();
        for i in 0..4 {
            let path = format!("/dev/dri/card{i}");
            match OpenOptions::new().read(true).write(true).open(&path) {
                Ok(f) => match Self::setup(Card(f)) {
                    Ok(d) => return Ok(d),
                    Err(e) => last = format!("{path}: {e}"),
                },
                Err(_) => continue,
            }
        }
        Err(last)
    }

    fn setup(card: Card) -> Result<Self, String> {
        let s = |e: std::io::Error| e.to_string();
        let res = card.resource_handles().map_err(s)?;
        for &h in res.connectors() {
            let con = card.get_connector(h, true).map_err(s)?;
            if con.state() != connector::State::Connected {
                continue;
            }
            let Some(&mode) = con.modes().first() else { continue };
            for &enc in con.encoders() {
                let enc = card.get_encoder(enc).map_err(s)?;
                let Some(&crtc) = res.filter_crtcs(enc.possible_crtcs()).first() else { continue };
                let (w, h) = mode.size();
                let twice = drm::Device::get_driver(&card).is_ok_and(|d| d.name() == "msm");
                let pages = (0..1 + twice as usize).map(|_| Self::page(&card, w as u32, h as u32)).collect::<Result<Vec<_>, _>>().map_err(s)?;
                card.set_crtc(crtc, Some(pages[0].fb), (0, 0), &[con.handle()], Some(mode)).map_err(s)?;
                return Ok(Self { card, pages, front: 0, pending: false, crtc, con: con.handle(), mode, on: true, pool: crate::pool::Pool::new(crate::hw::cores().saturating_sub(1).min(7)), shown: vec![], cost: (0.0, 0.0), w: w as usize, h: h as usize });
            }
        }
        Err("nenhuma tela conectada".into())
    }

    fn page(card: &Card, w: u32, h: u32) -> std::io::Result<Page> {
        let mut buf = card.create_dumb_buffer((w, h), DrmFourcc::Xrgb8888, 32)?;
        let (fb, pitch) = (card.add_framebuffer(&buf, 24, 32)?, buf.pitch() as usize);
        let mut m = card.map_dumb_buffer(&mut buf)?;
        let mem = m.as_mut();
        let map = unsafe { std::slice::from_raw_parts_mut(mem.as_mut_ptr(), mem.len()) };
        std::mem::forget(m);
        Ok(Page { map, pitch, fb, behind: vec![true; (h as usize).div_ceil(BAND)] })
    }

    /// É o painel que marca o ritmo?
    pub fn paced(&self) -> bool {
        self.pages.len() > 1
    }

    /// Espera que o painel mostre a última imagem pedida.
    /// Devolve se havia alguma por mostrar.
    pub fn settle(&mut self) -> bool {
        if !std::mem::take(&mut self.pending) {
            return false;
        }
        let mut p = libc::pollfd { fd: self.card.as_fd().as_raw_fd(), events: libc::POLLIN, revents: 0 };
        // Uma troca demora no máximo um quadro, 17 ms
        if unsafe { libc::poll(&mut p, 1, 100) } > 0 {
            let _ = self.card.receive_events().map(|e| e.count());
        } else {
            eprintln!("[ui] o painel não confirmou a imagem");
        }
        true
    }

    /// Liga ou desliga o painel. Demora umas décimas de segundo; a luz de
    /// trás vai com ele, e só acende depois de haver imagem.
    pub fn power(&mut self, on: bool) {
        if on == self.on {
            return;
        }
        self.settle();
        self.on = on;
        let began = std::time::Instant::now();
        let r = match on {
            true => self.card.set_crtc(self.crtc, Some(self.pages[self.front].fb), (0, 0), &[self.con], Some(self.mode)),
            false => self.card.set_crtc(self.crtc, None, (0, 0), &[], None),
        };
        let took = began.elapsed().as_millis();
        match r {
            Ok(()) => println!("[ui] painel {} em {took} ms", if on { "ligado" } else { "desligado" }),
            Err(e) => eprintln!("[ui] painel: {e}"),
        }
    }

    /// Mostra um quadro. `paint` escreve cada linha (BGRX) direto no buffer,
    /// dividida por vários núcleos.
    pub fn present(&mut self, paint: impl Fn(usize, &mut [u8]) + Sync) -> std::io::Result<()> {
        // Com o painel desligado não há onde mostrar
        if !self.on {
            return Ok(());
        }
        self.settle();
        let began = std::time::Instant::now();
        let back = (self.front + 1) % self.pages.len();
        let row = self.w * 4;
        let changed: Vec<AtomicBool> = (0..self.h.div_ceil(BAND)).map(|_| AtomicBool::new(false)).collect();
        // O primeiro quadro vai inteiro
        let whole = self.shown.is_empty();
        self.shown.resize(row * self.h, 0);
        {
            let Page { map, pitch, behind, .. } = &mut self.pages[back];
            let (pitch, behind) = (*pitch, &*behind);
            let paint = &paint;
            struct Mem(*mut u8, *mut u8);
            unsafe impl Sync for Mem {}
            let (mem, next, h) = (Mem(map.as_mut_ptr(), self.shown.as_mut_ptr()), AtomicUsize::new(0), self.h);
            let (mem, changed) = (&mem, &changed);
            self.pool.run(&|| {
                let mut tmp = vec![0; row];
                loop {
                    let band = next.fetch_add(1, Ordering::Relaxed);
                    if band * BAND >= h {
                        break;
                    }
                    let mut any = whole;
                    let old = behind[band];
                    for y in band * BAND..((band + 1) * BAND).min(h) {
                        paint(y, &mut tmp);
                        // Cada faixa só é entregue a um núcleo
                        let (to, was) = unsafe {
                            (std::slice::from_raw_parts_mut(mem.0.add(y * pitch), row), std::slice::from_raw_parts_mut(mem.1.add(y * row), row))
                        };
                        let new = whole || differ(was, &tmp);
                        if new {
                            was.copy_from_slice(&tmp);
                            any = true;
                        }
                        if new || old {
                            to.copy_from_slice(&tmp);
                        }
                    }
                    changed[band].store(any, Ordering::Relaxed);
                }
            });
        }
        let painted = began.elapsed();
        // Faixas seguidas vão juntas
        let mut clips: Vec<(usize, usize)> = vec![];
        for (i, _) in changed.iter().enumerate().filter(|c| c.1.load(Ordering::Relaxed)) {
            match clips.last_mut() {
                Some(c) if c.1 == i => c.1 = i + 1,
                _ => clips.push((i, i + 1)),
            }
        }
        let clips: Vec<ClipRect> = clips.iter().map(|&(a, b)| ClipRect::new(0, (a * BAND) as u16, self.w as u16, (b * BAND).min(self.h) as u16)).collect();
        if clips.is_empty() {
            self.cost = (painted.as_secs_f32() * 1e3, 0.0);
            return Ok(());
        }
        if self.pages.len() > 1 {
            // Esta fica em dia; à outra falta o que agora mudou
            self.pages[back].behind.fill(false);
            for (b, c) in self.pages[self.front].behind.iter_mut().zip(&changed) {
                *b |= c.load(Ordering::Relaxed);
            }
            match self.card.page_flip(self.crtc, self.pages[back].fb, PageFlipFlags::EVENT, None) {
                Ok(()) => (self.front, self.pending) = (back, true),
                // Não chegou a aparecer: o quadro seguinte refaz tudo
                Err(e) => {
                    eprintln!("[ui] troca de imagem: {e}");
                    self.shown.clear();
                }
            }
            self.cost = (painted.as_secs_f32() * 1e3, (began.elapsed() - painted).as_secs_f32() * 1e3);
            return Ok(());
        }
        let r = self.card.dirty_framebuffer(self.pages[0].fb, &clips);
        self.cost = (painted.as_secs_f32() * 1e3, (began.elapsed() - painted).as_secs_f32() * 1e3);
        match r {
            // Drivers que mostram a memória direto não precisam do aviso
            Err(e) if e.raw_os_error() == Some(libc::ENOSYS) => Ok(()),
            r => r,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn linhas_diferentes() {
        let a = vec![7u8; 4321];
        assert!(!super::differ(&a, &a.clone()));
        for i in [0, 239, 240, 4319, 4320] {
            let mut b = a.clone();
            b[i] = 8;
            assert!(super::differ(&a, &b), "{i}");
        }
    }
}
