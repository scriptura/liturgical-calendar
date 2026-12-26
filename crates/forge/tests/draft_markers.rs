//! Marqueurs `DRAFT` du corpus (ADR-017) : source entière et locale d'une
//! source.
//!
//! Rites synthétiques sous `CARGO_TARGET_TMPDIR` ; les locks réels et le corpus
//! réel ne sont pas touchés.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use liturgical_calendar_core::lits_provider::LitsProvider;
use liturgical_calendar_forge::composition::{CompositionError, CompositionGraph, SourceId};
use liturgical_calendar_forge::effective::{CompositionEpoch, load_epoch_sources};
use liturgical_calendar_forge::error::ParseError;
use liturgical_calendar_forge::identity::{list_rite_sources, scan_identity_sources};
use liturgical_calendar_forge::ingestion::load_source;
use liturgical_calendar_forge::lock::FeastRegistryLock;
use liturgical_calendar_forge::variant_lock::VariantRegistryLock;
use liturgical_calendar_forge::{
    ForgeError, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

const MALFORMED: &str = "::: [ not yaml";
const CONF: &str = "conferentiarum/c";
const DIO: &str = "dioecesana/d";

/// Forme matérielle du marqueur.
#[derive(Clone, Copy, Debug)]
enum Marker {
    File,
    Directory,
}

const FORMS: [Marker; 2] = [Marker::File, Marker::Directory];

struct Sandbox {
    base: PathBuf,
}

impl Sandbox {
    /// `generale` compilable : Baptême et `sanctus_g` (latin et français).
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("draft_markers")
            .join(name);
        if base.exists() {
            fs::remove_dir_all(&base).unwrap();
        }
        let sb = Self { base };
        common::install_boundary_probe_feasts(&sb.rite());
        sb.feast("generale", "sanctus_g", 10);
        sb.label("generale", "la", "sanctus_g", "Sanctus G");
        sb.label("generale", "fr_FR", "sanctus_g", "Saint G");
        sb
    }

    fn rite(&self) -> PathBuf {
        self.base.join("corpus/romanus")
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.rite().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn feast(&self, source: &str, slug: &str, day: u8) {
        self.write(
            &format!("{source}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: 5, day: {day} }}\n    from: 1969\n    precedence: 11\n    nature: memoria\n    color: albus\n"
            ),
        );
    }

    fn label(&self, source: &str, lang: &str, slug: &str, text: &str) {
        self.write(
            &format!("{source}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - label: \"{text}\"\n"),
        );
    }

    /// Source non générale avec une célébration propre et son libellé latin.
    fn source(&self, source: &str, include: Option<&str>, slug: &str, day: u8) {
        let entry = include.map_or_else(|| "from: 1969".to_owned(), |i| format!("include: {i}"));
        self.write(
            &format!("{source}/composition.yaml"),
            &format!("version: 1\nhistory:\n  - {entry}\n"),
        );
        self.feast(source, slug, day);
        self.label(source, "la", slug, &format!("Latine {slug}"));
    }

    fn mark(&self, relative: &str, form: Marker) {
        let dir = self.rite().join(relative);
        fs::create_dir_all(&dir).unwrap();
        match form {
            Marker::File => fs::write(dir.join("DRAFT"), MALFORMED).unwrap(),
            Marker::Directory => {
                fs::create_dir(dir.join("DRAFT")).unwrap();
                fs::write(dir.join("DRAFT/x.yaml"), MALFORMED).unwrap();
            }
        }
    }

    fn unmark(&self, relative: &str) {
        let marker = self.rite().join(relative).join("DRAFT");
        if marker.is_dir() {
            fs::remove_dir_all(marker).unwrap();
        } else {
            fs::remove_file(marker).unwrap();
        }
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kal-forge"))
            .current_dir(&self.base)
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) {
        let output = self.run(args);
        assert!(output.status.success(), "{}", stderr(&output));
    }

    fn feast_lock(&self) -> FeastRegistryLock {
        FeastRegistryLock::load(&self.rite().join("feast_registry.lock")).unwrap()
    }

    fn variant_lock(&self) -> VariantRegistryLock {
        VariantRegistryLock::load(&self.rite().join("variant_registry.lock")).unwrap()
    }

    fn sync(&self) {
        sync_feast_registry_lock(&self.rite(), &self.rite().join("feast_registry.lock")).unwrap();
    }

    fn sources(&self) -> Vec<String> {
        list_rite_sources(&self.rite())
            .unwrap()
            .iter()
            .map(|s| s.as_str().to_owned())
            .collect()
    }

    fn slugs(&self) -> Vec<(String, String)> {
        scan_identity_sources(&self.rite())
            .unwrap()
            .into_iter()
            .map(|p| (p.source.as_str().to_owned(), p.slug))
            .collect()
    }

    /// Tous les fichiers et répertoires sous la racine du bac à sable.
    fn tree(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        fn walk(dir: &Path, acc: &mut BTreeMap<PathBuf, Vec<u8>>) {
            for entry in fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    acc.insert(path.clone(), Vec::new());
                    walk(&path, acc);
                } else {
                    acc.insert(path.clone(), fs::read(&path).unwrap());
                }
            }
        }
        let mut acc = BTreeMap::new();
        walk(&self.base, &mut acc);
        acc
    }

    /// Compile `target` par l'API et retourne les `.lits` par locale.
    fn compile(&self, target: &str) -> Result<BTreeMap<String, Vec<u8>>, ForgeError> {
        let table = sync_feast_registry_lock(&self.rite(), &self.base.join("api_feast.lock"))?;
        let registry = build_effective_registry(&self.rite(), &sid(target))?;
        let ids = table.ids_for(&registry)?;
        let out = self.base.join("api_out");
        if out.exists() {
            fs::remove_dir_all(&out).unwrap();
        }
        fs::create_dir_all(&out).unwrap();
        compile_effective_with_i18n(
            &self.rite(),
            "romanus",
            &sid(target),
            &ids,
            &out.join("t.kald"),
            0,
            &out,
            liturgical_calendar_forge::YearRange::DEFAULT,
        )?;
        let mut lits = BTreeMap::new();
        for entry in fs::read_dir(&out).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().is_some_and(|x| x == "lits") {
                let lang = path.file_stem().unwrap().to_str().unwrap().to_owned();
                lits.insert(lang, fs::read(&path).unwrap());
            }
        }
        Ok(lits)
    }

    fn feast_id(&self, target: &str, slug: &str) -> u16 {
        let table =
            sync_feast_registry_lock(&self.rite(), &self.base.join("api_feast.lock")).unwrap();
        let registry = build_effective_registry(&self.rite(), &sid(target)).unwrap();
        table.ids_for(&registry).unwrap()[slug]
    }
}

