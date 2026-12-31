//! Tests unitaires : résolution i18n sur la composition commune.
//!
//! Rites synthétiques écrits sous un répertoire temporaire propre au test ;
//! aucun lock, aucun corpus réel. Les FeastID sont des entiers arbitraires
//! (la fonction pure ne les interprète pas) ; l'association au `FeastIdTable`
//! global est testée en intégration (`tests/i18n_composition.rs`).

use crate::years::YearRange;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use crate::composition::SourceId;
use crate::effective::build_effective_registry_with_epochs;
use crate::error::{ForgeError, ParseError};
use crate::i18n::{
    I18nDiagnostic, LabelTable, SourceDicts, load_epoch_dicts, parse_source_dict,
    resolve_label_table,
};

struct Rite {
    root: PathBuf,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir()
            .join(format!("forge_i18n_resolution_{}", std::process::id()))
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

    /// Célébration fixe, `from` explicite.
    fn feast(&self, source: &str, slug: &str, month: u8, day: u8, from: u16) -> &Self {
        self.write(
            &format!("{source}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: {month}, day: {day} }}\n    from: {from}\n    precedence: 11\n    nature: memoria\n    color: albus\n"
            ),
        )
    }

    fn i18n(&self, source: &str, lang: &str, slug: &str, body: &str) -> &Self {
        self.write(
            &format!("{source}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n{body}"),
        )
    }
}

type Resolved = (LabelTable, Vec<String>, Vec<I18nDiagnostic>);

fn run(r: &Rite, target: &str) -> Result<Resolved, ForgeError> {
    let target = SourceId::parse(target).unwrap();
    let (epochs, registry) = build_effective_registry_with_epochs(&r.root, &target)?;
    let dicts = load_epoch_dicts(&r.root, &epochs)?;
    let ids = ids_of(&registry);
    resolve_label_table(&epochs, &dicts, &registry, &ids, YearRange::DEFAULT)
}

fn ids_of(registry: &crate::FeastRegistry) -> BTreeMap<String, u16> {
    registry
        .iter()
        .map(|f| f.slug.as_str())
        .chain(registry.ferial.slugs())
        .enumerate()
        .map(|(i, slug)| (slug.to_owned(), i as u16 + 1))
        .collect()
}

/// `(label, annotation)` de `slug`/`lang` pour `year` ; exactement une tranche.
fn at(
    t: &LabelTable,
    ids: &BTreeMap<String, u16>,
    slug: &str,
    lang: &str,
    year: u16,
) -> (String, Option<String>) {
    let id = ids[slug];
    let hits: Vec<_> = t
        .iter()
        .filter(|((i, f, to, l), _)| *i == id && l == lang && *f <= year && year <= *to)
        .collect();
    assert_eq!(hits.len(), 1, "{slug}/{lang}/{year} : {hits:?}");
    (hits[0].1.label.clone(), hits[0].1.annotation.clone())
}

fn slices(t: &LabelTable, ids: &BTreeMap<String, u16>, slug: &str, lang: &str) -> Vec<(u16, u16)> {
    let id = ids[slug];
    t.keys()
        .filter(|(i, _, _, l)| *i == id && l == lang)
        .map(|(_, f, to, _)| (*f, *to))
        .collect()
}

fn ids_for(r: &Rite, target: &str) -> BTreeMap<String, u16> {
    let (_, reg) =
        build_effective_registry_with_epochs(&r.root, &SourceId::parse(target).unwrap()).unwrap();
    ids_of(&reg)
}

fn s(x: &str) -> String {
    x.to_owned()
}

/// Rite de base : `generale` (alpha 10/07, beta 11/07), `conferentiarum/c`,
/// `dioecesana/d` qui inclut `c` pour toute la période.
fn base(name: &str) -> Rite {
    let r = Rite::new(name);
    r.feast("generale", "alpha", 7, 10, 1969)
        .feast("generale", "beta", 7, 11, 1969)
        .i18n(
            "generale",
            "la",
            "alpha",
            "  - label: \"Alpha generalis\"\n    annotation: \"Annotatio generalis\"\n",
        )
        .i18n("generale", "la", "beta", "  - label: \"Beta generalis\"\n")
        .i18n(
            "generale",
            "fr_FR",
            "alpha",
            "  - label: \"Alpha général\"\n    annotation: \"Annotation générale\"\n",
        )
        .write("conferentiarum/c/sanctorale/.keep", "")
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - include: conferentiarum/c\n",
        );
    r
}

