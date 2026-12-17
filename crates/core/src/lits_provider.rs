//! `LitsProvider` — Projecteur zero-copy sur un buffer `.lits` validé.
//!
//! Ce module appartient au crate `liturgical_calendar_core`.
//! Contraintes : `no_std`, `no_alloc` — aucune allocation, aucune copie.
//!
//! # Protocole d'accès
//!
//! 1. Le client charge le buffer `.lits` (responsabilité client).
//! 2. `LitsProvider::new` le valide **entièrement** (structure, empreinte,
//!    Entry Table, String Pool) en O(taille du fichier) ; le client vérifie
//!    l'appariement avec le `.kald` validé via `LitsProvider::matches`.
//! 3. `LitsProvider::get` : O(log N), sans recalcul d'empreinte.
//!
//! # Poignée C-ABI
//!
//! `LitsProvider::handle` produit une `KalLitsHandle`, lue par
//! `kal_lits_get`. La poignée n'emporte aucune durée
//! de vie : elle meurt avec le tampon dont elle est issue.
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
//!
//! ## Invariants établis par la validation
//!
//! - entrées strictement ordonnées par `(feast_id, from)` ;
//! - `from <= to`, sans chevauchement pour un même `feast_id` ;
//! - String Pool UTF-8, terminé par `0x00` s'il n'est pas vide ;
//! - chaque offset désigne le début d'une chaîne du pool ; seul
//!   `annotation_offset` admet la sentinelle `0xFFFF_FFFF`.

use sha2::{Digest, Sha256};

use crate::ffi;
use crate::header::Header;

/// Taille de l'en-tête `.lits`.
pub const LITS_HEADER_LEN: usize = 88;

/// Début du champ `content_sha256`.
const CONTENT_SHA_OFFSET: usize = 56;

/// Sentinelle inscrite par la Forge quand aucune annotation n'est définie.
const ANNOTATION_ABSENT: u32 = u32::MAX;

/// Stride d'une entrée Entry Table en octets.
const ENTRY_STRIDE: usize = 14;

/// Erreurs de validation ou de lecture d'un `.lits`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
    /// String Pool non UTF-8 ou non terminé par `0x00`.
    InvalidPool,
    /// Entrées non strictement ordonnées par `(feast_id, from)`.
    InvalidOrder,
    /// Intervalle inversé (`from > to`).
    InvalidInterval,
    /// Deux intervalles d'un même `feast_id` se chevauchent.
    Overlap,
    /// Offset hors du pool ou ne désignant pas le début d'une chaîne.
    InvalidOffset,
}

impl LitsError {
    /// Code C-ABI `KAL_ERR_LITS_*` correspondant.
    ///
    /// Les défauts de contenu (pool, ordre, intervalles, offsets) partagent
    /// `KAL_ERR_LITS_CONTENT`.
    pub const fn code(self) -> i32 {
        match self {
            Self::BufferTooShort => ffi::KAL_ERR_LITS_BUF_TOO_SMALL,
            Self::InvalidMagic => ffi::KAL_ERR_LITS_MAGIC,
            Self::UnsupportedVersion(_) => ffi::KAL_ERR_LITS_VERSION,
            Self::CorruptLayout => ffi::KAL_ERR_LITS_LAYOUT,
            Self::Checksum => ffi::KAL_ERR_LITS_CHECKSUM,
            Self::InvalidPool
            | Self::InvalidOrder
            | Self::InvalidInterval
            | Self::Overlap
            | Self::InvalidOffset => ffi::KAL_ERR_LITS_CONTENT,
        }
    }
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

/// Entry Table et String Pool d'un `.lits` validé.
#[derive(Clone, Copy)]
pub(crate) struct Table<'a> {
    entries: &'a [[u8; ENTRY_STRIDE]],
    /// Les offsets lus n'indexent que cette tranche.
    pool: &'a [u8],
}

#[inline]
fn feast_id_of(e: &[u8; ENTRY_STRIDE]) -> u16 {
    u16::from_le_bytes([e[0], e[1]])
}
#[inline]
fn from_of(e: &[u8; ENTRY_STRIDE]) -> u16 {
    u16::from_le_bytes([e[2], e[3]])
}
#[inline]
fn to_of(e: &[u8; ENTRY_STRIDE]) -> u16 {
    u16::from_le_bytes([e[4], e[5]])
}
#[inline]
fn label_offset_of(e: &[u8; ENTRY_STRIDE]) -> u32 {
    u32::from_le_bytes([e[6], e[7], e[8], e[9]])
}
#[inline]
fn annotation_offset_of(e: &[u8; ENTRY_STRIDE]) -> u32 {
    u32::from_le_bytes([e[10], e[11], e[12], e[13]])
}

