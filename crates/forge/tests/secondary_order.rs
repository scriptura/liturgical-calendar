//! Ordre canonique des célébrations secondaires dans le `.kald` (ADR-012) :
//! précédence, classe, spécificité décroissante, slug.
//!
//! L'oracle recalcule cette clé à partir du `.kald` relu par la FFI du Core
//! (précédence d'élection) et du registre effectif (classe, spécificité), sans
//! passer par le code de résolution. Corpus réel en lecture seule ; locks et
//! artefacts sous `CARGO_TARGET_TMPDIR`.

use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::{FeastEntry, Nature, TimelineEntry, ffi};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    FeastRegistry, MONTH_STARTS, build_effective_registry, compile_effective_with_i18n,
    sync_feast_registry_lock,
};

struct Compiled {
    kald: Vec<u8>,
    /// Nom de fichier → contenu.
    lits: BTreeMap<String, Vec<u8>>,
    registry: FeastRegistry,
    slugs: BTreeMap<u16, String>,
}

fn compile(target: &str, run: &str) -> Compiled {
    let rite_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/romanus")
        .canonicalize()
        .expect("corpus/romanus");
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("secondary_order")
        .join(target.replace('/', "_"))
        .join(run);
    if work.exists() {
        fs::remove_dir_all(&work).unwrap();
    }
    let lits_dir = work.join("lits");
    fs::create_dir_all(&lits_dir).unwrap();

    let table = sync_feast_registry_lock(&rite_root, &work.join("feast_registry.lock")).unwrap();
    let source = SourceId::parse(target).unwrap();
    let registry = build_effective_registry(&rite_root, &source).unwrap();
    let ids = table.ids_for(&registry).unwrap();
    let kald_path = work.join("target.kald");
    compile_effective_with_i18n(
        &rite_root,
        "romanus",
        &source,
        &ids,
        &kald_path,
        0,
        &lits_dir,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .unwrap();

    let lits = fs::read_dir(&lits_dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            (name, fs::read(e.path()).unwrap())
        })
        .collect();

    Compiled {
        kald: fs::read(&kald_path).unwrap(),
        lits,
        registry,
        slugs: ids.into_iter().map(|(s, i)| (i, s)).collect(),
    }
}

fn entry(kald: &[u8], year: u16, doy: u16) -> TimelineEntry {
    let mut e = TimelineEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, doy, &mut e) };
    assert_eq!(rc, 0, "lecture {year}/{doy}");
    e
}

fn feast(kald: &[u8], index: u16) -> FeastEntry {
    let mut f = FeastEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc = unsafe { ffi::kal_read_feast(kald.as_ptr(), kald.len(), index, &mut f) };
    assert_eq!(rc, 0);
    f
}

fn secondaries(kald: &[u8], e: &TimelineEntry) -> Vec<u16> {
    let mut indices = vec![0u16; e.secondary_count as usize];
    if e.secondary_count > 0 {
        // SAFETY : `indices` a exactement `secondary_count` éléments.
        let rc = unsafe {
            ffi::kal_read_secondary(
                kald.as_ptr(),
                kald.len(),
                e.secondary_offset,
                e.secondary_count,
                indices.as_mut_ptr(),
                e.secondary_count,
            )
        };
        assert_eq!(rc, 0);
    }
    indices
}

/// Clé canonique d'une célébration lue dans le `.kald`.
fn key(c: &Compiled, year: u16, index: u16) -> (u8, u8, Reverse<usize>, &str) {
    let f = feast(&c.kald, index);
    let slug = c.slugs[&f.feast_id].as_str();
    let precedence = f.precedence().unwrap() as u8;
    // Une férie n'a pas de `FeastDef` : principale seulement, sa préséance
    // suffit à la placer avant les secondaires.
    let Some(def) = c.registry.get(slug) else {
        assert_eq!(f.nature().unwrap(), Nature::Feria, "{slug}");
        return (precedence, 3, Reverse(0), slug);
    };
    let version = def.active_version_for(year).unwrap();
    (
        precedence,
        def.class.unwrap() as u8,
        Reverse(version.specificity),
        slug,
    )
}

/// Vérifie, sur toute la plage d'une cible : ordre canonique strict (donc sans
/// doublon dans un jour), pool sans séquence répétée, sortie reproductible.
fn check_target(target: &str) -> Compiled {
    let c = compile(target, "a");
    let epoch = u16::from_le_bytes([c.kald[8], c.kald[9]]);
    let range = u16::from_le_bytes([c.kald[10], c.kald[11]]);

    // Séquence (dans l'ordre) → offset dans le pool.
    let mut offsets: BTreeMap<Vec<u16>, u16> = BTreeMap::new();
    let mut reordered_vs_registry = 0usize;

    for year in epoch..epoch + range {
        for doy in 0..=365u16 {
            let e = entry(&c.kald, year, doy);
            let indices = secondaries(&c.kald, &e);
            if indices.is_empty() {
                continue;
            }
            let keys: Vec<_> = std::iter::once(e.primary_index)
                .chain(indices.iter().copied())
                .map(|i| key(&c, year, i))
                .collect();
            assert!(
                keys.windows(2).all(|w| w[0] < w[1]),
                "{target} {year}/{doy} : ordre non canonique {keys:?}"
            );
            reordered_vs_registry += usize::from(!indices.is_sorted());
            let previous = offsets.insert(indices, e.secondary_offset);
            assert!(
                previous.is_none_or(|o| o == e.secondary_offset),
                "{target} {year}/{doy} : séquence identique stockée deux fois"
            );
        }
    }

    // Le pool ne contient que les séquences distinctes, une fois chacune.
    let pool_size = u32::from_le_bytes(c.kald[20..24].try_into().unwrap()) as usize;
    let distinct: usize = offsets.keys().map(Vec::len).sum();
    assert_eq!(pool_size, distinct * 2, "{target} : taille du pool");
    // Sans ce cas, l'oracle ne distinguerait pas l'ordre canonique d'un tri
    // par `registry_index`.
    assert!(
        reordered_vs_registry > 0,
        "{target} : test non discriminant"
    );

    let again = compile(target, "b");
    assert_eq!(c.kald, again.kald, "{target} : .kald non reproductible");
    assert_eq!(c.lits, again.lits, "{target} : .lits non reproductibles");
    c
}

#[test]
fn generale_full_range() {
    check_target("generale");
}

#[test]
fn galliae_full_range() {
    check_target("conferentiarum/galliae");
}

/// Inclut la régression du 6 juin 1971 : la mémoire obligatoire propre précède
/// la mémoire facultative.
#[test]
fn sancti_stephani_full_range() {
    let c = check_target("dioecesana/sancti_stephani");
    let june6 = MONTH_STARTS[5] + 6 - 1;
    let e = entry(&c.kald, 1971, june6);
    let slugs: Vec<&str> = secondaries(&c.kald, &e)
        .into_iter()
        .map(|i| c.slugs[&feast(&c.kald, i).feast_id].as_str())
        .collect();
    assert_eq!(slugs, ["marcellini_champagnat", "norberti"]);
}
