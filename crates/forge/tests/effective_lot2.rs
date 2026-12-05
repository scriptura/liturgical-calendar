//! Tests d'intégration — Lot 2 : registre effectif d'une cible.
//!
//! Fixtures temporaires et synthétiques au contrat YAML v1 courant, sous
//! `CARGO_TARGET_TMPDIR`. Aucune dépendance au corpus réel ; aucun lock lu ni
//! écrit (ni `compile` ni `allocate_feast_ids` ne sont appelés).
//!
//! Le test de référence compare, pour chaque année 1969–2399, le registre
//! produit par le sweep à un pliage naïf année par année, implémenté ici
//! indépendamment de `effective`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use liturgical_calendar_forge::ForgeError;
use liturgical_calendar_forge::composition::{CompositionError, CompositionGraph, SourceId};
use liturgical_calendar_forge::effective::{
    build_effective_registry, composition_epochs, load_epoch_sources,
};
use liturgical_calendar_forge::ingestion::{SourceRegistry, load_source};
use liturgical_calendar_forge::registry::{
    Color, FeastRegistry, LiturgicalPeriod, Nature, Temporality, TransferDef,
};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

struct Rite {
    root: PathBuf,
}

impl Rite {
    /// Rite vide, sans `generale/`.
    fn bare(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("effective_lot2")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).expect("purge fixture");
        }
        fs::create_dir_all(&root).unwrap();
        Rite { root }
    }

    fn new(name: &str) -> Self {
        let r = Self::bare(name);
        fs::create_dir_all(r.root.join("generale")).unwrap();
        r
    }

    fn composition(&self, source: &str, history: &str) -> &Self {
        let dir = self.root.join(source);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("composition.yaml"),
            format!("version: 1\nhistory:\n{history}"),
        )
        .unwrap();
        self
    }

    /// `rel` : chemin relatif à la source, ex. `sanctorale/05/x.yaml`.
    fn feast(&self, source: &str, rel: &str, yaml: &str) -> &Self {
        let path = self.root.join(source).join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, yaml).unwrap();
        self
    }

    fn build(&self, target: &str) -> Result<FeastRegistry, ForgeError> {
        build_effective_registry(&self.root, &id(target))
    }
}

fn id(s: &str) -> SourceId {
    SourceId::parse(s).unwrap()
}

fn full(month: u8, day: u8, prec: u8, nature: &str, color: &str) -> String {
    format!(
        "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - date: {{ month: {month}, day: {day} }}\n    precedence: {prec}\n    nature: {nature}\n    color: {color}\n"
    )
}

// ---------------------------------------------------------------------------
// Pliage de référence, année par année
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
struct Folded {
    temporality: Option<Temporality>,
    precedence: Option<u8>,
    nature: Option<Nature>,
    color: Option<Color>,
    period: Option<LiturgicalPeriod>,
    has_vigil_mass: bool,
    transfers: Vec<TransferDef>,
}

fn naive_fold(
    chain: &[SourceId],
    sources: &BTreeMap<SourceId, SourceRegistry>,
    slug: &str,
    year: u16,
) -> Option<Folded> {
    let mut any = false;
    let mut f = Folded {
        temporality: None,
        precedence: None,
        nature: None,
        color: None,
        period: None,
        has_vigil_mass: false,
        transfers: vec![],
    };
    let mut vigil = None;
    let mut transfers = None;
    for src in chain {
        let Some(feast) = sources[src].feasts.get(slug) else {
            continue;
        };
        let Some(h) = &feast.history else { continue };
        let Some(e) = h.iter().find(|e| e.from <= year && year <= e.to) else {
            continue;
        };
        any = true;
        if e.temporality.is_some() {
            f.temporality = e.temporality.clone();
        }
        if e.precedence.is_some() {
            f.precedence = e.precedence;
        }
        if e.nature.is_some() {
            f.nature = e.nature.clone();
        }
        if e.color.is_some() {
            f.color = e.color.clone();
        }
        if e.period.is_some() {
            f.period = e.period.clone();
        }
        if e.has_vigil_mass.is_some() {
            vigil = e.has_vigil_mass;
        }
        if e.transfers.is_some() {
            transfers = e.transfers.clone();
        }
    }
    f.has_vigil_mass = vigil.unwrap_or(false);
    f.transfers = transfers.unwrap_or_default();
    any.then_some(f)
}

