//! Tests d'intégration : identité des sources et résolution de composition.
//!
//! Fixtures temporaires et synthétiques sous `CARGO_TARGET_TMPDIR`, selon la
//! taxonomie plate adoptée (`generale/`, `conferentiarum/`, `dioecesana/`,
//! `alia/`). Aucune dépendance au corpus réel, aux locks ni à `full_range`.

use std::fs;
use std::path::PathBuf;

use liturgical_calendar_forge::ForgeError;
use liturgical_calendar_forge::composition::{CompositionError, CompositionGraph, SourceId};
use liturgical_calendar_forge::identity::list_rite_sources;

struct Rite {
    root: PathBuf,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("composition_resolution")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).expect("purge fixture");
        }
        fs::create_dir_all(root.join("generale")).unwrap();
        Rite { root }
    }

    /// Crée le répertoire de la source, avec `composition.yaml` si fourni.
    fn source(&self, id: &str, composition: Option<&str>) -> &Self {
        let dir = self.root.join(id);
        fs::create_dir_all(&dir).unwrap();
        if let Some(c) = composition {
            fs::write(dir.join("composition.yaml"), c).unwrap();
        }
        self
    }

    fn load(&self, target: &str) -> Result<CompositionGraph, CompositionError> {
        CompositionGraph::load(&self.root, &id(target))
    }

    fn chain(&self, target: &str, year: u16) -> Vec<String> {
        self.load(target)
            .unwrap()
            .chain(&id(target), year)
            .unwrap()
            .iter()
            .map(|s| s.to_string())
            .collect()
    }
}

fn id(s: &str) -> SourceId {
    SourceId::parse(s).unwrap()
}

fn comp(history: &str) -> String {
    format!("version: 1\nhistory:\n{history}")
}

// ── Absence de composition.yaml selon la catégorie ──────────────────────────

#[test]
fn generale_needs_no_composition() {
    let r = Rite::new("generale");
    assert_eq!(r.chain("generale", 2025), ["generale"]);
}

#[test]
fn dioecesana_without_composition_is_missing_composition() {
    let r = Rite::new("dioc_missing");
    r.source("dioecesana/d", None);
    assert!(matches!(
        r.load("dioecesana/d"),
        Err(CompositionError::MissingComposition { source, .. }) if source == id("dioecesana/d")
    ));
}

#[test]
fn alia_without_composition_is_missing_composition() {
    let r = Rite::new("alia_missing");
    r.source("alia/a", None);
    assert!(matches!(
        r.load("alia/a"),
        Err(CompositionError::MissingComposition { .. })
    ));
}

#[test]
fn included_source_without_required_composition_is_missing_composition() {
    let r = Rite::new("included_missing");
    r.source("alia/a", None)
        .source("dioecesana/d", Some(&comp("  - include: alia/a\n")));
    assert!(matches!(
        r.load("dioecesana/d"),
        Err(CompositionError::MissingComposition { source, .. }) if source == id("alia/a")
    ));
}

// ── Conférences : fichier obligatoire ───────────────────────────────────────

#[test]
fn conference_without_composition_is_missing_composition() {
    let r = Rite::new("conf_nofile");
    r.source("conferentiarum/galliae", None);
    assert!(matches!(
        r.load("conferentiarum/galliae"),
        Err(CompositionError::MissingComposition { source, .. })
            if source == id("conferentiarum/galliae")
    ));
}

#[test]
fn conference_from_1969_applies_on_whole_range() {
    let r = Rite::new("conf_full_range");
    r.source("conferentiarum/galliae", Some(&comp("  - from: 1969\n")));
    for y in [1969, 1985, 2025, 2399] {
        assert_eq!(
            r.chain("conferentiarum/galliae", y),
            ["generale", "conferentiarum/galliae"]
        );
    }
}

#[test]
fn conference_with_file_defines_applicability() {
    let r = Rite::new("conf_file");
    r.source(
        "conferentiarum/galliae",
        Some(&comp("  - from: 1980\n    to: 1999\n")),
    );
    assert_eq!(r.chain("conferentiarum/galliae", 1979), ["generale"]);
    assert_eq!(
        r.chain("conferentiarum/galliae", 1980),
        ["generale", "conferentiarum/galliae"]
    );
    assert_eq!(r.chain("conferentiarum/galliae", 2000), ["generale"]);
}

#[test]
fn conference_file_with_include_is_rejected() {
    let r = Rite::new("conf_include");
    r.source("alia/a", Some(&comp("  - {}\n")))
        .source("conferentiarum/c", Some(&comp("  - include: alia/a\n")));
    assert!(matches!(
        r.load("conferentiarum/c"),
        Err(CompositionError::IncludeNotAllowed { .. })
    ));
}

