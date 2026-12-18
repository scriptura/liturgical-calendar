//! Étape 6 — Binary Packing : sérialisation `.lits` v2.
//!
//! Invariants garantis ici :
//!   - Endianness Little-Endian canonique (to_le_bytes) — cross-platform.
//!   - Entry Table triée par (feast_id ASC, from ASC) — BTreeMap garantit l'ordre.
//!   - String Pool UTF-8, chaînes null-terminées (0x00), offsets depuis le début du pool.
//!   - Pool à 88 + entry_count × 14 (pas de padding inter-sections).
//!   - compat_id = checksum complet du `.kald` compagnon.
//!   - content_sha256 = SHA-256(header[0..56] ∥ table ∥ pool).
//!   - annotation_offset = 0xFFFF_FFFF si aucune annotation (sentinelle O(1) côté Engine).

use std::{
    io::{BufWriter, Write},
    path::Path,
};

use liturgical_calendar_core::lits_provider::LITS_HEADER_LEN;
use sha2::{Digest, Sha256};

use crate::{
    error::{ForgeError, ParseError},
    i18n::LabelTable,
};

/// Capacité du champ `lang` de l'en-tête (octets UTF-8).
const LANG_FIELD_BYTES: usize = 6;

/// Un nom de locale doit tenir en entier dans le champ `lang` : aucune
/// troncature.
pub(crate) fn validate_locale(locale: &str) -> Result<(), ParseError> {
    let octets = locale.len();
    if octets > LANG_FIELD_BYTES {
        return Err(ParseError::LocaleNameTooLong {
            locale: locale.to_owned(),
            octets,
        });
    }
    Ok(())
}

/// Sentinelle inscrite dans `annotation_offset` quand aucune annotation n'est définie.
/// L'Engine teste `offset == ANNOTATION_ABSENT` avant tout accès au pool.
const ANNOTATION_ABSENT: u32 = u32::MAX;

