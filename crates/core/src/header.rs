use core::mem::size_of;
use sha2::{Digest, Sha256};

/// Header binaire du format `.kald` v6 — 80 octets, little-endian.
///
/// Layout :
/// ```text
/// [0..4]   magic                b"KALD"
/// [4..6]   version              u16 = 6
/// [6..8]   variant_id           u16
/// [8..10]  epoch                u16
/// [10..12] range                u16
/// [12..16] entry_count          u32  — slots Timeline (= range × 366)
/// [16..20] pool_offset          u32  — offset absolu du Secondary Pool
/// [20..24] pool_size            u32  — taille en octets
/// [24..28] registry_offset      u32  — offset absolu du Feast Registry (= 80)
/// [28..32] registry_count       u32  — nombre d'entrées FeastEntry
/// [32..34] feast_id_base        u16  — métadonnée diagnostique
/// [34..36] _reserved            u16  — doit être nul
/// [36..68] checksum             [u8; 32] — SHA-256(Registry ∥ Timeline ∥ Pool)
/// [68..76] layout_discriminant  [u8; 8]
/// [76..80] _reserved2           [u8; 4] — doit être nul
/// ```
///
/// **Octets réservés.** Les six octets `[34..36]` et `[76..80]` n'ont aucune
/// sémantique en v6 et **doivent valoir zéro** : le writer les écrit à zéro, et
/// `validate_header_fast` comme `validate_header` rejettent toute valeur non
/// nulle avec `KAL_ERR_RESERVED` (−9). Ils sont hors du SHA-256 (qui ne couvre
/// que le payload) ; la version étant comparée strictement, une évolution qui
/// leur donnerait un sens exigerait une nouvelle version du format.
#[allow(missing_docs)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(C)]
pub struct Header {
    pub magic: [u8; 4],
    pub version: u16,
    pub variant_id: u16,
    pub epoch: u16,
    pub range: u16,
    pub entry_count: u32,
    pub pool_offset: u32,
    pub pool_size: u32,
    pub registry_offset: u32,
    pub registry_count: u32,
    pub feast_id_base: u16,
    pub _reserved: u16,
    pub checksum: [u8; 32],
    pub layout_discriminant: [u8; 8],
    pub _reserved2: [u8; 4],
}

const _: () = assert!(size_of::<Header>() == 80);

// ── Codes d'erreur internes ──────────────────────────────────────────────────

pub(crate) const ERR_BUF_TOO_SMALL: i32 = -2;
pub(crate) const ERR_MAGIC: i32 = -3;
pub(crate) const ERR_VERSION: i32 = -4;
pub(crate) const ERR_CHECKSUM: i32 = -5;
pub(crate) const ERR_FILE_SIZE: i32 = -6;
/// Octet réservé de l'en-tête non nul (`[34..36]` ou `[76..80]`).
pub(crate) const ERR_RESERVED: i32 = -9;
pub(crate) const ERR_SCHEMA: i32 = -10;

/// Valide les invariants structurels du header — **O(1), sans SHA-256**.
///
/// Ordre des contrôles : taille, magic, version, offsets/taille,
/// `entry_count == range × 366` (`ERR_FILE_SIZE`), discriminant de layout, puis
/// nullité des octets réservés `[34..36]` et `[76..80]` (`ERR_RESERVED`). Les octets réservés sont lus dans le buffer avant la
/// construction du `Header` : la structure retournée reflète le contenu réel.
pub(crate) fn validate_header_fast(data: &[u8]) -> Result<Header, i32> {
    if data.len() < 80 {
        return Err(ERR_BUF_TOO_SMALL);
    }

    let magic = [data[0], data[1], data[2], data[3]];
    let version = u16::from_le_bytes([data[4], data[5]]);
    let variant_id = u16::from_le_bytes([data[6], data[7]]);
    let epoch = u16::from_le_bytes([data[8], data[9]]);
    let range = u16::from_le_bytes([data[10], data[11]]);
    let entry_count = u32::from_le_bytes([data[12], data[13], data[14], data[15]]);
    let pool_offset = u32::from_le_bytes([data[16], data[17], data[18], data[19]]);
    let pool_size = u32::from_le_bytes([data[20], data[21], data[22], data[23]]);
    let registry_offset = u32::from_le_bytes([data[24], data[25], data[26], data[27]]);
    let registry_count = u32::from_le_bytes([data[28], data[29], data[30], data[31]]);
    let feast_id_base = u16::from_le_bytes([data[32], data[33]]);
    let reserved = u16::from_le_bytes([data[34], data[35]]);

    let mut checksum = [0u8; 32];
    checksum.copy_from_slice(&data[36..68]);

    let stored_discriminant = u64::from_le_bytes([
        data[68], data[69], data[70], data[71], data[72], data[73], data[74], data[75],
    ]);
    let reserved2 = [data[76], data[77], data[78], data[79]];

    if magic != *b"KALD" {
        return Err(ERR_MAGIC);
    }
    if version != crate::entry::KALD_FORMAT_VERSION {
        return Err(ERR_VERSION);
    }

    let registry_size = (registry_count as u64) * 4;
    let timeline_size = (entry_count as u64) * 8;
    let expected_pool_offset = 80u64 + registry_size + timeline_size;
    let expected_len = expected_pool_offset + pool_size as u64;

    if registry_offset != 80 {
        return Err(ERR_FILE_SIZE);
    }
    if pool_offset as u64 != expected_pool_offset {
        return Err(ERR_FILE_SIZE);
    }
    if data.len() as u64 != expected_len {
        return Err(ERR_FILE_SIZE);
    }
    // Chaque année couverte occupe 366 slots. `epoch` reste non recoupable.
    if u64::from(entry_count) != u64::from(range) * 366 {
        return Err(ERR_FILE_SIZE);
    }

    if stored_discriminant != crate::entry::LAYOUT_DISCRIMINANT {
        return Err(ERR_SCHEMA);
    }

    if reserved != 0 || reserved2 != [0u8; 4] {
        return Err(ERR_RESERVED);
    }

    Ok(Header {
        magic,
        version,
        variant_id,
        epoch,
        range,
        entry_count,
        pool_offset,
        pool_size,
        registry_offset,
        registry_count,
        feast_id_base,
        _reserved: reserved,
        checksum,
        layout_discriminant: stored_discriminant.to_le_bytes(),
        _reserved2: reserved2,
    })
}

