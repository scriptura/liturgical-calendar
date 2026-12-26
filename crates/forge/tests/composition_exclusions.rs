//! Tests d'intégration : exclusions de composition (ADR-016).
//!
//! Rites synthétiques et locks temporaires sous `CARGO_TARGET_TMPDIR`. Aucune
//! dépendance au corpus réel (hors définition du Baptême, `common`).

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use liturgical_calendar_core::{FeastEntry, TimelineEntry, ffi};
use liturgical_calendar_forge::composition::{CompositionError, SourceId};
use liturgical_calendar_forge::error::ParseError;
use liturgical_calendar_forge::registry::{Color, FeastRegistry};
use liturgical_calendar_forge::{
    FeastIdTable, ForgeError, build_effective_registry, compile_effective_with_i18n,
    sync_feast_registry_lock,
};

const G: &str = "generale";
const C: &str = "conferentiarum/c";
const D: &str = "dioecesana/d";
const E: &str = "dioecesana/e";

const COLLECTIVE: &str = "cornelii_et_cypriani";

// ── Fixtures ─────────────────────────────────────────────────────────────────

struct Rite {
    root: PathBuf,
}

struct Out {
    kald: Vec<u8>,
    lits: BTreeMap<String, Vec<u8>>,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("composition_exclusions")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(root.join(G)).unwrap();
        common::install_boundary_probe_feasts(&root);
        Rite { root }
    }

    fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    fn composition(&self, source: &str, history: &str) -> &Self {
        self.write(
            &format!("{source}/composition.yaml"),
            &format!("version: 1\nhistory:\n{history}"),
        )
    }

    fn yaml(&self, source: &str, slug: &str, content: &str) -> &Self {
        self.write(&format!("{source}/sanctorale/{slug}.yaml"), content)
    }

    fn feast(&self, source: &str, slug: &str, month: u8, day: u8) -> &Self {
        self.yaml(source, slug, &full(month, day, "albus"))
    }

    fn label(&self, source: &str, lang: &str, slug: &str, label: &str) -> &Self {
        self.write(
            &format!("{source}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - label: \"{label}\"\n"),
        )
    }

    fn build(&self, target: &str) -> Result<FeastRegistry, ForgeError> {
        build_effective_registry(&self.root, &id(target))
    }

    fn table(&self) -> FeastIdTable {
        let dir = self.root.join("tmp_lock");
        fs::create_dir_all(&dir).unwrap();
        sync_feast_registry_lock(&self.root, &dir.join("feast.lock")).unwrap()
    }

    fn compile(&self, target: &str, table: &FeastIdTable) -> Result<Out, ForgeError> {
        let dir = self.root.join("out").join(target.replace('/', "_"));
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        let ids = table.ids_for(&self.build(target)?)?;
        let kald = dir.join("t.kald");
        let result = compile_effective_with_i18n(
            &self.root,
            "romanus",
            &id(target),
            &ids,
            &kald,
            0,
            &dir,
            liturgical_calendar_forge::YearRange::DEFAULT,
        );
        result?;
        let mut lits = BTreeMap::new();
        for e in fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "lits") {
                let lang = p.file_stem().unwrap().to_str().unwrap().to_owned();
                lits.insert(lang, fs::read(&p).unwrap());
            }
        }
        Ok(Out {
            kald: fs::read(&kald).unwrap(),
            lits,
        })
    }
}

fn id(s: &str) -> SourceId {
    SourceId::parse(s).unwrap()
}

fn full(month: u8, day: u8, color: &str) -> String {
    format!(
        "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: {month}, day: {day} }}\n    precedence: 11\n    nature: memoria\n    color: {color}\n"
    )
}

/// `generale` : la célébration collective et `alpha` ; `conferentiarum/c`
/// porte les exclusions passées en paramètre.
fn base(name: &str, c_history: &str) -> Rite {
    let r = Rite::new(name);
    r.feast(G, COLLECTIVE, 9, 16)
        .feast(G, "alpha", 7, 10)
        .label(G, "la", COLLECTIVE, "Cornelii et Cypriani")
        .label(G, "la", "alpha", "Alpha")
        .composition(C, c_history);
    r
}

const EXCLUDE: &str = "  - from: 1969\n    exclude: [cornelii_et_cypriani]\n";

fn years(reg: &FeastRegistry, slug: &str) -> Vec<(u16, u16)> {
    reg.get(slug)
        .map(|f| f.history.iter().map(|h| (h.from, h.to)).collect())
        .unwrap_or_default()
}

