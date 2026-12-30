//! Saída de vídeo por DRM/KMS, com um buffer simples na memória.

use drm::buffer::{Buffer, DrmFourcc};
use drm::control::{connector, dumbbuffer::DumbBuffer, framebuffer, ClipRect, Device as _};
use std::fs::{File, OpenOptions};
use std::os::fd::{AsFd, BorrowedFd};

struct Card(File);
impl AsFd for Card {
    fn as_fd(&self) -> BorrowedFd<'_> {
        self.0.as_fd()
    }
}
impl drm::Device for Card {}
impl drm::control::Device for Card {}

pub struct Display {
    map: Option<&'static mut [u8]>,
    card: Card,
    buf: DumbBuffer,
    fb: framebuffer::Handle,
    pub w: usize,
    pub h: usize,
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
                let buf = card
                    .create_dumb_buffer((w as u32, h as u32), DrmFourcc::Xrgb8888, 32)
                    .map_err(s)?;
                let fb = card.add_framebuffer(&buf, 24, 32).map_err(s)?;
                card.set_crtc(crtc, Some(fb), (0, 0), &[con.handle()], Some(mode)).map_err(s)?;
                return Ok(Self { card, buf, fb, map: None, w: w as usize, h: h as usize });
            }
        }
        Err("nenhuma tela conectada".into())
    }

    /// Mostra um quadro. `paint` escreve cada linha (BGRX) direto no buffer,
    /// dividida por vários núcleos.
    pub fn present(&mut self, paint: impl Fn(usize, &mut [u8]) + Sync) -> std::io::Result<()> {
        const THREADS: usize = 4;
        let pitch = self.buf.pitch() as usize;
        let row = self.w * 4;
        let rows = self.h.div_ceil(THREADS);
        {
            // Fica mapeada para sempre: abri-la a cada quadro custava
            // milhares de faltas de página
            let map = match &mut self.map {
                Some(m) => m,
                None => {
                    let mut m = self.card.map_dumb_buffer(&mut self.buf)?;
                    let mem = m.as_mut();
                    let mem = unsafe { std::slice::from_raw_parts_mut(mem.as_mut_ptr(), mem.len()) };
                    std::mem::forget(m);
                    self.map.insert(mem)
                }
            };
            let paint = &paint;
            std::thread::scope(|s| {
                for (part, mem) in map[..pitch * self.h].chunks_mut(pitch * rows).enumerate() {
                    s.spawn(move || {
                        // Os efeitos releem o que escrevem, e ler o buffer da
                        // tela pode ser muito lento: monta a linha à parte
                        let mut tmp = vec![0; row];
                        for (i, line) in mem.chunks_mut(pitch).enumerate() {
                            paint(part * rows + i, &mut tmp);
                            line[..row].copy_from_slice(&tmp);
                        }
                    });
                }
            });
        }
        let clip = ClipRect::new(0, 0, self.w as u16, self.h as u16);
        match self.card.dirty_framebuffer(self.fb, &[clip]) {
            // Drivers que mostram a memória direto não precisam do aviso
            Err(e) if e.raw_os_error() == Some(libc::ENOSYS) => Ok(()),
            r => r,
        }
    }
}
