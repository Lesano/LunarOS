//! Idiomas. O código escreve sempre em português de Portugal; a troca faz-se no
//! momento de desenhar, a partir de textos.txt.

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::OnceLock;

/// Cada um no seu próprio idioma: não se traduzem.
pub const NAMES: [&str; 3] = ["Português (Portugal)", "Português (Brasil)", "English"];
#[cfg(test)]
pub const BRAZIL: u8 = 1;
pub const ENGLISH: u8 = 2;

static NOW: AtomicU8 = AtomicU8::new(0);
const TEXTS: &str = include_str!("textos.txt");

/// Cidade e fuso no formato POSIX, com as regras da hora de verão: dispensa a
/// base de dados de fusos.
pub const ZONES: [(&str, &str); 20] = [
    ("Lisboa", "WET0WEST,M3.5.0/1,M10.5.0"),
    ("Açores", "<-01>1<+00>,M3.5.0/0,M10.5.0/1"),
    ("Londres", "GMT0BST,M3.5.0/1,M10.5.0"),
    ("Madrid e Paris", "CET-1CEST,M3.5.0,M10.5.0/3"),
    ("São Paulo", "<-03>3"),
    ("Manaus", "<-04>4"),
    ("Rio Branco", "<-05>5"),
    ("Noronha", "<-02>2"),
    ("Cabo Verde", "<-01>1"),
    ("Bissau", "GMT0"),
    ("Luanda", "WAT-1"),
    ("Maputo", "CAT-2"),
    ("Nova Iorque", "EST5EDT,M3.2.0,M11.1.0"),
    ("Chicago", "CST6CDT,M3.2.0,M11.1.0"),
    ("Los Angeles", "PST8PDT,M3.2.0,M11.1.0"),
    ("Nova Deli", "IST-5:30"),
    ("Pequim", "CST-8"),
    ("Tóquio e Díli", "JST-9"),
    ("Sydney", "AEST-10AEDT,M10.1.0,M4.1.0/3"),
    ("Auckland", "NZST-12NZDT,M9.5.0,M4.1.0/3"),
];

/// O fuso mais provável de cada idioma.
pub fn likely_zone(lang: u8) -> u8 {
    [0, 4, 2][lang as usize % 3]
}

extern "C" {
    fn tzset();
}

pub fn english() -> bool {
    NOW.load(Relaxed) == ENGLISH
}

pub fn set(lang: u8, zone: u8) {
    NOW.store(lang, Relaxed);
    let zone = ZONES[zone as usize % ZONES.len()].1;
    if std::env::var("TZ").as_deref() != Ok(zone) {
        // O Terminal herda-o ao abrir
        std::env::set_var("TZ", zone);
        unsafe { tzset() };
    }
}

struct Book {
    whole: HashMap<&'static str, &'static str>,
    /// Textos com {}, dos mais específicos para os mais vagos
    shapes: Vec<(Vec<&'static str>, &'static str)>,
}

fn entries() -> impl Iterator<Item = (&'static str, &'static str, Option<&'static str>)> {
    TEXTS.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).filter_map(|l| {
        let mut f = l.split(" | ");
        Some((f.next()?, f.next()?, f.next()))
    })
}

fn book(lang: u8) -> Option<&'static Book> {
    static BOOKS: [OnceLock<Book>; 2] = [const { OnceLock::new() }; 2];
    let i = (lang as usize).checked_sub(1)?;
    Some(BOOKS.get(i)?.get_or_init(|| {
        let mut b = Book { whole: HashMap::new(), shapes: Vec::new() };
        for (pt, en, br) in entries() {
            let to = if lang == ENGLISH { en } else { br.unwrap_or(pt) };
            if pt.contains("{}") {
                b.shapes.push((pt.split("{}").collect(), to));
            } else if to != pt {
                b.whole.insert(pt, to);
            }
        }
        b.shapes.sort_by_key(|(p, _)| std::cmp::Reverse(p.iter().map(|t| t.len()).sum::<usize>()));
        b
    }))
}