// 1 ─ traduction disponible uniquement dans generale/
#[test]
fn general_only() {
    let r = base("general_only");
    let (t, langs, d) = run(&r, "generale").unwrap();
    let ids = ids_for(&r, "generale");
    assert_eq!(langs, vec![s("fr_FR"), s("la")]);
    assert_eq!(
        at(&t, &ids, "alpha", "la", 2000),
        (s("Alpha generalis"), Some(s("Annotatio generalis")))
    );
    assert_eq!(slices(&t, &ids, "alpha", "la"), vec![(1969, 2399)]);
    assert!(
        d.iter()
            .all(|x| !matches!(x, I18nDiagnostic::InactiveEntry { .. }))
    );
}

// 2 + 5 ─ la conférence surcharge le général ; label local, annotation générale conservée
#[test]
fn conference_overrides_general_keeps_general_annotation() {
    let r = base("conf_over");
    r.i18n(
        "conferentiarum/c",
        "la",
        "alpha",
        "  - label: \"Alpha c\"\n",
    );
    let (t, _, _) = run(&r, "conferentiarum/c").unwrap();
    let ids = ids_for(&r, "conferentiarum/c");
    assert_eq!(
        at(&t, &ids, "alpha", "la", 1990),
        (s("Alpha c"), Some(s("Annotatio generalis")))
    );
    // La cible générale n'est pas affectée par la conférence.
    let (tg, _, _) = run(&r, "generale").unwrap();
    assert_eq!(
        at(&tg, &ids_for(&r, "generale"), "alpha", "la", 1990).0,
        "Alpha generalis"
    );
}

// 3 ─ le diocèse surcharge la conférence ; 4 ─ absence locale : héritage
#[test]
fn diocese_overrides_conference_and_inherits() {
    let r = base("dio_over");
    r.i18n(
        "conferentiarum/c",
        "la",
        "alpha",
        "  - label: \"Alpha c\"\n",
    )
    .i18n("conferentiarum/c", "la", "beta", "  - label: \"Beta c\"\n")
    .i18n("dioecesana/d", "la", "alpha", "  - label: \"Alpha d\"\n");
    let (t, _, _) = run(&r, "dioecesana/d").unwrap();
    let ids = ids_for(&r, "dioecesana/d");
    assert_eq!(at(&t, &ids, "alpha", "la", 2010).0, "Alpha d");
    assert_eq!(
        at(&t, &ids, "beta", "la", 2010).0,
        "Beta c",
        "d sans fichier beta : hérite de c"
    );
}

// 6 ─ annotation seule : le label général n'est pas effacé
#[test]
fn annotation_only_override_keeps_general_label() {
    let r = base("ann_only");
    r.i18n(
        "dioecesana/d",
        "fr_FR",
        "alpha",
        "  - annotation: \"Annotation du diocèse\"\n",
    );
    let (t, _, _) = run(&r, "dioecesana/d").unwrap();
    let ids = ids_for(&r, "dioecesana/d");
    assert_eq!(
        at(&t, &ids, "alpha", "fr_FR", 2010),
        (s("Alpha général"), Some(s("Annotation du diocèse")))
    );
}

// `null` ≡ absent
#[test]
fn null_label_is_absence() {
    let r = base("null_label");
    r.i18n(
        "dioecesana/d",
        "la",
        "alpha",
        "  - label: ~\n    annotation: \"Nova\"\n",
    );
    let (t, _, _) = run(&r, "dioecesana/d").unwrap();
    assert_eq!(
        at(&t, &ids_for(&r, "dioecesana/d"), "alpha", "la", 2010),
        (s("Alpha generalis"), Some(s("Nova")))
    );
}

// 7 + 14 ─ aucune traduction fr_FR dans la chaîne : enregistrement latin COMPLET + diagnostic
#[test]
fn language_fallback_is_whole_record_with_warning() {
    let r = base("fallback");
    r.i18n(
        "conferentiarum/c",
        "la",
        "beta",
        "  - label: \"Beta c\"\n    annotation: \"Nota c\"\n",
    );
    let (t, _, d) = run(&r, "conferentiarum/c").unwrap();
    let ids = ids_for(&r, "conferentiarum/c");
    // `beta` n'a aucune entrée fr_FR : latin complet (label ET annotation).
    assert_eq!(
        at(&t, &ids, "beta", "fr_FR", 2000),
        (s("Beta c"), Some(s("Nota c")))
    );
    assert!(d.contains(&I18nDiagnostic::LatinFallback {
        slug: s("beta"),
        lang: s("fr_FR"),
        from: 1969,
        to: 2399
    }));
    // `alpha` est traduite en fr_FR : pas de repli.
    assert!(
        !d.iter()
            .any(|x| matches!(x, I18nDiagnostic::LatinFallback { slug, .. } if slug == "alpha"))
    );
}