// ── Historiques ─────────────────────────────────────────────────────────────

#[test]
fn single_entry_history_defaults_from_1969() {
    let r = Rite::new("single");
    r.source("dioecesana/d", Some(&comp("  - {}\n")));
    assert_eq!(r.chain("dioecesana/d", 1969), ["generale", "dioecesana/d"]);
}

#[test]
fn multi_entry_history_changes_parent_by_year() {
    let r = Rite::new("multi");
    r.source("conferentiarum/c", Some(&comp("  - from: 1969\n")))
        .source("alia/a", Some(&comp("  - {}\n")))
        .source(
            "dioecesana/d",
            Some(&comp(
                "  - from: 1969\n    include: alia/a\n  - from: 2000\n    include: conferentiarum/c\n",
            )),
        );
    assert_eq!(
        r.chain("dioecesana/d", 1999),
        ["generale", "alia/a", "dioecesana/d"]
    );
    assert_eq!(
        r.chain("dioecesana/d", 2000),
        ["generale", "conferentiarum/c", "dioecesana/d"]
    );
}

#[test]
fn transitive_chain_general_to_specific_with_alia_edges() {
    let r = Rite::new("transitive");
    r.source("conferentiarum/c", Some(&comp("  - from: 1969\n")))
        .source(
            "dioecesana/d1",
            Some(&comp("  - include: conferentiarum/c\n")),
        )
        .source("alia/a", Some(&comp("  - include: dioecesana/d1\n")))
        .source("dioecesana/d2", Some(&comp("  - include: alia/a\n")));
    assert_eq!(
        r.chain("dioecesana/d2", 2025),
        [
            "generale",
            "conferentiarum/c",
            "dioecesana/d1",
            "alia/a",
            "dioecesana/d2"
        ]
    );
}

// ── Trous, chevauchements, désordre ─────────────────────────────────────────

#[test]
fn gap_between_periods_means_not_applicable() {
    let r = Rite::new("gap");
    r.source(
        "dioecesana/d",
        Some(&comp("  - from: 1969\n    to: 1975\n  - from: 1990\n")),
    );
    assert_eq!(r.chain("dioecesana/d", 1975), ["generale", "dioecesana/d"]);
    assert_eq!(r.chain("dioecesana/d", 1980), ["generale"]);
    assert_eq!(r.chain("dioecesana/d", 1990), ["generale", "dioecesana/d"]);
}

#[test]
fn overlap_and_unordered_periods_are_rejected_on_load() {
    let r = Rite::new("overlap");
    r.source(
        "dioecesana/o",
        Some(&comp("  - from: 1970\n    to: 1990\n  - from: 1980\n")),
    )
    .source(
        "dioecesana/u",
        Some(&comp("  - from: 1990\n  - from: 1980\n")),
    );
    assert!(matches!(
        r.load("dioecesana/o"),
        Err(CompositionError::OverlappingPeriods { .. })
    ));
    assert!(matches!(
        r.load("dioecesana/u"),
        Err(CompositionError::UnorderedPeriods { .. })
    ));
}

// ── Cible non applicable / inclusion active vers source inactive ───────────

#[test]
fn target_not_yet_applicable_falls_back_to_generale() {
    let r = Rite::new("fallback");
    r.source("conferentiarum/galliae", Some(&comp("  - from: 1969\n")))
        .source(
            "dioecesana/sancti_stephani",
            Some(&comp(
                "  - from: 1970\n    include: conferentiarum/galliae\n",
            )),
        );
    assert_eq!(r.chain("dioecesana/sancti_stephani", 1969), ["generale"]);
    assert_eq!(
        r.chain("dioecesana/sancti_stephani", 1970),
        [
            "generale",
            "conferentiarum/galliae",
            "dioecesana/sancti_stephani"
        ]
    );
}

#[test]
fn active_include_to_inactive_source_is_an_error() {
    let r = Rite::new("inactive_include");
    r.source("alia/a", Some(&comp("  - from: 1990\n")))
        .source("dioecesana/d", Some(&comp("  - include: alia/a\n")));
    let g = r.load("dioecesana/d").unwrap();
    assert_eq!(
        g.chain(&id("dioecesana/d"), 1989),
        Err(CompositionError::IncludedSourceNotApplicable {
            declaring: id("dioecesana/d"),
            included: id("alia/a"),
            year: 1989,
        })
    );
    assert!(g.chain(&id("dioecesana/d"), 1990).is_ok());
    assert!(matches!(
        g.validate_all_years(&id("dioecesana/d")),
        Err(CompositionError::IncludedSourceNotApplicable { year: 1969, .. })
    ));
}

