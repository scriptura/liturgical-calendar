//! `LitsProvider` — Projecteur zero-copy sur un buffer `.lits`.
//!
//! Ce module appartient au crate `liturgical_calendar_core`.
//! Contraintes : `no_std`, `no_alloc` — aucune allocation, aucune copie.
//!
//! # Protocole d'accès
//!
//! 1. Le client charge le buffer `.lits` (responsabilité client).
//! 2. [`LitsProvider::new`] vérifie structure et empreinte ; le client vérifie
//!    l'appariement avec le `.kald` validé via [`LitsProvider::matches`].
//! 3. `LitsProvider::get(feast_id, year)` : O(log N + K).
//!
//! # Layout binaire attendu (v2)
//!
//! ```text
//! [ Header     :  88 octets              ]
//! [ Entry Table: entry_count × 14 octets ]
//! [ String Pool: pool_size octets        ]
//! ```
//!
//! ## Header (88 octets)
//!
//! | Offset | Champ          | Type                                        |
//! |--------|----------------|---------------------------------------------|
//! |  0.. 4 | magic          | b"LITS"                                     |
//! |  4.. 6 | version        | u16 LE = 2                                  |
//! |  6..12 | locale         | `[A-Za-z0-9_-]{1,6}`, complété par des zéros |
//! | 12..16 | entry_count    | u32 LE                                      |
//! | 16..20 | pool_size      | u32 LE                                      |
//! | 20..24 | réservé        | nul                                         |
//! | 24..56 | compat_id      | checksum du `.kald` compagnon               |
//! | 56..88 | content_sha256 | SHA-256(data[0..56] ∥ data[88..])           |
//!
//! ## Entry Table (14 octets / entrée)
//!
//! | Offset | Champ             | Type   |
//! |--------|-------------------|--------|
//! |  0.. 2 | feast_id          | u16 LE |
//! |  2.. 4 | from              | u16 LE |
//! |  4.. 6 | to                | u16 LE |
//! |  6..10 | label_offset      | u32 LE |
//! | 10..14 | annotation_offset | u32 LE | 0xFFFF_FFFF si absent
//!
//! Tous les entiers sont Little-Endian.

use sha2::{Digest, Sha256};

use crate::header::Header;

/// Taille de l'en-tête `.lits`.
pub const LITS_HEADER_LEN: usize = 88;

/// Début du champ `content_sha256`.
const CONTENT_SHA_OFFSET: usize = 56;

/// Sentinelle inscrite par la Forge quand aucune annotation n'est définie.
const ANNOTATION_ABSENT: u32 = u32::MAX;

/// Stride d'une entrée Entry Table en octets.
const ENTRY_STRIDE: usize = 14;

/// Erreurs de construction du projecteur.
#[derive(Debug, PartialEq, Eq)]
pub enum LitsError {
    /// Buffer trop court pour contenir un header valide (minimum 88 octets).
    BufferTooShort,
    /// Magic bytes invalides — attendu `b"LITS"`.
    InvalidMagic,
    /// Version non supportée — attendu 2.
    UnsupportedVersion(u16),
    /// Longueur incohérente, octet réservé non nul ou locale mal formée.
    CorruptLayout,
    /// `content_sha256` incorrect.
    Checksum,
}

/// Label et annotation retournés par `LitsProvider::get`.
///
/// `annotation` est `None` si la Forge a inscrit `ANNOTATION_ABSENT`
/// dans `annotation_offset` — l'Engine ne doit pas déréférencer dans ce cas.
#[derive(Debug, PartialEq, Eq)]
pub struct LitsEntry<'a> {
    /// Titre officiel de la fête pour la langue et l'année demandées.
    pub label: &'a str,
    /// Précision liturgique ou titre alternatif — `None` si absent du corpus.
    pub annotation: Option<&'a str>,
}

/// Projecteur de mémoire sur un buffer `.lits` fourni par l'appelant.
///
/// Zéro allocation. Zéro copie. Zéro état interne.
/// Le buffer doit rester valide pour toute la durée de vie `'a`.
pub struct LitsProvider<'a> {
    data: &'a [u8],
    entry_count: u32,
    /// String Pool isolé : les offsets lus n'indexent que cette tranche.
    pool: &'a [u8],
}