/// Valide le header + intégrité SHA-256 — **O(payload_size)**.
pub(crate) fn validate_header(data: &[u8]) -> Result<Header, i32> {
    let header = validate_header_fast(data)?;

    let mut hasher = Sha256::new();
    hasher.update(&data[80..]);
    let computed = hasher.finalize();
    if computed.as_slice() != header.checksum {
        return Err(ERR_CHECKSUM);
    }

    Ok(header)
}

// ── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    /// Construit un buffer `.kald` valide pour la version courante (`KALD_FORMAT_VERSION`).
    ///
    /// Renommé de `make_valid_kald_v5` en v6 : la version est désormais dynamique
    /// via `crate::entry::KALD_FORMAT_VERSION` — aucun hardcode.
    pub(crate) fn make_valid_kald(n_registry: u32, range: u16) -> Vec<u8> {
        let n_entries = u32::from(range) * 366;
        let registry_size = n_registry as usize * 4;
        let timeline_size = n_entries as usize * 8;
        let total = 80 + registry_size + timeline_size;
        let pool_offset = 80u32 + n_registry * 4 + n_entries * 8;

        let payload = vec![0u8; registry_size + timeline_size];
        let checksum = {
            let mut h = Sha256::new();
            h.update(&payload);
            h.finalize()
        };

        let mut buf = vec![0u8; total];
        buf[0..4].copy_from_slice(b"KALD");
        buf[4..6].copy_from_slice(&crate::entry::KALD_FORMAT_VERSION.to_le_bytes());
        buf[8..10].copy_from_slice(&1969u16.to_le_bytes());
        buf[10..12].copy_from_slice(&range.to_le_bytes());
        buf[12..16].copy_from_slice(&n_entries.to_le_bytes());
        buf[16..20].copy_from_slice(&pool_offset.to_le_bytes());
        buf[24..28].copy_from_slice(&80u32.to_le_bytes());
        buf[28..32].copy_from_slice(&n_registry.to_le_bytes());
        buf[36..68].copy_from_slice(checksum.as_slice());
        buf[68..76].copy_from_slice(&crate::entry::LAYOUT_DISCRIMINANT.to_le_bytes());
        buf[80..].copy_from_slice(&payload);
        buf
    }

    #[test]
    fn fast_accepts_corrupt_checksum() {
        let mut buf = make_valid_kald(2, 1);
        buf[80] = 0xFF;
        assert!(
            validate_header_fast(&buf).is_ok(),
            "validate_header_fast ne doit pas vérifier le SHA-256"
        );
        assert_eq!(validate_header(&buf), Err(ERR_CHECKSUM));
    }

    #[test]
    fn layout_header_size() {
        assert_eq!(size_of::<Header>(), 80);
    }

    #[test]
    fn valid_header_ok() {
        assert!(validate_header(&make_valid_kald(4, 2)).is_ok());
    }

    #[test]
    fn err_buf_too_small() {
        assert_eq!(validate_header(&[0u8; 79]), Err(ERR_BUF_TOO_SMALL));
    }

    #[test]
    fn err_magic() {
        let mut buf = make_valid_kald(0, 0);
        buf[0] = b'X';
        assert_eq!(validate_header(&buf), Err(ERR_MAGIC));
    }

    #[test]
    fn err_version() {
        let mut buf = make_valid_kald(0, 0);
        buf[4] = 4;
        assert_eq!(validate_header(&buf), Err(ERR_VERSION));
    }

    #[test]
    fn err_schema() {
        let mut buf = make_valid_kald(0, 0);
        buf[68] ^= 0xFF;
        assert_eq!(validate_header(&buf), Err(ERR_SCHEMA));
    }

    #[test]
    fn err_checksum() {
        let mut buf = make_valid_kald(2, 1);
        buf[80] = 0xFF;
        assert_eq!(validate_header(&buf), Err(ERR_CHECKSUM));
    }

    // ── Octets réservés : [34..36] et [76..80] doivent valoir zéro ──────────

    /// Les deux validateurs rejettent avec `ERR_RESERVED` un buffer valide dont
    /// seul l'octet `$off` est modifié (`$val`), et l'acceptent tant qu'il vaut 0.
    macro_rules! reserved_byte_test {
        ($name:ident, $off:expr) => {
            #[test]
            fn $name() {
                let valid = make_valid_kald(2, 1);
                assert_eq!(valid[$off], 0, "le writer de référence écrit 0");
                assert!(validate_header_fast(&valid).is_ok());
                assert!(validate_header(&valid).is_ok());

                for val in [0x01u8, 0x80, 0xFF] {
                    let mut buf = valid.clone();
                    buf[$off] = val;
                    let changed = buf.iter().zip(&valid).filter(|(a, b)| a != b).count();
                    assert_eq!(changed, 1, "un seul octet modifié");
                    assert_eq!(
                        validate_header_fast(&buf),
                        Err(ERR_RESERVED),
                        "fast, val={val:#x}"
                    );
                    assert_eq!(
                        validate_header(&buf),
                        Err(ERR_RESERVED),
                        "full, val={val:#x}"
                    );
                }
            }
        };
    }

    reserved_byte_test!(reserved_byte_34_nonzero_rejected, 34);
    reserved_byte_test!(reserved_byte_35_nonzero_rejected, 35);
    reserved_byte_test!(reserved_byte_76_nonzero_rejected, 76);
    reserved_byte_test!(reserved_byte_77_nonzero_rejected, 77);
    reserved_byte_test!(reserved_byte_78_nonzero_rejected, 78);
    reserved_byte_test!(reserved_byte_79_nonzero_rejected, 79);

    #[test]
    fn reserved_bytes_all_zero_accepted_and_reflected() {
        let buf = make_valid_kald(3, 1);
        assert!(buf[34..36].iter().chain(&buf[76..80]).all(|&b| b == 0));
        let h = validate_header(&buf).unwrap();
        assert_eq!(h._reserved, 0);
        assert_eq!(h._reserved2, [0; 4]);
        assert_eq!(validate_header_fast(&buf).unwrap(), h);
    }

    #[test]
    fn reserved_check_precedes_sha256_in_full_validation() {
        // La validation complète hérite du contrôle structurel : un octet
        // réservé non nul est signalé avant tout calcul de SHA-256.
        let mut buf = make_valid_kald(2, 1);
        buf[34] = 1;
        buf[80] = 0xFF; // payload corrompu : checksum invalide aussi
        assert_eq!(validate_header(&buf), Err(ERR_RESERVED));
        // Avec les octets réservés nuls, le SHA-256 reste contrôlé.
        buf[34] = 0;
        assert_eq!(validate_header(&buf), Err(ERR_CHECKSUM));
    }

    // ── Couverture : entry_count == range × 366 ─────────────────────────────

    fn assert_file_size_rejected(buf: &[u8]) {
        assert_eq!(validate_header_fast(buf), Err(ERR_FILE_SIZE));
        assert_eq!(validate_header(buf), Err(ERR_FILE_SIZE));
    }

    #[test]
    fn coverage_accepted_for_any_consistent_range() {
        for range in [0u16, 1, 2, 7, 431, 500] {
            let buf = make_valid_kald(0, range);
            let h = validate_header(&buf).unwrap();
            assert_eq!(h.range, range);
            assert_eq!(h.entry_count, u32::from(range) * 366);
        }
    }

    #[test]
    fn coverage_rejects_altered_range() {
        for altered in [0u16, 1, 3, 431, u16::MAX] {
            let mut buf = make_valid_kald(1, 2);
            buf[10..12].copy_from_slice(&altered.to_le_bytes());
            assert_file_size_rejected(&buf);
        }
    }

    /// `entry_count` et offsets cohérents avec la taille du fichier, mais pas
    /// avec `range` : une entrée de trop, puis une de moins.
    #[test]
    fn coverage_rejects_entry_count_off_by_one() {
        for n_entries in [365u32, 367] {
            let mut buf = make_valid_kald(0, 1);
            let len = 80 + n_entries as usize * 8;
            buf.resize(len, 0);
            buf[12..16].copy_from_slice(&n_entries.to_le_bytes());
            buf[16..20].copy_from_slice(&(len as u32).to_le_bytes());
            assert_file_size_rejected(&buf);
        }
    }

    #[test]
    fn header_fields_roundtrip() {
        let buf = make_valid_kald(10, 1);
        let h = validate_header(&buf).unwrap();
        assert_eq!(h.registry_count, 10);
        assert_eq!(h.entry_count, 366);
        assert_eq!(h.registry_offset, 80);
        assert_eq!(h.pool_offset, 80 + 10 * 4 + 366 * 8);
    }
}