#[test]
fn explicit_absence_of_include_makes_intermediate_gap_valid() {
    let r = Rite::new("explicit_absence");
    r.source("alia/a", Some(&comp("  - from: 1990\n"))).source(
        "dioecesana/d",
        Some(&comp(
            "  - from: 1969\n  - from: 1990\n    include: alia/a\n",
        )),
    );
    let g = r.load("dioecesana/d").unwrap();
    g.validate_all_years(&id("dioecesana/d")).unwrap();
    assert_eq!(r.chain("dioecesana/d", 1989), ["generale", "dioecesana/d"]);
}

// ── Découverte : présence exigée hors de la cible ──────────────────────────

#[test]
fn discovery_requires_composition_for_every_non_general_source() {
    for (n, source) in ["conferentiarum/c", "dioecesana/d", "alia/a"]
        .into_iter()
        .enumerate()
    {
        let r = Rite::new(&format!("discovery{n}"));
        r.source(source, None);
        // La cible `generale` ne l'atteint pas : le chargement du graphe passe.
        r.load("generale").unwrap();
        let err = list_rite_sources(&r.root).unwrap_err();
        assert!(
            matches!(
                &err,
                ForgeError::Composition(CompositionError::MissingComposition { source: s, .. })
                    if *s == id(source)
            ),
            "{err:?}"
        );
        r.source(source, Some(&comp("  - from: 1969\n")));
        list_rite_sources(&r.root).unwrap();
    }
}

// ── Cycles ──────────────────────────────────────────────────────────────────

#[test]
fn self_include_is_a_cycle() {
    let r = Rite::new("self");
    r.source("dioecesana/d", Some(&comp("  - include: dioecesana/d\n")));
    let g = r.load("dioecesana/d").unwrap();
    assert!(matches!(
        g.validate_all_years(&id("dioecesana/d")),
        Err(CompositionError::Cycle { year: 1969, .. })
    ));
}

#[test]
fn simple_cycle_is_detected() {
    let r = Rite::new("cycle");
    r.source("alia/a", Some(&comp("  - include: alia/b\n")))
        .source("alia/b", Some(&comp("  - include: alia/a\n")));
    let g = r.load("alia/a").unwrap();
    assert!(matches!(
        g.chain(&id("alia/a"), 2000),
        Err(CompositionError::Cycle { .. })
    ));
}

#[test]
fn cycle_limited_to_a_period_only_exists_in_that_period() {
    let r = Rite::new("cycle_period");
    r.source("alia/a", Some(&comp("  - include: alia/b\n")))
        .source(
            "alia/b",
            Some(&comp(
                "  - from: 1969\n    to: 1999\n  - from: 2000\n    include: alia/a\n",
            )),
        );
    let g = r.load("alia/a").unwrap();
    assert!(g.chain(&id("alia/a"), 1999).is_ok());
    assert!(matches!(
        g.chain(&id("alia/a"), 2000),
        Err(CompositionError::Cycle { year: 2000, .. })
    ));
    assert!(matches!(
        g.validate_all_years(&id("alia/a")),
        Err(CompositionError::Cycle { year: 2000, .. })
    ));
}

#[test]
fn opposite_edges_on_disjoint_periods_are_valid() {
    let r = Rite::new("disjoint_edges");
    r.source(
        "alia/a",
        Some(&comp(
            "  - from: 1969\n    include: alia/b\n  - from: 2000\n",
        )),
    )
    .source(
        "alia/b",
        Some(&comp(
            "  - from: 1969\n  - from: 2000\n    include: alia/a\n",
        )),
    );
    for t in ["alia/a", "alia/b"] {
        r.load(t).unwrap().validate_all_years(&id(t)).unwrap();
    }
    assert_eq!(r.chain("alia/a", 1990), ["generale", "alia/b", "alia/a"]);
    assert_eq!(r.chain("alia/b", 2010), ["generale", "alia/a", "alia/b"]);
}

// ── Références inconnues, répertoires absents, chemins invalides ───────────

#[test]
fn unknown_target_directory_is_unknown_source() {
    let r = Rite::new("unknown_target");
    assert!(matches!(
        r.load("dioecesana/absent"),
        Err(CompositionError::UnknownSource {
            referenced_by: None,
            ..
        })
    ));
}

