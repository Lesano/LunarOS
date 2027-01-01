//! Fundos de ecrã, calculados ponto a ponto: servem qualquer tamanho e não
//! ocupam espaço. Cada um tem versão escura e clara.

use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};
use tiny_skia::Pixmap;

/// Nome e a cor da paleta que combina com o fundo
pub const ALL: [(&str, usize); 10] = [
    ("Liso", 0),
    ("Puro", 0),
    ("Estrelas", 1),
    ("Lua", 4),
    ("Fases", 7),
    ("Serra", 6),
    ("Aurora", 2),
    ("Eclipse", 5),
    // Uma da Galeria: cada ecrã tem o seu ficheiro
    ("Fotografia", 0),
    ("Fotografia", 0),
];
pub const PLAIN: u8 = 0;
pub const PURE: u8 = 1;

pub const PHOTO_LOCK: u8 = 8;
pub const PHOTO_HOME: u8 = 9;
/// Fundos calculados, que se escolhem na lista
pub const DRAWN: usize = 8;

fn photo_file(id: u8) -> String {
    let p = crate::settings::place(if id == PHOTO_LOCK { "fundos/bloqueio" } else { "fundos/inicio" });
    p.to_string_lossy().into_owned()
}

/// Guarda `pm` como fundo do bloqueio, do início ou dos dois.
pub fn hang(pm: &Pixmap, (lock, home): (bool, bool)) -> std::io::Result<()> {
    std::fs::create_dir_all(crate::settings::place("fundos"))?;
    let mut out = [pm.width().to_le_bytes(), pm.height().to_le_bytes()].concat();
    out.extend(pm.data().chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
    for id in [(lock, PHOTO_LOCK), (home, PHOTO_HOME)].into_iter().filter(|i| i.0).map(|i| i.1) {
        let to = photo_file(id);
        std::fs::write(format!("{to}.novo"), &out)?;
        std::fs::rename(format!("{to}.novo"), to)?;
    }
    Ok(())
}

/// Os ficheiros das fotografias mudaram, ou só agora se conseguem ler.
pub fn forget_photos() {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).retain(|r| r.key.0 < PHOTO_LOCK);
    GLASS.lock().unwrap_or_else(|e| e.into_inner()).retain(|g| g.0.0 < PHOTO_LOCK);
}

/// Fotografia escolhida, mais escura (ou mais clara) para o texto se ler. Sem
/// ela, por exemplo antes do primeiro desbloqueio, fica o fundo liso.
fn photo(id: u8, w: usize, h: usize, light: bool) -> Pixmap {
    let mut pm = Pixmap::new(w as u32, h as u32).expect("tamanho inválido");
    let plain = if light { [233, 240, 243, 255] } else { [12, 9, 8, 255] };
    let raw = std::fs::read(photo_file(id)).unwrap_or_default();
    let side = |at: usize| raw.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let (fw, fh) = (side(0), side(4));
    if fw == 0 || fh == 0 || fw > 9000 || fh > 9000 || raw.len() != 8 + fw * fh * 3 {
        pm.data_mut().chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&plain));
        return pm;
    }
    let tone = |c: u8| if light { 118 + c as u32 * 137 / 255 } else { c as u32 * 158 / 255 };
    for (y, line) in pm.data_mut().chunks_exact_mut(w * 4).enumerate() {
        let from = &raw[8 + (y * fh / h) * fw * 3..][..fw * 3];
        for (x, p) in line.chunks_exact_mut(4).enumerate() {
            let q = &from[x * fw / w * 3..][..3];
            (0..3).for_each(|k| p[k] = tone(q[k]) as u8);
            p[3] = 255;
        }
    }
    pm
}

type Rgb = [f32; 3];

fn blend(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = k.clamp(0.0, 1.0);
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * k)
}

/// Passagem suave de 0 a 1 entre `a` e `b`.
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn hash(x: i32, y: i32) -> f32 {
    let mut n = (x as u32).wrapping_mul(0x9e37_79b1) ^ (y as u32).wrapping_mul(0x85eb_ca77);
    n = (n ^ (n >> 15)).wrapping_mul(0x2c1b_3c6d);
    n = (n ^ (n >> 12)).wrapping_mul(0x297a_2d39);
    ((n ^ (n >> 15)) & 0xffff) as f32 / 65535.0
}

/// Ruído suave, de 0 a 1.
fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(0.0, 1.0, x - ix), smooth(0.0, 1.0, y - iy));
    let (ix, iy) = (ix as i32, iy as i32);
    let top = hash(ix, iy) * (1.0 - fx) + hash(ix + 1, iy) * fx;
    let low = hash(ix, iy + 1) * (1.0 - fx) + hash(ix + 1, iy + 1) * fx;
    top * (1.0 - fy) + low * fy
}