/// Produit un fichier `.lits` pour une langue donnée.
///
/// # Paramètres
///
/// * `path`          — chemin de destination.
/// * `table`         — `LabelTable` complète (toutes langues) ; filtrée ici par `lang`.
/// * `lang`          — locale compilée (≤ 6 octets), ex: `"la"`, `"fr_FR"`.
/// * `compat_id`     — checksum du `.kald` compagnon.
///
/// # Layout binaire
///
/// ```text
/// Header     :  88 octets
/// Entry Table:  entry_count × 14 octets
/// String Pool:  pool_size octets (UTF-8 null-terminé)
/// ```
///
/// ## Header (88 octets)
///
/// | Offset | Champ          | Type     | Valeur                            |
/// |--------|----------------|----------|-----------------------------------|
/// |  0.. 4 | magic          | [u8; 4]  | b"LITS"                           |
/// |  4.. 6 | version        | u16 LE   | 2                                 |
/// |  6..12 | locale         | [u8; 6]  | `[A-Za-z0-9_-]`, zero-padded      |
/// | 12..16 | entry_count    | u32 LE   |                                   |
/// | 16..20 | pool_size      | u32 LE   |                                   |
/// | 20..24 | réservé        |          | nul                               |
/// | 24..56 | compat_id      | [u8; 32] |                                   |
/// | 56..88 | content_sha256 | [u8; 32] | SHA-256(data[0..56] ∥ data[88..]) |
///
/// ## Entry Table (14 octets / entrée)
///
/// | Offset | Champ              | Type   | Note                        |
/// |--------|--------------------|--------|-----------------------------|
/// |  0.. 2 | feast_id           | u16 LE |                             |
/// |  2.. 4 | from               | u16 LE |                             |
/// |  4.. 6 | to                 | u16 LE |                             |
/// |  6..10 | label_offset       | u32 LE | offset depuis début pool    |
/// | 10..14 | annotation_offset  | u32 LE | 0xFFFF_FFFF si absent      |
pub(crate) fn write_lits(
    path: &Path,
    table: &LabelTable,
    lang: &str,
    compat_id: &[u8; 32],
) -> Result<(), ForgeError> {
    // Défense en profondeur : le contrôle principal a lieu à la découverte des
    // locales (`i18n::load_epoch_dicts`). Rien n'est créé en cas d'échec.
    validate_locale(lang)?;

    // ── Collecte des entrées pour cette langue ────────────────────────────────
    // BTreeMap garantit feast_id ASC puis from ASC — conforme §9.2.

    let entries: Vec<(u16, u16, u16, &crate::i18n::ResolvedLabel)> = table
        .iter()
        .filter(|((_, _, _, l), _)| l.as_str() == lang)
        .map(|((feast_id, from, to, _), resolved)| (*feast_id, *from, *to, resolved))
        .collect();

    let too_large = |section| ForgeError::ArtifactTooLarge { section };
    let entry_count = u32::try_from(entries.len()).map_err(|_| too_large("Entry Table .lits"))?;

    // ── Construction du String Pool ───────────────────────────────────────────
    // Labels et annotations interleaved, null-terminés.
    // `ANNOTATION_ABSENT` (0xFFFF_FFFF) si annotation absente — aucun octet pool.

    let mut pool: Vec<u8> = Vec::new();
    let mut label_offsets: Vec<u32> = Vec::with_capacity(entries.len());
    let mut annotation_offsets: Vec<u32> = Vec::with_capacity(entries.len());

    for (_, _, _, resolved) in &entries {
        // label — toujours présent
        label_offsets.push(u32::try_from(pool.len()).map_err(|_| too_large("String Pool"))?);
        pool.extend_from_slice(resolved.label.as_bytes());
        pool.push(0x00);

        // annotation — sentinelle si absente
        match &resolved.annotation {
            Some(ann) => {
                let offset = u32::try_from(pool.len()).map_err(|_| too_large("String Pool"))?;
                // La sentinelle d'absence n'est pas un offset.
                if offset == ANNOTATION_ABSENT {
                    return Err(too_large("String Pool"));
                }
                annotation_offsets.push(offset);
                pool.extend_from_slice(ann.as_bytes());
                pool.push(0x00);
            }
            None => annotation_offsets.push(ANNOTATION_ABSENT),
        }
    }

    let pool_size = u32::try_from(pool.len()).map_err(|_| too_large("String Pool"))?;

    // ── Entry Table (14 octets / entrée) ─────────────────────────────────────

    let mut entry_table: Vec<u8> = Vec::with_capacity(entries.len() * 14);

    for ((feast_id, from, to, _), (label_off, ann_off)) in entries
        .iter()
        .zip(label_offsets.iter().zip(annotation_offsets.iter()))
    {
        entry_table.extend_from_slice(&feast_id.to_le_bytes());
        entry_table.extend_from_slice(&from.to_le_bytes());
        entry_table.extend_from_slice(&to.to_le_bytes());
        entry_table.extend_from_slice(&label_off.to_le_bytes());
        entry_table.extend_from_slice(&ann_off.to_le_bytes());
    }

    debug_assert_eq!(
        entry_table.len(),
        entries.len() * 14,
        "Entry Table : taille calculée incohérente"
    );

    // ── Header (88 octets) ────────────────────────────────────────────────────

    let mut header = [0u8; LITS_HEADER_LEN];
    header[0..4].copy_from_slice(b"LITS");
    header[4..6].copy_from_slice(&2u16.to_le_bytes());
    header[6..6 + lang.len()].copy_from_slice(lang.as_bytes());
    header[12..16].copy_from_slice(&entry_count.to_le_bytes());
    header[16..20].copy_from_slice(&pool_size.to_le_bytes());
    header[24..56].copy_from_slice(compat_id);

    let mut hasher = Sha256::new();
    hasher.update(&header[..56]);
    hasher.update(&entry_table);
    hasher.update(&pool);
    header[56..88].copy_from_slice(&hasher.finalize());

    // ── Assemblage et écriture ────────────────────────────────────────────────

    let file = std::fs::File::create(path).map_err(ForgeError::Io)?;
    let mut w = BufWriter::new(file);

    w.write_all(&header).map_err(ForgeError::Io)?;
    w.write_all(&entry_table).map_err(ForgeError::Io)?;
    w.write_all(&pool).map_err(ForgeError::Io)?;
    w.flush().map_err(ForgeError::Io)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Le writer refuse lui-même un nom trop long, sans créer de fichier, et
    /// écrit en entier un nom qui tient.
    #[test]
    fn writer_rejects_long_locale_without_creating_a_file() {
        let dir = std::env::temp_dir().join(format!("lits_writer_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let table = LabelTable::new();

        for (lang, octets) in [("abcdefg", 7), ("abcde\u{e9}", 7)] {
            let path = dir.join(format!("{lang}.lits"));
            let err = write_lits(&path, &table, lang, &[0; 32]).unwrap_err();
            assert!(
                matches!(
                    &err,
                    ForgeError::Parse(ParseError::LocaleNameTooLong { locale, octets: o })
                        if locale == lang && *o == octets
                ),
                "{err:?}"
            );
            assert!(!path.exists(), "{lang}");
        }

        for (lang, field) in [("abcdef", b"abcdef"), ("la", b"la\0\0\0\0")] {
            let path = dir.join(format!("{lang}.lits"));
            write_lits(&path, &table, lang, &[0; 32]).unwrap();
            assert_eq!(&std::fs::read(&path).unwrap()[6..12], field);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