fn assert_matches_reference(rite: &Rite, target: &str) -> FeastRegistry {
    let reg = rite
        .build(target)
        .expect("construction du registre effectif");
    let graph = CompositionGraph::load(&rite.root, &id(target)).unwrap();
    let epochs = composition_epochs(&graph, &id(target)).unwrap();
    let sources = load_epoch_sources(&rite.root, &epochs).unwrap();
    let slugs: BTreeSet<&str> = sources
        .values()
        .flat_map(|s| s.feasts.keys().map(String::as_str))
        .collect();

    for year in 1969u16..=2399 {
        let chain = graph.chain(&id(target), year).unwrap();
        for slug in &slugs {
            let expected = naive_fold(&chain, &sources, slug, year);
            let got = reg
                .get(slug)
                .and_then(|f| f.active_version_for(year))
                .map(|e| Folded {
                    temporality: e.temporality.clone(),
                    precedence: e.precedence,
                    nature: e.nature.clone(),
                    color: e.color.clone(),
                    period: e.period.clone(),
                    has_vigil_mass: e.has_vigil_mass,
                    transfers: e.transfers.clone(),
                });
            assert_eq!(got, expected, "slug={slug} année={year}");
        }
    }
    reg
}

// ---------------------------------------------------------------------------
// Scénario complet : parent qui change selon l'année
// ---------------------------------------------------------------------------

/// - `dioecesana/d` : non applicable avant 1975 ; inclut `conferentiarum/c1`
///   1975–1999, `conferentiarum/c2` 2000–2049, rien à partir de 2050.
/// - `alia/z` : présent sur disque, jamais dans la chaîne.
fn scenario(name: &str) -> Rite {
    let r = Rite::new(name);
    r.composition(
        "dioecesana/d",
        "  - from: 1975\n    to: 1999\n    include: conferentiarum/c1\n  - from: 2000\n    to: 2049\n    include: conferentiarum/c2\n  - from: 2050\n",
    );
    // Historique général à deux versions, temporalité changeante.
    r.feast(
        "generale",
        "temporale/epi.yaml",
        r#"version: 1
category: 0
class: lord
history:
  - from: 1969
    to: 1990
    date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: albus
    has_vigil_mass: true
  - from: 1991
    date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: aureus
"#,
    );
    r.feast(
        "generale",
        "sanctorale/05/s.yaml",
        &full(5, 1, 10, "memoria", "albus"),
    );
    r.feast(
        "generale",
        "sanctorale/03/iosephi.yaml",
        r#"version: 1
category: 1
class: saint
history:
  - from: 1969
    to: 2007
    date: { month: 3, day: 19 }
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      - collides: epi
        offset: 1
  - from: 2008
    date: { month: 3, day: 19 }
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      - collides: epi
        offset: -1
"#,
    );
    // c1 : temporalité mobile pour epi ; surcharge partielle de s.
    r.feast(
        "conferentiarum/c1",
        "temporale/epi.yaml",
        "version: 1\ncategory: 0\nhistory:\n  - mobile: { anchor: epiphania, offset: 0 }\n",
    );
    r.feast(
        "conferentiarum/c1",
        "sanctorale/s.yaml",
        "version: 1\ncategory: 3\nhistory:\n  - from: 1980\n    to: 1995\n    color: rubeus\n",
    );
    // c2 : autre surcharge ; transfers vidés explicitement pour iosephi.
    r.feast(
        "conferentiarum/c2",
        "sanctorale/s.yaml",
        "version: 1\ncategory: 3\nhistory:\n  - precedence: 11\n    has_vigil_mass: false\n",
    );
    r.feast(
        "conferentiarum/c2",
        "sanctorale/iosephi.yaml",
        "version: 1\ncategory: 1\nhistory:\n  - from: 2005\n    to: 2020\n    transfers: []\n",
    );
    // d : fête propre (union, introduite localement) et surcharge de epi.
    r.feast(
        "dioecesana/d",
        "sanctorale/patroni.yaml",
        r#"version: 1
category: 2
class: proper
history:
  - from: 1980
    date: { month: 9, day: 9 }
    precedence: 4
    nature: sollemnitas
    color: albus
"#,
    );
    r.feast(
        "dioecesana/d",
        "temporale/epi.yaml",
        "version: 1\ncategory: 0\nclass: lord\nhistory:\n  - from: 2000\n    to: 2010\n    period: tempus_nativitatis\n",
    );
    // alia/z : hors chaîne, ne doit rien changer.
    r.feast(
        "alia/z",
        "sanctorale/s.yaml",
        "version: 1\ncategory: 1\nhistory:\n  - color: niger\n",
    );
    r.feast(
        "alia/z",
        "sanctorale/z_only.yaml",
        &full(2, 2, 12, "memoria", "albus"),
    );
    r
}