fn sid(s: &str) -> SourceId {
    SourceId::parse(s).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn label_of(lits: &BTreeMap<String, Vec<u8>>, lang: &str, id: u16) -> String {
    LitsProvider::new(&lits[lang])
        .unwrap()
        .get(id, 2000)
        .unwrap()
        .unwrap()
        .label
        .to_owned()
}

// ── A. Source entière DRAFT ─────────────────────────────────────────────────

#[test]
fn a_draft_source_is_never_read() {
    for form in FORMS {
        let sb = Sandbox::new(&format!("a_unread_{form:?}"));
        // Aucun composition.yaml, tout le contenu est invalide.
        for path in [
            "alia/x/temporale/a.yaml",
            "alia/x/sanctorale/b.yaml",
            "alia/x/i18n/la/b.yaml",
            "alia/x/i18n/nom_de_locale_trop_long/b.yaml",
        ] {
            sb.write(path, MALFORMED);
        }
        sb.mark("alia/x", form);

        assert_eq!(sb.sources(), ["generale"], "{form:?}");
        assert!(sb.slugs().iter().all(|(source, _)| source == "generale"));

        sb.ok(&["--reserve-variants"]);
        let lock = sb.variant_lock();
        assert_eq!(
            lock.entries.keys().collect::<Vec<_>>(),
            ["romanus/generale"]
        );
        sb.ok(&[]);
        assert!(sb.base.join("artifacts/romanus_generale.kald").is_file());
    }
}

#[test]
fn a_marker_outside_the_two_locations_has_no_effect() {
    let sb = Sandbox::new("a_other_locations");
    sb.source("alia/x", None, "sanctus_x", 11);
    for dir in ["alia/x/temporale", "alia/x/sanctorale"] {
        sb.mark(dir, Marker::Directory);
        // Comportement inchangé : un répertoire imbriqué est parcouru.
        fs::remove_file(sb.rite().join(dir).join("DRAFT/x.yaml")).unwrap();
    }
    sb.write("alia/x/i18n/DRAFT", "");
    sb.write("alia/x/draft", "");
    assert_eq!(sb.sources(), ["alia/x", "generale"]);
    assert!(sb.compile("alia/x").unwrap().contains_key("la"));
}

#[test]
fn a_draft_source_identifier_is_still_validated() {
    let sb = Sandbox::new("a_invalid_id");
    sb.mark("alia/Pas-Valide", Marker::File);
    let err = list_rite_sources(&sb.rite()).unwrap_err();
    assert!(
        matches!(
            err,
            ForgeError::Composition(CompositionError::InvalidSourceId { .. })
        ),
        "{err:?}"
    );
}

// ── B. Cycle de vie des FeastID ─────────────────────────────────────────────

#[test]
fn draft_tombstones_the_slug_and_publication_revives_the_same_id() {
    let sb = Sandbox::new("b_lifecycle");
    sb.source("alia/x", None, "sanctus_x", 11);
    sb.source("alia/y", None, "sanctus_commun", 12);
    sb.feast("alia/x", "sanctus_commun", 12);
    sb.sync();
    let id = sb.feast_lock().get("sanctus_x").unwrap();
    let shared = sb.feast_lock().get("sanctus_commun").unwrap();

    sb.mark("alia/x", Marker::File);
    sb.sync();
    let lock = sb.feast_lock();
    assert_eq!(lock.get("sanctus_x"), None);
    assert_eq!(lock.retired_id("sanctus_x"), Some(id));
    // Encore déclaré par une source publiée : reste actif.
    assert_eq!(lock.get("sanctus_commun"), Some(shared));

    // Un nouveau slug ne reprend pas l'identifiant retiré.
    sb.feast("generale", "sanctus_novus", 13);
    sb.sync();
    assert_ne!(sb.feast_lock().get("sanctus_novus"), Some(id));

    sb.unmark("alia/x");
    sb.sync();
    assert_eq!(sb.feast_lock().get("sanctus_x"), Some(id));
    assert_eq!(sb.feast_lock().get("sanctus_commun"), Some(shared));
}

// ── C. variant_registry.lock ────────────────────────────────────────────────

#[test]
fn draft_keeps_existing_reservations_and_creates_none() {
    let sb = Sandbox::new("c_variants");
    sb.source("alia/x", None, "sanctus_x", 11);
    sb.ok(&["--reserve-variants"]);
    let id = sb.variant_lock().get("romanus/alia/x").unwrap();

    sb.mark("alia/x", Marker::File);
    sb.source("alia/nova", None, "sanctus_n", 12);
    sb.mark("alia/nova", Marker::Directory);
    sb.source("alia/z", None, "sanctus_z", 13);
    sb.ok(&["--reserve-variants"]);
    let lock = sb.variant_lock();
    assert_eq!(lock.get("romanus/alia/x"), Some(id));
    assert_eq!(lock.get("romanus/alia/nova"), None);
    assert!(lock.tombstones.is_empty());
    assert_ne!(lock.get("romanus/alia/z"), Some(id));

    sb.unmark("alia/x");
    sb.ok(&["--reserve-variants"]);
    assert_eq!(sb.variant_lock().get("romanus/alia/x"), Some(id));
    sb.ok(&["-t", "alia/x"]);
}

// ── D. Cible DRAFT et include ───────────────────────────────────────────────

#[test]
fn a_selected_draft_target_fails_before_any_write() {
    for form in FORMS {
        let sb = Sandbox::new(&format!("d_target_{form:?}"));
        sb.source("alia/x", None, "sanctus_x", 11);
        sb.ok(&["--reserve-variants"]);
        sb.mark("alia/x", form);
        let before = sb.tree();

        for args in [
            &["-t", "alia/x"][..],
            &["-t", "generale", "-t", "alia/x"][..],
        ] {
            let output = sb.run(args);
            assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
            assert!(stderr(&output).contains("cible DRAFT : alia/x"));
        }
        assert_eq!(sb.tree(), before);
    }
}

/// `dioecesana/d` inclut `conferentiarum/c`, marquée DRAFT, et porte un delta
/// sur un slug qu'elle seule introduit : le contrôle d'include doit précéder le
/// diagnostic d'identité.
fn draft_include(name: &str) -> Sandbox {
    let sb = Sandbox::new(name);
    sb.source(CONF, None, "sanctus_c", 11);
    sb.source(DIO, Some(CONF), "sanctus_d", 12);
    sb.write("dioecesana/d/sanctorale/sanctus_c.yaml", "version: 1\n");
    sb.ok(&["--reserve-variants"]);
    sb.ok(&["-t", DIO]);
    sb.mark(CONF, Marker::File);
    sb
}

#[test]
fn an_include_of_a_draft_source_fails_before_any_write() {
    let sb = draft_include("d_include");
    let before = sb.tree();
    let output = sb.run(&["-t", "generale", "-t", DIO]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(
        err.contains("dioecesana/d inclut la source DRAFT conferentiarum/c"),
        "{err}"
    );
    assert_eq!(sb.tree(), before);
}

#[test]
fn composition_apis_reject_draft_sources() {
    let sb = draft_include("d_api");
    let included = CompositionError::DraftInclude {
        declaring: sid(DIO),
        included: sid(CONF),
        path: sb.rite().join(CONF).join("DRAFT"),
    };
    assert_eq!(
        CompositionGraph::load(&sb.rite(), &sid(DIO)).unwrap_err(),
        included
    );
    assert!(matches!(
        build_effective_registry(&sb.rite(), &sid(DIO)),
        Err(ForgeError::Composition(
            CompositionError::DraftInclude { .. }
        ))
    ));
    assert!(matches!(
        CompositionGraph::load(&sb.rite(), &sid(CONF)),
        Err(CompositionError::DraftSource { .. })
    ));
    let out = sb.base.join("api.kald");
    let err = compile_effective_with_i18n(
        &sb.rite(),
        "romanus",
        &sid(CONF),
        &BTreeMap::new(),
        &out,
        0,
        &sb.base,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .unwrap_err();
    assert!(
        matches!(
            err,
            ForgeError::Composition(CompositionError::DraftSource { .. })
        ),
        "{err:?}"
    );
    assert!(!out.exists());
}

#[test]
fn an_include_declared_in_an_inactive_period_is_still_rejected() {
    let sb = Sandbox::new("d_inactive_period");
    sb.source(CONF, None, "sanctus_c", 11);
    sb.source(DIO, None, "sanctus_d", 12);
    sb.write(
        "dioecesana/d/composition.yaml",
        "version: 1\nhistory:\n  - from: 1969\n    include: conferentiarum/c\n    to: 1970\n  - from: 1971\n",
    );
    sb.mark(CONF, Marker::File);
    assert!(matches!(
        CompositionGraph::load(&sb.rite(), &sid(DIO)),
        Err(CompositionError::DraftInclude { .. })
    ));
}

#[test]
fn an_unreached_draft_source_does_not_block() {
    let sb = Sandbox::new("d_unreached");
    sb.source(DIO, None, "sanctus_d", 12);
    sb.write("alia/x/composition.yaml", MALFORMED);
    sb.mark("alia/x", Marker::File);
    sb.ok(&["--reserve-variants"]);
    sb.ok(&["-t", "generale", "-t", DIO]);
}

#[test]
fn generale_cannot_be_draft() {
    for form in FORMS {
        let sb = Sandbox::new(&format!("d_generale_{form:?}"));
        sb.source(DIO, None, "sanctus_d", 12);
        sb.ok(&["--reserve-variants"]);
        sb.mark("generale", form);
        let before = sb.tree();

        for args in [&[][..], &["-t", DIO][..], &["--reserve-variants"][..]] {
            let output = sb.run(args);
            assert!(!output.status.success(), "{args:?}");
            assert!(stderr(&output).contains("DRAFT"), "{}", stderr(&output));
        }
        assert_eq!(sb.tree(), before);

        assert!(matches!(
            list_rite_sources(&sb.rite()),
            Err(ForgeError::Composition(
                CompositionError::DraftGenerale { .. }
            ))
        ));
        for target in ["generale", DIO] {
            assert!(matches!(
                CompositionGraph::load(&sb.rite(), &sid(target)),
                Err(CompositionError::DraftGenerale { .. })
            ));
        }
    }
}

// ── E. Locale DRAFT ─────────────────────────────────────────────────────────

#[test]
fn a_draft_locale_keeps_the_locale_and_drops_local_contributions() {
    for form in FORMS {
        let sb = Sandbox::new(&format!("e_locale_{form:?}"));
        sb.source(DIO, None, "sanctus_d", 12);
        sb.label(DIO, "fr_FR", "sanctus_d", "Saint local");
        sb.label(DIO, "en_EN", "sanctus_d", "Saint D");
        sb.label(DIO, "en_EN", "sanctus_g", "Saint G local");
        // Contributions qui ne doivent pas être lues.
        sb.write("dioecesana/d/i18n/fr_FR/sanctus_g.yaml", MALFORMED);
        sb.write("dioecesana/d/i18n/fr_FR/orphelin.yaml", MALFORMED);
        // Locale déclarée par la seule source dont elle est DRAFT.
        sb.write("dioecesana/d/i18n/de_DE/sanctus_d.yaml", MALFORMED);
        sb.mark("dioecesana/d/i18n/fr_FR", form);
        sb.mark("dioecesana/d/i18n/de_DE", form);

        let lits = sb.compile(DIO).unwrap();
        assert_eq!(
            lits.keys().collect::<Vec<_>>(),
            ["de_DE", "en_EN", "fr_FR", "la"],
            "{form:?}"
        );
        let inherited = sb.feast_id(DIO, "sanctus_g");
        let own = sb.feast_id(DIO, "sanctus_d");
        assert_eq!(label_of(&lits, "fr_FR", inherited), "Saint G");
        assert_eq!(label_of(&lits, "fr_FR", own), "Latine sanctus_d");
        assert_eq!(label_of(&lits, "de_DE", own), "Latine sanctus_d");
        assert_eq!(label_of(&lits, "en_EN", own), "Saint D");
        assert_eq!(label_of(&lits, "en_EN", inherited), "Saint G local");
    }
}

#[test]
fn a_draft_locale_name_is_still_validated() {
    let sb = Sandbox::new("e_long_name");
    sb.source(DIO, None, "sanctus_d", 12);
    sb.mark("dioecesana/d/i18n/abcdefg", Marker::File);
    assert!(matches!(
        sb.compile(DIO),
        Err(ForgeError::Parse(ParseError::LocaleNameTooLong { .. }))
    ));
}

// ── F. Latin ────────────────────────────────────────────────────────────────

#[test]
fn a_draft_latin_locale_falls_back_to_the_inherited_latin_label() {
    let sb = Sandbox::new("f_inherited");
    sb.source(CONF, None, "sanctus_c", 11);
    sb.source(DIO, Some(CONF), "sanctus_d", 12);
    sb.write("dioecesana/d/i18n/la/sanctus_g.yaml", MALFORMED);
    // Libellé latin de `sanctus_d` hérité de la conférence.
    sb.label(CONF, "la", "sanctus_d", "Latine hereditaria");
    sb.mark("dioecesana/d/i18n/la", Marker::File);

    let lits = sb.compile(DIO).unwrap();
    let own = sb.feast_id(DIO, "sanctus_d");
    assert_eq!(label_of(&lits, "la", own), "Latine hereditaria");
}

#[test]
fn a_draft_latin_locale_does_not_waive_the_latin_requirement() {
    let sb = Sandbox::new("f_missing");
    sb.source(DIO, None, "sanctus_d", 12);
    sb.mark("dioecesana/d/i18n/la", Marker::Directory);
    let err = sb.compile(DIO).unwrap_err();
    assert!(
        matches!(
            &err,
            ForgeError::Parse(ParseError::I18nNoLatinLabel { slug, .. }) if slug == "sanctus_d"
        ),
        "{err:?}"
    );
}

// ── Lecteurs publics bas niveau ─────────────────────────────────────────────

/// Source dont toutes les célébrations sont illisibles.
fn unreadable_source(sb: &Sandbox, source: &str) {
    sb.write(&format!("{source}/temporale/a.yaml"), MALFORMED);
    sb.write(&format!("{source}/sanctorale/b.yaml"), MALFORMED);
}

fn epoch(chain: &[&str]) -> CompositionEpoch {
    CompositionEpoch {
        from: 1969,
        to: 2399,
        chain: chain.iter().map(|s| sid(s)).collect(),
    }
}

fn assert_draft_source(err: ForgeError, sb: &Sandbox, source: &str) {
    let expected = CompositionError::DraftSource {
        source: sid(source),
        path: sb.rite().join(source).join("DRAFT"),
    };
    assert!(
        matches!(&err, ForgeError::Composition(e) if *e == expected),
        "{err:?}"
    );
}

#[test]
fn low_level_loaders_reject_a_draft_source_before_reading_it() {
    for form in FORMS {
        let sb = Sandbox::new(&format!("g_loaders_{form:?}"));
        unreadable_source(&sb, "alia/x");
        // Sans marqueur, le contenu est lu : les fixtures sont bien invalides.
        assert!(matches!(
            load_source(&sb.rite(), &sid("alia/x")),
            Err(ForgeError::Parse(_))
        ));

        sb.mark("alia/x", form);
        let err = load_source(&sb.rite(), &sid("alia/x")).unwrap_err();
        assert_draft_source(err, &sb, "alia/x");
        let err = load_epoch_sources(&sb.rite(), &[epoch(&["generale", "alia/x"])]).unwrap_err();
        assert_draft_source(err, &sb, "alia/x");
    }
}

#[test]
fn low_level_loaders_reject_a_draft_generale() {
    for form in FORMS {
        let sb = Sandbox::new(&format!("g_generale_{form:?}"));
        unreadable_source(&sb, "generale");
        sb.mark("generale", form);
        let expected = CompositionError::DraftGenerale {
            path: sb.rite().join("generale/DRAFT"),
        };
        for err in [
            load_source(&sb.rite(), &sid("generale")).unwrap_err(),
            load_epoch_sources(&sb.rite(), &[epoch(&["generale"])]).unwrap_err(),
        ] {
            assert!(
                matches!(&err, ForgeError::Composition(e) if *e == expected),
                "{err:?}"
            );
        }
    }
}

#[test]
fn low_level_loaders_keep_loading_published_sources() {
    let sb = Sandbox::new("g_published");
    sb.source("alia/x", None, "sanctus_x", 11);
    sb.mark("alia/x/i18n/la", Marker::File);

    let registry = load_source(&sb.rite(), &sid("alia/x")).unwrap();
    assert_eq!(registry.source, sid("alia/x"));
    assert_eq!(registry.feasts.keys().collect::<Vec<_>>(), ["sanctus_x"]);

    let sources = load_epoch_sources(&sb.rite(), &[epoch(&["generale", "alia/x"])]).unwrap();
    assert_eq!(sources[&sid("alia/x")], registry);
    assert!(sources[&sid("generale")].feasts.contains_key("sanctus_g"));

    assert!(matches!(
        load_source(&sb.rite(), &sid("alia/absente")),
        Err(ForgeError::Composition(
            CompositionError::UnknownSource { .. }
        ))
    ));
}