// D-5 ─ annotation isolée dans la locale, sans label : jamais mélangée au latin
#[test]
fn lone_locale_annotation_is_not_mixed_with_latin() {
    let r = base("lone_ann");
    r.i18n(
        "dioecesana/d",
        "fr_FR",
        "beta",
        "  - annotation: \"Seule en français\"\n",
    );
    let (t, _, d) = run(&r, "dioecesana/d").unwrap();
    let ids = ids_for(&r, "dioecesana/d");
    assert_eq!(
        at(&t, &ids, "beta", "fr_FR", 2000),
        (s("Beta generalis"), None)
    );
    assert!(d.contains(&I18nDiagnostic::AnnotationIgnored {
        slug: s("beta"),
        lang: s("fr_FR"),
        from: 1969,
        to: 2399
    }));
}

// D-5 ─ label hérité du général + annotation locale : résultat entièrement français
#[test]
fn inherited_label_with_local_annotation_is_fully_local_language() {
    let r = base("inherit_fr");
    r.i18n(
        "dioecesana/d",
        "fr_FR",
        "alpha",
        "  - annotation: \"Locale\"\n",
    );
    let (t, _, d) = run(&r, "dioecesana/d").unwrap();
    assert_eq!(
        at(&t, &ids_for(&r, "dioecesana/d"), "alpha", "fr_FR", 2000),
        (s("Alpha général"), Some(s("Locale")))
    );
    assert!(
        d.iter()
            .all(|x| !matches!(x, I18nDiagnostic::LatinFallback { slug, .. } if slug == "alpha"))
    );
}

// 8 (D-4) ─ aucun label latin dans toute la composition : erreur
#[test]
fn missing_latin_label_is_an_error() {
    let r = base("no_latin");
    r.feast("generale", "gamma", 7, 12, 1969);
    let err = run(&r, "generale").unwrap_err();
    assert!(
        matches!(&err, ForgeError::Parse(ParseError::I18nNoLatinLabel { slug, from: 1969, to: 9999 }) if slug == "gamma"),
        "{err:?}"
    );
}

#[test]
fn latin_label_missing_on_part_of_the_period_is_an_error() {
    let r = base("latin_partial");
    r.feast("generale", "gamma", 7, 12, 1969).i18n(
        "generale",
        "la",
        "gamma",
        "  - from: 2000\n    label: \"Gamma\"\n",
    );
    let err = run(&r, "generale").unwrap_err();
    assert!(
        matches!(
            &err,
            ForgeError::Parse(ParseError::I18nNoLatinLabel {
                from: 1969,
                to: 1999,
                ..
            })
        ),
        "{err:?}"
    );
}

// 9 + 10 ─ source non applicable une partie de l'horizon ; changement de composition
#[test]
fn inapplicable_source_does_not_contribute_and_boundaries_follow_epochs() {
    let r = base("epochs");
    r.write(
        "dioecesana/d/composition.yaml",
        "version: 1\nhistory:\n  - from: 1969\n    to: 1999\n  - from: 2000\n    include: conferentiarum/c\n",
    )
    .i18n("conferentiarum/c", "la", "alpha", "  - label: \"Alpha c\"\n")
    // Entrée de c bornée à 1999 : jamais active pour d (c n'y est incluse qu'à partir de 2000).
    .i18n("conferentiarum/c", "la", "beta", "  - from: 1969\n    to: 1999\n    label: \"Beta c\"\n");
    let (t, _, d) = run(&r, "dioecesana/d").unwrap();
    let ids = ids_for(&r, "dioecesana/d");
    assert_eq!(at(&t, &ids, "alpha", "la", 1990).0, "Alpha generalis");
    assert_eq!(at(&t, &ids, "alpha", "la", 2010).0, "Alpha c");
    assert_eq!(
        slices(&t, &ids, "alpha", "la"),
        vec![(1969, 1999), (2000, 2399)]
    );
    assert_eq!(at(&t, &ids, "beta", "la", 1990).0, "Beta generalis");
    assert!(d.contains(&I18nDiagnostic::InactiveEntry {
        source: SourceId::parse("conferentiarum/c").unwrap(),
        lang: s("la"),
        slug: s("beta"),
        from: 1969,
        to: 1999,
    }));
}