/// Brilho das estrelas neste ponto: no máximo uma por quadrado da grelha.
fn stars(x: f32, y: f32, cell: f32, some: f32, soft: f32) -> f32 {
    let (gx, gy) = ((x / cell).floor() as i32, (y / cell).floor() as i32);
    if hash(gx, gy) > some {
        return 0.0;
    }
    let r = 0.45 + 0.95 * hash(gx + 71, gy).powi(3);
    let at = |k: f32, g: i32| (g as f32 + 0.15 + 0.7 * k) * cell;
    let (dx, dy) = (x - at(hash(gx, gy + 37), gx), y - at(hash(gx + 13, gy + 5), gy));
    let light = 0.35 + 0.65 * hash(gx + 5, gy + 91);
    (1.0 - smooth(r - soft, r + soft, (dx * dx + dy * dy).sqrt())) * light
}

/// Quanto deste ponto está dentro de um círculo.
fn disc(d: f32, r: f32, soft: f32) -> f32 {
    1.0 - smooth(r - soft, r + soft, d)
}

/// Cor em (x, y), com 390 de largura e `h` de altura. `soft` é meio píxel.
fn shade(id: u8, x: f32, y: f32, h: f32, soft: f32, light: bool) -> Rgb {
    let pick = |dark: Rgb, bright: Rgb| if light { bright } else { dark };
    let v = y / h;
    match id {
        2 => {
            let base = blend(pick([7., 8., 13.], [240., 238., 233.]), pick([18., 22., 40.], [208., 219., 236.]), v);
            // Faixa de poeira na diagonal
            let d = (x * 0.55 + (y - h * 0.62)) / 120.0;
            let dust = (-d * d).exp() * (0.35 + 0.65 * noise(x / 46.0, y / 46.0)) * (0.5 + 0.5 * noise(x / 13.0, y / 13.0));
            let c = blend(base, pick([62., 70., 112.], [176., 194., 226.]), dust * 0.55);
            let s = stars(x, y, 30.0, 0.55, soft).max(stars(x + 9.0, y + 4.0, 13.0, 0.22 + 0.3 * dust, soft) * 0.6);
            blend(c, pick([236., 236., 244.], [96., 112., 150.]), s)
        }
        3 => {
            let base = blend(pick([7., 8., 11.], [243., 240., 233.]), pick([15., 16., 22.], [226., 222., 212.]), v);
            let (dx, dy) = (x - 292.0, y - h * 0.63);
            let (r, d) = (150.0, (dx * dx + dy * dy).sqrt());
            let s = stars(x, y, 34.0, 0.4, soft) * smooth(r, r + 30.0, d) * 0.8;
            let base = blend(base, pick([210., 210., 215.], [150., 148., 142.]), s);
            // Luz à volta
            let base = blend(base, pick([70., 66., 58.], [255., 253., 246.]), (-(d - r).max(0.0) / 46.0).exp() * 0.45);
            let inside = disc(d, r, soft);
            if inside <= 0.0 {
                return base;
            }
            let z = (1.0 - (d / r).powi(2)).max(0.0).sqrt();
            let (nx, ny) = (dx / r, dy / r);
            // Mares escuros e crateras pequenas
            let seas = smooth(0.42, 0.68, noise(nx * 2.1 + 5.0, ny * 2.1 + 9.0) * 0.7 + noise(nx * 5.0, ny * 5.0 + 3.0) * 0.3);
            let grain = noise(nx * 17.0 + 40.0, ny * 17.0) * 0.6 + noise(nx * 38.0, ny * 38.0 + 8.0) * 0.4;
            let sun = (nx * -0.62 + ny * -0.38 + z * 0.62).clamp(0.0, 1.0).powf(0.8);
            let ground = pick([124., 120., 110.], [250., 246., 236.]);
            let c = ground.map(|c| c * (1.0 - 0.36 * seas) * (0.86 + 0.24 * grain));
            blend(base, blend(pick([13., 13., 18.], [206., 202., 192.]), c, sun), inside)
        }
        4 => {
            let base = blend(pick([10., 9., 16.], [241., 238., 240.]), pick([22., 18., 34.], [222., 215., 230.]), v);
            let s = stars(x, y, 40.0, 0.4, soft) * 0.45;
            let mut c = blend(base, pick([200., 196., 220.], [150., 140., 168.]), s);
            let (cx, cy, big) = (195.0, h * 0.74, 150.0);
            let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
            c = blend(c, pick([70., 62., 96.], [190., 180., 204.]), disc((d - big).abs(), 0.5, soft) * smooth(6.0, -40.0, y - cy));
            for i in 0..7 {
                let a = PI + PI * i as f32 / 6.0;
                let r = 13.0 + 11.0 * (PI * i as f32 / 6.0).sin();
                let (dx, dy) = (x - cx - big * a.cos(), y - cy - big * a.sin());
                let d = (dx * dx + dy * dy).sqrt();
                if d > r + 5.0 {
                    continue;
                }
                c = blend(c, base, disc(d, r + 4.0, soft));
                c = blend(c, pick([36., 32., 52.], [204., 196., 214.]), disc(d, r, soft));
                // De nova a nova: cresce pela direita, mingua pela esquerda
                let p = (i as f32 + 0.35) / 6.7;
                let edge = (TAU * p).cos() * (r * r - dy * dy).max(0.0).sqrt();
                let lit = if p < 0.5 { smooth(-soft, soft, dx - edge) } else { smooth(-soft, soft, -dx - edge) };
                c = blend(c, pick([206., 198., 220.], [120., 106., 146.]), lit * disc(d, r, soft));
            }
            c
        }
        5 => {
            let sky = if v < 0.42 {
                blend(pick([9., 10., 20.], [214., 226., 240.]), pick([38., 30., 56.], [238., 220., 226.]), v / 0.42)
            } else {
                blend(pick([38., 30., 56.], [238., 220., 226.]), pick([116., 66., 82.], [252., 214., 196.]), (v - 0.42) / 0.2)
            };
            let mut c = blend(sky, pick([220., 220., 236.], [255., 255., 255.]), stars(x, y, 32.0, 0.5, soft) * (1.0 - v * 2.4).max(0.0));
            let d = ((x - 324.0).powi(2) + (y - 116.0).powi(2)).sqrt();
            c = blend(c, pick([240., 226., 206.], [255., 255., 255.]), (-(d - 17.0).max(0.0) / 16.0).exp() * 0.25);
            c = blend(c, pick([232., 224., 208.], [255., 253., 246.]), disc(d, 17.0, soft));
            for i in 0..4 {
                let f = i as f32;
                let ridge = h * (0.565 + 0.075 * f)
                    - (22.0 - 2.0 * f) * ((x / (66.0 - 8.0 * f) + f * 2.3).sin() + 0.55 * (x / (27.0 - 2.0 * f) + f * 4.1).sin())
                    - 9.0 * noise(x / 11.0 + f * 31.0, f);
                let hill = blend(pick([82., 52., 78.], [226., 186., 190.]), pick([11., 10., 18.], [134., 120., 152.]), f / 3.0);
                // Névoa no fundo de cada vale
                let hill = blend(hill, pick([104., 64., 86.], [246., 214., 206.]), ((y - ridge) / 190.0).clamp(0.0, 1.0) * 0.3 * (1.0 - f / 3.0));
                c = blend(c, hill, smooth(-soft, soft, y - ridge));
            }
            c
        }
        6 => {
            let base = blend(pick([6., 9., 16.], [232., 240., 240.]), pick([9., 20., 28.], [208., 230., 226.]), v);
            let mut c = blend(base, pick([226., 236., 240.], [150., 176., 178.]), stars(x, y, 30.0, 0.45, soft) * 0.7);
            for (i, (foot, tall, power)) in [(0.70, 250.0, 0.62), (0.58, 190.0, 0.46)].into_iter().enumerate() {
                let f = i as f32;
                let low = h * foot + 34.0 * (x / 74.0 + f * 2.0).sin() + 15.0 * (x / 31.0 + f * 5.0).sin();
                let up = (low - y) / tall;
                // Raios verticais, como cortinas
                let rays = 0.55 + 0.45 * noise(x / 9.0 + f * 50.0 + 6.0 * (y / 260.0).sin(), y / 420.0);
                let glow = if up < 0.0 { (up * 11.0).exp() } else { (-up * 2.4).exp() };
                let tint = blend(pick([52., 206., 156.], [92., 204., 172.]), pick([116., 78., 190.], [176., 160., 224.]), up * 0.9 + 0.1);
                c = blend(c, tint, glow * rays * power);
            }
            c
        }
        7 => {
            let base = blend(pick([6., 6., 9.], [244., 238., 230.]), pick([14., 11., 14.], [236., 224., 214.]), v);
            let mut c = blend(base, pick([220., 214., 210.], [170., 152., 140.]), stars(x, y, 36.0, 0.42, soft) * 0.55);
            let (dx, dy) = (x - 195.0, y - h * 0.61);
            let (r, d) = (92.0, (dx * dx + dy * dy).sqrt());
            let a = dy.atan2(dx);
            // Coroa: mais forte de um lado, com fios
            let side = 0.62 + 0.38 * (a + 0.9).cos();
            let threads = 0.8 + 0.2 * noise(a * 7.0 + 30.0, d / 60.0);
            let glow = (-(d - r).max(0.0) / 34.0).exp() * side * threads;
            c = blend(c, pick([232., 128., 74.], [240., 142., 92.]), glow * 0.75);
            c = blend(c, pick([255., 226., 190.], [255., 246., 226.]), (-(d - r).max(0.0) / 5.0).exp() * side);
            blend(c, pick([5., 5., 7.], [248., 240., 230.]), disc(d, r, soft))
        }
        _ => pick([0.; 3], [255.; 3]),
    }
}