impl<'a> Table<'a> {
    /// Contrôle le pool puis les entrées, en une passe chacun.
    fn validate(&self) -> Result<(), LitsError> {
        // `0x00` n'apparaît dans aucune séquence UTF-8 multi-octets : valider le
        // pool entier valide chacune de ses chaînes.
        if self.pool.last().is_some_and(|&b| b != 0) || core::str::from_utf8(self.pool).is_err() {
            return Err(LitsError::InvalidPool);
        }

        let starts_string = |offset: u32| {
            usize::try_from(offset)
                .is_ok_and(|at| at < self.pool.len() && (at == 0 || self.pool[at - 1] == 0))
        };

        let mut previous: Option<(u16, u16, u16)> = None;
        for entry in self.entries {
            let (feast_id, from, to) = (feast_id_of(entry), from_of(entry), to_of(entry));
            if from > to {
                return Err(LitsError::InvalidInterval);
            }
            if let Some((prev_id, prev_from, prev_to)) = previous {
                if (feast_id, from) <= (prev_id, prev_from) {
                    return Err(LitsError::InvalidOrder);
                }
                if feast_id == prev_id && from <= prev_to {
                    return Err(LitsError::Overlap);
                }
            }
            previous = Some((feast_id, from, to));

            let annotation = annotation_offset_of(entry);
            if !starts_string(label_offset_of(entry))
                || (annotation != ANNOTATION_ABSENT && !starts_string(annotation))
            {
                return Err(LitsError::InvalidOffset);
            }
        }
        Ok(())
    }

    /// Recherche l'unique tranche couvrant `(feast_id, year)` — O(log N).
    pub(crate) fn get(&self, feast_id: u16, year: u16) -> Result<Option<LitsEntry<'a>>, LitsError> {
        // Ordre strict et absence de chevauchement : seule la dernière entrée
        // `(id, from) <= (feast_id, year)` peut couvrir l'année.
        let after = self
            .entries
            .partition_point(|e| (feast_id_of(e), from_of(e)) <= (feast_id, year));
        let Some(entry) = after.checked_sub(1).and_then(|i| self.entries.get(i)) else {
            return Ok(None);
        };
        if feast_id_of(entry) != feast_id || year > to_of(entry) {
            return Ok(None);
        }

        let label = self.string(label_offset_of(entry))?;
        let annotation = match annotation_offset_of(entry) {
            ANNOTATION_ABSENT => None,
            offset => Some(self.string(offset)?),
        };
        Ok(Some(LitsEntry { label, annotation }))
    }

    /// Chaîne null-terminée à `offset`, empruntée au pool.
    ///
    /// Ne peut échouer après validation tant que le tampon reste immuable. Le
    /// contrôle borné à la chaîne lue garantit qu'une violation de ce contrat
    /// par un hôte C ou WASM produit une erreur, pas un comportement indéfini
    /// sur `&str`.
    fn string(&self, offset: u32) -> Result<&'a str, LitsError> {
        let rest = usize::try_from(offset)
            .ok()
            .and_then(|at| self.pool.get(at..))
            .ok_or(LitsError::InvalidOffset)?;
        let len = rest
            .iter()
            .position(|&b| b == 0)
            .ok_or(LitsError::InvalidPool)?;
        core::str::from_utf8(&rest[..len]).map_err(|_| LitsError::InvalidPool)
    }
}

/// Poignée C-ABI sur un `.lits` validé — 4 mots machine, champs opaques.
///
/// Seul [`LitsProvider::handle`] (et [`kal_open_pair`](crate::ffi::kal_open_pair))
/// produit une poignée ouverte. Elle désigne le tampon sans l'emprunter :
/// l'hôte doit garder ce tampon vivant et immuable tant que la poignée est lue,
/// et l'abandonner avec lui.
#[repr(C)]
#[derive(Debug)]
pub struct KalLitsHandle {
    entries: *const u8,
    entry_count: usize,
    pool: *const u8,
    pool_len: usize,
}

const _: () = assert!(core::mem::size_of::<KalLitsHandle>() == 4 * core::mem::size_of::<usize>());