#[test]
fn reference_year_by_year_with_composition_changes() {
    let r = scenario("reference");
    let reg = assert_matches_reference(&r, "dioecesana/d");

    // Contrôles ciblés en complément du pliage.
    let epi = reg.get("epi").unwrap();
    let b: Vec<_> = epi.history.iter().map(|e| (e.from, e.to)).collect();
    assert_eq!(
        b,
        vec![
            (1969, 1974),
            (1975, 1990),
            (1991, 1999),
            (2000, 2010),
            (2011, 2399)
        ]
    );
    assert!(matches!(
        epi.history[1].temporality,
        Some(Temporality::Mobile { .. })
    ));
    // Hors c1 (2011+), retour à la date fixe générale.
    assert!(matches!(
        epi.history[4].temporality,
        Some(Temporality::Fixed { .. })
    ));
    // Lot 3d : pas de scope effectif ; spécificité par segment.
    assert_eq!(epi.scope, None);
    // [g] 1969–1974 ; [g, c1, d] avec c1 1975–1999 ; d (position 2)
    // 2000–2010 ; generale seule ensuite, y compris à travers le changement
    // de chaîne de 2050 (position 0 inchangée : segment non coupé).
    let spec: Vec<usize> = epi.history.iter().map(|e| e.specificity).collect();
    assert_eq!(spec, vec![0, 1, 1, 2, 0]);

    let patroni = reg.get("patroni").unwrap();
    assert!(patroni.active_version_for(1974).is_none());
    assert!(patroni.active_version_for(1980).is_some());
    // Lot 3c : la catégorie relève de l'univers global (`identity.rs`).
    assert_eq!(patroni.category, None);

    assert!(!reg.contains("z_only"));
}

#[test]
fn reference_for_generale_and_for_conference_targets() {
    let r = scenario("reference_other_targets");
    assert_matches_reference(&r, "generale");
    assert_matches_reference(&r, "conferentiarum/c1");
    assert_matches_reference(&r, "conferentiarum/c2");
}

#[test]
fn deterministic_build() {
    let r = scenario("deterministic");
    assert_eq!(
        r.build("dioecesana/d").unwrap(),
        r.build("dioecesana/d").unwrap()
    );
}

// ---------------------------------------------------------------------------
// 7.3 — composition
// ---------------------------------------------------------------------------

#[test]
fn target_not_applicable_falls_back_to_generale() {
    let r = Rite::new("not_applicable");
    r.composition("dioecesana/d", "  - from: 2000\n");
    r.feast(
        "generale",
        "sanctorale/s.yaml",
        &full(5, 1, 10, "memoria", "albus"),
    );
    r.feast(
        "dioecesana/d",
        "sanctorale/s.yaml",
        "version: 1\ncategory: 1\nhistory:\n  - color: rubeus\n",
    );
    let reg = r.build("dioecesana/d").unwrap();
    let s = reg.get("s").unwrap();
    assert_eq!(
        s.active_version_for(1999).unwrap().color,
        Some(Color::Albus)
    );
    assert_eq!(
        s.active_version_for(2000).unwrap().color,
        Some(Color::Rubeus)
    );
}

#[test]
fn included_source_not_applicable_is_an_error() {
    let r = Rite::new("included_not_applicable");
    r.composition("dioecesana/d", "  - include: conferentiarum/c\n");
    r.composition("conferentiarum/c", "  - from: 2000\n");
    let err = r.build("dioecesana/d").unwrap_err();
    assert!(matches!(
        err,
        ForgeError::Composition(CompositionError::IncludedSourceNotApplicable { year: 1969, .. })
    ));
}

#[test]
fn no_parent_inferred_from_path_or_category() {
    // d n'inclut rien : conferentiarum/c ne contribue pas, malgré sa présence.
    let r = Rite::new("no_inference");
    r.composition("dioecesana/d", "  - from: 1969\n");
    r.feast(
        "generale",
        "sanctorale/s.yaml",
        &full(5, 1, 10, "memoria", "albus"),
    );
    r.feast(
        "conferentiarum/c",
        "sanctorale/s.yaml",
        "version: 1\ncategory: 1\nhistory:\n  - color: rubeus\n",
    );
    let reg = r.build("dioecesana/d").unwrap();
    assert_eq!(reg.get("s").unwrap().history[0].color, Some(Color::Albus));

    let graph = CompositionGraph::load(&r.root, &id("dioecesana/d")).unwrap();
    let epochs = composition_epochs(&graph, &id("dioecesana/d")).unwrap();
    let loaded: Vec<String> = load_epoch_sources(&r.root, &epochs)
        .unwrap()
        .keys()
        .map(|k| k.to_string())
        .collect();
    assert_eq!(loaded, vec!["dioecesana/d", "generale"]);
}

