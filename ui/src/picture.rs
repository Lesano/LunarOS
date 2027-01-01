//! Ler fotografias: JPEG, PNG e WebP, já direitas e no tamanho pedido.

use std::fs;
use std::io::Cursor;
use std::path::Path;
use tiny_skia::{IntSize, Pixmap};
use zune_jpeg::zune_core::{bytestream::ZCursor, colorspace::ColorSpace, options::DecoderOptions};

/// Ficheiros e imagens maiores do que isto não se abrem: um ficheiro feito por
/// maldade podia pedir a memória toda
const MAX_FILE: u64 = 80_000_000;
const MAX_PIXELS: usize = 110_000_000;

pub fn known(p: &Path) -> bool {
    let end = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    matches!(end.as_str(), "jpg" | "jpeg" | "png" | "webp")
}

/// Como encher o espaço pedido.
#[derive(Clone, Copy, PartialEq)]
pub enum Fit {
    /// Cabe toda lá dentro; o resultado tem só o tamanho dela
    Whole,
    /// Enche tudo e corta o que sobra
    Cover,
}

/// Três ou quatro bytes por ponto, e o lado para que está virada (1 a 8).
struct Raw {
    w: usize,
    h: usize,
    step: usize,
    px: Vec<u8>,
    turn: u8,
}

/// Sentido da fotografia, guardado pela câmara nos dados EXIF.
fn turn(exif: &[u8]) -> u8 {
    let b = exif.strip_prefix(b"Exif\0\0").unwrap_or(exif);
    let little = b.starts_with(b"II");
    let two = |at: usize| b.get(at..at + 2).map(|x| if little { u16::from_le_bytes([x[0], x[1]]) } else { u16::from_be_bytes([x[0], x[1]]) });
    let four = |at: usize| {
        let (a, c) = (two(at)? as usize, two(at + 2)? as usize);
        Some(if little { c << 16 | a } else { a << 16 | c })
    };
    let find = || {
        let first = four(4)?;
        (0..two(first)? as usize).map(|i| first + 2 + 12 * i).find(|&at| two(at) == Some(0x112)).and_then(|at| two(at + 8))
    };
    find().filter(|t| (1..=8).contains(t)).unwrap_or(1) as u8
}

fn decode(data: &[u8]) -> Option<Raw> {
    let fits = |w: usize, h: usize| w > 0 && h > 0 && w.checked_mul(h).is_some_and(|n| n <= MAX_PIXELS);
    if data.starts_with(&[0xff, 0xd8]) {
        let options = DecoderOptions::default().jpeg_set_out_colorspace(ColorSpace::RGB).set_max_width(20_000).set_max_height(20_000);
        let mut d = zune_jpeg::JpegDecoder::new_with_options(ZCursor::new(data), options);
        d.decode_headers().ok()?;
        let (w, h) = d.dimensions().filter(|&(w, h)| fits(w, h))?;
        let px = d.decode().ok()?;
        let turn = d.exif().map_or(1, |e| turn(e));
        return (px.len() >= w * h * 3).then_some(Raw { w, h, step: 3, px, turn });
    }
    if data.starts_with(b"\x89PNG") {
        let side = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?) as usize);
        let (w, h) = (side(16)?, side(20)?);
        // O transparente fica sobre preto, porque as cores já vêm multiplicadas
        let pm = fits(w, h).then(|| Pixmap::decode_png(data).ok())??;
        return Some(Raw { w, h, step: 4, px: pm.take(), turn: 1 });
    }
    let mut d = image_webp::WebPDecoder::new(Cursor::new(data)).ok()?;
    let (w, h) = d.dimensions();
    let (w, h) = Some((w as usize, h as usize)).filter(|&(w, h)| fits(w, h))?;
    d.set_memory_limit(MAX_PIXELS * 4);
    let mut px = vec![0; d.output_buffer_size()?];
    d.read_image(&mut px).ok()?;
    let turn = d.exif_metadata().ok().flatten().map_or(1, |e| turn(&e));
    let step = if d.has_alpha() { 4 } else { 3 };
    (px.len() >= w * h * step).then_some(Raw { w, h, step, px, turn })
}

