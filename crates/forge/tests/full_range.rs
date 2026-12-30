use liturgical_calendar_core::{
    entry::TimelineEntry,
    ffi::{KAL_ENGINE_OK, kal_read_entry, kal_validate_header},
};
use liturgical_calendar_forge::{
    compile_effective_with_i18n, composition::SourceId, sync_feast_registry_lock,
};
use std::{
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::OnceLock,
};

// ---------------------------------------------------------------------------
// Fixture mutualisée — compilation effective de `generale`, une seule fois
// ---------------------------------------------------------------------------

/// Slug de la célébration dont l'identifiant est résolu via la table globale.
const SLUG_IMMACULATI: &str = "immaculati_cordis_beatae_mariae_virginis";

struct FullRange {
    /// `.0` : utilisé par tous les tests sauf `full_range_deterministic` ;
    /// `.1` : second build indépendant pour le test de déterminisme SHA-256.
    kalds: (Vec<u8>, Vec<u8>),
    /// FeastID issus de la table globale (slug → id), jamais codés en dur.
    ids: std::collections::BTreeMap<String, u16>,
}

static FULL_RANGE: OnceLock<FullRange> = OnceLock::new();

fn kalds() -> &'static (Vec<u8>, Vec<u8>) {
    &full_range().kalds
}

fn full_range() -> &'static FullRange {
    FULL_RANGE.get_or_init(|| {
        let (kald1, ids) = build("build1");
        let (kald2, ids2) = build("build2");
        assert_eq!(ids, ids2, "FeastID non déterministes entre deux builds");
        FullRange {
            kalds: (kald1, kald2),
            ids,
        }
    })
}