// ── Lecture des artefacts ────────────────────────────────────────────────────

/// FeastID (primaire et secondaires) présents en `year`.
fn ids_of_year(kald: &[u8], year: u16) -> BTreeSet<u16> {
    let feast = |index: u16| {
        let mut f = FeastEntry {
            feast_id: 0,
            flags: 0,
        };
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc = unsafe { ffi::kal_read_feast(kald.as_ptr(), kald.len(), index, &mut f) };
        assert_eq!(rc, 0);
        f.feast_id
    };
    let mut out = BTreeSet::new();
    for doy in 0..=365u16 {
        let mut e = TimelineEntry {
            primary_index: 0,
            secondary_offset: 0,
            occurrence_flags: 0,
            secondary_count: 0,
            liturgical_week: 0,
            _reserved: 0,
        };
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, doy, &mut e) };
        assert_eq!(rc, 0, "lecture {year}/{doy}");
        if e.primary_index != 0 {
            out.insert(feast(e.primary_index));
        }
        if e.secondary_count > 0 {
            let mut idx = vec![0u16; e.secondary_count as usize];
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
            out.extend(idx.into_iter().map(feast));
        }
    }
    out
}

/// Entrées d'un `.lits` v2 : `(feast_id, from, to, label)`.
fn lits_entries(b: &[u8]) -> Vec<(u16, u16, u16, String)> {
    let u16le = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let u32le = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    assert_eq!(&b[0..4], b"LITS");
    let count = u32le(12) as usize;
    let pool = 88 + 14 * count;
    (0..count)
        .map(|i| {
            let o = 88 + i * 14;
            let start = pool + u32le(o + 6) as usize;
            let end = start + b[start..].iter().position(|&c| c == 0).unwrap();
            (
                u16le(o),
                u16le(o + 2),
                u16le(o + 4),
                String::from_utf8(b[start..end].to_vec()).unwrap(),
            )
        })
        .collect()
}

fn labels(out: &Out, lang: &str) -> BTreeSet<String> {
    lits_entries(&out.lits[lang])
        .into_iter()
        .map(|e| e.3)
        .collect()
}

/// `.lits` apparié au `.kald` : même `compat_id` et toute célébration placée
/// a une entrée couvrant l'année, dans chaque locale.
fn assert_paired(out: &Out) {
    let compat = liturgical_calendar_forge::artifacts::validate_kald(&out.kald)
        .map(|h| liturgical_calendar_forge::artifacts::compat_id_of(&h))
        .unwrap();
    for (lang, bytes) in &out.lits {
        assert_eq!(
            liturgical_calendar_forge::artifacts::validate_lits(bytes).unwrap(),
            compat,
            "{lang}"
        );
        let entries = lits_entries(bytes);
        for year in 1969..=2399u16 {
            for fid in ids_of_year(&out.kald, year) {
                assert!(
                    entries
                        .iter()
                        .any(|e| e.0 == fid && e.1 <= year && year <= e.2),
                    "{lang} : FeastID {fid} sans libellé en {year}"
                );
            }
        }
    }
}

// ── A, B, H, I — exclusion, indépendance, i18n, identité ─────────────────────

#[test]
fn exclusion_is_local_to_the_target_in_registry_kald_and_lits() {
    let r = base("elementary", EXCLUDE);
    // Dictionnaires hérités de la célébration exclue, dont une locale non latine
    // que rien d'autre n'emploie pour elle.
    r.label(G, "fr_FR", COLLECTIVE, "Corneille et Cyprien");
    let table = r.table();
    let fid = table.get(COLLECTIVE).expect("identité globale conservée");

    let general = r.compile(G, &table).unwrap();
    let local = r.compile(C, &table).unwrap();

    assert!(r.build(G).unwrap().contains(COLLECTIVE));
    let reg = r.build(C).unwrap();
    assert!(!reg.contains(COLLECTIVE));
    assert!(reg.contains("alpha"));

    for year in 1969..=2399u16 {
        assert!(ids_of_year(&general.kald, year).contains(&fid), "{year}");
        let ids = ids_of_year(&local.kald, year);
        assert!(!ids.contains(&fid), "{year}");
        assert!(ids.contains(&table.get("alpha").unwrap()), "{year}");
    }

    for (lang, label) in [
        ("la", "Cornelii et Cypriani"),
        ("fr_FR", "Corneille et Cyprien"),
    ] {
        assert!(labels(&general, lang).contains(label), "{lang}");
        assert!(!labels(&local, lang).contains(label), "{lang}");
        assert!(lits_entries(&local.lits[lang]).iter().all(|e| e.0 != fid));
    }
    assert_paired(&general);
    assert_paired(&local);
}

