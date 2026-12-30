//! Interface C-ABI du Core — `no_std`, `no_alloc`.
//!
//! Toutes les fonctions sont `unsafe extern "C"`. L'appelant garantit la validité
//! des pointeurs et la durée de vie des buffers.
//!
//! Intégrité et lectures : [`kal_validate_header`] et [`kal_open_pair`] vérifient
//! le SHA-256 ; les lectures (`kal_read_*`, [`kal_scan_flags`]) ne refont que le
//! contrôle structurel O(1) de l'en-tête (`kal_validate_header_fast`), sans
//! SHA-256.
//!
//! Libellés : [`kal_open_pair`] valide une fois, [`kal_lits_get`] lit sans
//! revalider.
//!
//! Les corps de fonctions `unsafe` utilisent des blocs `unsafe {}` explicites
//! conformément à l'édition Rust 2024 (`unsafe_op_in_unsafe_fn`).

use crate::entry::{FeastEntry, TimelineEntry};
use crate::header::{Header, validate_header, validate_header_fast};
use crate::lits_provider::{KalLitsHandle, LitsProvider};

// ── Constantes publiques — surface ABI C ─────────────────────────────────────

/// Succès.
pub const KAL_ENGINE_OK: i32 = 0;
/// Pointeur null passé à une fonction FFI.
pub const KAL_ERR_NULL_PTR: i32 = -1;
/// Buffer trop court (< 96 octets pour un header valide).
pub const KAL_ERR_BUF_TOO_SMALL: i32 = -2;
/// Signature `b"KALD"` absente.
pub const KAL_ERR_MAGIC: i32 = -3;
/// Version du format incompatible avec cet Engine.
pub const KAL_ERR_VERSION: i32 = -4;
/// SHA-256 incorrect — données corrompues.
pub const KAL_ERR_CHECKSUM: i32 = -5;
/// Taille ou offsets du fichier incohérents avec l'header, ou
/// `entry_count` différent de `range × 366`.
pub const KAL_ERR_FILE_SIZE: i32 = -6;
/// `year`, `doy` ou `registry_index` hors plage.
pub const KAL_ERR_INDEX_OOB: i32 = -7;
/// Offset ou count hors des bornes du Secondary Pool.
pub const KAL_ERR_POOL_OOB: i32 = -8;
/// Réservé non nul : `header[34..36]` ou `header[60..64]` ; ou bit `[10]` /
/// `[15]` d'un `FeastEntry.flags` (ce dernier cas par `kal_validate_header` et
/// `kal_open_pair` seulement). Émis par `kal_validate_header_fast`,
/// `kal_validate_header` et par les lectures (`kal_read_*`, `kal_scan_flags`)
/// qui refont le contrôle structurel de l'en-tête.
pub const KAL_ERR_RESERVED: i32 = -9;
/// Discriminant de layout incompatible — dérive de schéma Forge / Engine.
pub const KAL_ERR_SCHEMA: i32 = -10;
/// Champ `rite` de l'en-tête mal formé.
pub const KAL_ERR_RITE: i32 = -11;

/// `kal_lits_get` : aucun libellé pour ce `(feast_id, year)`.
pub const KAL_LITS_ABSENT: i32 = 1;
/// Le `compat_id` du `.lits` n'est pas le checksum du `.kald` validé.
pub const KAL_ERR_COMPAT_MISMATCH: i32 = -22;
/// `.lits` trop court (< 88 octets).
pub const KAL_ERR_LITS_BUF_TOO_SMALL: i32 = -30;
/// Signature `b"LITS"` absente.
pub const KAL_ERR_LITS_MAGIC: i32 = -31;
/// Version `.lits` non supportée.
pub const KAL_ERR_LITS_VERSION: i32 = -32;
/// Longueur, octets réservés ou locale du `.lits` incohérents.
pub const KAL_ERR_LITS_LAYOUT: i32 = -33;
/// `content_sha256` incorrect.
pub const KAL_ERR_LITS_CHECKSUM: i32 = -34;
/// Entry Table ou String Pool invalide.
pub const KAL_ERR_LITS_CONTENT: i32 = -35;

// ── kal_validate_header ───────────────────────────────────────────────────────