fn render(id: u8, w: usize, h: usize, light: bool) -> Pixmap {
    if id >= PHOTO_LOCK {
        return photo(id, w, h, light);
    }
    let mut pm = Pixmap::new(w as u32, h as u32).expect("tamanho inválido");
    let k = 390.0 / w as f32;
    let tall = h as f32 * k;
    let part = h.div_ceil(4);
    std::thread::scope(|s| {
        for (i, rows) in pm.data_mut().chunks_mut(part * w * 4).enumerate() {
            s.spawn(move || {
                for (n, px) in rows.chunks_exact_mut(4).enumerate() {
                    let (x, y) = (n % w, n / w + i * part);
                    let c = shade(id, (x as f32 + 0.5) * k, (y as f32 + 0.5) * k, tall, k * 0.7, light);
                    // Um grão mínimo esconde os degraus dos tons escuros
                    let grain = hash(x as i32, y as i32);
                    let [r, g, b] = c.map(|v| (v + grain).clamp(0.0, 255.0) as u8);
                    px.copy_from_slice(&[b, g, r, 255]);
                }
            });
        }
    });
    pm
}

struct Ready {
    key: (u8, usize, usize, bool),
    pm: Arc<Pixmap>,
}

static CACHE: Mutex<Vec<Ready>> = Mutex::new(Vec::new());