/// La cible générale est identique octet pour octet, avec ou sans l'exclusion
/// d'une autre cible ; la table d'identité aussi.
#[test]
fn exclusion_changes_neither_other_targets_nor_identity() {
    let without = base("independence_without", "  - from: 1969\n");
    let with = base("independence_with", EXCLUDE);
    let (ta, tb) = (without.table(), with.table());
    assert_eq!(ta.as_map(), tb.as_map());
    assert_eq!(
        fs::read(without.root.join("tmp_lock/feast.lock")).unwrap(),
        fs::read(with.root.join("tmp_lock/feast.lock")).unwrap()
    );
    let a = without.compile(G, &ta).unwrap();
    let b = with.compile(G, &tb).unwrap();
    assert_eq!(a.kald, b.kald);
    assert_eq!(a.lits, b.lits);
}

/// Une réservation existante survit : aucune pierre tombale, aucun
/// réattribution après introduction de l'exclusion.
#[test]
fn existing_reservations_survive_an_added_exclusion() {
    let r = base("reservations", "  - from: 1969\n");
    let before = r.table();
    let lock = r.root.join("tmp_lock/feast.lock");
    let bytes = fs::read(&lock).unwrap();
    r.composition(C, EXCLUDE);
    let after = r.table();
    assert_eq!(before.as_map(), after.as_map());
    assert_eq!(bytes, fs::read(&lock).unwrap());
}

/// Remplacement d'une célébration collective par des identités distinctes.
#[test]
fn collective_replaced_by_distinct_celebrations() {
    let r = base("substitution", EXCLUDE);
    r.feast(C, "cornelii", 9, 16)
        .feast(C, "cypriani_carthaginensis", 9, 14)
        .label(C, "la", "cornelii", "Cornelii")
        .label(C, "la", "cypriani_carthaginensis", "Cypriani");
    let table = r.table();
    let out = r.compile(C, &table).unwrap();
    assert_eq!(
        labels(&out, "la")
            .into_iter()
            .filter(|l| l.starts_with('C'))
            .collect::<Vec<_>>(),
        ["Cornelii", "Cypriani"]
    );
    let ids: BTreeSet<u16> = [COLLECTIVE, "cornelii", "cypriani_carthaginensis"]
        .iter()
        .map(|s| table.get(s).unwrap())
        .collect();
    assert_eq!(ids.len(), 3);
    assert_paired(&out);
}

#[test]
fn i18n_errors_unrelated_to_the_exclusion_are_kept() {
    // Slug inconnu du corpus.
    let r = base("i18n_orphan", EXCLUDE);
    r.label(G, "la", "ignotus", "Ignotus");
    let ids = r.build(C).unwrap();
    assert!(!ids.contains("ignotus"));
    let err = r.compile(C, &r.table()).err().unwrap();
    assert!(
        matches!(
            &err,
            ForgeError::Parse(ParseError::I18nOrphanSlug { slug, .. }) if slug == "ignotus"
        ),
        "{err:?}"
    );

    // Latin manquant sur une célébration effectivement présente.
    let r = base("i18n_no_latin", EXCLUDE);
    r.feast(G, "sine_nomine", 3, 3);
    let err = r.compile(C, &r.table()).err().unwrap();
    assert!(
        matches!(
            &err,
            ForgeError::Parse(ParseError::I18nNoLatinLabel { slug, .. }) if slug == "sine_nomine"
        ),
        "{err:?}"
    );
}

/// Sans aucun libellé latin, la célébration exclue n'exige rien de la cible.
#[test]
fn excluded_celebration_needs_no_label_for_that_target() {
    let r = base("i18n_not_required", EXCLUDE);
    fs::remove_file(r.root.join(format!("{G}/i18n/la/{COLLECTIVE}.yaml"))).unwrap();
    let table = r.table();
    assert_paired(&r.compile(C, &table).unwrap());
    assert!(r.compile(G, &table).is_err());
}

// ── C — limites temporelles ──────────────────────────────────────────────────