/// Valide le header d'un buffer `.kald` v8.
///
/// `out_header` : si non-NULL, reçoit le `Header` parsé en cas de succès.
///
/// Reprend tous les contrôles de [`kal_validate_header_fast`] (dont la nullité
/// des octets réservés, `KAL_ERR_RESERVED`) puis vérifie le SHA-256 de
/// `header[0..64] ∥ data[96..]` (tout le fichier sauf l'emplacement du checksum).
///
/// # Safety
/// `buf` doit être valide pour `len` octets. `out_header` doit être valide ou NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_validate_header(
    buf: *const u8,
    len: usize,
    out_header: *mut Header,
) -> i32 {
    if buf.is_null() {
        return KAL_ERR_NULL_PTR;
    }

    let data = unsafe { core::slice::from_raw_parts(buf, len) };

    match validate_header(data) {
        Err(code) => code,
        Ok(header) => {
            if !out_header.is_null() {
                unsafe {
                    *out_header = header;
                }
            }
            KAL_ENGINE_OK
        }
    }
}

// ── kal_validate_header_fast ──────────────────────────────────────────────────

/// Valide les invariants structurels du header sans vérifier le SHA-256.
///
/// Les octets réservés `header[34..36]` et `header[60..64]` doivent être nuls,
/// sinon `KAL_ERR_RESERVED`.
///
/// # Safety
/// `buf` doit être valide pour `len` octets. `out_header` doit être valide ou NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_validate_header_fast(
    buf: *const u8,
    len: usize,
    out_header: *mut Header,
) -> i32 {
    if buf.is_null() {
        return KAL_ERR_NULL_PTR;
    }

    let data = unsafe { core::slice::from_raw_parts(buf, len) };

    match validate_header_fast(data) {
        Err(code) => code,
        Ok(header) => {
            if !out_header.is_null() {
                unsafe {
                    *out_header = header;
                }
            }
            KAL_ENGINE_OK
        }
    }
}

// ── kal_read_entry ────────────────────────────────────────────────────────────

/// Lit la `TimelineEntry` pour le slot `(year, doy)`.
///
/// `doy` : 0-based (0 = 1er janvier, 59 = Padding Feb29 hors bissextile, 365 = 31 déc).
/// Un slot `primary_index == 0` est une Padding Entry valide — pas une erreur.
/// Un jour réel sans principal (corpus sans identités fériales) porte néanmoins
/// `occurrence_flags[4:2]` (LiturgicalPeriod) et `liturgical_week`. Seul le slot 59
/// d'une année non bissextile est entièrement nul, sans signification.
///
/// # Safety
/// `buf` valide pour `len` octets. `out` non-NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_read_entry(
    buf: *const u8,
    len: usize,
    year: u16,
    doy: u16,
    out: *mut TimelineEntry,
) -> i32 {
    if buf.is_null() || out.is_null() {
        return KAL_ERR_NULL_PTR;
    }
    if doy > 365 {
        return KAL_ERR_INDEX_OOB;
    }

    let data = unsafe { core::slice::from_raw_parts(buf, len) };

    let header = match validate_header_fast(data) {
        Err(code) => return code,
        Ok(h) => h,
    };

    if year < header.epoch || year >= header.epoch.saturating_add(header.range) {
        return KAL_ERR_INDEX_OOB;
    }

    let slot = (year - header.epoch) as u64 * 366 + doy as u64;

    if slot >= header.entry_count as u64 {
        return KAL_ERR_INDEX_OOB;
    }

    let timeline_base = header.registry_offset as u64 + header.registry_count as u64 * 4;
    let byte_offset = timeline_base + slot * 8;

    if byte_offset + 8 > data.len() as u64 {
        return KAL_ERR_BUF_TOO_SMALL;
    }

    let s = &data[byte_offset as usize..byte_offset as usize + 8];

    // Layout `TimelineEntry` : bytes 0–1 primary_index, 2–3 secondary_offset,
    //             4 occurrence_flags, 5 secondary_count,
    //             6 liturgical_week, 7 _reserved.
    unsafe {
        *out = TimelineEntry {
            primary_index: u16::from_le_bytes([s[0], s[1]]),
            secondary_offset: u16::from_le_bytes([s[2], s[3]]),
            occurrence_flags: s[4],
            secondary_count: s[5],
            liturgical_week: s[6],
            _reserved: s[7],
        };
    }

    KAL_ENGINE_OK
}

// ── kal_read_feast ────────────────────────────────────────────────────────────