// ---------------------------------------------------------------------------
// 7.4 — ingestion
// ---------------------------------------------------------------------------

#[test]
fn generale_missing_is_an_error() {
    let r = Rite::bare("generale_missing");
    let err = r.build("generale").unwrap_err();
    assert!(matches!(err, ForgeError::GeneraleMissing { .. }));

    let err = load_source(&r.root, &SourceId::generale()).unwrap_err();
    assert!(matches!(err, ForgeError::GeneraleMissing { .. }));
}

#[test]
fn empty_generale_is_accepted() {
    let r = Rite::new("generale_empty");
    let reg = r.build("generale").unwrap();
    assert!(reg.is_empty());
}

#[test]
fn included_source_missing_is_an_error() {
    let r = Rite::new("included_missing");
    r.composition("dioecesana/d", "  - include: conferentiarum/absent\n");
    let err = r.build("dioecesana/d").unwrap_err();
    assert!(matches!(
        err,
        ForgeError::Composition(CompositionError::UnknownSource { .. })
    ));
}

#[test]
fn diocesan_target_without_composition_is_an_error() {
    let r = Rite::new("missing_composition");
    fs::create_dir_all(r.root.join("dioecesana/d")).unwrap();
    let err = r.build("dioecesana/d").unwrap_err();
    assert!(matches!(
        err,
        ForgeError::Composition(CompositionError::MissingComposition { .. })
    ));
}

#[test]
fn each_chain_source_loaded_once_and_only_chain_sources() {
    let r = scenario("loaded_sources");
    let graph = CompositionGraph::load(&r.root, &id("dioecesana/d")).unwrap();
    let epochs = composition_epochs(&graph, &id("dioecesana/d")).unwrap();
    let sources = load_epoch_sources(&r.root, &epochs).unwrap();
    let keys: Vec<String> = sources.keys().map(|k| k.to_string()).collect();
    // `generale` présent une seule fois (clé de map) ; `alia/z` absent.
    assert_eq!(
        keys,
        vec![
            "conferentiarum/c1",
            "conferentiarum/c2",
            "dioecesana/d",
            "generale"
        ]
    );
    let generale_in_chains = epochs
        .iter()
        .filter(|e| e.chain.iter().filter(|s| s.is_generale()).count() == 1)
        .count();
    assert_eq!(generale_in_chains, epochs.len());
}

#[test]
fn duplicate_slug_in_source_is_an_error() {
    let r = Rite::new("duplicate_slug");
    r.feast(
        "generale",
        "temporale/s.yaml",
        &full(5, 1, 10, "memoria", "albus"),
    );
    r.feast(
        "generale",
        "sanctorale/05/s.yaml",
        &full(5, 1, 10, "memoria", "albus"),
    );
    let err = r.build("generale").unwrap_err();
    assert!(matches!(err, ForgeError::DuplicateSlugInSource { .. }));
}

#[test]
fn legacy_root_layout_rejected_by_new_pipeline() {
    let r = Rite::new("legacy_layout");
    r.feast(
        "generale",
        "sanctorale/s.yaml",
        "version: 1\ncategory: 1\nclass: saint\ndate:\n  month: 5\n  day: 1\nhistory:\n  - precedence: 10\n    nature: memoria\n    color: albus\n",
    );
    let err = r.build("generale").unwrap_err();
    assert!(matches!(err, ForgeError::Parse(_)));
}

#[test]
fn files_outside_temporale_and_sanctorale_ignored() {
    let r = Rite::new("outside_dirs");
    r.feast(
        "generale",
        "sanctorale/s.yaml",
        &full(5, 1, 10, "memoria", "albus"),
    );
    // i18n et répertoire mal orthographié : jamais lus comme célébrations.
    r.feast("generale", "i18n/la/s.yaml", "1969:\n  title: x\n");
    r.feast("generale", "tamporale/t.yaml", "garbage: [");
    let reg = r.build("generale").unwrap();
    assert_eq!(reg.len(), 1);
}