/// Locale non vide, `[A-Za-z0-9_-]`, suivie uniquement de zéros.
fn is_locale_field(field: &[u8]) -> bool {
    let len = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    let (name, padding) = field.split_at(len);
    !name.is_empty()
        && name
            .iter()
            .all(|&b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        && padding.iter().all(|&b| b == 0)
}

impl<'a> LitsProvider<'a> {
    /// Construit le projecteur depuis un buffer brut.
    ///
    /// Valide : magic, version, octets réservés, locale, longueur exacte et
    /// `content_sha256` — **O(taille du fichier)**. Ne valide pas
    /// l'appariement avec un `.kald` : voir [`matches`](Self::matches).
    pub fn new(data: &'a [u8]) -> Result<Self, LitsError> {
        if data.len() < LITS_HEADER_LEN {
            // Un fichier v1 court (32 octets + contenu) doit être nommé comme tel.
            if data.len() >= 6 && &data[0..4] == b"LITS" {
                let version = u16::from_le_bytes([data[4], data[5]]);
                if version != 2 {
                    return Err(LitsError::UnsupportedVersion(version));
                }
            }
            return Err(LitsError::BufferTooShort);
        }

        if &data[0..4] != b"LITS" {
            return Err(LitsError::InvalidMagic);
        }

        let version = u16::from_le_bytes([data[4], data[5]]);
        if version != 2 {
            return Err(LitsError::UnsupportedVersion(version));
        }

        let entry_count = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
        let pool_size = u32::from_le_bytes([data[16], data[17], data[18], data[19]]);

        // Calcul en u64 : aucun débordement, y compris sur cible 32 bits.
        let table_len = u64::from(entry_count) * ENTRY_STRIDE as u64;
        let expected_len = LITS_HEADER_LEN as u64 + table_len + u64::from(pool_size);

        if expected_len != data.len() as u64
            || data[20..24] != [0; 4]
            || !is_locale_field(&data[6..12])
        {
            return Err(LitsError::CorruptLayout);
        }

        let mut hasher = Sha256::new();
        hasher.update(&data[..CONTENT_SHA_OFFSET]);
        hasher.update(&data[LITS_HEADER_LEN..]);
        if hasher.finalize().as_slice() != &data[CONTENT_SHA_OFFSET..LITS_HEADER_LEN] {
            return Err(LitsError::Checksum);
        }

        // Borné par `data.len()` d'après l'égalité de longueur ci-dessus.
        let pool = &data[LITS_HEADER_LEN + table_len as usize..];

        Ok(Self {
            data,
            entry_count,
            pool,
        })
    }

    /// Retourne `compat_id` (octets 24–55 du header).
    #[inline]
    pub fn compat_id(&self) -> &'a [u8] {
        &self.data[24..CONTENT_SHA_OFFSET]
    }

    /// Vrai si ce `.lits` a été produit avec le `.kald` de cet en-tête.
    /// L'en-tête doit provenir d'une validation complète.
    #[inline]
    pub fn matches(&self, header: &Header) -> bool {
        self.compat_id() == header.checksum
    }

    /// Retourne le `LitsEntry` pour `(feast_id, year)`, ou `None` si absent.
    ///
    /// Algorithme : recherche binaire sur `feast_id` → scan linéaire des tranches
    /// `[from, to]` pour trouver celle couvrant `year`.
    ///
    /// Complexité : O(log N + K), N = `entry_count`, K ≤ 10 (tranches par fête).
    pub fn get(&self, feast_id: u16, year: u16) -> Option<LitsEntry<'a>> {
        if self.entry_count == 0 {
            return None;
        }

        let n = self.entry_count as usize;

        // ── Recherche binaire sur feast_id ────────────────────────────────────
        let first = {
            let mut lo: usize = 0;
            let mut hi: usize = n;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let fid = self.read_feast_id(mid);
                if fid < feast_id {
                    lo = mid + 1;
                } else {
                    hi = mid;
                }
            }
            lo
        };

        if first >= n {
            return None;
        }

        // ── Scan linéaire des tranches [from, to] ────────────────────────────
        let mut idx = first;
        while idx < n {
            if self.read_feast_id(idx) != feast_id {
                break;
            }

            let from = self.read_from(idx);
            let to = self.read_to(idx);

            if year >= from && year <= to {
                let label_offset = self.read_label_offset(idx);
                let annotation_offset = self.read_annotation_offset(idx);

                let label = self.read_string(label_offset)?;
                let annotation = if annotation_offset == ANNOTATION_ABSENT {
                    None
                } else {
                    self.read_string(annotation_offset)
                };

                return Some(LitsEntry { label, annotation });
            }

            idx += 1;
        }

        None
    }

    // ── Accesseurs Entry Table (LE) ───────────────────────────────────────────

    #[inline]
    fn entry_base(&self, idx: usize) -> usize {
        LITS_HEADER_LEN + idx * ENTRY_STRIDE
    }

    #[inline]
    fn read_feast_id(&self, idx: usize) -> u16 {
        let b = self.entry_base(idx);
        u16::from_le_bytes([self.data[b], self.data[b + 1]])
    }

    #[inline]
    fn read_from(&self, idx: usize) -> u16 {
        let b = self.entry_base(idx) + 2;
        u16::from_le_bytes([self.data[b], self.data[b + 1]])
    }

    #[inline]
    fn read_to(&self, idx: usize) -> u16 {
        let b = self.entry_base(idx) + 4;
        u16::from_le_bytes([self.data[b], self.data[b + 1]])
    }

    #[inline]
    fn read_label_offset(&self, idx: usize) -> u32 {
        let b = self.entry_base(idx) + 6;
        u32::from_le_bytes([
            self.data[b],
            self.data[b + 1],
            self.data[b + 2],
            self.data[b + 3],
        ])
    }

    #[inline]
    fn read_annotation_offset(&self, idx: usize) -> u32 {
        let b = self.entry_base(idx) + 10;
        u32::from_le_bytes([
            self.data[b],
            self.data[b + 1],
            self.data[b + 2],
            self.data[b + 3],
        ])
    }

    /// Lit une chaîne UTF-8 null-terminée depuis le String Pool.
    /// `str_offset` est relatif au début du pool.
    #[inline]
    fn read_string(&self, str_offset: u32) -> Option<&'a str> {
        let slice = self.pool.get(usize::try_from(str_offset).ok()?..)?;
        let len = slice.iter().position(|&b| b == 0x00)?;

        core::str::from_utf8(&slice[..len]).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `.lits` v2 : une entrée (feast_id 7, 2026), sans annotation.
    fn make_lits() -> Vec<u8> {
        let mut buf = vec![0u8; 88 + 14];
        buf[0..4].copy_from_slice(b"LITS");
        buf[4..6].copy_from_slice(&2u16.to_le_bytes());
        buf[6..8].copy_from_slice(b"la");
        buf[12..16].copy_from_slice(&1u32.to_le_bytes());
        buf[16..20].copy_from_slice(&6u32.to_le_bytes());
        buf[24..56].fill(0xAB);
        buf[88..90].copy_from_slice(&7u16.to_le_bytes());
        buf[90..92].copy_from_slice(&2026u16.to_le_bytes());
        buf[92..94].copy_from_slice(&2026u16.to_le_bytes());
        buf[98..102].copy_from_slice(&u32::MAX.to_le_bytes());
        buf.extend_from_slice(b"label\0");
        reseal(&mut buf);
        buf
    }

    fn reseal(buf: &mut [u8]) {
        let mut h = Sha256::new();
        h.update(&buf[..56]);
        h.update(&buf[88..]);
        buf[56..88].copy_from_slice(&h.finalize());
    }

    fn error(buf: &[u8]) -> Option<LitsError> {
        LitsProvider::new(buf).err()
    }

    #[test]
    fn valid_file_is_read() {
        let buf = make_lits();
        let p = LitsProvider::new(&buf).unwrap();
        assert_eq!(p.compat_id(), &[0xAB; 32]);
        assert_eq!(p.get(7, 2026).unwrap().label, "label");
        assert!(p.get(8, 2026).is_none());
    }

    #[test]
    fn every_byte_is_covered() {
        let valid = make_lits();
        for off in 0..valid.len() {
            let mut buf = valid.clone();
            buf[off] ^= 0x01;
            assert!(error(&buf).is_some(), "octet {off}");
        }
    }

    #[test]
    fn exact_length_is_required() {
        let valid = make_lits();
        for len in 0..valid.len() {
            assert!(error(&valid[..len]).is_some(), "longueur {len}");
        }
        let mut long = valid;
        long.push(0);
        assert_eq!(error(&long), Some(LitsError::CorruptLayout));
    }

    #[test]
    fn huge_counts_do_not_overflow() {
        let mut buf = make_lits();
        buf[12..20].fill(0xFF);
        reseal(&mut buf);
        assert_eq!(error(&buf), Some(LitsError::CorruptLayout));
    }

    /// Contrôles de structure indépendants de l'empreinte (fichier rescellé).
    #[test]
    fn resealed_header_faults_are_rejected() {
        for (off, val) in [(20, 1), (23, 1), (6, 0), (9, b'x'), (6, b'/')] {
            let mut buf = make_lits();
            buf[off] = val;
            reseal(&mut buf);
            assert_eq!(error(&buf), Some(LitsError::CorruptLayout), "{off}={val}");
        }
    }

    #[test]
    fn previous_version_is_named() {
        let mut v1 = [0u8; 32];
        v1[0..4].copy_from_slice(b"LITS");
        v1[4] = 1;
        assert_eq!(error(&v1), Some(LitsError::UnsupportedVersion(1)));
    }

    /// Un offset hors pool ne peut ni déborder ni relire l'en-tête ou la table.
    #[test]
    fn out_of_pool_offset_yields_nothing() {
        for offset in [6u32, 1000, u32::MAX - 1, u32::MAX] {
            let mut buf = make_lits();
            buf[94..98].copy_from_slice(&offset.to_le_bytes());
            reseal(&mut buf);
            let p = LitsProvider::new(&buf).unwrap();
            assert!(p.get(7, 2026).is_none(), "{offset}");
        }
    }
}