/// Os pedaços que mudam, se `t` tiver esta forma.
fn fit<'a>(t: &'a str, parts: &[&str]) -> Option<Vec<&'a str>> {
    let mut rest = t.strip_prefix(parts[0])?;
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate().skip(1) {
        let at = if i == parts.len() - 1 { rest.len().checked_sub(p.len()).filter(|_| rest.ends_with(p))? } else { rest.find(p)? };
        if at == 0 {
            return None;
        }
        out.push(&rest[..at]);
        rest = &rest[at + p.len()..];
    }
    Some(out)
}

fn put(lang: u8, t: &str) -> Option<String> {
    let b = book(lang)?;
    if let Some(to) = b.whole.get(t) {
        return Some(to.to_string());
    }
    if t.contains(" · ") {
        return Some(t.split(" · ").map(|p| put(lang, p).unwrap_or_else(|| p.into())).collect::<Vec<_>>().join(" · "));
    }
    for (parts, to) in &b.shapes {
        let Some(bits) = fit(t, parts) else { continue };
        let mut out = to.to_string();
        for bit in bits {
            let number = bit.chars().all(|c| c.is_ascii_digit() || c == ',');
            let bit = if lang == ENGLISH && number { bit.replace(',', ".") } else { bit.into() };
            out = out.replacen("{}", &bit, 1);
        }
        return Some(out);
    }
    // Números com casas decimais: 30,8 °C
    let decimal = lang == ENGLISH && t.starts_with(|c: char| c.is_ascii_digit()) && t.contains(',');
    decimal.then(|| t.replace(',', "."))
}

/// O texto no idioma escolhido; o que não se conhece fica como está.
pub fn tr(t: &str) -> Cow<'_, str> {
    put(NOW.load(Relaxed), t).map_or(Cow::Borrowed(t), Cow::Owned)
}

/// "30 de dezembro", à maneira de cada idioma.
pub fn day(d: i64, month: &str) -> String {
    if NOW.load(Relaxed) == ENGLISH { format!("{d} {}", tr(month)) } else { format!("{d} de {month}") }
}