/// Parte (x, y, w, h) de `r` com o tamanho pedido, pela média dos pontos ao
/// reduzir. Sai em azul, verde, vermelho, 255.
fn scale(r: &Raw, (cx, cy, cw, ch): (usize, usize, usize, usize), tw: usize, th: usize) -> Vec<u8> {
    let mut out = vec![255; tw * th * 4];
    let at = |x: usize, y: usize| &r.px[(y * r.w + x) * r.step..][..3];
    let part = th.div_ceil(4).max(1);
    std::thread::scope(|s| {
        for (n, rows) in out.chunks_mut(part * tw * 4).enumerate() {
            s.spawn(move || {
                for (i, line) in rows.chunks_mut(tw * 4).enumerate() {
                    let y = i + n * part;
                    if tw > cw || th > ch {
                        // A ampliar, entre os quatro vizinhos
                        let spot = |v: usize, all: usize, n: usize| {
                            let p = ((v as f32 + 0.5) * n as f32 / all as f32 - 0.5).max(0.0);
                            let a = (p as usize).min(n - 1);
                            (a, (a + 1).min(n - 1), p - a as f32)
                        };
                        let (y0, y1, fy) = spot(y, th, ch);
                        for (x, p) in line.chunks_mut(4).enumerate() {
                            let (x0, x1, fx) = spot(x, tw, cw);
                            let c = [at(cx + x0, cy + y0), at(cx + x1, cy + y0), at(cx + x0, cy + y1), at(cx + x1, cy + y1)];
                            for k in 0..3 {
                                let mix = |a: u8, b: u8, f: f32| a as f32 + (b as f32 - a as f32) * f;
                                let (a, b) = (mix(c[0][k], c[1][k], fx), mix(c[2][k], c[3][k], fx));
                                p[2 - k] = (a + (b - a) * fy + 0.5) as u8;
                            }
                        }
                        continue;
                    }
                    let (y0, y1) = (cy + y * ch / th, cy + ((y + 1) * ch / th).max(y * ch / th + 1));
                    for (x, p) in line.chunks_mut(4).enumerate() {
                        let (x0, x1) = (cx + x * cw / tw, cx + ((x + 1) * cw / tw).max(x * cw / tw + 1));
                        let mut sum = [0u32; 3];
                        for yy in y0..y1 {
                            for q in r.px[(yy * r.w + x0) * r.step..(yy * r.w + x1) * r.step].chunks_exact(r.step) {
                                (0..3).for_each(|k| sum[k] += q[k] as u32);
                            }
                        }
                        let n = ((y1 - y0) * (x1 - x0)) as u32;
                        (0..3).for_each(|k| p[2 - k] = (sum[k] / n) as u8);
                    }
                }
            });
        }
    });
    out
}

/// Endireita uma imagem de `w` por `h` pontos.
fn upright(px: Vec<u8>, w: usize, h: usize, turn: u8) -> (Vec<u8>, usize, usize) {
    if turn <= 1 {
        return (px, w, h);
    }
    let (nw, nh) = if turn >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0; px.len()];
    for y in 0..nh {
        for x in 0..nw {
            let (sx, sy) = match turn {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            out[(y * nw + x) * 4..][..4].copy_from_slice(&px[(sy * w + sx) * 4..][..4]);
        }
    }
    (out, nw, nh)
}

/// A fotografia em `w` por `h` pontos do ecrã, ou menos com `Fit::Whole`.
pub fn load(path: &Path, w: usize, h: usize, fit: Fit) -> Option<Pixmap> {
    if fs::metadata(path).ok()?.len() > MAX_FILE {
        return None;
    }
    shape(&decode(&fs::read(path).ok()?)?, w, h, fit)
}