// 11 ─ bornes i18n différentes des bornes structurelles
#[test]
fn i18n_boundaries_inside_a_segment_and_structural_frontiers_are_preserved() {
    let r = base("bounds");
    // `alpha` : i18n à deux entrées (1969, 1990) dans un seul segment structurel.
    r.i18n(
        "generale",
        "la",
        "alpha",
        "  - from: 1969\n    label: \"Alpha I\"\n  - from: 1990\n    label: \"Alpha II\"\n",
    );
    // `beta` : deux segments structurels (1969, 2000), une seule entrée i18n.
    r.write(
        "generale/sanctorale/beta.yaml",
        "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 7, day: 11 }\n    from: 1969\n    precedence: 11\n    nature: memoria\n    color: albus\n  - date: { month: 7, day: 11 }\n    from: 2000\n    precedence: 12\n    nature: memoria\n    color: albus\n",
    );
    let (t, _, _) = run(&r, "generale").unwrap();
    let ids = ids_for(&r, "generale");
    assert_eq!(
        slices(&t, &ids, "alpha", "la"),
        vec![(1969, 1989), (1990, 2399)]
    );
    assert_eq!(at(&t, &ids, "alpha", "la", 1989).0, "Alpha I");
    assert_eq!(at(&t, &ids, "alpha", "la", 1990).0, "Alpha II");
    // Même ensemble actif, mais la frontière structurelle reste observable.
    assert_eq!(
        slices(&t, &ids, "beta", "la"),
        vec![(1969, 1999), (2000, 2399)]
    );
    assert_eq!(
        at(&t, &ids, "beta", "la", 1999),
        at(&t, &ids, "beta", "la", 2000)
    );
}

// Le `to` i18n est effectif ; trou → repli latin documenté
#[test]
fn explicit_to_is_honoured_and_gap_falls_back() {
    let r = base("gap");
    r.i18n(
        "generale",
        "fr_FR",
        "beta",
        "  - from: 1969\n    to: 1989\n    label: \"Bêta I\"\n  - from: 2000\n    label: \"Bêta II\"\n",
    );
    let (t, _, d) = run(&r, "generale").unwrap();
    let ids = ids_for(&r, "generale");
    assert_eq!(at(&t, &ids, "beta", "fr_FR", 1989).0, "Bêta I");
    assert_eq!(
        at(&t, &ids, "beta", "fr_FR", 1995).0,
        "Beta generalis",
        "trou : repli latin"
    );
    assert_eq!(at(&t, &ids, "beta", "fr_FR", 2000).0, "Bêta II");
    assert!(d.contains(&I18nDiagnostic::LatinFallback {
        slug: s("beta"),
        lang: s("fr_FR"),
        from: 1990,
        to: 1999
    }));
}

// Intersection avec l'existence structurelle
#[test]
fn i18n_outside_structural_existence_is_ignored_by_intersection() {
    let r = base("existence");
    r.feast("generale", "gamma", 7, 12, 2000)
        .i18n("generale", "la", "gamma", "  - from: 1969\n    to: 1980\n    label: \"Gamma vetus\"\n  - from: 1990\n    label: \"Gamma\"\n");
    let (t, _, d) = run(&r, "generale").unwrap();
    let ids = ids_for(&r, "generale");
    assert_eq!(slices(&t, &ids, "gamma", "la"), vec![(2000, 2399)]);
    assert!(d.contains(&I18nDiagnostic::InactiveEntry {
        source: SourceId::generale(),
        lang: s("la"),
        slug: s("gamma"),
        from: 1969,
        to: 1980,
    }));
}

// 11 (handoff) ─ slug orphelin : erreur ; surcharge d'un slug défini en amont : autorisée
#[test]
fn orphan_slug_is_an_error_but_upstream_override_is_allowed() {
    let r = base("orphan");
    r.i18n(
        "conferentiarum/c",
        "la",
        "alpha",
        "  - label: \"Alpha c\"\n",
    ); // alpha défini seulement en generale
    assert!(run(&r, "conferentiarum/c").is_ok());
    r.i18n(
        "conferentiarum/c",
        "la",
        "ghost",
        "  - label: \"Fantôme\"\n",
    );
    let err = run(&r, "conferentiarum/c").unwrap_err();
    assert!(
        matches!(&err, ForgeError::Parse(ParseError::I18nOrphanSlug { source, lang, slug }) if source == "conferentiarum/c" && lang == "la" && slug == "ghost"),
        "{err:?}"
    );
}