/// Lit le `FeastEntry` pour le `registry_index` donné.
///
/// `registry_index` : 1-based (valeurs valides : `1..=header.registry_count`).
/// `0` est le sentinel Padding — retourne `KAL_ERR_INDEX_OOB`.
///
/// # Safety
/// `buf` valide pour `len` octets. `out` non-NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_read_feast(
    buf: *const u8,
    len: usize,
    registry_index: u16,
    out: *mut FeastEntry,
) -> i32 {
    if buf.is_null() || out.is_null() {
        return KAL_ERR_NULL_PTR;
    }
    if registry_index == 0 {
        return KAL_ERR_INDEX_OOB;
    }

    let data = unsafe { core::slice::from_raw_parts(buf, len) };

    let header = match validate_header_fast(data) {
        Err(code) => return code,
        Ok(h) => h,
    };

    if registry_index as u32 > header.registry_count {
        return KAL_ERR_INDEX_OOB;
    }

    let byte_offset = header.registry_offset as u64 + (registry_index - 1) as u64 * 4;

    if byte_offset + 4 > data.len() as u64 {
        return KAL_ERR_BUF_TOO_SMALL;
    }

    let s = &data[byte_offset as usize..byte_offset as usize + 4];

    unsafe {
        *out = FeastEntry {
            feast_id: u16::from_le_bytes([s[0], s[1]]),
            flags: u16::from_le_bytes([s[2], s[3]]),
        };
    }

    KAL_ENGINE_OK
}

// ── kal_read_secondary ────────────────────────────────────────────────────────

/// Lit `count` registry_indices depuis le Secondary Pool.
///
/// # Safety
/// `buf` valide pour `len` octets. `out_indices` valide pour `capacity` u16.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_read_secondary(
    buf: *const u8,
    len: usize,
    secondary_offset: u16,
    count: u8,
    out_indices: *mut u16,
    capacity: u8,
) -> i32 {
    if buf.is_null() || out_indices.is_null() {
        return KAL_ERR_NULL_PTR;
    }
    if count == 0 {
        return KAL_ENGINE_OK;
    }
    if capacity < count {
        return KAL_ERR_BUF_TOO_SMALL;
    }

    let data = unsafe { core::slice::from_raw_parts(buf, len) };

    let header = match validate_header_fast(data) {
        Err(code) => return code,
        Ok(h) => h,
    };

    let pool_base = header.pool_offset as u64;
    let pool_end = pool_base + header.pool_size as u64;
    let entry_start = pool_base + secondary_offset as u64 * 2;
    let entry_end = entry_start + count as u64 * 2;

    if entry_end > pool_end || entry_end > data.len() as u64 {
        return KAL_ERR_POOL_OOB;
    }

    let out_slice = unsafe { core::slice::from_raw_parts_mut(out_indices, count as usize) };

    for (i, slot) in out_slice.iter_mut().enumerate().take(count as usize) {
        let off = (entry_start + i as u64 * 2) as usize;
        *slot = u16::from_le_bytes([data[off], data[off + 1]]);
    }

    KAL_ENGINE_OK
}

// ── kal_scan_flags ────────────────────────────────────────────────────────────

