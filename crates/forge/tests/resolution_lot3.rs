//! Tests d'intégration — Lot 3d : résolution sur le registre effectif,
//! observée dans le `.kald`.
//!
//! Rite synthétique et lock temporaires sous `CARGO_TARGET_TMPDIR`. Les tests
//! « YAML réels » copient `tests/fixtures/lot3d_rite` (copies verbatim de
//! fichiers du corpus) dans un répertoire temporaire ; aucun lock réel. Le `.kald` est relu jour par jour via l'API FFI
//! du Core ; les FeastID lus sont reconvertis en slugs par la table utilisée
//! pour compiler.
//!
//! Couvre : absence d'exclusion §3.1 (transfert observable), mémoires
//! empêchées 2027, Nativité de saint Jean-Baptiste, spécificité au-dessus de la préséance 3,
//! spécificité recalculée quand la chaîne change entre époques, sortie
//! déterministe et indépendante de la table FeastID.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::{FeastEntry, TimelineEntry, ffi};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    FeastRegistry, MONTH_STARTS, build_effective_registry, compile_effective_with_i18n,
    sync_feast_registry_lock,
};

struct Rite {
    root: PathBuf,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("resolution_lot3")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(root.join("generale")).unwrap();
        Rite { root }
    }

    /// Copie récursive du rite de fixtures (lecture seule) dans un
    /// répertoire temporaire, où le lock temporaire sera écrit.
    fn from_fixture(name: &str) -> Self {
        fn copy(src: &Path, dst: &Path) {
            fs::create_dir_all(dst).unwrap();
            for e in fs::read_dir(src).unwrap() {
                let e = e.unwrap();
                let to = dst.join(e.file_name());
                if e.file_type().unwrap().is_dir() {
                    copy(&e.path(), &to);
                } else {
                    fs::copy(e.path(), to).unwrap();
                }
            }
        }
        let r = Rite::new(name);
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/lot3d_rite");
        copy(&src, &r.root);
        r
    }

    fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    fn registry(&self, target: &str) -> FeastRegistry {
        build_effective_registry(&self.root, &SourceId::parse(target).unwrap()).unwrap()
    }

    /// IDs de la table globale (lock temporaire du rite synthétique).
    fn ids(&self, target: &str) -> BTreeMap<String, u16> {
        let table =
            sync_feast_registry_lock(&self.root, &self.root.join("feast_registry.lock")).unwrap();
        table.ids_for(&self.registry(target)).unwrap()
    }

    /// Labels latins synthétiques des célébrations de la cible, régénérés à
    /// chaque compilation dans la copie temporaire du rite (un label d'une
    /// autre cible serait un slug orphelin). La compilation effective les
    /// exige ; le `.kald` n'en dépend pas.
    fn latin_labels(&self, target: &str) {
        let i18n = self.root.join("generale/i18n");
        if i18n.exists() {
            fs::remove_dir_all(&i18n).unwrap();
        }
        for feast in self.registry(target).iter() {
            let body = format!(
                "version: 1\nhistory:\n  - label: \"Label {}\"\n",
                feast.slug
            );
            self.write(&format!("generale/i18n/la/{}.yaml", feast.slug), &body);
        }
    }

    fn compile(&self, target: &str, ids: &BTreeMap<String, u16>, name: &str) -> Vec<u8> {
        let out = self.root.join("out");
        fs::create_dir_all(&out).unwrap();
        let path = out.join(format!("{name}.kald"));
        self.latin_labels(target);
        let lits_dir = out.join(format!("{name}_lits"));
        fs::create_dir_all(&lits_dir).unwrap();
        let target = SourceId::parse(target).unwrap();
        compile_effective_with_i18n(&self.root, &target, ids, &path, 0, &lits_dir).unwrap();
        fs::read(path).unwrap()
    }
}

const PASCHA: &str = "version: 1\ncategory: 0\nclass: dominus\nhistory:\n  - mobile:\n      anchor: pascha\n      offset: 0\n    precedence: 1\n    nature: sollemnitas\n    color: albus\n    period: tempus_paschale\n";

/// `prec` en précédence YAML (interne + 1).
fn fixed(category: u8, class: &str, month: u8, day: u8, prec: u8, nature: &str) -> String {
    format!(
        "version: 1\ncategory: {category}\nclass: {class}\nhistory:\n  - date: {{ month: {month}, day: {day} }}\n    precedence: {prec}\n    nature: {nature}\n    color: albus\n"
    )
}