// 12 ─ source hors composition : jamais lue, jamais prise en compte
#[test]
fn out_of_composition_source_is_never_read_nor_used() {
    let r = base("out_of_comp");
    r.i18n(
        "conferentiarum/c",
        "la",
        "alpha",
        "  - label: \"Alpha c\"\n",
    );
    // Le chargeur ne lit pas `c` pour la cible générale.
    let target = SourceId::generale();
    let (epochs, registry) = build_effective_registry_with_epochs(&r.root, &target).unwrap();
    let dicts = load_epoch_dicts(&r.root, &epochs).unwrap();
    assert!(!dicts.contains_key(&SourceId::parse("conferentiarum/c").unwrap()));
    // Un fichier illisible hors composition ne casse pas la cible.
    r.write("conferentiarum/c/i18n/la/zzz.yaml", "version: [");
    assert!(run(&r, "generale").is_ok());
    // La fonction pure ignore aussi une source absente des époques si on la lui fournit.
    r.write(
        "conferentiarum/c/i18n/la/zzz.yaml",
        "version: 1\nhistory:\n  - label: \"Zzz\"\n",
    );
    let (epochs_c, _) = build_effective_registry_with_epochs(
        &r.root,
        &SourceId::parse("conferentiarum/c").unwrap(),
    )
    .unwrap();
    let dicts_c: SourceDicts = load_epoch_dicts(&r.root, &epochs_c).unwrap();
    let ids = ids_of(&registry);
    let (t, _, _) =
        resolve_label_table(&epochs, &dicts_c, &registry, &ids, YearRange::DEFAULT).unwrap();
    assert_eq!(at(&t, &ids, "alpha", "la", 2000).0, "Alpha generalis");
}

// D-10 ─ locales : union des sources des époques, trie, `la` toujours
#[test]
fn locales_are_the_union_over_epochs() {
    let r = base("locales");
    r.write(
        "dioecesana/d/composition.yaml",
        "version: 1\nhistory:\n  - from: 1969\n    to: 1999\n  - from: 2000\n    include: conferentiarum/c\n",
    )
    .i18n("conferentiarum/c", "en_EN", "alpha", "  - label: \"Alpha c en\"\n");
    let (t, langs, d) = run(&r, "dioecesana/d").unwrap();
    assert_eq!(langs, vec![s("en_EN"), s("fr_FR"), s("la")]);
    let ids = ids_for(&r, "dioecesana/d");
    // en_EN n'existe qu'à partir de 2000 : avant, repli latin avec diagnostic.
    assert_eq!(at(&t, &ids, "alpha", "en_EN", 1999).0, "Alpha generalis");
    assert_eq!(at(&t, &ids, "alpha", "en_EN", 2000).0, "Alpha c en");
    assert!(d.contains(&I18nDiagnostic::LatinFallback {
        slug: s("alpha"),
        lang: s("en_EN"),
        from: 1969,
        to: 1999
    }));
    // Pour la cible générale, en_EN n'est pas déclarée.
    let (_, langs_g, _) = run(&r, "generale").unwrap();
    assert_eq!(langs_g, vec![s("fr_FR"), s("la")]);
}

// D-8 ─ pas de `continue` silencieux
#[test]
fn missing_feast_id_is_an_error() {
    let r = base("no_id");
    let target = SourceId::generale();
    let (epochs, registry) = build_effective_registry_with_epochs(&r.root, &target).unwrap();
    let dicts = load_epoch_dicts(&r.root, &epochs).unwrap();
    let mut ids = ids_of(&registry);
    ids.remove("beta");
    let err =
        resolve_label_table(&epochs, &dicts, &registry, &ids, YearRange::DEFAULT).unwrap_err();
    assert!(
        matches!(&err, ForgeError::Parse(ParseError::I18nMissingFeastId { slug }) if slug == "beta"),
        "{err:?}"
    );
}

