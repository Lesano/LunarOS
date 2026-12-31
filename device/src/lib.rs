//! O que muda de aparelho para aparelho, lido de `devices/<nome>/device.conf`.
//!
//! A imagem leva os ficheiros de todos em /devices; ao arrancar escolhe-se o
//! que tem o nome que o próprio aparelho dá no device tree. O que o ficheiro
//! não diz não se usa: nunca se experimenta uma peça à sorte.

use std::fs;
use std::str::FromStr;
use std::sync::OnceLock;

#[derive(Default, Debug)]
pub struct Device(Vec<(String, String)>);

impl Device {
    /// Linhas `chave="valor"`, que a shell também sabe ler.
    pub fn parse(text: &str) -> Self {
        let line = |l: &str| {
            let (k, v) = l.trim().split_once('=')?;
            (!k.starts_with('#')).then(|| (k.to_string(), v.trim_matches('"').to_string()))
        };
        Self(text.lines().filter_map(line).collect())
    }

    /// `None` se não estiver lá ou estiver vazio.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| &v[..]).filter(|v| !v.is_empty())
    }

    /// Números separados por espaços; só vale com a quantidade certa.
    pub fn numbers<T: FromStr + Copy, const N: usize>(&self, key: &str) -> Option<[T; N]> {
        let all = self.get(key)?.split(' ').map(|n| n.parse().ok()).collect::<Option<Vec<T>>>()?;
        all.try_into().ok()
    }

    /// Pasta de uma fonte de energia ("battery" ou "charger") em /sys.
    pub fn power(&self, key: &str) -> Option<String> {
        self.get(key).map(|n| format!("/sys/class/power_supply/{n}"))
    }

    /// Altura do ecrã quando a largura é 390, como no desenho da interface.
    pub fn height(&self) -> f32 {
        self.numbers("screen").map_or(823.33, |[w, h]: [f32; 2]| 390.0 * h / w)
    }
}

/// `names`: o que o aparelho diz ser, do mais ao menos exacto.
fn choose(names: &str, all: Vec<Device>) -> Option<Device> {
    let at = |d: &Device| names.split('\0').position(|n| !n.is_empty() && d.get("compatible") == Some(n));
    all.into_iter().filter_map(|d| Some((at(&d)?, d))).min_by_key(|d| d.0).map(|d| d.1)
}

/// Este aparelho. Sem ficheiro que lhe sirva, vem vazio.
pub fn device() -> &'static Device {
    static NOW: OnceLock<Device> = OnceLock::new();
    NOW.get_or_init(|| {
        let names = fs::read_to_string("/proc/device-tree/compatible").unwrap_or_default();
        let files = fs::read_dir("/devices").into_iter().flatten().flatten();
        let all = files.filter_map(|e| fs::read_to_string(e.path()).ok()).map(|t| Device::parse(&t)).collect();
        choose(&names, all).unwrap_or_else(|| {
            eprintln!("[aparelho] sem ficheiro para {:?}", names.split('\0').next().unwrap_or(""));
            Device::default()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Os ficheiros de aparelho que há no projecto.
    fn files() -> Vec<(String, Device)> {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../devices");
        let all = fs::read_dir(dir).unwrap().flatten().filter(|e| e.path().is_dir());
        all.map(|e| (e.file_name().into_string().unwrap(), Device::parse(&fs::read_to_string(e.path().join("device.conf")).unwrap()))).collect()
    }

    #[test]
    fn le_e_escolhe() {
        let d = Device::parse("# nada=1\nname=\"Um = dois\"\nsize=\"3 4\"\nempty=\"\"\n\n");
        assert_eq!((d.get("name"), d.get("empty"), d.get("nada"), d.get("# nada")), (Some("Um = dois"), None, None, None));
        assert_eq!((d.numbers("size"), d.numbers::<u32, 3>("size")), (Some([3, 4]), None));
        let pick = |names: &str| choose(names, files().into_iter().map(|f| f.1).collect()).and_then(|d| d.get("name").map(String::from));
        assert_eq!(pick("xiaomi,platina\0qcom,sdm660\0").as_deref(), Some("Mi 8 Lite"));
        assert_eq!(pick("linux,dummy-virt\0").as_deref(), Some("QEMU"));
        // Um aparelho parecido não herda nada
        assert_eq!((pick("xiaomi,lavender\0qcom,sdm660\0"), pick("")), (None, None));
    }

    #[test]
    fn ficheiros_completos() {
        let all = files();
        assert!(all.len() >= 2);
        for (name, d) in &all {
            for key in ["name", "compatible", "screen"] {
                assert!(d.get(key).is_some(), "{name}: falta {key}");
            }
            assert!(d.numbers::<f32, 2>("screen").is_some(), "{name}: ecrã");
            assert!(d.get("cutout").is_none() || d.numbers::<f32, 2>("cutout").is_some(), "{name}: recorte");
            assert_eq!(all.iter().filter(|o| o.1.get("compatible") == d.get("compatible")).count(), 1, "{name}: repetido");
        }
    }

    /// Valores de segurança do Mi 8 Lite: mudá-los tem de ser de propósito.
    #[test]
    fn platina_igual() {
        let d = files().into_iter().find(|f| f.0 == "platina").unwrap().1;
        assert_eq!(d.numbers("battery_max_uv"), Some([4_430_000i64]));
        assert_eq!(d.numbers("finger"), Some([114u32, 64, 55, 72]));
        assert_eq!((d.power("battery").as_deref(), d.power("charger").as_deref()), (Some("/sys/class/power_supply/qcom-battery"), Some("/sys/class/power_supply/pm660-charger")));
        assert_eq!((d.get("amp"), d.get("pmic"), d.get("radio")), (Some("tfa9894"), Some("pm660"), Some("wcn3990")));
        assert!((d.height() - 823.33).abs() < 0.01);
    }
}