#[test]
fn include_of_missing_directory_is_an_error_even_in_inactive_period() {
    let r = Rite::new("unknown_include");
    // La période référençante n'est pas active en 2025, la référence reste vérifiée.
    r.source(
        "dioecesana/d",
        Some(&comp(
            "  - from: 1969\n    to: 1980\n    include: alia/absent\n  - from: 1990\n",
        )),
    );
    assert!(matches!(
        r.load("dioecesana/d"),
        Err(CompositionError::UnknownSource { source, referenced_by: Some(by) })
            if source == id("alia/absent") && by == id("dioecesana/d")
    ));
}

#[test]
fn include_directory_check_only_covers_reachable_subgraph() {
    let r = Rite::new("unrelated_ignored");
    r.source("dioecesana/d", Some(&comp("  - {}\n")))
        // Source sans rapport, invalide : ne doit pas être explorée.
        .source("dioecesana/broken", Some("not: [valid"));
    r.load("dioecesana/d").unwrap();
}

#[test]
fn invalid_include_paths_are_rejected_before_any_filesystem_access() {
    let r = Rite::new("bad_paths");
    for (n, bad) in [
        "/etc",
        "dioecesana/../generale",
        "../outside",
        "universale/x",
        "alia/a/b",
        "alia",
        "generale",
    ]
    .iter()
    .enumerate()
    {
        let name = format!("dioecesana/bad{n}");
        r.source(&name, Some(&comp(&format!("  - include: {bad}\n"))));
        let err = r.load(&name).unwrap_err();
        let ok = match (*bad, &err) {
            ("generale", CompositionError::RedundantGeneralInclude { .. }) => true,
            ("generale", _) => false,
            (_, CompositionError::InvalidInclude { .. }) => true,
            _ => false,
        };
        assert!(ok, "{bad}: {err:?}");
    }
}

#[test]
fn invalid_target_ids_are_rejected_by_parse() {
    for raw in [
        "/abs",
        "dioecesana/../x",
        "dioecesana/a/b",
        "nationalia/x",
        "",
    ] {
        assert!(matches!(
            SourceId::parse(raw),
            Err(CompositionError::InvalidSourceId { .. })
        ));
    }
}

// ── Schéma et domaine, via load ─────────────────────────────────────────────

#[test]
fn schema_errors_surface_through_load() {
    let r = Rite::new("schema");
    r.source("dioecesana/v2", Some("version: 2\nhistory:\n  - {}\n"))
        .source("dioecesana/empty", Some("version: 1\nhistory: []\n"))
        .source("dioecesana/list", Some(&comp("  - include: [alia/a]\n")))
        .source("dioecesana/nofrom", Some(&comp("  - from: 1969\n  - {}\n")))
        .source("dioecesana/range", Some(&comp("  - from: 1900\n")));
    assert!(matches!(
        r.load("dioecesana/v2"),
        Err(CompositionError::UnsupportedVersion { .. })
    ));
    assert!(matches!(
        r.load("dioecesana/empty"),
        Err(CompositionError::EmptyHistory { .. })
    ));
    assert!(matches!(
        r.load("dioecesana/list"),
        Err(CompositionError::MalformedYaml { .. })
    ));
    assert!(matches!(
        r.load("dioecesana/nofrom"),
        Err(CompositionError::MissingFrom { .. })
    ));
    assert!(matches!(
        r.load("dioecesana/range"),
        Err(CompositionError::InvalidRange { .. })
    ));
}

#[test]
fn chain_rejects_years_outside_domain() {
    let r = Rite::new("years");
    r.source("dioecesana/d", Some(&comp("  - {}\n")));
    let g = r.load("dioecesana/d").unwrap();
    assert!(matches!(
        g.chain(&id("dioecesana/d"), 1968),
        Err(CompositionError::YearOutOfRange { .. })
    ));
    assert!(matches!(
        g.chain(&id("dioecesana/d"), 10000),
        Err(CompositionError::YearOutOfRange { .. })
    ));
    assert!(g.chain(&id("dioecesana/d"), 9999).is_ok());
}

#[test]
fn resolution_is_deterministic_across_loads() {
    let r = Rite::new("determinism");
    r.source("conferentiarum/c", Some(&comp("  - from: 1969\n")))
        .source(
            "dioecesana/d",
            Some(&comp("  - include: conferentiarum/c\n")),
        );
    let a = r.chain("dioecesana/d", 2025);
    let b = r.chain("dioecesana/d", 2025);
    assert_eq!(a, b);
    assert_eq!(a.iter().filter(|s| *s == "generale").count(), 1);
}

#[test]
fn composition_error_converts_into_forge_error() {
    let e: ForgeError = CompositionError::YearOutOfRange { year: 1 }.into();
    assert!(matches!(e, ForgeError::Composition(_)));
}
