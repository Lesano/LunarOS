//! WPA2-Personal: chaves e mensagens do acordo de 4 vias (IEEE 802.11i).

use aes::cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit};
use aes::Aes128;
use hmac::{Hmac, Mac};
use sha1::Sha1;

const CCMP: u8 = 4;
const TKIP: u8 = 2;
const PSK: u8 = 2;
const OUI: [u8; 3] = [0x00, 0x0f, 0xac];

const PAIRWISE: u16 = 1 << 3;
const ACK: u16 = 1 << 7;
const MIC: u16 = 1 << 8;
const SECURE: u16 = 1 << 9;
const ENCRYPTED: u16 = 1 << 12;

pub fn pmk(pass: &str, ssid: &[u8]) -> [u8; 32] {
    pbkdf2::pbkdf2_hmac_array::<Sha1, 32>(pass.as_bytes(), ssid, 4096)
}

fn hmac(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
    let mut m = <Hmac<Sha1> as Mac>::new_from_slice(key).expect("qualquer tamanho serve");
    parts.iter().for_each(|p| m.update(p));
    m.finalize().into_bytes().into()
}

fn prf(key: &[u8], label: &str, data: &[u8]) -> [u8; 48] {
    let mut out = [0; 48];
    for (i, c) in out.chunks_mut(20).enumerate() {
        c.copy_from_slice(&hmac(key, &[label.as_bytes(), &[0], data, &[i as u8]])[..c.len()]);
    }
    out
}

/// AES Key Wrap (RFC 3394), só abrir.
fn unwrap(kek: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 24 || data.len() % 8 != 0 {
        return None;
    }
    let aes = Aes128::new_from_slice(kek).ok()?;
    let n = data.len() / 8 - 1;
    let mut a: [u8; 8] = data[..8].try_into().ok()?;
    let mut r = data[8..].to_vec();
    for j in (0..6).rev() {
        for i in (1..=n).rev() {
            let t = u64::from_be_bytes(a) ^ (n * j + i) as u64;
            let mut b = [0u8; 16];
            b[..8].copy_from_slice(&t.to_be_bytes());
            b[8..].copy_from_slice(&r[(i - 1) * 8..i * 8]);
            let mut g = GenericArray::from(b);
            aes.decrypt_block(&mut g);
            a.copy_from_slice(&g[..8]);
            r[(i - 1) * 8..i * 8].copy_from_slice(&g[8..]);
        }
    }
    (a == [0xa6; 8]).then_some(r)
}

/// O que o ponto de acesso aceita (elemento RSN), se nos servir.
/// Devolve a cifra de grupo e o nosso elemento RSN.
pub fn choose(rsn: &[u8]) -> Result<(u8, Vec<u8>), &'static str> {
    const BAD: &str = "Rede com segurança desconhecida";
    fn list(b: &mut &[u8]) -> Option<Vec<u8>> {
        let n = u16::from_le_bytes([*b.first()?, *b.get(1)?]) as usize;
        let v = b.get(2..2 + n * 4)?.chunks(4).filter(|s| s[..3] == OUI).map(|s| s[3]).collect();
        *b = &b[2 + n * 4..];
        Some(v)
    }
    let group = rsn.get(2..6).filter(|s| s[..3] == OUI).ok_or(BAD)?[3];
    let mut b = &rsn[6..];
    let pairwise = list(&mut b).ok_or(BAD)?;
    let akm = list(&mut b).ok_or(BAD)?;
    let caps = b.first().copied().unwrap_or(0);
    // Bit 6: a rede exige protecção de gestão, só usada com WPA3
    if !akm.contains(&PSK) || caps & 0x40 != 0 {
        return Err(if akm.contains(&8) { "WPA3 ainda não é suportado" } else { "Tipo de segurança não suportado" });
    }
    if !pairwise.contains(&CCMP) || !(group == CCMP || group == TKIP) {
        return Err("Cifra não suportada");
    }
    let mut ie = vec![48, 20, 1, 0];
    for part in [&[0, 0x0f, 0xac, group][..], &[1, 0, 0, 0x0f, 0xac, CCMP], &[1, 0, 0, 0x0f, 0xac, PSK], &[0, 0]] {
        ie.extend(part);
    }
    Ok((group, ie))
}

#[derive(Debug, PartialEq)]
pub struct GroupKey {
    pub index: u8,
    pub key: Vec<u8>,
    pub seq: [u8; 6],
}

/// O que fazer com uma mensagem recebida.
#[derive(Debug, PartialEq)]
pub enum Step {
    Ignore,
    Reply(Vec<u8>),
    /// Responder e instalar: chave de par (só na primeira vez) e de grupo
    Install(Vec<u8>, Option<[u8; 16]>, GroupKey),
}

pub struct Handshake {
    pmk: [u8; 32],
    own: [u8; 6],
    ap: [u8; 6],
    nonce: [u8; 32],
    ie: Vec<u8>,
    ptk: Option<[u8; 48]>,
    installed: bool,
    last_group: Option<Vec<u8>>,
    replay: Option<u64>,
}