/// Compile `generale` du corpus réel par le chemin effectif.
///
/// Le corpus n'est que lu. Le lock des FeastID et les `.lits` vivent dans un
/// répertoire temporaire neuf : aucun lock persistant du dépôt n'est touché.
fn build(name: &str) -> (Vec<u8>, std::collections::BTreeMap<String, u16>) {
    let rite_root: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/romanus")
        .canonicalize()
        .expect("corpus/romanus");
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("full_range")
        .join(name);
    if work.exists() {
        fs::remove_dir_all(&work).unwrap();
    }
    fs::create_dir_all(&work).unwrap();

    let table = sync_feast_registry_lock(&rite_root, &work.join("feast_registry.lock"))
        .expect("table globale des FeastID");
    let target = SourceId::generale();
    let registry = liturgical_calendar_forge::build_effective_registry(&rite_root, &target)
        .expect("registre effectif de generale");
    let ids = table.ids_for(&registry).expect("FeastID de generale");

    let kald_path = work.join("generale.kald");
    compile_effective_with_i18n(
        &rite_root,
        "romanus",
        &target,
        &ids,
        &kald_path,
        0,
        &work,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .expect("compilation effective de generale");
    (fs::read(&kald_path).unwrap(), ids)
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || (year % 400 == 0)
}

/// Lit la `TimelineEntry` pour `(year, doy)` — panique si le code de retour ≠ OK.
unsafe fn read_entry(kald: &[u8], year: u16, doy: u16) -> TimelineEntry {
    let mut e = TimelineEntry::zeroed();
    let rc = unsafe { kal_read_entry(kald.as_ptr(), kald.len(), year, doy, &mut e) };
    assert_eq!(
        rc, KAL_ENGINE_OK,
        "kal_read_entry({year}, {doy}) KO : code={rc}"
    );
    e
}

// ---------------------------------------------------------------------------
// 1. Validité du header sur la plage complète
// ---------------------------------------------------------------------------

#[test]
fn full_range_header_valid() {
    let kald = &kalds().0;
    let rc = unsafe { kal_validate_header(kald.as_ptr(), kald.len(), null_mut()) };
    assert_eq!(rc, KAL_ENGINE_OK);
}

// ---------------------------------------------------------------------------
// 2. Padding entries — doy=59 sur 431 années
// ---------------------------------------------------------------------------

/// Invariant : les primitives temporelles sont toujours écrites, même au 29 février
/// d'une année bissextile ; `primary_index` peut y valoir 0 sans fête.
/// La présence des primitives temporelles (semaine > 0, ou période de Carême,
/// dont les jours après les Cendres portent 0) est la garantie structurelle.
/// Le padding pur (non-bissextile) reste zéro absolu.
#[test]
fn full_range_padding_entries_correct() {
    let kald = &kalds().0;

    for year in 1969u16..=2399 {
        let is_leap = is_leap_year(year as i32);
        let e = unsafe { read_entry(kald, year, 59) };

        if is_leap {
            assert!(
                e.liturgical_week > 0 || (e.occurrence_flags >> 2) & 0x07 == 3,
                "year {year} (bissextile) : doy=59 doit porter ses primitives temporelles"
            );
        } else {
            // Padding pur — zéro absolu sur tous les champs.
            assert_eq!(
                e.primary_index, 0,
                "year {year} (non-bissextile) : doy=59 doit être un Padding Entry",
            );
            assert_eq!(
                e.liturgical_week, 0,
                "year {year} (non-bissextile) : doy=59 = padding pur, liturgical_week doit être 0",
            );
            assert_eq!(
                e.occurrence_flags, 0,
                "year {year} (non-bissextile) : doy=59 = padding pur, occurrence_flags doit être nul",
            );
        }
    }
}

// ---------------------------------------------------------------------------
// 3. Déterminisme SHA-256 — deux builds doivent produire un hash identique
// ---------------------------------------------------------------------------

/// En v7, le checksum SHA-256 est aux octets [64..96] du header.
#[test]
fn full_range_deterministic() {
    let (kald1, kald2) = kalds();
    assert_eq!(
        &kald1[64..96],
        &kald2[64..96],
        "SHA-256 (octets 64–95) doit être identique entre deux builds successifs"
    );
}

// ---------------------------------------------------------------------------
// 4. Saint Justin le 1er juin 2025 — relégation en secondary
// ---------------------------------------------------------------------------

/// Le 1er juin 2025 (doy=152), le 7e Dimanche de Pâques est prioritaire.
/// Saint Justin doit apparaître dans la liste secondary (secondary_count ≥ 1).
#[test]
fn full_range_iustini_june1_2025() {
    let kald = &kalds().0;
    let e = unsafe { read_entry(kald, 2025, 152) };
    assert!(
        e.secondary_count >= 1,
        "Saint Justin doit être en secondary le 1er juin 2025 (doy=152)"
    );
}

// ---------------------------------------------------------------------------
// 5. Triduum pascal 2025 — exactement 3 entrées Precedence 0
// ---------------------------------------------------------------------------

/// `kal_scan_flags` scanne la Timeline : pour chaque slot, résout le FeastEntry
/// et vérifie `FeastEntry.flags & flag_mask == flag_value`.
/// Masque : 0x000F (bits [3:0] = Precedence), valeur attendue : 0 (Triduum).
#[test]
fn full_range_triduum_2025_exactly_3_entries() {
    use liturgical_calendar_core::ffi::{KAL_ERR_BUF_TOO_SMALL, kal_scan_flags};

    let kald = &kalds().0;
    let mut indices = [0u32; 10];
    let mut count = 0u32;

    let rc = unsafe {
        kal_scan_flags(
            kald.as_ptr(),
            kald.len(),
            2025,
            2025,   // year_from, year_to
            0x000F, // flag_mask  : bits [3:0] = Precedence
            0,      // flag_value : Precedence 0 (Triduum)
            indices.as_mut_ptr(),
            10,
            &mut count,
        )
    };

    assert_ne!(
        rc, KAL_ERR_BUF_TOO_SMALL,
        "buffer trop petit — augmenter la capacité"
    );
    assert_eq!(rc, KAL_ENGINE_OK);
    assert_eq!(
        count, 3,
        "Triduum pascal 2025 = exactement 3 jours Precedence-0"
    );
}

// ---------------------------------------------------------------------------
// 6. Transfer de Ss. Petri et Pauli
// ---------------------------------------------------------------------------

/// En 1973 et 1984, Pâques = 22 avril. Le Sacré-Cœur (pascha+68) atterrit le 29 juin (doy=180).
/// La résolution de préséance transfère Ss. Petri et Pauli au 30 juin (doy=181).
#[test]
fn full_range_petri_et_pauli_transfer_easter_april22() {
    let kald = &kalds().0;

    // Référence : 1970, Pâques ≠ 22 avril → Ss. Petri et Pauli en doy=180 sans conflit.
    let e_ref = unsafe { read_entry(kald, 1970, 180) };
    assert_ne!(
        e_ref.primary_index, 0,
        "Référence 1970 doy=180 : Padding Entry inattendu"
    );
    let petri_et_pauli_ridx = e_ref.primary_index;

    for year in [1973u16, 1984] {
        let e_june29 = unsafe { read_entry(kald, year, 180) };
        assert_ne!(
            e_june29.primary_index, petri_et_pauli_ridx,
            "doy=180 (29 juin {year}) : Ss. Petri et Pauli ne doit pas être en primary"
        );

        let e_june30 = unsafe { read_entry(kald, year, 181) };
        assert_eq!(
            e_june30.primary_index, petri_et_pauli_ridx,
            "doy=181 (30 juin {year}) : Ss. Petri et Pauli doit être en primary (transfert)"
        );
    }
}

// ---------------------------------------------------------------------------
// 7. Fabiani et Sebastiani — même DOY, primary + secondary
// ---------------------------------------------------------------------------

/// S. Fabianus et S. Sebastianus tombent tous deux le 20 janvier (doy=19).
/// Invariants : primary_index ≠ 0, secondary_count ≥ 1,
/// aucun registry_index secondaire identique au primaire.
#[test]
fn full_range_fabiani_et_sebastiani_same_doy() {
    use liturgical_calendar_core::ffi::kal_read_secondary;

    let kald = &kalds().0;

    for year in [2025u16, 2026, 2030] {
        let e = unsafe { read_entry(kald, year, 19) };

        assert_ne!(
            e.primary_index, 0,
            "{year} doy=19 : Padding Entry — l'une des deux mémoires doit occuper le slot"
        );
        assert!(
            e.secondary_count >= 1,
            "{year} doy=19 : secondary_count={} — Fabiani ou Sebastiani doit être en secondary",
            e.secondary_count
        );

        let mut sec_indices = vec![0u16; e.secondary_count as usize];
        let rc = unsafe {
            kal_read_secondary(
                kald.as_ptr(),
                kald.len(),
                e.secondary_offset,
                e.secondary_count,
                sec_indices.as_mut_ptr(),
                e.secondary_count,
            )
        };
        assert_eq!(rc, KAL_ENGINE_OK, "kal_read_secondary KO — {year} doy=19");

        assert!(
            sec_indices.iter().all(|&ridx| ridx != e.primary_index),
            "{year} doy=19 : un registry_index secondaire est identique au primaire"
        );
    }
}

// ---------------------------------------------------------------------------
// 8. Dominica II per annum 2026 (DOY 17)
// ---------------------------------------------------------------------------

#[test]
fn full_range_dominica_ii_2026_segment_i() {
    let kald = &kalds().0;
    let e = unsafe { read_entry(kald, 2026, 17) };
    assert_ne!(
        e.primary_index, 0,
        "Dominica II 2026 absente du .kald (doy=17)"
    );
}

// ---------------------------------------------------------------------------
// 9. Non-régression — Mercredi des Cendres 2026
// ---------------------------------------------------------------------------

/// Mercredi des Cendres 2026 (DOY=48) doit être présent ; DOY=49 porte la férie
/// du jeudi après les Cendres.
#[test]
fn full_range_ash_wednesday_early_easter_2026() {
    let kald = &kalds().0;

    let e48 = unsafe { read_entry(kald, 2026, 48) };
    assert_ne!(
        e48.primary_index, 0,
        "Feria IV Cinerum absente du DOY 48 en 2026"
    );

    let e49 = unsafe { read_entry(kald, 2026, 49) };
    let mut feria = liturgical_calendar_core::entry::FeastEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    unsafe {
        liturgical_calendar_core::ffi::kal_read_feast(
            kald.as_ptr(),
            kald.len(),
            e49.primary_index,
            &mut feria,
        )
    };
    assert_eq!(feria.feast_id, full_range().ids["feria_v_post_cineres"]);
}

// ---------------------------------------------------------------------------
// 10. Non-régression — Immaculati Cordis : flags history 1996
// ---------------------------------------------------------------------------

/// Vérifie que les flags du FeastEntry d'Immaculati Cordis reflètent l'entrée
/// `history` de 1996 (precedence interne 9 = MemoriaeObligatoriaGenerales)
/// et non l'entrée 1969 gelée (precedence 11 = MemoriaeAdLibitum).
///
/// Régression couverte : le registre AOT gelait les flags à la première
/// insertion (année 1969), ignorant les entrées `history` ultérieures.
#[test]
fn full_range_immaculati_cordis_flags_post_1996() {
    // 9 juin 2029, sans autre mémoire obligatoire : l'entrée de 1996 donne 9.
    let flags = immaculati_flags(2029, 160);
    assert_eq!(
        flags & 0x000F,
        9,
        "history depuis 1996, et non l'entrée 1969"
    );

    // 13 juin 2026, avec saint Antoine : règle de 1998, les deux facultatives.
    let flags = immaculati_flags(2026, 164);
    assert_eq!(flags & 0x000F, 11);
    assert_eq!((flags >> 8) & 0x3, 1, "Alternativa");
}

/// `flags` d'Immaculati Cordis, principale ou secondaire du jour.
fn immaculati_flags(year: u16, doy: u16) -> u16 {
    use liturgical_calendar_core::ffi::{kal_read_feast, kal_read_secondary};

    let feast_id_immaculati: u16 = full_range().ids[SLUG_IMMACULATI];
    let kald = &kalds().0;
    let ptr = kald.as_ptr();
    let len = kald.len();

    let entry = unsafe { read_entry(kald, year, doy) };
    assert!(
        !entry.is_padding(),
        "DOY {doy} {year} : Padding Entry inattendu"
    );
    // Chercher Immaculati Cordis parmi primary + secondaries.
    let mut immaculati_flags: Option<u16> = None;

    // Vérifier primary
    let mut fe = liturgical_calendar_core::entry::FeastEntry::zeroed();
    unsafe { kal_read_feast(ptr, len, entry.primary_index, &mut fe) };
    if fe.feast_id == feast_id_immaculati {
        immaculati_flags = Some(fe.flags);
    }

    // Vérifier secondaries
    if immaculati_flags.is_none() && entry.secondary_count > 0 {
        let mut sec = vec![0u16; entry.secondary_count as usize];
        unsafe {
            kal_read_secondary(
                ptr,
                len,
                entry.secondary_offset,
                entry.secondary_count,
                sec.as_mut_ptr(),
                entry.secondary_count,
            );
        };
        for &ridx in &sec {
            let mut sf = liturgical_calendar_core::entry::FeastEntry::zeroed();
            unsafe { kal_read_feast(ptr, len, ridx, &mut sf) };
            if sf.feast_id == feast_id_immaculati {
                immaculati_flags = Some(sf.flags);
                break;
            }
        }
    }

    immaculati_flags.unwrap_or_else(|| panic!("Immaculati Cordis introuvable, {year} doy={doy}"))
}