fn doy(month: u8, day: u8) -> u16 {
    MONTH_STARTS[month as usize - 1] + day as u16 - 1
}

/// Rite :
/// - `generale` : `g_sol` (solennité propre, 10/07), `a_g_mem` (mémoire, 20/07) ;
/// - `conferentiarum/c` : `c_sol` (même précédence et classe que `g_sol`,
///   même jour), `z_c_mem` (mémoire, 20/07) ;
/// - `dioecesana/d` : général seul jusqu'en 1999, puis inclut `c` ;
///   `m_d` (mémoire, 20/07).
///
/// Les slugs sont choisis pour que l'ordre alphabétique contredise la
/// spécificité.
fn rite(name: &str) -> Rite {
    let r = Rite::new(name);
    r.write("generale/temporale/dominica_resurrectionis.yaml", PASCHA)
        .write(
            "generale/sanctorale/g_sol.yaml",
            &fixed(1, "sanctus", 7, 10, 4, "sollemnitas"),
        )
        .write(
            "generale/sanctorale/a_g_mem.yaml",
            &fixed(1, "sanctus", 7, 20, 10, "memoria"),
        )
        .write(
            "conferentiarum/c/sanctorale/c_sol.yaml",
            &fixed(3, "sanctus", 7, 10, 4, "sollemnitas"),
        )
        .write(
            "conferentiarum/c/sanctorale/z_c_mem.yaml",
            &fixed(3, "sanctus", 7, 20, 10, "memoria"),
        )
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n    to: 1999\n  - from: 2000\n    include: conferentiarum/c\n",
        )
        .write(
            "dioecesana/d/sanctorale/m_d.yaml",
            &fixed(2, "sanctus", 7, 20, 10, "memoria"),
        );
    r
}

/// Jour lu dans le `.kald` : (primaire, secondaires), en slugs.
///
/// Les secondaires sont rendues **triées par slug** : `PoolBuilder::insert`
/// trie les `registry_index` pour dédupliquer le Secondary Pool
/// (comportement préexistant), si bien que l'ordre de résolution des
/// secondaires n'est pas représenté dans le `.kald`. Cet ordre est vérifié
/// par les tests unitaires de `resolution`.
fn read_day(
    kald: &[u8],
    by_id: &BTreeMap<u16, String>,
    year: u16,
    d: u16,
) -> (String, Vec<String>) {
    let mut e = TimelineEntry {
        primary_index: 0,
        secondary_offset: 0,
        occurrence_flags: 0,
        secondary_count: 0,
        liturgical_week: 0,
        _reserved: 0,
    };
    let feast = |index: u16| {
        let mut f = FeastEntry {
            feast_id: 0,
            flags: 0,
        };
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc = unsafe { ffi::kal_read_feast(kald.as_ptr(), kald.len(), index, &mut f) };
        assert_eq!(rc, 0);
        by_id[&f.feast_id].clone()
    };
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, d, &mut e) };
    assert_eq!(rc, 0, "lecture {year}/{d}");
    let primary = if e.primary_index == 0 {
        String::new()
    } else {
        feast(e.primary_index)
    };
    let mut idx = vec![0u16; e.secondary_count as usize];
    if e.secondary_count > 0 {
        // SAFETY : `idx` a exactement `secondary_count` éléments.
        let rc = unsafe {
            ffi::kal_read_secondary(
                kald.as_ptr(),
                kald.len(),
                e.secondary_offset,
                e.secondary_count,
                idx.as_mut_ptr(),
                e.secondary_count,
            )
        };
        assert_eq!(rc, 0);
    }
    let mut secondaries: Vec<String> = idx.into_iter().map(feast).collect();
    secondaries.sort();
    (primary, secondaries)
}

fn invert(ids: &BTreeMap<String, u16>) -> BTreeMap<u16, String> {
    ids.iter().map(|(s, i)| (*i, s.clone())).collect()
}

/// Toutes les occurrences d'un slug dans une année (primaire ou secondaire).
fn days_of(kald: &[u8], by_id: &BTreeMap<u16, String>, year: u16, slug: &str) -> Vec<u16> {
    (0..=365u16)
        .filter(|&d| {
            let (p, s) = read_day(kald, by_id, year, d);
            p == slug || s.iter().any(|x| x == slug)
        })
        .collect()
}