impl Handshake {
    pub fn new(pmk: [u8; 32], own: [u8; 6], ap: [u8; 6], nonce: [u8; 32], ie: Vec<u8>) -> Self {
        Self { pmk, own, ap, nonce, ie, ptk: None, installed: false, last_group: None, replay: None }
    }

    fn derive(&self, anonce: &[u8]) -> [u8; 48] {
        let mut d = Vec::new();
        d.extend(self.own.min(self.ap));
        d.extend(self.own.max(self.ap));
        d.extend(anonce.min(&self.nonce[..]));
        d.extend(anonce.max(&self.nonce[..]));
        prf(&self.pmk, "Pairwise key expansion", &d)
    }

    fn message(ptk: &[u8; 48], info: u16, replay: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
        let mut m = vec![1, 3];
        m.extend((95 + data.len() as u16).to_be_bytes());
        m.push(2);
        m.extend((info | MIC | 2).to_be_bytes());
        m.extend([0, 0]);
        m.extend(replay);
        m.extend(nonce);
        m.extend([0; 48]);
        m.extend((data.len() as u16).to_be_bytes());
        m.extend(data);
        let mic = hmac(&ptk[..16], &[&m]);
        m[81..97].copy_from_slice(&mic[..16]);
        m
    }

    pub fn receive(&mut self, frame: &[u8]) -> Step {
        self.step(frame).unwrap_or(Step::Ignore)
    }

    fn step(&mut self, frame: &[u8]) -> Option<Step> {
        if frame.len() < 99 || frame[1] != 3 || frame[4] != 2 {
            return None;
        }
        let f = frame.get(..4 + u16::from_be_bytes([frame[2], frame[3]]) as usize)?;
        let info = u16::from_be_bytes([f[5], f[6]]);
        let data = f.get(99..99 + u16::from_be_bytes([f[97], f[98]]) as usize)?;
        // Só a versão 2 (HMAC-SHA1 e AES), a do WPA2-PSK
        if info & 7 != 2 || info & ACK == 0 {
            return None;
        }
        let (replay, anonce) = (&f[9..17], &f[17..49]);

        if info & MIC == 0 {
            if info & PAIRWISE == 0 {
                return None;
            }
            let ptk = self.derive(anonce);
            // Chave ainda por confirmar: só a mensagem 3 prova que é do ponto de acesso
            self.ptk = Some(ptk);
            self.installed = false;
            return Some(Step::Reply(Self::message(&ptk, PAIRWISE, replay, &self.nonce, &self.ie)));
        }

        let ptk = self.ptk?;
        let mut clear = f.to_vec();
        clear[81..97].fill(0);
        if hmac(&ptk[..16], &[&clear])[..16] != f[81..97] {
            return None;
        }
        let count = u64::from_be_bytes(replay.try_into().ok()?);
        if self.replay.is_some_and(|r| count <= r) {
            return None;
        }
        self.replay = Some(count);
        let pairwise = info & PAIRWISE != 0;
        if !pairwise && !self.installed {
            return None;
        }
        let reply = Self::message(&ptk, (info & PAIRWISE) | SECURE, replay, &[0; 32], &[]);
        let plain = if info & ENCRYPTED != 0 { unwrap(&ptk[16..32], data)? } else { return None };
        let (index, key) = group_key(&plain)?;
        // Repetição: responde, mas nunca reinstala a mesma chave (KRACK)
        if self.last_group.as_ref() == Some(&key) && (self.installed || !pairwise) {
            return Some(Step::Reply(reply));
        }
        let pair = (pairwise && !self.installed).then(|| ptk[32..48].try_into().unwrap());
        self.installed = true;
        self.last_group = Some(key.clone());
        Some(Step::Install(reply, pair, GroupKey { index, key, seq: f[65..71].try_into().ok()? }))
    }
}