impl KalLitsHandle {
    /// Poignée fermée : toute lecture retourne `KAL_ERR_NULL_PTR`.
    pub const CLOSED: Self = Self {
        entries: core::ptr::null(),
        entry_count: 0,
        pool: core::ptr::null(),
        pool_len: 0,
    };

    /// # Safety
    /// Le tampon dont la poignée est issue est vivant et immuable pendant `'h`.
    pub(crate) unsafe fn table<'h>(&self) -> Option<Table<'h>> {
        if self.entries.is_null() || self.pool.is_null() {
            return None;
        }
        // SAFETY : une poignée ouverte vient de `handle()`, qui y inscrit deux
        // tranches d'un tampon validé ; leur vie relève de l'appelant.
        unsafe {
            Some(Table {
                entries: core::slice::from_raw_parts(
                    self.entries.cast::<[u8; ENTRY_STRIDE]>(),
                    self.entry_count,
                ),
                pool: core::slice::from_raw_parts(self.pool, self.pool_len),
            })
        }
    }
}

/// Projecteur de mémoire sur un buffer `.lits` fourni par l'appelant.
///
/// Zéro allocation. Zéro copie. Un `LitsProvider` n'existe que si son tampon a
/// passé la validation complète ; l'emprunt `'a` le garde vivant et immuable.
pub struct LitsProvider<'a> {
    compat_id: &'a [u8],
    table: Table<'a>,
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
    /// Valide entièrement `data` et construit le projecteur.
    ///
    /// Valide : magic, version, octets réservés, locale, longueur exacte,
    /// `content_sha256`, puis les invariants du String Pool et de l'Entry Table
    /// — **O(taille du fichier)**, sans allocation. Ne valide pas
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
        let (entry_table, pool) = data[LITS_HEADER_LEN..].split_at(table_len as usize);
        let (entries, _) = entry_table.as_chunks::<ENTRY_STRIDE>();
        let table = Table { entries, pool };
        table.validate()?;

        Ok(Self {
            compat_id: &data[24..CONTENT_SHA_OFFSET],
            table,
        })
    }

    /// Retourne `compat_id` (octets 24–55 du header).
    #[inline]
    pub fn compat_id(&self) -> &'a [u8] {
        self.compat_id
    }

    /// Vrai si ce `.lits` a été produit avec le `.kald` de cet en-tête.
    /// L'en-tête doit provenir d'une validation complète.
    #[inline]
    pub fn matches(&self, header: &Header) -> bool {
        self.compat_id == header.checksum
    }

    /// Libellé de `(feast_id, year)` — O(log N), sans recalcul d'empreinte.
    ///
    /// `Ok(None)` : absence réelle dans un fichier validé. Une anomalie de
    /// lecture est une erreur, jamais une absence.
    #[inline]
    pub fn get(&self, feast_id: u16, year: u16) -> Result<Option<LitsEntry<'a>>, LitsError> {
        self.table.get(feast_id, year)
    }

    /// Poignée C-ABI sur ce projecteur validé.
    ///
    /// La lire est `unsafe` : le tampon doit rester vivant et immuable.
    pub fn handle(&self) -> KalLitsHandle {
        KalLitsHandle {
            entries: self.table.entries.as_ptr().cast::<u8>(),
            entry_count: self.table.entries.len(),
            pool: self.table.pool.as_ptr(),
            pool_len: self.table.pool.len(),
        }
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
        assert_eq!(p.get(7, 2026).unwrap().unwrap().label, "label");
        for (id, year) in [(8, 2026), (6, 2026), (7, 2025), (7, 2027)] {
            assert_eq!(p.get(id, year), Ok(None), "{id} {year}");
        }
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

    type Entry = (u16, u16, u16, u32, u32);

    /// `.lits` v2 scellé à partir d'entrées et d'un pool arbitraires.
    fn build(entries: &[Entry], pool: &[u8]) -> Vec<u8> {
        let mut buf = vec![0u8; 88];
        buf[0..4].copy_from_slice(b"LITS");
        buf[4..6].copy_from_slice(&2u16.to_le_bytes());
        buf[6..8].copy_from_slice(b"la");
        buf[12..16].copy_from_slice(&(entries.len() as u32).to_le_bytes());
        buf[16..20].copy_from_slice(&(pool.len() as u32).to_le_bytes());
        for &(id, from, to, label, annotation) in entries {
            for v in [id, from, to] {
                buf.extend_from_slice(&v.to_le_bytes());
            }
            for v in [label, annotation] {
                buf.extend_from_slice(&v.to_le_bytes());
            }
        }
        buf.extend_from_slice(pool);
        reseal(&mut buf);
        buf
    }

    const NONE: u32 = u32::MAX;

    #[test]
    fn invalid_offsets_are_rejected() {
        // Pool « ab\0cd\0 » : débuts de chaîne 0 et 3 uniquement.
        let pool = b"ab\0cd\0";
        for ok in [(0, NONE), (3, 0), (0, 3)] {
            let buf = build(&[(1, 2000, 2000, ok.0, ok.1)], pool);
            assert!(error(&buf).is_none(), "{ok:?}");
        }
        for bad in [1, 2, 4, 5, 6, 1000, u32::MAX - 1] {
            for (label, annotation) in [(bad, NONE), (0, bad)] {
                let buf = build(&[(1, 2000, 2000, label, annotation)], pool);
                assert_eq!(error(&buf), Some(LitsError::InvalidOffset), "{bad}");
            }
        }
        // La sentinelle n'est admise que pour l'annotation.
        let buf = build(&[(1, 2000, 2000, NONE, NONE)], pool);
        assert_eq!(error(&buf), Some(LitsError::InvalidOffset));
        let buf = build(&[(1, 2000, 2000, 0, NONE)], b"");
        assert_eq!(error(&buf), Some(LitsError::InvalidOffset));
    }

    #[test]
    fn invalid_pool_is_rejected_even_when_unreferenced() {
        for pool in [&b"a"[..], b"a\0b", b"a\0\xff\0", b"\xc3\0\xa9\0"] {
            let buf = build(&[], pool);
            assert_eq!(error(&buf), Some(LitsError::InvalidPool), "{pool:?}");
        }
        assert!(error(&build(&[], b"")).is_none());
    }

    #[test]
    fn entry_order_and_intervals_are_enforced() {
        let e = |id, from, to| (id, from, to, 0, NONE);
        let check = |entries: &[Entry]| error(&build(entries, b"x\0"));

        assert_eq!(
            check(&[e(1, 2000, 2010), e(1, 2011, 2011), e(2, 1969, 2399)]),
            None
        );
        assert_eq!(
            check(&[e(2, 2000, 2000), e(1, 2000, 2000)]),
            Some(LitsError::InvalidOrder)
        );
        assert_eq!(
            check(&[e(1, 2011, 2012), e(1, 2000, 2001)]),
            Some(LitsError::InvalidOrder)
        );
        assert_eq!(
            check(&[e(1, 2000, 2000), e(1, 2000, 2000)]),
            Some(LitsError::InvalidOrder)
        );
        assert_eq!(check(&[e(1, 2001, 2000)]), Some(LitsError::InvalidInterval));
        assert_eq!(
            check(&[e(1, 2000, 2010), e(1, 2010, 2020)]),
            Some(LitsError::Overlap)
        );
        assert_eq!(
            check(&[e(1, 2000, 2399), e(1, 2100, 2100)]),
            Some(LitsError::Overlap)
        );
    }

    #[test]
    fn lookup_selects_the_covering_interval() {
        let pool = b"a\0b\0c\0";
        let buf = build(
            &[
                (1, 2000, 2001, 0, NONE),
                (1, 2005, 2005, 2, 4),
                (3, 1969, 2399, 4, NONE),
            ],
            pool,
        );
        let p = LitsProvider::new(&buf).unwrap();
        let label = |id, year| p.get(id, year).unwrap().map(|e| e.label);
        assert_eq!(label(1, 1999), None);
        assert_eq!(label(1, 2001), Some("a"));
        assert_eq!(label(1, 2003), None);
        assert_eq!(label(1, 2005), Some("b"));
        assert_eq!(label(2, 2005), None);
        assert_eq!(label(3, 2399), Some("c"));
        assert_eq!(label(0, 2000), None);
        assert_eq!(label(u16::MAX, u16::MAX), None);
    }

    /// Les chaînes retournées pointent dans le tampon.
    #[test]
    fn strings_are_borrowed_from_the_buffer() {
        let buf = build(&[(1, 2000, 2000, 0, 2)], b"a\0b\0");
        let p = LitsProvider::new(&buf).unwrap();
        let entry = p.get(1, 2000).unwrap().unwrap();
        let pool = 88 + 14;
        assert_eq!(entry.label.as_ptr(), buf[pool..].as_ptr());
        assert_eq!(entry.annotation.unwrap().as_ptr(), buf[pool + 2..].as_ptr());
    }
}