/// §3.1 supprimé : `g_sol` (moins spécifique, même précédence et classe que
/// `c_sol`) n'est plus exclue mais transférée au premier jour libre (11/07),
/// où elle apparaît exactement une fois.
#[test]
fn less_specific_solemnity_is_transferred_in_kald() {
    let r = rite("filter");
    for target in ["conferentiarum/c", "dioecesana/d"] {
        let ids = r.ids(target);
        let kald = r.compile(target, &ids, &target.replace('/', "_"));
        let by_id = invert(&ids);
        let year = 2010;
        assert_eq!(
            read_day(&kald, &by_id, year, doy(7, 10)).0,
            "c_sol",
            "{target}"
        );
        assert_eq!(
            days_of(&kald, &by_id, year, "g_sol"),
            vec![doy(7, 11)],
            "{target} : `g_sol` transférée"
        );
        assert_eq!(read_day(&kald, &by_id, year, doy(7, 11)).0, "g_sol");
    }
    // Pour la cible générale, aucune concurrence : `g_sol` à sa date.
    let ids = r.ids("generale");
    let kald = r.compile("generale", &ids, "generale");
    assert_eq!(read_day(&kald, &invert(&ids), 2010, doy(7, 10)).0, "g_sol");
}

#[test]
fn specificity_above_precedence_3_and_chain_change_between_epochs() {
    let r = rite("chain");
    let ids = r.ids("dioecesana/d");
    let kald = r.compile("dioecesana/d", &ids, "d");
    let by_id = invert(&ids);
    let d20 = doy(7, 20);

    // 1990 : chaîne (generale, d) — `c` absente ; `m_d` en position 1.
    assert_eq!(
        read_day(&kald, &by_id, 1990, d20),
        ("m_d".to_string(), vec!["a_g_mem".to_string()])
    );
    assert_eq!(
        read_day(&kald, &by_id, 1990, doy(7, 10)).0,
        "g_sol",
        "pas de concurrent"
    );

    // 2010 : chaîne (generale, c, d) — `m_d` position 2 l'emporte sur
    // `z_c_mem` (1) et `a_g_mem` (0) ; secondaires en ensemble (voir `read_day`).
    assert_eq!(
        read_day(&kald, &by_id, 2010, d20),
        (
            "m_d".to_string(),
            vec!["a_g_mem".to_string(), "z_c_mem".to_string()]
        )
    );
    assert_eq!(days_of(&kald, &by_id, 2010, "g_sol"), vec![doy(7, 11)]);

    // Cible `c` : `z_c_mem` (position 1) l'emporte sur `a_g_mem` malgré le slug.
    let ids = r.ids("conferentiarum/c");
    let kald = r.compile("conferentiarum/c", &ids, "c");
    assert_eq!(
        read_day(&kald, &invert(&ids), 2010, d20),
        ("z_c_mem".to_string(), vec!["a_g_mem".to_string()])
    );
}

#[test]
fn compilation_is_deterministic() {
    let r = rite("determinism");
    let ids = r.ids("dioecesana/d");
    let a = r.compile("dioecesana/d", &ids, "a");
    let b = r.compile("dioecesana/d", &ids, "b");
    assert_eq!(a, b);
}

/// La table FeastID change les octets du `.kald` (les IDs y sont écrits),
/// mais pas la résolution : vues par slug identiques pour chaque jour.
#[test]
fn kald_resolution_independent_of_feast_id_table() {
    let r = rite("ids");
    let ids = r.ids("dioecesana/d");
    // Table inversée : même ensemble de valeurs, associations permutées.
    let values: Vec<u16> = ids.values().copied().collect();
    let permuted: BTreeMap<String, u16> =
        ids.keys().cloned().zip(values.into_iter().rev()).collect();
    assert_ne!(permuted, ids);

    let a = r.compile("dioecesana/d", &ids, "ids_a");
    let b = r.compile("dioecesana/d", &permuted, "ids_b");
    let (ia, ib) = (invert(&ids), invert(&permuted));
    for year in [1990u16, 2010, 2025] {
        for d in 0..=365u16 {
            assert_eq!(
                read_day(&a, &ia, year, d),
                read_day(&b, &ib, year, d),
                "{year}/{d}"
            );
        }
    }
}

// ── YAML réels (tests/fixtures/lot3d_rite) ──────────────────────────────────

