//! Construction des entrées de fuzzing KALD v7 / LITS v2.
//!
//! Le premier octet choisit le mode :
//! - **brut** : les octets du fuzzer sont le tampon, sans aucune réparation ;
//! - **structuré** : un fichier bien formé est construit puis altéré
//!   (octets XOR, troncature ou extension), rescellé ou non.
//!
//! Sans le mode structuré, magic et SHA-256 arrêtent presque toute entrée avant
//! les calculs d'offsets. Aucune cible ne suppose le tampon valide : seul le
//! validateur du Core décide.

#![allow(dead_code)]

use liturgical_calendar_core::entry::LAYOUT_DISCRIMINANT;
use sha2::{Digest, Sha256};

pub const KALD_HEADER: usize = 96;
pub const LITS_HEADER: usize = 88;
pub const LITS_STRIDE: usize = 14;
pub const ABSENT: u32 = u32::MAX;

/// Lecture des paramètres ; les octets manquants valent zéro.
pub struct Input<'a>(pub &'a [u8]);

impl<'a> Input<'a> {
    pub fn u8(&mut self) -> u8 {
        match self.0.split_first() {
            Some((&b, rest)) => {
                self.0 = rest;
                b
            }
            None => 0,
        }
    }

    pub fn u16(&mut self) -> u16 {
        u16::from_le_bytes([self.u8(), self.u8()])
    }

    pub fn take(&mut self, n: usize) -> &'a [u8] {
        let (head, rest) = self.0.split_at(n.min(self.0.len()));
        self.0 = rest;
        head
    }
}

fn put(buf: &mut [u8], at: usize, bytes: &[u8]) {
    buf[at..at + bytes.len()].copy_from_slice(bytes);
}

fn seal(buf: &mut [u8], field: usize, end: usize) {
    if buf.len() >= end {
        let mut h = Sha256::new();
        h.update(&buf[..field]);
        h.update(&buf[end..]);
        put(buf, field, &h.finalize());
    }
}

pub fn seal_kald(buf: &mut [u8]) {
    seal(buf, 64, KALD_HEADER);
}

pub fn seal_lits(buf: &mut [u8]) {
    seal(buf, 56, LITS_HEADER);
}

/// Altérations communes : longueur, octets, puis rescellement facultatif.
fn mutate(input: &mut Input, buf: &mut Vec<u8>, header: usize, reseal: fn(&mut [u8])) {
    let flags = input.u8();
    if flags & 1 != 0 {
        let delta = usize::from(input.u8());
        if flags & 2 != 0 {
            buf.truncate(buf.len().saturating_sub(delta));
        } else {
            buf.resize(buf.len() + delta, 0);
        }
    }
    for _ in 0..(flags >> 4) {
        // Une altération sur deux vise l'en-tête : champs de taille et d'offset.
        let (target, at, xor) = (input.u8(), usize::from(input.u16()), input.u8());
        let span = if target & 1 == 0 {
            header.min(buf.len())
        } else {
            buf.len()
        };
        if span != 0 {
            buf[at % span] ^= xor;
        }
    }
    if flags & 4 == 0 {
        reseal(buf);
    }
}

pub fn kald(input: &mut Input) -> Vec<u8> {
    if input.u8() & 1 == 0 {
        let n = usize::from(input.u16());
        return input.take(n).to_vec();
    }
    let epoch = input.u16();
    let range = u16::from(input.u8() % 3);
    let registry = usize::from(input.u8() % 33);
    let pool = usize::from(input.u8() % 65);
    let entries = usize::from(range) * 366;
    let timeline = KALD_HEADER + registry * 4;
    let pool_at = timeline + entries * 8;
    let mut buf = vec![0u8; pool_at + pool];

    put(&mut buf, 0, b"KALD");
    put(&mut buf, 4, &7u16.to_le_bytes());
    put(&mut buf, 8, &epoch.to_le_bytes());
    put(&mut buf, 10, &range.to_le_bytes());
    put(&mut buf, 12, &(entries as u32).to_le_bytes());
    put(&mut buf, 16, &(pool_at as u32).to_le_bytes());
    put(&mut buf, 20, &(pool as u32).to_le_bytes());
    put(&mut buf, 24, &(KALD_HEADER as u32).to_le_bytes());
    put(&mut buf, 28, &(registry as u32).to_le_bytes());
    put(&mut buf, 36, b"romanus");
    put(&mut buf, 52, &LAYOUT_DISCRIMINANT.to_le_bytes());

    let bytes = input.take(registry * 4);
    put(&mut buf, KALD_HEADER, bytes);
    let bytes = input.take(pool);
    put(&mut buf, pool_at, bytes);
    // Slots épars : index de registre, offsets de pool et compteurs arbitraires.
    for _ in 0..input.u8() % 8 {
        let slot = usize::from(input.u16());
        let bytes = input.take(8);
        if entries != 0 {
            put(&mut buf, timeline + (slot % entries) * 8, bytes);
        }
    }

    mutate(input, &mut buf, KALD_HEADER, seal_kald);
    buf
}