/// Scanne la Timeline pour la plage `[year_from, year_to]` et retourne les
/// slots dont `FeastEntry.flags & flag_mask == flag_value`.
///
/// Un slot sans célébration, ou dont `primary_index` dépasse `registry_count`,
/// est ignoré.
///
/// Seule la célébration **principale** est lue : un masque de disposition
/// (`0x0300`) ne trouve jamais une secondaire `Commemorabilis` ou `Omissa`,
/// accessible uniquement par le Secondary Pool.
///
/// # Safety
/// `buf` valide pour `len` octets. `out_count` non-NULL.
/// `out_indices` valide pour `out_capacity` u32 ou NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_scan_flags(
    buf: *const u8,
    len: usize,
    year_from: u16,
    year_to: u16,
    flag_mask: u16,
    flag_value: u16,
    out_indices: *mut u32,
    out_capacity: u32,
    out_count: *mut u32,
) -> i32 {
    if buf.is_null() || out_count.is_null() {
        return KAL_ERR_NULL_PTR;
    }

    let data = unsafe { core::slice::from_raw_parts(buf, len) };

    let header = match validate_header_fast(data) {
        Err(code) => return code,
        Ok(h) => h,
    };

    if year_from > year_to
        || year_from < header.epoch
        || year_to >= header.epoch.saturating_add(header.range)
    {
        return KAL_ERR_INDEX_OOB;
    }

    let registry_base = header.registry_offset as u64;
    let timeline_base = registry_base + header.registry_count as u64 * 4;

    let has_out = !out_indices.is_null();
    let mut count: u32 = 0;

    for y in year_from..=year_to {
        let year_offset = (y - header.epoch) as u64;

        for doy in 0u64..366 {
            let slot = year_offset * 366 + doy;
            if slot >= header.entry_count as u64 {
                break;
            }

            let tl_off = timeline_base + slot * 8;
            if tl_off + 2 > len as u64 {
                continue;
            }
            let primary_index =
                u16::from_le_bytes([data[tl_off as usize], data[tl_off as usize + 1]]);
            // 0 = aucune célébration ; au-delà du registre = référence invalide.
            if primary_index == 0 || u32::from(primary_index) > header.registry_count {
                continue;
            }

            let reg_off = registry_base + (primary_index - 1) as u64 * 4;
            if reg_off + 4 > len as u64 {
                continue;
            }
            let feast_flags =
                u16::from_le_bytes([data[reg_off as usize + 2], data[reg_off as usize + 3]]);

            if feast_flags & flag_mask == flag_value {
                if has_out && count < out_capacity {
                    unsafe {
                        *out_indices.add(count as usize) = slot as u32;
                    }
                }
                count += 1;
            }
        }
    }

    unsafe {
        *out_count = count;
    }

    if has_out && count > out_capacity {
        KAL_ERR_BUF_TOO_SMALL
    } else {
        KAL_ENGINE_OK
    }
}

// ── kal_open_pair ────────────────────────────────────────────────────────────

/// Valide un couple `.kald` / `.lits` et ouvre une poignée sur les libellés.
///
/// Ordre : validation complète du `.kald` (SHA-256 compris), validation
/// complète du `.lits`, puis égalité `compat_id` == checksum du `.kald`. Aucune
/// lecture ultérieure ne recalcule d'empreinte.
///
/// Toute erreur laisse `*out_handle` fermée et `*out_header` non écrit. Les
/// codes `KAL_ERR_*` de -2 à -11 désignent le `.kald`, ceux de -30 à -35 le
/// `.lits`, `KAL_ERR_COMPAT_MISMATCH` l'appariement.
///
/// # Safety
/// `kald` et `lits` valides pour leur longueur. `out_handle` non-NULL, aligné
/// et inscriptible. `out_header` inscriptible ou NULL. Tant que la poignée est
/// lue, le tampon `lits` doit rester vivant et immuable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_open_pair(
    kald: *const u8,
    kald_len: usize,
    lits: *const u8,
    lits_len: usize,
    out_header: *mut Header,
    out_handle: *mut KalLitsHandle,
) -> i32 {
    if out_handle.is_null() {
        return KAL_ERR_NULL_PTR;
    }
    unsafe { out_handle.write(KalLitsHandle::CLOSED) };
    if kald.is_null() || lits.is_null() {
        return KAL_ERR_NULL_PTR;
    }

    let kald = unsafe { core::slice::from_raw_parts(kald, kald_len) };
    let lits = unsafe { core::slice::from_raw_parts(lits, lits_len) };

    let header = match validate_header(kald) {
        Ok(h) => h,
        Err(code) => return code,
    };
    let provider = match LitsProvider::new(lits) {
        Ok(p) => p,
        Err(e) => return e.code(),
    };
    if !provider.matches(&header) {
        return KAL_ERR_COMPAT_MISMATCH;
    }

    unsafe {
        if !out_header.is_null() {
            out_header.write(header);
        }
        out_handle.write(provider.handle());
    }
    KAL_ENGINE_OK
}

// ── kal_lits_get ─────────────────────────────────────────────────────────────