fn s(v: &str) -> String {
    v.to_string()
}

/// 2027 : Saint Nom de Jésus (3/01) et saint Jean Bosco (31/01), empêchés par
/// un dimanche, restent secondaires au même jour dans le `.kald`. Dans
/// `galliae`, l'Épiphanie occupe le 3/01 ; le dimanche II après la Nativité
/// est omis (exception D1).
#[test]
fn impeded_memorials_2027_in_kald() {
    let r = Rite::from_fixture("fixture_2027");
    let (jan3, jan31) = (doy(1, 3), doy(1, 31));

    let ids = r.ids("generale");
    let kald = r.compile("generale", &ids, "generale");
    let by_id = invert(&ids);
    assert_eq!(
        read_day(&kald, &by_id, 2027, jan3),
        (
            s("dominica_ii_post_nativitatem"),
            vec![s("sanctissimi_nominis_iesu")]
        )
    );
    assert_eq!(
        read_day(&kald, &by_id, 2027, jan31),
        (s("dominica_iv_per_annum"), vec![s("ioannis_bosco")])
    );
    assert_eq!(
        days_of(&kald, &by_id, 2027, "sanctissimi_nominis_iesu"),
        vec![jan3]
    );
    assert_eq!(days_of(&kald, &by_id, 2027, "ioannis_bosco"), vec![jan31]);

    let ids = r.ids("conferentiarum/galliae");
    let kald = r.compile("conferentiarum/galliae", &ids, "galliae");
    let by_id = invert(&ids);
    assert_eq!(
        read_day(&kald, &by_id, 2027, jan3),
        (
            s("in_epiphania_domini"),
            vec![s("sanctissimi_nominis_iesu")]
        )
    );
    assert!(days_of(&kald, &by_id, 2027, "dominica_ii_post_nativitatem").is_empty());
}

/// Nativité de saint Jean-Baptiste : règle déclarée (Sacré-Cœur → 23/06 en
/// 2022) et collision avec le Saint-Sacrement par la file générique (→ 25/06 :
/// `galliae` 1973, `generale` 2038).
#[test]
fn nativity_of_john_in_kald() {
    let ioannis = "in_nativitate_ioannis_baptistae";
    let r = Rite::from_fixture("fixture_ioannis");
    for target in ["generale", "conferentiarum/galliae"] {
        let ids = r.ids(target);
        let kald = r.compile(target, &ids, &target.replace('/', "_"));
        let by_id = invert(&ids);
        assert_eq!(
            read_day(&kald, &by_id, 2022, doy(6, 24)).0,
            "sacratissimi_cordis_iesu"
        );
        assert_eq!(
            days_of(&kald, &by_id, 2022, ioannis),
            vec![doy(6, 23)],
            "{target}"
        );
        let (year, expected) = if target == "generale" {
            (2038, doy(6, 25))
        } else {
            (1973, doy(6, 25))
        };
        assert_eq!(
            read_day(&kald, &by_id, year, doy(6, 24)).0,
            "sanctissimi_corporis_et_sanguinis_christi",
            "{target} {year}"
        );
        assert_eq!(
            days_of(&kald, &by_id, year, ioannis),
            vec![expected],
            "{target} {year}"
        );
    }
}

/// Compatibilité semaine 34 (formule de `materialization.rs` inchangée) :
/// chaque année, les sept jours précédant le premier dimanche de l'Avent
/// (27/11–3/12) portent `liturgical_week = 34` dans le `.kald`.
#[test]
fn week_34_precedes_advent_every_year() {
    let r = rite("week34");
    let ids = r.ids("generale");
    let kald = r.compile("generale", &ids, "week34");
    let week = |year: u16, d: u16| {
        let mut e = TimelineEntry {
            primary_index: 0,
            secondary_offset: 0,
            occurrence_flags: 0,
            secondary_count: 0,
            liturgical_week: 0,
            _reserved: 0,
        };
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, d, &mut e) };
        assert_eq!(rc, 0);
        e.liturgical_week
    };
    for year in 1969u16..=2399 {
        let advent = (doy(11, 27)..=doy(12, 3))
            .find(|&d| week(year, d) == 1 && week(year, d - 1) == 34)
            .unwrap_or_else(|| panic!("{year} : transition 34 → Avent 1 introuvable"));
        for d in advent - 7..advent {
            assert_eq!(week(year, d), 34, "{year}/{d}");
        }
    }
}