/// Quem calcula um fundo inteiro fica com isto; quem o quer espera em vez de
/// repetir o trabalho
static BUSY: Mutex<()> = Mutex::new(());

fn cached(key: (u8, usize, usize, bool)) -> Option<Arc<Pixmap>> {
    let mut all = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let i = all.iter().position(|r| r.key == key)?;
    let r = all.remove(i);
    let pm = r.pm.clone();
    all.push(r);
    Some(pm)
}

/// Fundo já calculado, ou calculado agora. Guarda os dois últimos inteiros
/// (bloqueio e início) e as miniaturas de um modo e meio.
pub fn get(id: u8, w: usize, h: usize, light: bool) -> Arc<Pixmap> {
    let key = (id, w, h, light);
    if let Some(pm) = cached(key) {
        return pm;
    }
    let big = |w: usize| w > 600;
    let _turn = big(w).then(|| BUSY.lock().unwrap_or_else(|e| e.into_inner()));
    if let Some(pm) = cached(key) {
        return pm;
    }
    let pm = Arc::new(render(id, w, h, light));
    let mut all = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let limit = if big(w) { 2 } else { 24 };
    while all.iter().filter(|r| big(r.key.1) == big(w)).count() >= limit {
        let i = all.iter().position(|r| big(r.key.1) == big(w)).expect("há pelo menos um");
        all.remove(i);
    }
    all.push(Ready { key, pm: pm.clone() });
    pm
}

/// Calcula noutro fio, para o gesto seguinte já os encontrar prontos.
pub fn warm(ids: [u8; 2], w: usize, h: usize, light: bool) {
    let want = ids.into_iter().filter(|&id| id > PURE && cached((id, w, h, light)).is_none()).collect::<Vec<_>>();
    if !want.is_empty() {
        std::thread::spawn(move || want.into_iter().for_each(|id| drop(get(id, w, h, light))));
    }
}

type Key = (u8, u32, u32, u32, bool, u32);
type Glass = (Key, Arc<Pixmap>);
static GLASS: Mutex<Vec<Glass>> = Mutex::new(Vec::new());