/// Lit le libellé de `(feast_id, year)` à travers une poignée validée.
///
/// Retourne `KAL_ENGINE_OK` (trouvé), `KAL_LITS_ABSENT` (absent) ou un code
/// négatif (erreur). Les sorties pointent dans le tampon `.lits` (zero-copy,
/// sans `0x00` compté) ; elles sont nulles après tout autre retour que
/// `KAL_ENGINE_OK`, et `out_annotation_*` l'est aussi sans annotation.
///
/// Une poignée fermée retourne `KAL_ERR_NULL_PTR`.
///
/// # Safety
/// `handle` NULL ou pointant une [`KalLitsHandle`] écrite par ce Core, dont le
/// tampon est toujours vivant et immuable. `out_label_ptr` et `out_label_len`
/// inscriptibles ; `out_annotation_*` inscriptibles ou NULL.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kal_lits_get(
    handle: *const KalLitsHandle,
    feast_id: u16,
    year: u16,
    out_label_ptr: *mut *const u8,
    out_label_len: *mut usize,
    out_annotation_ptr: *mut *const u8,
    out_annotation_len: *mut usize,
) -> i32 {
    if handle.is_null() || out_label_ptr.is_null() || out_label_len.is_null() {
        return KAL_ERR_NULL_PTR;
    }
    let annotation_out = !out_annotation_ptr.is_null() && !out_annotation_len.is_null();
    unsafe {
        out_label_ptr.write(core::ptr::null());
        out_label_len.write(0);
        if annotation_out {
            out_annotation_ptr.write(core::ptr::null());
            out_annotation_len.write(0);
        }
    }

    let Some(table) = (unsafe { (*handle).table() }) else {
        return KAL_ERR_NULL_PTR;
    };
    let entry = match table.get(feast_id, year) {
        Ok(Some(entry)) => entry,
        Ok(None) => return KAL_LITS_ABSENT,
        Err(e) => return e.code(),
    };

    unsafe {
        out_label_ptr.write(entry.label.as_ptr());
        out_label_len.write(entry.label.len());
        if annotation_out && let Some(annotation) = entry.annotation {
            out_annotation_ptr.write(annotation.as_ptr());
            out_annotation_len.write(annotation.len());
        }
    }
    KAL_ENGINE_OK
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::TimelineEntry;
    use crate::header::tests::make_valid_kald;

    #[test]
    fn validate_null_buf() {
        let rc = unsafe { kal_validate_header(core::ptr::null(), 0, core::ptr::null_mut()) };
        assert_eq!(rc, KAL_ERR_NULL_PTR);
    }

    #[test]
    fn validate_ok_and_out_written() {
        let buf = make_valid_kald(3, 1);
        let mut h = unsafe { core::mem::zeroed::<Header>() };
        let rc = unsafe { kal_validate_header(buf.as_ptr(), buf.len(), &mut h) };
        assert_eq!(rc, KAL_ENGINE_OK);
        assert_eq!(h.registry_count, 3);
        assert_eq!(h.entry_count, 366);
    }

    #[test]
    fn err_reserved_code_is_stable_abi_value() {
        assert_eq!(KAL_ERR_RESERVED, -9);
        assert_eq!(crate::header::ERR_RESERVED, KAL_ERR_RESERVED);
    }

    /// Octet réservé non nul : `-9` par les deux fonctions C, `out_header`
    /// non écrit, et les lectures (contrôle structurel) refusent aussi.
    macro_rules! reserved_ffi_test {
        ($name:ident, $off:expr) => {
            #[test]
            fn $name() {
                let valid = make_valid_kald(1, 1);
                let mut h = unsafe { core::mem::zeroed::<Header>() };
                assert_eq!(
                    unsafe { kal_validate_header_fast(valid.as_ptr(), valid.len(), &mut h) },
                    KAL_ENGINE_OK
                );
                assert_eq!(
                    unsafe { kal_validate_header(valid.as_ptr(), valid.len(), &mut h) },
                    KAL_ENGINE_OK
                );

                let mut buf = valid.clone();
                buf[$off] = 0x01;
                let mut out = unsafe { core::mem::zeroed::<Header>() };
                let fast = unsafe { kal_validate_header_fast(buf.as_ptr(), buf.len(), &mut out) };
                assert_eq!(fast, KAL_ERR_RESERVED);
                let full = unsafe { kal_validate_header(buf.as_ptr(), buf.len(), &mut out) };
                assert_eq!(full, KAL_ERR_RESERVED);
                assert_eq!(out.magic, [0; 4], "out_header non écrit en cas d'erreur");

                let mut e = TimelineEntry::zeroed();
                let rc = unsafe { kal_read_entry(buf.as_ptr(), buf.len(), 1969, 0, &mut e) };
                assert_eq!(rc, KAL_ERR_RESERVED);
            }
        };
    }

    reserved_ffi_test!(ffi_reserved_byte_34_returns_err_reserved, 34);
    reserved_ffi_test!(ffi_reserved_byte_35_returns_err_reserved, 35);
    reserved_ffi_test!(ffi_reserved_byte_60_returns_err_reserved, 60);
    reserved_ffi_test!(ffi_reserved_byte_61_returns_err_reserved, 61);
    reserved_ffi_test!(ffi_reserved_byte_62_returns_err_reserved, 62);
    reserved_ffi_test!(ffi_reserved_byte_63_returns_err_reserved, 63);

    #[test]
    fn read_entry_padding_slot() {
        let buf = make_valid_kald(1, 1);
        let mut e = TimelineEntry::zeroed();
        let rc = unsafe { kal_read_entry(buf.as_ptr(), buf.len(), 1969, 0, &mut e) };
        assert_eq!(rc, KAL_ENGINE_OK);
        assert!(e.is_padding());
    }

    #[test]
    fn read_entry_doy_out_of_range() {
        let buf = make_valid_kald(0, 1);
        let mut e = TimelineEntry::zeroed();
        let rc = unsafe { kal_read_entry(buf.as_ptr(), buf.len(), 1969, 366, &mut e) };
        assert_eq!(rc, KAL_ERR_INDEX_OOB);
    }

    #[test]
    fn read_entry_year_out_of_range() {
        let buf = make_valid_kald(0, 1);
        let mut e = TimelineEntry::zeroed();
        let rc = unsafe { kal_read_entry(buf.as_ptr(), buf.len(), 1900, 0, &mut e) };
        assert_eq!(rc, KAL_ERR_INDEX_OOB);
    }

    #[test]
    fn read_feast_sentinel_zero() {
        use crate::entry::FeastEntry;
        let buf = make_valid_kald(2, 0);
        let mut fe = FeastEntry::zeroed();
        let rc = unsafe { kal_read_feast(buf.as_ptr(), buf.len(), 0, &mut fe) };
        assert_eq!(rc, KAL_ERR_INDEX_OOB);
    }

    #[test]
    fn read_feast_out_of_bounds() {
        use crate::entry::FeastEntry;
        let buf = make_valid_kald(2, 0);
        let mut fe = FeastEntry::zeroed();
        let rc = unsafe { kal_read_feast(buf.as_ptr(), buf.len(), 3, &mut fe) };
        assert_eq!(rc, KAL_ERR_INDEX_OOB);
    }

    #[test]
    fn reads_reject_header_with_altered_range() {
        let mut buf = make_valid_kald(1, 1);
        buf[10..12].copy_from_slice(&2u16.to_le_bytes());
        let mut e = TimelineEntry::zeroed();
        let rc = unsafe { kal_read_entry(buf.as_ptr(), buf.len(), 1969, 0, &mut e) };
        assert_eq!(rc, KAL_ERR_FILE_SIZE);
    }

    /// Registre de 3 entrées (`flags` = 1, 2, 1) et une année de Timeline.
    /// Slot 0 sans célébration, slots 1 à 3 valides (index 1, 2, 3 = dernier),
    /// slots 4 à 6 hors registre.
    ///
    /// Les `secondary_offset` des slots 0 et 3 valent 1 : ils occupent la place
    /// où les index 4 et 10 liraient des `flags` au-delà du registre.
    fn scan_fixture() -> Vec<u8> {
        const TIMELINE: usize = 96 + 3 * 4;
        let mut buf = make_valid_kald(3, 1);
        for (i, flags) in [1u16, 2, 1].into_iter().enumerate() {
            buf[98 + i * 4..100 + i * 4].copy_from_slice(&flags.to_le_bytes());
        }
        for (slot, index) in [0u16, 1, 2, 3, 4, 10, u16::MAX].into_iter().enumerate() {
            let at = TIMELINE + slot * 8;
            buf[at..at + 2].copy_from_slice(&index.to_le_bytes());
        }
        for slot in [0, 3] {
            buf[TIMELINE + slot * 8 + 2] = 1;
        }
        buf
    }

    fn scan(buf: &[u8], mask: u16, value: u16) -> Vec<u32> {
        let mut out = [0u32; 366];
        let mut count = 0u32;
        let rc = unsafe {
            kal_scan_flags(
                buf.as_ptr(),
                buf.len(),
                1969,
                1969,
                mask,
                value,
                out.as_mut_ptr(),
                366,
                &mut count,
            )
        };
        assert_eq!(rc, KAL_ENGINE_OK);
        out[..count as usize].to_vec()
    }

    #[test]
    fn scan_skips_empty_and_out_of_registry_indices() {
        // Masque nul : toute référence valide correspond, et elles seules.
        assert_eq!(scan(&scan_fixture(), 0, 0), [1, 2, 3]);
    }

    #[test]
    fn scan_never_matches_bytes_outside_the_registry() {
        let buf = scan_fixture();
        assert_eq!(scan(&buf, u16::MAX, 1), [1, 3]);
        assert_eq!(scan(&buf, u16::MAX, 2), [2]);
    }

    #[test]
    fn read_secondary_zero_count_ok() {
        let buf = make_valid_kald(0, 0);
        let mut out = [0u16; 4];
        let rc = unsafe { kal_read_secondary(buf.as_ptr(), buf.len(), 0, 0, out.as_mut_ptr(), 4) };
        assert_eq!(rc, KAL_ENGINE_OK);
    }

    #[test]
    fn read_secondary_capacity_insufficient() {
        let buf = make_valid_kald(0, 0);
        let mut out = [0u16; 1];
        let rc = unsafe { kal_read_secondary(buf.as_ptr(), buf.len(), 0, 3, out.as_mut_ptr(), 1) };
        assert_eq!(rc, KAL_ERR_BUF_TOO_SMALL);
    }

    // ── kal_open_pair / kal_lits_get ─────────────────────────────────────────

    use crate::header::tests::reseal as reseal_kald;

    /// Couple valide : une entrée (feast_id 7, 2026) annotée.
    fn make_pair() -> (Vec<u8>, Vec<u8>) {
        let kald = make_valid_kald(1, 1);
        let mut lits = vec![0u8; 88 + 14];
        lits[0..4].copy_from_slice(b"LITS");
        lits[4] = 2;
        lits[6..8].copy_from_slice(b"la");
        lits[12] = 1;
        lits[16] = 11;
        lits[24..56].copy_from_slice(&kald[64..96]);
        lits[88] = 7;
        lits[90..92].copy_from_slice(&2026u16.to_le_bytes());
        lits[92..94].copy_from_slice(&2026u16.to_le_bytes());
        lits[98] = 6; // annotation
        lits.extend_from_slice(b"label\0note\0");
        reseal_lits(&mut lits);
        (kald, lits)
    }

    fn reseal_lits(buf: &mut [u8]) {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        h.update(&buf[..56]);
        h.update(&buf[88..]);
        buf[56..88].copy_from_slice(&h.finalize());
    }

    fn open(kald: &[u8], lits: &[u8], handle: &mut KalLitsHandle) -> i32 {
        unsafe {
            kal_open_pair(
                kald.as_ptr(),
                kald.len(),
                lits.as_ptr(),
                lits.len(),
                core::ptr::null_mut(),
                handle,
            )
        }
    }

    /// (code, label, annotation)
    fn lits_get(handle: &KalLitsHandle, id: u16, year: u16) -> (i32, String, String) {
        let stale = b"stale".as_ptr();
        let (mut lp, mut ll, mut ap, mut al) = (stale, 5usize, stale, 5usize);
        let rc = unsafe { kal_lits_get(handle, id, year, &mut lp, &mut ll, &mut ap, &mut al) };
        let text = |p: *const u8, len: usize| {
            if p.is_null() {
                assert_eq!(len, 0);
                return String::new();
            }
            let bytes = unsafe { core::slice::from_raw_parts(p, len) };
            String::from_utf8(bytes.to_vec()).unwrap()
        };
        (rc, text(lp, ll), text(ap, al))
    }

    #[test]
    fn open_pair_then_read_found_and_absent() {
        let (kald, lits) = make_pair();
        let mut handle = KalLitsHandle::CLOSED;
        let mut header = unsafe { core::mem::zeroed::<Header>() };
        let rc = unsafe {
            kal_open_pair(
                kald.as_ptr(),
                kald.len(),
                lits.as_ptr(),
                lits.len(),
                &mut header,
                &mut handle,
            )
        };
        assert_eq!(rc, KAL_ENGINE_OK);
        assert_eq!(header.checksum, kald[64..96]);
        assert_eq!(
            lits_get(&handle, 7, 2026),
            (KAL_ENGINE_OK, "label".into(), "note".into())
        );
        assert_eq!(
            lits_get(&handle, 7, 2027),
            (KAL_LITS_ABSENT, String::new(), String::new())
        );
        assert_eq!(lits_get(&handle, 8, 2026).0, KAL_LITS_ABSENT);
    }

    #[test]
    fn open_pair_failures_close_the_handle() {
        let (kald, lits) = make_pair();

        let mut bad_kald = kald.clone();
        bad_kald[96] ^= 1;
        let mut bad_lits = lits.clone();
        *bad_lits.last_mut().unwrap() ^= 1;
        let mut bad_content = lits.clone();
        bad_content[94] = 1; // offset au milieu d'une chaîne
        reseal_lits(&mut bad_content);
        let mut other_kald = kald.clone();
        other_kald[32] ^= 1;
        reseal_kald(&mut other_kald);

        for (k, l, expected) in [
            (&bad_kald, &lits, KAL_ERR_CHECKSUM),
            (&kald, &bad_lits, KAL_ERR_LITS_CHECKSUM),
            (&kald, &bad_content, KAL_ERR_LITS_CONTENT),
            (&other_kald, &lits, KAL_ERR_COMPAT_MISMATCH),
        ] {
            let mut handle = KalLitsHandle::CLOSED;
            assert_eq!(open(&kald, &lits, &mut handle), KAL_ENGINE_OK);
            assert_eq!(open(k, l, &mut handle), expected);
            assert_eq!(lits_get(&handle, 7, 2026).0, KAL_ERR_NULL_PTR, "{expected}");
        }
    }

    #[test]
    fn open_pair_and_get_reject_null_pointers() {
        let (kald, lits) = make_pair();
        let null = core::ptr::null_mut::<Header>();
        let mut handle = KalLitsHandle::CLOSED;
        let rc = unsafe {
            kal_open_pair(
                kald.as_ptr(),
                kald.len(),
                core::ptr::null(),
                0,
                null,
                &mut handle,
            )
        };
        assert_eq!(rc, KAL_ERR_NULL_PTR);
        let rc = unsafe {
            kal_open_pair(
                kald.as_ptr(),
                kald.len(),
                lits.as_ptr(),
                lits.len(),
                null,
                core::ptr::null_mut(),
            )
        };
        assert_eq!(rc, KAL_ERR_NULL_PTR);

        assert_eq!(open(&kald, &lits, &mut handle), KAL_ENGINE_OK);
        let (mut p, mut n) = (core::ptr::null(), 0usize);
        let none = core::ptr::null_mut();
        let rc = unsafe {
            kal_lits_get(
                core::ptr::null(),
                7,
                2026,
                &mut p,
                &mut n,
                none,
                core::ptr::null_mut(),
            )
        };
        assert_eq!(rc, KAL_ERR_NULL_PTR);
        // Annotation non demandée.
        let rc = unsafe {
            kal_lits_get(
                &handle,
                7,
                2026,
                &mut p,
                &mut n,
                none,
                core::ptr::null_mut(),
            )
        };
        assert_eq!((rc, n), (KAL_ENGINE_OK, 5));
    }

    /// Preuve d'absence de revalidation : après l'ouverture, un octet de
    /// l'empreinte puis d'un libellé sont modifiés (violation volontaire du
    /// contrat d'immuabilité) sans que la lecture ne recalcule quoi que ce soit.
    #[test]
    fn reads_do_not_rehash() {
        let (kald, mut lits) = make_pair();
        let mut handle = KalLitsHandle::CLOSED;
        let base = lits.as_mut_ptr();
        let rc = unsafe {
            kal_open_pair(
                kald.as_ptr(),
                kald.len(),
                base,
                lits.len(),
                core::ptr::null_mut(),
                &mut handle,
            )
        };
        assert_eq!(rc, KAL_ENGINE_OK);
        unsafe {
            *base.add(56) ^= 1;
            *base.add(88 + 14) = b'L';
        }
        assert_eq!(lits_get(&handle, 7, 2026).1, "Label");
        // Une chaîne devenue non UTF-8 est une erreur, pas une absence.
        unsafe { *base.add(88 + 14) = 0xFF };
        assert_eq!(lits_get(&handle, 7, 2026).0, KAL_ERR_LITS_CONTENT);
    }
}