fn shape(r: &Raw, w: usize, h: usize, fit: Fit) -> Option<Pixmap> {
    // Deitada no ficheiro: trabalha-se assim e endireita-se no fim
    let (w, h) = if r.turn >= 5 { (h, w) } else { (w, h) };
    let (kx, ky) = (w as f32 / r.w as f32, h as f32 / r.h as f32);
    let size = |n: usize, k: f32| ((n as f32 * k).round() as usize).max(1);
    let (crop, tw, th) = match fit {
        Fit::Whole => {
            // Uma imagem pequenina não se estica até ficar só manchas
            let k = kx.min(ky).min(4.0);
            ((0, 0, r.w, r.h), size(r.w, k).min(w), size(r.h, k).min(h))
        }
        Fit::Cover => {
            let k = kx.max(ky);
            let (cw, ch) = (size(w, 1.0 / k).min(r.w), size(h, 1.0 / k).min(r.h));
            (((r.w - cw) / 2, (r.h - ch) / 2, cw, ch), w, h)
        }
    };
    let (px, tw, th) = upright(scale(r, crop, tw, th), tw, th, r.turn);
    Pixmap::from_vec(px, IntSize::from_wh(tw as u32, th as u32)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(turn: u8) -> Raw {
        // Vermelho à esquerda, azul à direita
        let px = (0..40 * 80).flat_map(|i| if i % 80 < 40 { [255, 0, 0] } else { [0, 0, 255] }).collect();
        Raw { w: 80, h: 40, step: 3, px, turn }
    }

    fn at(pm: &Pixmap, x: usize, y: usize) -> [u8; 3] {
        let p = &pm.data()[(y * pm.width() as usize + x) * 4..];
        [p[2], p[1], p[0]]
    }

    #[test]
    fn cabe_ou_enche() {
        let a = shape(&raw(1), 40, 40, Fit::Whole).unwrap();
        assert_eq!((a.width(), a.height()), (40, 20));
        assert_eq!((at(&a, 2, 5), at(&a, 37, 5)), ([255, 0, 0], [0, 0, 255]));
        let b = shape(&raw(1), 30, 30, Fit::Cover).unwrap();
        assert_eq!((b.width(), b.height()), (30, 30));
        assert_eq!((at(&b, 2, 5), at(&b, 27, 5)), ([255, 0, 0], [0, 0, 255]));
        let c = shape(&raw(1), 800, 800, Fit::Whole).unwrap();
        assert_eq!((c.width(), c.height()), (320, 160), "não estica mais de quatro vezes");
    }

    #[test]
    fn direita_em_todos_os_sentidos() {
        // 6: a câmara estava de pé, a esquerda do ficheiro é o cimo
        let a = shape(&raw(6), 40, 80, Fit::Whole).unwrap();
        assert_eq!((a.width(), a.height()), (40, 80));
        assert_eq!((at(&a, 5, 5), at(&a, 5, 75)), ([255, 0, 0], [0, 0, 255]));
        let b = shape(&raw(8), 40, 80, Fit::Whole).unwrap();
        assert_eq!((at(&b, 5, 5), at(&b, 5, 75)), ([0, 0, 255], [255, 0, 0]));
        let c = shape(&raw(3), 80, 40, Fit::Whole).unwrap();
        assert_eq!((at(&c, 5, 5), at(&c, 75, 5)), ([0, 0, 255], [255, 0, 0]));
        let tag = |order: &[u8], t: [u8; 2], n: [u8; 2]| [order, &[1, 0][..], &t, &[3, 0, 1, 0, 0, 0], &n, &[0, 0]].concat();
        assert_eq!(turn(&tag(b"Exif\0\0II*\0\x08\0\0\0", [0x12, 1], [6, 0])), 6);
        assert_eq!(turn(b"II*\0\xff\xff\xff\xff"), 1, "estragado: fica como está");
    }

    #[test]
    fn estragados_nao_abrem() {
        for d in [&b""[..], b"\xff\xd8", b"\xff\xd8\xff\xe0lixo", b"\x89PNG\r\n\x1a\n", b"RIFF1234WEBPVP8 ", b"ola"] {
            assert!(decode(d).is_none());
        }
        // Diz que tem 65535 por 65535 pontos
        let mut big = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\xff\xff\0\0\xff\xff".to_vec();
        big.extend([8, 2, 0, 0, 0]);
        assert!(decode(&big).is_none());
    }

    /// Fotografias verdadeiras: cargo test ... -- --ignored medir, com FOTOS="a.jpg b.webp"
    #[test]
    #[ignore]
    fn medir() {
        for p in std::env::var("FOTOS").unwrap().split(' ') {
            let t = std::time::Instant::now();
            let pm = load(Path::new(p), 1080, 2280, Fit::Whole).expect(p);
            println!("{p}: {}x{} em {} ms, meio {:?}", pm.width(), pm.height(), t.elapsed().as_millis(), at(&pm, pm.width() as usize / 2, pm.height() as usize / 2));
        }
    }
}