// 16 ─ déterminisme, indépendance à l'ordre de création des fichiers
#[test]
fn resolution_is_deterministic_and_independent_of_file_creation_order() {
    let build = |name: &str, reverse: bool| {
        let r = Rite::new(name);
        r.feast("generale", "alpha", 7, 10, 1969)
            .feast("generale", "beta", 7, 11, 1969);
        let mut files: Vec<(&str, &str, &str)> = vec![
            ("la", "alpha", "  - label: \"Alpha\"\n"),
            ("la", "beta", "  - label: \"Beta\"\n"),
            ("fr_FR", "alpha", "  - label: \"Alpha fr\"\n"),
            ("en_EN", "beta", "  - label: \"Beta en\"\n"),
        ];
        if reverse {
            files.reverse();
        }
        for (l, sl, b) in files {
            r.i18n("generale", l, sl, b);
        }
        r
    };
    let a = build("det_a", false);
    let b = build("det_b", true);
    let (ta, la, da) = run(&a, "generale").unwrap();
    let (tb, lb, db) = run(&b, "generale").unwrap();
    assert_eq!(la, lb);
    assert_eq!(da, db);
    assert_eq!(ta.len(), tb.len());
    for (k, v) in &ta {
        let w = &tb[k];
        assert_eq!((&v.label, &v.annotation), (&w.label, &w.annotation));
    }
    let (ta2, _, da2) = run(&a, "generale").unwrap();
    assert_eq!(da, da2);
    assert!(ta.keys().eq(ta2.keys()));
}

// ── Parsing (D-1, D-3) ───────────────────────────────────────────────────────

fn parse(body: &str) -> Result<Vec<crate::i18n::I18nPeriod>, ForgeError> {
    parse_source_dict(
        &format!("version: 1\nhistory:\n{body}"),
        "t.yaml",
        &SourceId::generale(),
        "la",
        "alpha",
    )
}

#[test]
fn parse_rejects_empty_fields_and_empty_entries() {
    for (body, reason) in [
        ("  - label: \"\"\n", "label vide ou uniquement whitespace"),
        ("  - annotation: \"\"\n", "annotation vide"),
        ("  - annotation: \"   \"\n", "annotation vide"),
        ("  - from: 1969\n", "entrée sans label ni annotation"),
        (
            "  - label: ~\n    annotation: ~\n",
            "entrée sans label ni annotation",
        ),
    ] {
        let err = parse(body).unwrap_err();
        assert!(
            matches!(&err, ForgeError::Parse(ParseError::I18nInvalidEntry { reason: r, source, lang, slug, .. })
                if *r == reason && source == "generale" && lang == "la" && slug == "alpha"),
            "{body:?} → {err:?}"
        );
    }
    assert!(matches!(
        parse_source_dict(
            "version: 1\nhistory: []\n",
            "t",
            &SourceId::generale(),
            "la",
            "alpha"
        ),
        Err(ForgeError::Parse(ParseError::I18nInvalidEntry {
            reason: "history vide",
            ..
        }))
    ));
    // Champ inconnu (ex. `description`) : rejeté.
    assert!(matches!(
        parse("  - label: \"Alpha\"\n    description: \"x\"\n"),
        Err(ForgeError::Parse(ParseError::MalformedYaml(_)))
    ));
}

#[test]
fn parse_uses_the_shared_bounds_model() {
    let ok =
        parse("  - from: 1969\n    label: \"Alpha\"\n  - from: 2000\n    label: \"Beta II\"\n")
            .unwrap();
    assert_eq!(
        (ok[0].from, ok[0].to, ok[1].from, ok[1].to),
        (1969, 1999, 2000, 9999)
    );
    let single = parse("  - label: \"Alpha\"\n").unwrap();
    assert_eq!((single[0].from, single[0].to), (1969, 9999));
    for body in [
        // `from` manquant en multi-entrées
        "  - label: \"Alpha\"\n  - from: 2000\n    label: \"Beta II\"\n",
        // non strictement croissants
        "  - from: 2000\n    label: \"Alpha\"\n  - from: 1990\n    label: \"Beta II\"\n",
        // chevauchement (`to` explicite)
        "  - from: 1969\n    to: 2000\n    label: \"Alpha\"\n  - from: 2000\n    label: \"Beta II\"\n",
        // hors domaine
        "  - from: 1900\n    label: \"Alpha\"\n",
    ] {
        let err = parse(body).unwrap_err();
        assert!(
            matches!(&err, ForgeError::Parse(ParseError::I18nInvalidBounds { source, lang, slug, .. })
                if source == "generale" && lang == "la" && slug == "alpha"),
            "{body:?} → {err:?}"
        );
    }
}

// ── Corpus réel (lecture seule, résolution pure : ni lock ni écriture) ────────

fn real(target: &str) -> (Resolved, BTreeMap<String, u16>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/romanus");
    let target = SourceId::parse(target).unwrap();
    let (epochs, registry) = build_effective_registry_with_epochs(&root, &target).unwrap();
    let dicts = load_epoch_dicts(&root, &epochs).unwrap();
    let ids = ids_of(&registry);
    (
        resolve_label_table(&epochs, &dicts, &registry, &ids, YearRange::DEFAULT).unwrap(),
        ids,
    )
}