#[test]
fn exclusion_is_bounded_and_inclusive() {
    let r = base(
        "bounds",
        "  - from: 1969\n  - from: 2025\n    to: 2030\n    exclude: [cornelii_et_cypriani]\n  - from: 2031\n  - from: 2100\n    to: 2100\n    exclude: [cornelii_et_cypriani]\n  - from: 2101\n",
    );
    let reg = r.build(C).unwrap();
    assert_eq!(
        years(&reg, COLLECTIVE),
        vec![(1969, 2024), (2031, 2099), (2101, 9999)]
    );
    assert_eq!(years(&reg, "alpha"), vec![(1969, 9999)]);

    let table = r.table();
    let fid = table.get(COLLECTIVE).unwrap();
    let out = r.compile(C, &table).unwrap();
    for (year, present) in [
        (2024, true),
        (2025, false),
        (2030, false),
        (2031, true),
        (2099, true),
        (2100, false),
        (2101, true),
    ] {
        assert_eq!(
            ids_of_year(&out.kald, year).contains(&fid),
            present,
            "{year}"
        );
    }
    let ranges: Vec<(u16, u16)> = lits_entries(&out.lits["la"])
        .into_iter()
        .filter(|e| e.0 == fid)
        .map(|e| (e.1, e.2))
        .collect();
    assert_eq!(ranges, vec![(1969, 2024), (2031, 2099), (2101, 2399)]);
    assert_paired(&out);
}

/// Source hors domaine d'application : la chaîne retombe sur le général, qui
/// conserve la célébration.
#[test]
fn exclusion_is_inactive_while_its_source_is_not_applicable() {
    let r = base(
        "not_applicable",
        "  - from: 2000\n    exclude: [cornelii_et_cypriani]\n",
    );
    assert_eq!(years(&r.build(C).unwrap(), COLLECTIVE), vec![(1969, 1999)]);
}

// ── D — exclusion orpheline ──────────────────────────────────────────────────

fn assert_orphan(r: &Rite, target: &str, source: &str, slug: &str, from: u16, to: u16) {
    let err = r.build(target).unwrap_err();
    assert!(
        matches!(
            &err,
            ForgeError::OrphanExclusion { target: t, source: s, slug: g, from: f, to: l }
                if *t == id(target) && *s == id(source) && g == slug && (*f, *l) == (from, to)
        ),
        "{err:?}"
    );
}