pub fn lits(input: &mut Input, compat: Option<&[u8]>) -> Vec<u8> {
    if input.u8() & 1 == 0 {
        let n = usize::from(input.u16());
        return input.take(n).to_vec();
    }
    // String Pool : chaînes terminées, octets arbitraires (UTF-8 non garanti).
    let mut pool = Vec::new();
    let mut starts = Vec::new();
    for _ in 0..1 + input.u8() % 8 {
        starts.push(pool.len() as u32);
        let n = usize::from(input.u8() % 12);
        let ascii = input.u8() & 3 != 0;
        pool.extend(input.take(n).iter().map(|&b| {
            let b = if ascii { b & 0x7F } else { b };
            b.max(1)
        }));
        pool.push(0);
    }
    let count = usize::from(input.u8() % 16);
    let mut buf = vec![0u8; LITS_HEADER + count * LITS_STRIDE + pool.len()];
    put(&mut buf, 0, b"LITS");
    put(&mut buf, 4, &2u16.to_le_bytes());
    put(&mut buf, 6, b"la");
    put(&mut buf, 12, &(count as u32).to_le_bytes());
    put(&mut buf, 16, &(pool.len() as u32).to_le_bytes());
    if let Some(compat) = compat {
        put(&mut buf, 24, compat);
    }
    // Entrées ordonnées et disjointes par construction ; `mutate` casse l'ordre.
    let (mut id, mut year) = (0u16, 0u16);
    for i in 0..count {
        let step = input.u8();
        if step & 1 != 0 {
            id = id.saturating_add(u16::from(step >> 1));
            year = 0;
        }
        let from = year.saturating_add(1 + u16::from(input.u8()));
        let to = from.saturating_add(u16::from(input.u8()));
        year = to;
        let label = starts[usize::from(input.u8()) % starts.len()];
        let pick = usize::from(input.u8()) % (starts.len() + 1);
        let annotation = starts.get(pick).copied().unwrap_or(ABSENT);
        let at = LITS_HEADER + i * LITS_STRIDE;
        put(&mut buf, at, &id.to_le_bytes());
        put(&mut buf, at + 2, &from.to_le_bytes());
        put(&mut buf, at + 4, &to.to_le_bytes());
        put(&mut buf, at + 6, &label.to_le_bytes());
        put(&mut buf, at + 10, &annotation.to_le_bytes());
    }
    put(&mut buf, LITS_HEADER + count * LITS_STRIDE, &pool);

    mutate(input, &mut buf, LITS_HEADER, seal_lits);
    buf
}

/// Référence naïve, O(N), sur un `.lits` **déjà accepté** par le Core.
pub fn linear_lookup(buf: &[u8], feast_id: u16, year: u16) -> Option<(&[u8], Option<&[u8]>)> {
    let u16_at = |at: usize| u16::from_le_bytes([buf[at], buf[at + 1]]);
    let u32_at = |at: usize| u32::from_le_bytes([buf[at], buf[at + 1], buf[at + 2], buf[at + 3]]);
    let count = u32_at(12) as usize;
    let pool = &buf[LITS_HEADER + count * LITS_STRIDE..];
    let string = |offset: u32| {
        pool[offset as usize..]
            .split(|&b| b == 0)
            .next()
            .unwrap_or(&[])
    };
    (0..count)
        .map(|i| LITS_HEADER + i * LITS_STRIDE)
        .find(|&e| u16_at(e) == feast_id && u16_at(e + 2) <= year && year <= u16_at(e + 4))
        .map(|e| {
            let annotation = u32_at(e + 10);
            (
                string(u32_at(e + 6)),
                (annotation != ABSENT).then(|| string(annotation)),
            )
        })
}