fn counts(d: &[I18nDiagnostic]) -> (usize, usize, usize) {
    (
        d.iter()
            .filter(|x| matches!(x, I18nDiagnostic::LatinFallback { .. }))
            .count(),
        d.iter()
            .filter(|x| matches!(x, I18nDiagnostic::AnnotationIgnored { .. }))
            .count(),
        d.iter()
            .filter(|x| matches!(x, I18nDiagnostic::InactiveEntry { .. }))
            .count(),
    )
}

/// Résolution pure sur le corpus réel : aucune erreur, aucune entrée
/// inactive, repli latin dénombré.
#[test]
fn real_corpus_resolution() {
    let ((t, langs, d), ids) = real("generale");
    assert_eq!(langs, vec![s("en_EN"), s("fr_FR"), s("la")]);
    assert_eq!(counts(&d), (0, 0, 0), "{d:?}");
    // Tout le registre est couvert dans les 3 locales : 1 tranche au moins par (id, lang).
    for (slug, id) in &ids {
        for lang in &langs {
            assert!(
                t.keys().any(|(i, _, _, l)| i == id && l == lang),
                "{slug}/{lang}"
            );
        }
    }

    let ((t, _, d), ids) = real("conferentiarum/galliae");
    assert_eq!(
        counts(&d),
        (0, 0, 0),
        "le corpus réel doit résoudre les locales sans repli latin ni autre diagnostic"
    );
    // Aucune surcharge latine dans `galliae` : le label général s'applique, avec
    // la même frontière que l'historique structurel (1969–1997 / dès 1998).
    for year in [1969, 1997] {
        assert_eq!(
            at(&t, &ids, "teresiae_a_iesu_infante", "la", year).0,
            "S. Teresiæ a Iesu Infante, virginis",
            "{year}"
        );
    }
    for year in [1998, 2010] {
        assert_eq!(
            at(&t, &ids, "teresiae_a_iesu_infante", "la", year).0,
            "S. Teresiæ a Iesu Infante, virginis et Ecclesiæ doctoris",
            "{year}"
        );
    }

    let ((t, _, d), ids) = real("dioecesana/sancti_stephani");
    assert_eq!(
        counts(&d),
        (0, 0, 0),
        "traductions en_EN et fr_FR complétées : plus aucun repli latin"
    );
    // 1969 : le propre diocésain n'est pas applicable (composition dès 1970) →
    // label général de `generale/i18n/la/stephani.yaml`.
    assert_eq!(
        at(&t, &ids, "stephani", "la", 1969).0,
        "S. Stephani, protomartyris"
    );
    // Les 17 propres latins de la cible sont résolus (plus de V-I1).
    assert_eq!(
        at(&t, &ids, "stephani", "la", 1970),
        (
            s("S. Stephani, protomartyris, patroni principalis dioecesis"),
            Some(s("Sollemnitas in urbe Sancti Stephani, festum extra urbem"))
        )
    );
    assert_ne!(
        at(&t, &ids, "stephani", "la", 1969).0,
        at(&t, &ids, "stephani", "la", 1970).0,
        "1969 : le propre diocésain n'est pas encore applicable"
    );
}

// ── Avertissements « jamais active » et exclusions (ADR-016) ─────────────────

/// Slugs signalés « jamais actifs », avec la source du dictionnaire.
fn inactive(d: &[I18nDiagnostic]) -> Vec<(&str, &str)> {
    d.iter()
        .filter_map(|x| match x {
            I18nDiagnostic::InactiveEntry { source, slug, .. } => {
                Some((source.as_str(), slug.as_str()))
            }
            _ => None,
        })
        .collect()
}

/// Exclusion sur toute la plage : la traduction générale reste légitime pour les
/// autres cibles, elle ne doit rien signaler.
#[test]
fn an_identity_excluded_over_the_whole_range_is_not_reported() {
    let r = Rite::new("excluded_everywhere");
    r.feast("generale", "alpha", 7, 10, 1969)
        .i18n("generale", "la", "alpha", "  - label: \"Alpha\"\n")
        .i18n("generale", "fr", "alpha", "  - label: \"Alpha\"\n")
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n    exclude:\n      - alpha\n",
        );
    let (_, _, d) = run(&r, "conferentiarum/c").unwrap();
    assert!(inactive(&d).is_empty(), "{d:?}");
}