/// Procura a chave de grupo entre os elementos da mensagem 3.
fn group_key(mut b: &[u8]) -> Option<(u8, Vec<u8>)> {
    while b.len() >= 2 {
        let n = b[1] as usize;
        let d = b.get(2..2 + n)?;
        if b[0] == 0xdd && n >= 6 + 16 && d[..4] == [0, 0x0f, 0xac, 1] {
            return Some((d[4] & 3, d[6..].to_vec()));
        }
        b = &b[2 + n..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// Só para os testes: o inverso de `unwrap`, como faz o ponto de acesso.
    fn wrap(kek: &[u8], p: &[u8]) -> Vec<u8> {
        use aes::cipher::BlockEncrypt;
        let aes = Aes128::new_from_slice(kek).unwrap();
        let n = p.len() / 8;
        let (mut a, mut r) = ([0xa6u8; 8], p.to_vec());
        for j in 0..6 {
            for i in 1..=n {
                let mut b = [0u8; 16];
                b[..8].copy_from_slice(&a);
                b[8..].copy_from_slice(&r[(i - 1) * 8..i * 8]);
                let mut g = GenericArray::from(b);
                aes.encrypt_block(&mut g);
                let t = u64::from_be_bytes(g[..8].try_into().unwrap()) ^ (n * j + i) as u64;
                a = t.to_be_bytes();
                r[(i - 1) * 8..i * 8].copy_from_slice(&g[8..]);
            }
        }
        [a.to_vec(), r].concat()
    }

    #[test]
    fn pmk_do_padrao() {
        // IEEE 802.11i, anexo H.4
        let k = pmk("password", b"IEEE");
        assert_eq!(k.to_vec(), hex("f42c6fc52df0ebef9ebb4b90b38a5f902e83fe1b135a70e23aed762e9710a12e"));
    }

    #[test]
    fn prf_do_padrao() {
        // IEEE 802.11i, anexo H.3, caso 1
        let p = prf(&[0x0b; 20], "prefix", b"Hi There");
        assert_eq!(p[..24].to_vec(), hex("bcd4c650b30b9684951829e0d75f9d54b862175ed9f00606"));
    }

    #[test]
    fn unwrap_do_rfc3394() {
        let k = hex("000102030405060708090a0b0c0d0e0f");
        let c = hex("1fa68b0a8112b447aef34bd8fb5a7b829d3e862371d2cfe5");
        assert_eq!(unwrap(&k, &c).unwrap(), hex("00112233445566778899aabbccddeeff"));
        assert!(unwrap(&hex("ff0102030405060708090a0b0c0d0e0f"), &c).is_none());
    }

    #[test]
    fn escolha_da_seguranca() {
        let wpa2 = hex("0100000fac040100000fac040100000fac020000");
        assert_eq!(choose(&wpa2).unwrap(), (4, [vec![48, 20], wpa2].concat()));
        // WPA2 e WPA3 juntos servem; só WPA3 não
        assert!(choose(&hex("0100000fac040100000fac040200000fac02000fac088000")).is_ok());
        assert!(choose(&hex("0100000fac040100000fac040100000fac08c000")).unwrap_err().contains("WPA3"));
        assert!(choose(&[1, 0]).is_err());
    }

    /// Acordo completo contra um ponto de acesso simulado.
    #[test]
    fn acordo_de_4_vias() {
        let (own, ap) = ([2, 0, 0, 0, 0, 9], [2, 0, 0, 0, 0, 1]);
        let ie = choose(&hex("0100000fac040100000fac040100000fac020000")).unwrap().1;
        let k = pmk("palavra-passe", b"Casa");
        let mut h = Handshake::new(k, own, ap, [7; 32], ie.clone());
        let build = |ptk: Option<&[u8; 48]>, info: u16, n: u64, data: &[u8]| {
            let zero = [0; 48];
            let mut m = Handshake::message(ptk.unwrap_or(&zero), info, &n.to_be_bytes(), &[9; 32], data);
            if ptk.is_none() {
                m[5..7].copy_from_slice(&(info | 2).to_be_bytes());
                m[81..97].fill(0);
            }
            m
        };
        let Step::Reply(m2) = h.receive(&build(None, PAIRWISE | ACK, 1, &[])) else { panic!() };
        // O ponto de acesso chega à mesma chave pelo outro lado
        let ptk = Handshake::new(k, ap, own, [9; 32], vec![]).derive(&m2[17..49]);
        let mut clear = m2.clone();
        clear[81..97].fill(0);
        assert_eq!(hmac(&ptk[..16], &[&clear])[..16], m2[81..97]);
        assert_eq!(m2[99..], ie[..]);

        let mut kde = ie.clone();
        kde.extend([0xdd, 22, 0, 0x0f, 0xac, 1, 1, 0]);
        kde.extend([5; 16]);
        kde.extend([0xdd, 0]);
        let info = PAIRWISE | ACK | SECURE | ENCRYPTED | 1 << 6;
        kde.resize(kde.len().next_multiple_of(8), 0);
        let m3 = build(Some(&ptk), info, 2, &wrap(&ptk[16..32], &kde));
        let mut bad = m3.clone();
        bad[90] ^= 1;
        assert_eq!(h.receive(&bad), Step::Ignore);
        let Step::Install(m4, pair, g) = h.receive(&m3) else { panic!() };
        assert_eq!(pair.unwrap()[..], ptk[32..48]);
        assert_eq!((g.index, &g.key[..]), (1, &[5u8; 16][..]));
        assert_eq!(m4[5..7], [0x03, 0x0a]);
        // Mensagem 3 repetida: responde sem reinstalar
        assert_eq!(h.receive(&m3), Step::Ignore);
        let again = build(Some(&ptk), info, 3, &wrap(&ptk[16..32], &kde));
        assert!(matches!(h.receive(&again), Step::Reply(_)));
        // Troca da chave de grupo
        let mut kde = vec![0xdd, 22, 0, 0x0f, 0xac, 1, 2, 0];
        kde.extend([6; 16]);
        let g1 = build(Some(&ptk), ACK | SECURE | ENCRYPTED, 4, &wrap(&ptk[16..32], &kde));
        let Step::Install(r, None, g) = h.receive(&g1) else { panic!() };
        assert_eq!((g.index, g.key[0], &r[5..7]), (2, 6, &[0x03, 0x02][..]));
    }
}
