//! Tests d'intégration : univers d'identité du rite et allocation
//! globale des FeastID.
//!
//! Rites synthétiques et locks temporaires sous `CARGO_TARGET_TMPDIR`.
//! Seul `real_corpus_inventory_is_read_only` lit le corpus réel, en lecture
//! seule : il n'écrit aucun lock et vérifie que les locks réels sont
//! inchangés octet pour octet.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_forge::ForgeError;
use liturgical_calendar_forge::compile_effective_with_i18n;
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::effective::build_effective_registry;
use liturgical_calendar_forge::error::ParseError;
use liturgical_calendar_forge::identity::{
    FeastIdTable, assign_feast_ids, resolve_identities, scan_identity_sources,
    sync_feast_registry_lock,
};
use liturgical_calendar_forge::lock::FeastRegistryLock;

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

struct Rite {
    root: PathBuf,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("feast_identity")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(root.join("generale")).unwrap();
        Rite { root }
    }

    fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    fn feast(&self, source: &str, slug: &str, yaml: &str) -> &Self {
        self.write(&format!("{source}/sanctorale/{slug}.yaml"), yaml)
    }

    fn lock_path(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    fn sync(&self, lock: &Path) -> Result<FeastIdTable, ForgeError> {
        sync_feast_registry_lock(&self.root, lock)
    }

    fn target_ids(&self, table: &FeastIdTable, target: &str) -> BTreeMap<String, u16> {
        let reg = build_effective_registry(&self.root, &sid(target)).unwrap();
        table.ids_for(&reg).unwrap()
    }
}

fn sid(s: &str) -> SourceId {
    SourceId::parse(s).unwrap()
}

fn full(class: &str, month: u8, day: u8) -> String {
    format!(
        "version: 1\nclass: {class}\nhistory:\n  - date: {{ month: {month}, day: {day} }}\n    precedence: 12\n    nature: memoria\n    color: albus\n"
    )
}

const PASCHA: &str = "version: 1\nclass: dominus\nhistory:\n  - mobile:\n      anchor: pascha\n      offset: 0\n    precedence: 1\n    nature: sollemnitas\n    color: albus\n";