/// Sans exclusion, une entrée qui ne rencontre jamais l'existence de la
/// célébration reste signalée, y compris à côté d'un slug exclu.
#[test]
fn an_entry_never_active_without_exclusion_is_still_reported() {
    let r = Rite::new("inactive_not_excluded");
    r.feast("generale", "alpha", 7, 10, 1969)
        .i18n("generale", "la", "alpha", "  - label: \"Alpha\"\n")
        .feast("generale", "beta", 7, 11, 2000)
        .i18n(
            "generale",
            "la",
            "beta",
            "  - from: 1969\n    to: 1999\n    label: \"Beta vetus\"\n  - from: 2000\n    label: \"Beta\"\n",
        )
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n    exclude:\n      - alpha\n",
        );
    let (_, _, d) = run(&r, "conferentiarum/c").unwrap();
    assert_eq!(inactive(&d), vec![("generale", "beta")]);
}

/// Exclusion bornée à un segment : les entrées actives avant et après restent
/// résolues, l'entrée couvrant le seul segment exclu est silencieuse, et une
/// entrée inactive pour une autre raison reste signalée.
#[test]
fn a_segment_exclusion_only_silences_the_entries_it_hides() {
    let r = Rite::new("excluded_segment");
    r.feast("generale", "alpha", 7, 10, 1980)
        .i18n(
            "generale",
            "la",
            "alpha",
            "  - from: 1969\n    to: 1979\n    label: \"Alpha ante\"\n  - from: 1980\n    to: 1999\n    label: \"Alpha I\"\n  - from: 2000\n    to: 2009\n    label: \"Alpha latens\"\n  - from: 2010\n    label: \"Alpha III\"\n",
        )
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n    to: 1999\n  - from: 2000\n    to: 2009\n    exclude:\n      - alpha\n  - from: 2010\n",
        );
    let (t, _, d) = run(&r, "conferentiarum/c").unwrap();
    let ids = ids_for(&r, "conferentiarum/c");
    assert_eq!(at(&t, &ids, "alpha", "la", 1990).0, "Alpha I");
    assert_eq!(at(&t, &ids, "alpha", "la", 2020).0, "Alpha III");
    // Seule l'entrée 1969–1979, antérieure à l'existence, est signalée.
    let reported: Vec<(u16, u16)> = d
        .iter()
        .filter_map(|x| match x {
            I18nDiagnostic::InactiveEntry { from, to, .. } => Some((*from, *to)),
            _ => None,
        })
        .collect();
    assert_eq!(reported, vec![(1969, 1979)]);
}

/// Identité exclue par une conférence puis réintroduite par une source plus
/// spécifique : la fusion résout ses libellés sur les seuls segments effectifs,
/// l'exclusion ne signale rien et l'anomalie étrangère au segment exclu reste.
#[test]
fn a_reintroduction_by_a_more_specific_source_follows_the_effective_segments() {
    let r = Rite::new("excluded_then_reintroduced");
    r.feast("generale", "alpha", 7, 10, 1980)
        .i18n(
            "generale",
            "la",
            "alpha",
            "  - from: 1969\n    to: 1979\n    label: \"Alpha ante\"\n  - from: 1980\n    label: \"Alpha generalis\"\n",
        )
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n    to: 1979\n  - from: 1980\n    exclude:\n      - alpha\n",
        )
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n    include: conferentiarum/c\n",
        )
        .feast("dioecesana/d", "alpha", 7, 12, 2000)
        .i18n(
            "dioecesana/d",
            "la",
            "alpha",
            "  - from: 2000\n    label: \"Alpha d\"\n",
        );
    let (t, _, d) = run(&r, "dioecesana/d").unwrap();
    let ids = ids_for(&r, "dioecesana/d");
    assert_eq!(slices(&t, &ids, "alpha", "la"), vec![(2000, 2399)]);
    assert_eq!(at(&t, &ids, "alpha", "la", 2000).0, "Alpha d");
    // 1969–1979 précède l'existence héritée ; l'entrée générale ouverte en 1980,
    // masquée par l'exclusion puis surchargée par `d`, n'est pas signalée.
    let reported: Vec<(u16, u16)> = d
        .iter()
        .filter_map(|x| match x {
            I18nDiagnostic::InactiveEntry { from, to, .. } => Some((*from, *to)),
            _ => None,
        })
        .collect();
    assert_eq!(reported, vec![(1969, 1979)]);
}