/// O fundo muito desfocado e tingido com `tint` (0xRRGGBB); `keep` é a parte do
/// fundo que se vê, em 256 avos. Fica guardado, porque os painéis redesenham-se
/// a cada quadro das animações.
pub fn glass(id: u8, w: u32, h: u32, tint: u32, keep: u32, light: bool) -> Arc<Pixmap> {
    let key = (id, w, h, keep, light, tint);
    let mut all = GLASS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(g) = all.iter().find(|g| g.0 == key) {
        return g.1.clone();
    }
    // Calculado já pequeno: ampliar é metade do desfoque
    const SW: usize = 40;
    let sh = (SW * h as usize / w as usize).max(2);
    let tint = [tint & 255, tint >> 8 & 255, tint >> 16 & 255].map(|v| v as f32);
    let mut small: Vec<[f32; 3]> = match id {
        PLAIN => vec![tint; SW * sh],
        _ => render(id, SW * 4, sh * 4, light).data().chunks(SW * 4 * 4 * 4).fold(vec![[0.0; 3]; SW * sh], {
            let mut row = 0;
            move |mut out, four| {
                for (i, p) in four.chunks(4).enumerate() {
                    let o = &mut out[row * SW + i % (SW * 4) / 4];
                    (0..3).for_each(|c| o[c] += p[c] as f32 / 16.0);
                }
                row += 1;
                out
            }
        }),
    };
    for _ in 0..2 {
        let old = small.clone();
        for (i, o) in small.iter_mut().enumerate() {
            let (x, y) = ((i % SW) as i32, (i / SW) as i32);
            let mut sum = [0.0; 3];
            for (dx, dy) in (-2..=2).flat_map(|a| (-2..=2).map(move |b| (a, b))) {
                let p = old[(y + dy).clamp(0, sh as i32 - 1) as usize * SW + (x + dx).clamp(0, SW as i32 - 1) as usize];
                (0..3).for_each(|c| sum[c] += p[c] / 25.0);
            }
            *o = sum;
        }
    }
    let k = keep as f32 / 256.0;
    let mut pm = Pixmap::new(w, h).expect("tamanho inválido");
    let row = w as usize * 4;
    let part = (h as usize).div_ceil(4);
    let small = &small;
    std::thread::scope(|s| {
        for (n, rows) in pm.data_mut().chunks_mut(part * row).enumerate() {
            s.spawn(move || {
                let spot = |v: usize, all: u32, cells: usize| {
                    let p = ((v as f32 + 0.5) * cells as f32 / all as f32 - 0.5).clamp(0.0, cells as f32 - 1.001);
                    (p as usize, p.fract())
                };
                for (i, line) in rows.chunks_mut(row).enumerate() {
                    let y = i + n * part;
                    let (sy, fy) = spot(y, h, sh);
                    let line_at: Vec<[f32; 3]> = (0..SW).map(|x| blend(small[sy * SW + x], small[(sy + 1) * SW + x], fy)).collect();
                    for (x, px) in line.chunks_mut(4).enumerate() {
                        let (sx, fx) = spot(x, w, SW);
                        let c = blend(line_at[sx], line_at[sx + 1], fx);
                        let grain = hash(x as i32, y as i32);
                        (0..3).for_each(|i| px[i] = (tint[i] + (c[i] - tint[i]) * k + grain) as u8);
                        px[3] = 255;
                    }
                }
            });
        }
    });
    let pm = Arc::new(pm);
    // Três do tamanho do ecrã (menu, PIN e multitarefa) e seis miniaturas
    let big = |g: &Glass| g.0.1 > 600;
    let max = if w > 600 { 3 } else { 6 };
    if all.iter().filter(|g| big(g) == (w > 600)).count() >= max {
        let i = all.iter().position(|g| big(g) == (w > 600)).unwrap();
        all.remove(i);
    }
    all.push((key, pm.clone()));
    pm
}

#[cfg(test)]
mod tests {
    use super::*;

    /// O texto claro tem de se ler onde fica o relógio, em qualquer fundo.
    #[test]
    fn relogio_legivel() {
        for id in 0..ALL.len() as u8 {
            for light in [false, true] {
                let pm = render(id, 130, 274, light);
                let row = |y: usize| &pm.data()[y * 520 + 60..y * 520 + 460];
                let sum: u64 = (55..100).flat_map(|y| row(y).chunks(4).map(|p| p[0] as u64 + p[1] as u64 + p[2] as u64)).sum();
                let mean = sum / (45 * 100 * 3);
                assert!(if light { mean > 190 } else { mean < 60 }, "{id} {light}: {mean}");
            }
        }
    }
}