/// Rite de référence, valide pour l'univers et pour trois cibles :
///
/// - `generale` : `dominica_resurrectionis`, `a`, `b` ;
/// - `conferentiarum/c` : introduit `n`, delta sur `a` ;
/// - `dioecesana/d` → inclut `c` ; introduit `x` ;
/// - `dioecesana/e` → général seul ; introduit `y` et réintroduit `n` ;
/// - `alia/z` : introduit `w`, hors de toute cible compilée ;
/// - bruit : i18n, README, `composition.yaml`, fichier au niveau catégorie.
fn reference_rite(name: &str) -> Rite {
    let r = Rite::new(name);
    r.write("generale/temporale/dominica_resurrectionis.yaml", PASCHA)
        .feast("generale", "a", &full("sanctus", 1, 10))
        .feast("generale", "b", &full("sanctus", 1, 11))
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .feast("conferentiarum/c", "n", &full("sanctus", 2, 10))
        .feast("conferentiarum/c", "a", "version: 1\n")
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - include: conferentiarum/c\n",
        )
        .feast("dioecesana/d", "x", &full("proprium", 3, 10))
        .write(
            "dioecesana/e/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .feast("dioecesana/e", "y", &full("proprium", 4, 10))
        .feast("dioecesana/e", "n", &full("sanctus", 2, 11))
        .write(
            "alia/z/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .feast("alia/z", "w", &full("proprium", 5, 10))
        // Bruit : jamais lu par l'inventaire.
        .write(
            "generale/i18n/la/a.yaml",
            "version: 1\nhistory: []\nlabel: x\n",
        )
        .write("generale/sanctorale/README.md", "# not yaml: [")
        .write("conferentiarum/README.md", "documentation")
        .write("conferentiarum/c/i18n/fr/n.yaml", "::: not yaml")
        .write("generale/sanctorale/vide.yaml", "   \n");
    r
}

/// IDs par cible, puis octets du lock.
type Snapshot = (BTreeMap<&'static str, BTreeMap<String, u16>>, Vec<u8>);

const TARGETS: [&str; 3] = ["generale", "dioecesana/d", "dioecesana/e"];

// ---------------------------------------------------------------------------
// Inventaire
// ---------------------------------------------------------------------------

#[test]
fn inventory_is_deterministic_and_independent_of_file_creation_order() {
    let r1 = reference_rite("order_1");
    // Même contenu, fichiers créés dans l'ordre inverse.
    let r2 = Rite::new("order_2");
    r2.feast("alia/z", "w", &full("proprium", 5, 10))
        .write(
            "alia/z/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .write(
            "dioecesana/e/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .feast("dioecesana/e", "n", &full("sanctus", 2, 11))
        .feast("dioecesana/e", "y", &full("proprium", 4, 10))
        .feast("dioecesana/d", "x", &full("proprium", 3, 10))
        .feast("conferentiarum/c", "a", "version: 1\n")
        .feast("conferentiarum/c", "n", &full("sanctus", 2, 10))
        .feast("generale", "b", &full("sanctus", 1, 11))
        .feast("generale", "a", &full("sanctus", 1, 10))
        .write("generale/temporale/dominica_resurrectionis.yaml", PASCHA);

    let p1 = scan_identity_sources(&r1.root).unwrap();
    assert_eq!(p1, scan_identity_sources(&r1.root).unwrap());
    assert_eq!(p1, scan_identity_sources(&r2.root).unwrap());

    let u1 = resolve_identities(&p1).unwrap();
    let slugs: Vec<&str> = u1.slugs.iter().map(String::as_str).collect();
    assert_eq!(
        slugs,
        ["a", "b", "dominica_resurrectionis", "n", "w", "x", "y"]
    );
}

#[test]
fn draft_sources_are_outside_the_universe() {
    let r = reference_rite("draft");
    r.write("alia/z/DRAFT", "");
    let table = r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    assert_eq!(table.get("w"), None);
}

#[test]
fn i18n_and_documentary_files_are_not_ingested() {
    // Le rite de référence contient un YAML i18n invalide comme célébration,
    // un README, un fichier au niveau catégorie et un fichier vide.
    let r = reference_rite("noise");
    let probes = scan_identity_sources(&r.root).unwrap();
    assert!(
        probes
            .iter()
            .all(|p| p.slug != "readme" && p.slug != "vide")
    );
    assert_eq!(probes.len(), 9);
}

#[test]
fn out_of_chain_liturgical_defect_does_not_block_the_universe() {
    let r = reference_rite("liturgical_defect");
    // Préséance, nature, temporalité et transferts invalides : hors du
    // probe minimal.
    r.feast(
        "alia/z",
        "w",
        "version: 1\nclass: proprium\nhistory:\n  - precedence: 99\n    nature: nonsense\n    mobile: { anchor: nowhere, offset: 0 }\n    transfers: oops\n",
    );
    let table = r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    assert!(table.get("w").is_some());
    // Les cibles qui n'incluent pas alia/z compilent leur registre effectif.
    for target in TARGETS {
        r.target_ids(&table, target);
    }
    // La validation liturgique reste propre à la cible qui inclut la source.
    r.write(
        "alia/z/composition.yaml",
        "version: 1\nhistory:\n  - from: 1969\n",
    );
    let err = build_effective_registry(&r.root, &sid("alia/z")).unwrap_err();
    assert!(
        matches!(err, ForgeError::Parse(ParseError::MalformedYaml(_))),
        "{err:?}"
    );
}

#[test]
fn empty_history_is_a_global_error() {
    let r = reference_rite("empty_history");
    r.feast("alia/z", "w", "version: 1\nhistory: []\n");
    assert!(matches!(
        r.sync(&r.lock_path("feast_registry.lock")),
        Err(ForgeError::Parse(ParseError::EmptyFeastHistory { .. }))
    ));
}

#[test]
fn absent_history_is_not_an_introduction() {
    let r = reference_rite("absent_history");
    // `a` n'est qu'un delta dans conferentiarum/c : il n'introduit rien.
    let table = r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    let a = table.get("a").unwrap();
    assert_ne!(a, 0);
}

#[test]
fn slug_without_any_introducer_is_a_global_error() {
    let r = reference_rite("orphan");
    r.feast("alia/z", "orphan", "version: 1\n");
    r.feast("dioecesana/d", "orphan", "version: 1\n");
    match r.sync(&r.lock_path("feast_registry.lock")) {
        Err(ForgeError::IdentityWithoutIntroducer { slug, sources }) => {
            assert_eq!(slug, "orphan");
            assert_eq!(sources, vec![sid("alia/z"), sid("dioecesana/d")]);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn category_key_out_of_chain_is_a_global_error_without_lock() {
    let r = reference_rite("category_key");
    r.feast(
        "alia/z",
        "w",
        "version: 1\ncategory: 1\nhistory:\n  - from: 1969\n",
    );
    let lock = r.lock_path("feast_registry.lock");
    assert!(matches!(
        r.sync(&lock),
        Err(ForgeError::Parse(ParseError::MalformedYaml(m))) if m.contains("category")
    ));
    assert!(!lock.exists(), "aucun lock écrit en cas d'erreur");
}

#[test]
fn class_conflict_between_unrelated_sources() {
    let r = reference_rite("class_conflict");
    r.feast("alia/z", "y", "version: 1\nclass: sanctus\n");
    assert!(matches!(
        r.sync(&r.lock_path("feast_registry.lock")),
        Err(ForgeError::ClassConflict { .. })
    ));
}

// ---------------------------------------------------------------------------
// Allocation globale
// ---------------------------------------------------------------------------

fn permutations(items: &[&'static str]) -> Vec<Vec<&'static str>> {
    if items.len() <= 1 {
        return vec![items.to_vec()];
    }
    let mut out = Vec::new();
    for i in 0..items.len() {
        let mut rest = items.to_vec();
        let head = rest.remove(i);
        for mut tail in permutations(&rest) {
            tail.insert(0, head);
            out.push(tail);
        }
    }
    out
}

#[test]
fn same_feast_ids_for_every_target_and_compilation_order() {
    let r = reference_rite("permutations");
    let mut reference: Option<Snapshot> = None;

    for (n, order) in permutations(&TARGETS).into_iter().enumerate() {
        let lock = r.lock_path(&format!("perm_{n}.lock"));
        let mut per_target = BTreeMap::new();
        for target in &order {
            // Chaque compilation ciblée resynchronise le lock global puis
            // consomme la table en lecture seule.
            let table = r.sync(&lock).unwrap();
            per_target.insert(*target, r.target_ids(&table, target));
        }
        let bytes = fs::read(&lock).unwrap();
        match &reference {
            None => reference = Some((per_target, bytes)),
            Some((ids, b)) => {
                assert_eq!(&per_target, ids, "ordre {order:?}");
                assert_eq!(&bytes, b, "octets du lock, ordre {order:?}");
            }
        }
    }

    // Un slug partagé porte le même ID dans toutes les cibles qui le
    // contiennent.
    let (ids, _) = reference.unwrap();
    let a: Vec<u16> = ids.values().map(|m| m["a"]).collect();
    assert!(a.windows(2).all(|w| w[0] == w[1]));
    assert_eq!(ids["dioecesana/d"]["n"], ids["dioecesana/e"]["n"]);
}

#[test]
fn slug_of_one_target_is_never_tombstoned_by_another() {
    let r = reference_rite("no_cross_tombstone");
    let lock = r.lock_path("feast_registry.lock");
    let t0 = r.sync(&lock).unwrap();
    // Compiler seulement generale ne retire ni x (d), ni y (e), ni w (z).
    let t1 = r.sync(&lock).unwrap();
    r.target_ids(&t1, "generale");
    assert_eq!(t0, t1);
    assert!(
        FeastRegistryLock::load(&lock)
            .unwrap()
            .tombstones
            .is_empty()
    );
}

#[test]
fn slug_removed_from_whole_rite_is_tombstoned_then_revived() {
    let r = reference_rite("rite_removal");
    let lock = r.lock_path("feast_registry.lock");
    let t0 = r.sync(&lock).unwrap();
    let x = t0.get("x").unwrap();

    fs::remove_file(r.root.join("dioecesana/d/sanctorale/x.yaml")).unwrap();
    let t1 = r.sync(&lock).unwrap();
    assert_eq!(t1.get("x"), None);
    let l1 = FeastRegistryLock::load(&lock).unwrap();
    assert_eq!(l1.tombstones.get(&x).map(String::as_str), Some("x"));

    // Un nouveau slug ne reçoit pas l'ID retiré.
    r.feast("dioecesana/d", "x2", &full("proprium", 3, 11));
    let t2 = r.sync(&lock).unwrap();
    assert_ne!(t2.get("x2"), Some(x));

    r.feast("dioecesana/d", "x", &full("proprium", 3, 10));
    let t3 = r.sync(&lock).unwrap();
    assert_eq!(t3.get("x"), Some(x));
}

#[test]
fn adding_a_source_or_slug_does_not_move_existing_ids() {
    let r = reference_rite("additions");
    let lock = r.lock_path("feast_registry.lock");
    let t0 = r.sync(&lock).unwrap();
    r.write(
        "alia/q/composition.yaml",
        "version: 1\nhistory:\n  - from: 1969\n",
    )
    .feast("alia/q", "aa", &full("sanctus", 6, 1)) // nouvelle source
    .feast("generale", "aaa", &full("sanctus", 6, 2)) // slug lexicographiquement tôt
    .write(
        "dioecesana/e/composition.yaml",
        "version: 1\nhistory:\n  - include: conferentiarum/c\n",
    );
    let t1 = r.sync(&lock).unwrap();
    for (slug, id) in t0.as_map() {
        assert_eq!(t1.get(slug), Some(*id), "{slug}");
    }
}

#[test]
fn identical_syncs_produce_identical_lock_bytes() {
    let r = reference_rite("bytes");
    let lock = r.lock_path("feast_registry.lock");
    r.sync(&lock).unwrap();
    let first = fs::read(&lock).unwrap();
    r.sync(&lock).unwrap();
    assert_eq!(fs::read(&lock).unwrap(), first);

    // Un second lock bâti de zéro sur les mêmes données est identique.
    let other = r.lock_path("other.lock");
    r.sync(&other).unwrap();
    assert_eq!(fs::read(&other).unwrap(), first);
}

#[test]
fn pinned_id_is_stable_when_introducers_change() {
    let r = reference_rite("pinned_stability");
    let lock = r.lock_path("feast_registry.lock");
    let x = r.sync(&lock).unwrap().get("x").unwrap();
    // x est désormais aussi introduit par generale.
    r.feast("generale", "x", &full("proprium", 3, 10));
    assert_eq!(r.sync(&lock).unwrap().get("x"), Some(x));
}

#[test]
fn removing_one_introducer_keeps_id_then_full_removal_reserves_it() {
    let r = reference_rite("introducer_lifecycle");
    let lock = r.lock_path("feast_registry.lock");
    // x : introduit par generale et dioecesana/d.
    r.feast("generale", "x", &full("proprium", 3, 10));
    let x = r.sync(&lock).unwrap().get("x").unwrap();

    // Disparition d'une introductrice : ID conservé.
    fs::remove_file(r.root.join("generale/sanctorale/x.yaml")).unwrap();
    assert_eq!(r.sync(&lock).unwrap().get("x"), Some(x));

    // Disparition de toutes les introductrices : tombstone.
    fs::remove_file(r.root.join("dioecesana/d/sanctorale/x.yaml")).unwrap();
    assert_eq!(r.sync(&lock).unwrap().get("x"), None);
    let retired = FeastRegistryLock::load(&lock).unwrap();
    assert_eq!(retired.tombstones.get(&x).map(String::as_str), Some("x"));

    // Réintroduction par la seule source spécifique : même ID.
    r.feast("dioecesana/d", "x", &full("proprium", 3, 10));
    assert_eq!(r.sync(&lock).unwrap().get("x"), Some(x));
    assert!(
        FeastRegistryLock::load(&lock)
            .unwrap()
            .tombstones
            .is_empty()
    );
}

#[test]
fn registered_slug_left_without_introducer_is_an_error_not_a_retirement() {
    let r = reference_rite("orphaned_registered_slug");
    let lock = r.lock_path("feast_registry.lock");
    r.sync(&lock).unwrap();
    let before = fs::read(&lock).unwrap();

    // x reste déclaré, mais sans `history`.
    r.feast("dioecesana/d", "x", "version: 1\n");
    match r.sync(&lock) {
        Err(ForgeError::IdentityWithoutIntroducer { slug, sources }) => {
            assert_eq!(slug, "x");
            assert_eq!(sources, vec![sid("dioecesana/d")]);
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fs::read(&lock).unwrap(), before);
}

#[test]
fn feast_id_is_shared_even_outside_target_chain() {
    // D3 : dioecesana/e n'inclut pas conferentiarum/c, qui introduit aussi
    // `n` ; le FeastID est le même dans toutes les cibles.
    let r = reference_rite("global_category");
    let table = r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    let reg_e = build_effective_registry(&r.root, &sid("dioecesana/e")).unwrap();
    let ids_e = table.ids_for(&reg_e).unwrap();
    let ids_d = r.target_ids(&table, "dioecesana/d");
    assert_eq!(ids_e["n"], ids_d["n"]);
}

// ---------------------------------------------------------------------------
// Isolation des locks
// ---------------------------------------------------------------------------

#[test]
fn variant_lock_is_never_read_or_written() {
    let r = reference_rite("variant_lock");
    let variant = r.lock_path("variant_registry.lock");
    let content = "[entries]\n\"romanus/generale\" = 1\n\n[tombstones]\n";
    fs::write(&variant, content).unwrap();

    r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    assert_eq!(fs::read_to_string(&variant).unwrap(), content);

    // Passé par erreur comme feast lock : rejeté, jamais réécrit.
    assert!(matches!(
        r.sync(&variant),
        Err(ForgeError::LockFileMalformed(_))
    ));
    assert_eq!(fs::read_to_string(&variant).unwrap(), content);
}

#[test]
fn real_corpus_inventory_is_read_only() {
    let rite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/romanus");
    let read = |name: &str| fs::read(rite.join(name)).ok();
    let before = (read("feast_registry.lock"), read("variant_registry.lock"));

    // Inventaire et allocation en mémoire uniquement : aucun `save`.
    let probes = scan_identity_sources(&rite).unwrap();
    let universe = resolve_identities(&probes).unwrap();
    let mut lock = FeastRegistryLock::default();
    let table = assign_feast_ids(&universe, &mut lock).unwrap();
    assert_eq!(table.len(), universe.len());

    let after = (read("feast_registry.lock"), read("variant_registry.lock"));
    assert_eq!(before, after, "locks réels inchangés");
}

// ---------------------------------------------------------------------------
// Raccordement à la compilation
// ---------------------------------------------------------------------------

/// Compilation avec les IDs de la table globale : sortie déterministe.
#[test]
fn compiles_deterministically_with_global_ids() {
    let r = Rite::new("compile");
    common::install_boundary_probe_feasts(&r.root);
    r.write("generale/temporale/dominica_resurrectionis.yaml", PASCHA)
        .write(
            "generale/i18n/la/dominica_resurrectionis.yaml",
            "version: 1\nhistory:\n  - label: \"Dominica Resurrectionis\"\n",
        );
    let table = r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    let ids = r.target_ids(&table, "generale");
    assert_eq!(ids["dominica_resurrectionis"], 0x0001);

    let kalds: Vec<Vec<u8>> = ["new_1", "new_2"]
        .iter()
        .map(|name| {
            let out = r.root.join(name);
            fs::create_dir_all(&out).unwrap();
            let kald = out.join("generale.kald");
            compile_effective_with_i18n(
                &r.root,
                "romanus",
                &sid("generale"),
                &ids,
                &kald,
                0,
                &out,
                liturgical_calendar_forge::YearRange::DEFAULT,
            )
            .unwrap();
            fs::read(kald).unwrap()
        })
        .collect();
    assert_eq!(kalds[0], kalds[1]);
}

/// L'introductrice de `x` change entre époques dans la chaîne de
/// `dioecesana/d` : `generale` jusqu'en 1999, puis `d` à partir de 2000. Le
/// FeastID est unique sur les deux époques.
#[test]
fn epoch_introducer_change_keeps_one_id() {
    let r = Rite::new("epoch_introducer");
    r.write("generale/temporale/dominica_resurrectionis.yaml", PASCHA)
        .feast(
            "generale",
            "x",
            "version: 1\nclass: sanctus\nhistory:\n  - to: 1999\n    date: { month: 3, day: 10 }\n    precedence: 12\n    nature: memoria\n    color: albus\n",
        )
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .feast(
            "dioecesana/d",
            "x",
            "version: 1\nclass: sanctus\nhistory:\n  - from: 2000\n    date: { month: 3, day: 10 }\n    precedence: 12\n    nature: memoria\n    color: albus\n",
        );
    let table = r.sync(&r.lock_path("feast_registry.lock")).unwrap();
    let reg = build_effective_registry(&r.root, &sid("dioecesana/d")).unwrap();
    let x = reg.get("x").unwrap();
    assert!(x.active_version_for(1990).is_some());
    assert!(x.active_version_for(2010).is_some());
    let ids = table.ids_for(&reg).unwrap();
    assert_eq!(Some(ids["x"]), table.get("x"));
}