#[test]
fn orphan_exclusions_are_rejected_without_output() {
    // Slug inconnu du corpus.
    let r = base("orphan_unknown", "  - exclude: [ignotus]\n");
    assert_orphan(&r, C, C, "ignotus", 1969, 9999);
    let out = r.root.join("orphan.kald");
    let err = compile_effective_with_i18n(
        &r.root,
        "romanus",
        &id(C),
        r.table().as_map(),
        &out,
        0,
        &r.root,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .unwrap_err();
    assert!(matches!(err, ForgeError::OrphanExclusion { .. }), "{err:?}");
    assert!(!out.exists());
    assert!(!r.root.join("la.lits").exists());

    // Connu globalement, absent de la chaîne héritée.
    let r = base("orphan_outside_chain", "  - exclude: [localis]\n");
    r.composition(E, "  - from: 1969\n")
        .feast(E, "localis", 4, 4);
    assert_orphan(&r, C, C, "localis", 1969, 9999);

    // Déclaré seulement par la source elle-même ou par une plus spécifique.
    let r = base("orphan_more_specific", "  - exclude: [localis]\n");
    r.composition(D, "  - include: conferentiarum/c\n")
        .feast(D, "localis", 4, 4);
    assert_orphan(&r, D, C, "localis", 1969, 9999);

    // Déclaré en amont sans contribution pendant une partie de la période.
    let r = base("orphan_inactive_year", "  - exclude: [serus]\n");
    r.yaml(
        G,
        "serus",
        "version: 1\nclass: sanctus\nhistory:\n  - from: 1980\n    date: { month: 5, day: 5 }\n    precedence: 11\n    nature: memoria\n    color: albus\n",
    );
    assert_orphan(&r, C, C, "serus", 1969, 1979);

    // Déjà retiré par un niveau intermédiaire.
    let r = base("orphan_already_excluded", EXCLUDE);
    r.composition(
        D,
        "  - include: conferentiarum/c\n    exclude: [cornelii_et_cypriani]\n",
    );
    assert_orphan(&r, D, D, COLLECTIVE, 1969, 9999);
}

// ── E — contradiction locale ─────────────────────────────────────────────────

fn local_history(from: u16, to: u16) -> String {
    format!("version: 1\nhistory:\n  - from: {from}\n    to: {to}\n    color: rubeus\n")
}

#[test]
fn excluding_and_declaring_over_overlapping_years_is_rejected() {
    let r = base(
        "contradiction",
        "  - from: 1969\n  - from: 2000\n    to: 2010\n    exclude: [cornelii_et_cypriani]\n",
    );
    r.yaml(C, COLLECTIVE, &local_history(2010, 2020));
    let err = r.build(C).unwrap_err();
    assert!(
        matches!(
            &err,
            ForgeError::ExcludedSlugDeclared { target, source, slug, from: 2010, to: 2010 }
                if *target == id(C) && *source == id(C) && slug == COLLECTIVE
        ),
        "{err:?}"
    );
}

#[test]
fn disjoint_exclusion_and_declaration_are_accepted() {
    let r = base(
        "disjoint",
        "  - from: 1969\n  - from: 2000\n    to: 2010\n    exclude: [cornelii_et_cypriani]\n  - from: 2011\n",
    );
    r.yaml(C, COLLECTIVE, &local_history(2011, 2020));
    let reg = r.build(C).unwrap();
    assert_eq!(
        years(&reg, COLLECTIVE),
        vec![(1969, 1999), (2011, 2020), (2021, 9999)]
    );
}

#[test]
fn delta_without_history_does_not_cancel_the_exclusion() {
    let r = base("delta_same_source", EXCLUDE);
    r.yaml(C, COLLECTIVE, "version: 1\n");
    assert!(!r.build(C).unwrap().contains(COLLECTIVE));
}

// ── F — réintroduction ───────────────────────────────────────────────────────

#[test]
fn only_an_active_declaration_reintroduces_a_slug() {
    let r = base("reintroduction", EXCLUDE);
    r.composition(D, "  - include: conferentiarum/c\n")
        .yaml(D, COLLECTIVE, &full(9, 17, "rubeus"))
        .composition(E, "  - include: conferentiarum/c\n")
        .yaml(E, COLLECTIVE, "version: 1\n");

    assert!(!r.build(C).unwrap().contains(COLLECTIVE));
    assert!(!r.build(E).unwrap().contains(COLLECTIVE));

    let reg = r.build(D).unwrap();
    let entry = &reg.get(COLLECTIVE).unwrap().history[0];
    assert_eq!(entry.color, Some(Color::Rubeus));
    assert_eq!(entry.specificity, 2);
    assert_eq!(years(&reg, COLLECTIVE), vec![(1969, 9999)]);

    let table = r.table();
    let out = r.compile(D, &table).unwrap();
    assert!(labels(&out, "la").contains("Cornelii et Cypriani"));
    assert_paired(&out);
}

/// La réintroduction n'hérite d'aucune donnée de la déclaration exclue.
#[test]
fn reintroduction_does_not_restore_excluded_fields() {
    let r = base("reintroduction_partial", EXCLUDE);
    r.composition(D, "  - include: conferentiarum/c\n").yaml(
        D,
        COLLECTIVE,
        "version: 1\nhistory:\n  - color: rubeus\n",
    );
    let err = r.build(D).unwrap_err();
    assert!(
        matches!(&err, ForgeError::MissingTemporality { slug, .. } if slug == COLLECTIVE),
        "{err:?}"
    );
}

#[test]
fn exclusions_apply_through_transitive_includes() {
    let r = base("transitive", "  - from: 1969\n");
    r.feast(C, "gamma", 8, 8)
        .composition(
            D,
            "  - include: conferentiarum/c\n    exclude: [cornelii_et_cypriani, gamma]\n",
        )
        .composition(E, "  - include: dioecesana/d\n");
    let reg = r.build(E).unwrap();
    assert!(!reg.contains(COLLECTIVE));
    assert!(!reg.contains("gamma"));
    assert!(reg.contains("alpha"));
    assert!(r.build(C).unwrap().contains("gamma"));
}

// ── Portée de la validation des compositions ─────────────────────────────────

#[test]
fn unreached_composition_content_is_not_read() {
    let r = base("unreached", EXCLUDE);
    r.composition(E, "  - exclude: []\n");
    assert!(r.build(C).is_ok());
    assert!(r.build(G).is_ok());
    let err = r.build(E).unwrap_err();
    assert!(
        matches!(
            err,
            ForgeError::Composition(CompositionError::InvalidExclude { .. })
        ),
        "{err:?}"
    );
}