/// Iniciais dos dias, a começar na segunda.
pub fn initials() -> [&'static str; 7] {
    if NOW.load(Relaxed) == ENGLISH { ["M", "T", "W", "T", "F", "S", "S"] } else { ["S", "T", "Q", "Q", "S", "S", "D"] }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn traduz() {
        let en = |t: &str| put(ENGLISH, t).unwrap_or(t.into());
        assert_eq!(en("Definições"), "Settings");
        assert_eq!(en("78% · faltam 1 h 20"), "78% · 1 h 20 left");
        assert_eq!(en("LunarOS · 53 GB livres de 53 GB"), "LunarOS · 53 GB free of 53 GB");
        assert_eq!(en("De parede, até 1,5 A"), "Wall charger, up to 1.5 A");
        assert_eq!(en("0,35 A a entrar"), "0.35 A in");
        assert_eq!(en("30,8 °C"), "30.8 °C");
        assert_eq!(en("Pavilhão de festas"), "Pavilhão de festas");
        assert_eq!(put(BRAZIL, "Escreve o PIN").unwrap(), "Digite o PIN");
        assert_eq!(put(BRAZIL, "Bateria"), None);
        assert_eq!(put(0, "Bateria"), None);
    }

    #[test]
    fn dicionario_bem_feito() {
        let mut seen = std::collections::HashSet::new();
        for (pt, en, br) in entries() {
            assert!(seen.insert(pt), "repetido: {pt}");
            let n = |t: &str| t.matches("{}").count();
            assert!(n(pt) == n(en) && br.is_none_or(|b| n(b) == n(pt)), "pedaços trocados: {pt}");
        }
        let lines = TEXTS.lines().filter(|l| !l.is_empty() && !l.starts_with('#')).count();
        assert_eq!(lines, seen.len());
    }

    /// Todo o texto escrito no código tem de estar no dicionário, ou aqui, na
    /// lista do que é igual em todos os idiomas.
    #[test]
    fn nada_por_traduzir() {
        const SAME: &[&str] = &["> lunar boot", 
            "LunarOS", "Wi-Fi", "Wi-Fi {}", "Bluetooth", "Hardware", "GPS", "Linux", "DNS", "WPA2", "5 GHz", "Esc", "Tab", "Ctrl",
            "Novatek NT36672A", "WCN3990", "Snapdragon 660", "1 min", "5 min", "Português (Portugal)", "Português (Brasil)", "English",
            "Oi", "Hello", "{} dormiu {} s, bateria {}% -> {}%, {} mA {}", "Toca para começar · Tap to start",
            "{} h {} min", "{} min", "{}-{}-{} {}.{}.{}.png", "{} min {} s", "{} GB", "{} MB", "{} dBm", "a entrar", "a sair", "{} A {}",
            "áéíóúÁÉÍÓÚ", "àèòÀÈÒ", "âêôÂÊÔ", "ãõñÃÕÑ",
            // Não se mostram: ordens de outros serviços, nomes de peças e de ficheiros
            "Headset", "Hall", "Battery", "Charging", "MemTotal:", "MemAvailable:", "Mi 8 Lite", "Documents", "Downloads", "Music", "Pictures", "Videos", "OK", "GB", "MB", "{} {}", "2: subs {}, {}, #1", "b.ne 2b",
        ];
        let files = [
            include_str!("about.rs"), include_str!("home.rs"), include_str!("boot.rs"), include_str!("apps.rs"), include_str!("battery.rs"), include_str!("bt.rs"), include_str!("cat.rs"),
            include_str!("charge.rs"), include_str!("face.rs"), include_str!("files.rs"), include_str!("gallery.rs"), include_str!("hardware.rs"), include_str!("hw.rs"), include_str!("island.rs"),
            include_str!("keyboard.rs"), include_str!("look.rs"), include_str!("main.rs"), include_str!("panel.rs"), include_str!("pin.rs"),
            include_str!("recents.rs"), include_str!("settings.rs"), include_str!("setup.rs"), include_str!("story.rs"), include_str!("theme.rs"), include_str!("wall.rs"),
            include_str!("widgets.rs"), include_str!("wifi.rs"),
        ];
        let known: Vec<&str> = entries().map(|e| e.0).collect();
        let mut missing = Vec::new();
        for f in files {
            let code = f.split("#[cfg(test)]").next().unwrap();
            for l in code.lines().filter(|l| !l.trim_start().starts_with("//") && !l.contains("println!") && !l.contains("expect(")) {
                for t in l.split('"').skip(1).step_by(2) {
                    // {nome} e {:.1} contam como {}
                    let mut parts = t.split('{');
                    let mut t = parts.next().unwrap().to_string();
                    for p in parts {
                        t += "{}";
                        t += p.split_once('}').map_or(p, |x| x.1);
                    }
                    let word = t.split(|c: char| !c.is_alphabetic()).any(|w| w.chars().count() > 1);
                    let shown = !t.is_ascii() || t.contains(' ') || t.starts_with(|c: char| c.is_ascii_uppercase());
                    let code = t.contains(['/', '\\', '=', '_', '[']) || t.starts_with(|c: char| "Mm".contains(c)) && t.contains(|c: char| c.is_ascii_digit());
                    if !word || !shown || code || SAME.contains(&t.as_str()) {
                        continue;
                    }
                    let ok = t.split(" · ").all(|p| !p.chars().any(|c| c.is_alphabetic()) || SAME.contains(&p) || known.contains(&p) || known.iter().any(|k| *k == format!("{p}{{}}")));
                    if !ok {
                        missing.push(t);
                    }
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(missing.is_empty(), "{} por traduzir:\n{}", missing.len(), missing.join("\n"));
    }
}
