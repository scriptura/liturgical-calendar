//! Validation des entrées du corpus : `ordinal`, ancres, noms de locale.
//!
//! Chaque rejet est comparé au message complet de l'erreur : le test vaut en
//! Debug comme en Release. Rites synthétiques sous `CARGO_TARGET_TMPDIR`.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

// ── Fixtures ─────────────────────────────────────────────────────────────────

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// `<base>/corpus/romanus` avec une célébration `f` de temporalité `when`,
/// libellée en latin.
fn rite(name: &str, when: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("input_validation")
        .join(name);
    if base.exists() {
        fs::remove_dir_all(&base).unwrap();
    }
    let rite = base.join("corpus/romanus");
    write(
        &rite.join("generale/sanctorale/f.yaml"),
        &format!(
            "version: 1\nclass: sanctus\nhistory:\n  - {when}\n    precedence: 11\n    nature: memoria\n    color: albus\n"
        ),
    );
    write(
        &rite.join("generale/i18n/la/f.yaml"),
        "version: 1\nhistory:\n  - label: \"Festum\"\n",
    );
    common::install_boundary_probe_feasts(&rite);
    base
}

const FIXED: &str = "date: { month: 7, day: 1 }";

/// Déclare une locale (répertoire vide) dans `source`.
fn locale(base: &Path, source: &str, name: &str) {
    fs::create_dir_all(
        base.join("corpus/romanus")
            .join(source)
            .join("i18n")
            .join(name),
    )
    .unwrap();
}

/// Compile `generale` par la bibliothèque dans un répertoire neuf. Retourne
/// le message d'erreur éventuel et les fichiers écrits.
fn compile(base: &Path) -> (Result<(), String>, BTreeMap<String, Vec<u8>>) {
    let rite = base.join("corpus/romanus");
    let target = SourceId::parse("generale").unwrap();
    let out = base.join("lib_out");
    fs::create_dir_all(&out).unwrap();

    let ids = build_effective_registry(&rite, &target).and_then(|registry| {
        sync_feast_registry_lock(&rite, &base.join("feast.lock"))?.ids_for(&registry)
    });
    // Une erreur de parsing apparaît dès le registre : la compilation est
    // tout de même appelée pour prouver qu'elle n'écrit rien.
    let result = compile_effective_with_i18n(
        &rite,
        "romanus",
        &target,
        &ids.unwrap_or_default(),
        &out.join("t.kald"),
        0,
        &out,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .map(|_| ())
    .map_err(|e| e.to_string());

    (result, files(&out))
}

/// Contenu d'un répertoire ; un sous-répertoire (staging) apparaît sans octets.
fn files(dir: &Path) -> BTreeMap<String, Vec<u8>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            (name, fs::read(e.path()).unwrap_or_default())
        })
        .collect()
}

fn cli(base: &Path) -> Output {
    let reserved = Command::new(env!("CARGO_BIN_EXE_kal-forge"))
        .arg("--corpus")
        .arg(base.join("corpus"))
        .arg("--reserve-variants")
        .output()
        .unwrap();
    assert!(reserved.status.success(), "{reserved:?}");

    Command::new(env!("CARGO_BIN_EXE_kal-forge"))
        .arg("--corpus")
        .arg(base.join("corpus"))
        .arg("--out")
        .arg(base.join("artifacts"))
        .args(["--target", "generale"])
        .output()
        .unwrap()
}

// ── Temporalités ─────────────────────────────────────────────────────────────

#[test]
fn invalid_temporality_is_rejected_before_any_artifact() {
    for (name, when, expected) in [
        (
            "ordinal_1",
            "mobile: { anchor: tempus_ordinarium, ordinal: 1 }",
            "Parse(OrdinalOutOfRange { slug: \"f\", ordinal: 1 })",
        ),
        (
            "pashca",
            "mobile: { anchor: pashca }",
            "Parse(UnknownMobileAnchor { slug: \"f\", anchor: \"pashca\" })",
        ),
        (
            "post_epiphaniam",
            "mobile: { anchor: tempus_ordinarium_post_epiphaniam }",
            "Parse(UnknownMobileAnchor { slug: \"f\", anchor: \"tempus_ordinarium_post_epiphaniam\" })",
        ),
    ] {
        let base = rite(name, when);
        // Rejet dès le parsing du registre, sans résolution annuelle.
        let target = SourceId::parse("generale").unwrap();
        let parsed = build_effective_registry(&base.join("corpus/romanus"), &target);
        assert_eq!(parsed.unwrap_err().to_string(), expected);

        let (result, written) = compile(&base);
        assert_eq!(result.unwrap_err(), expected);
        assert!(written.is_empty(), "{name}: {:?}", written.keys());
    }
}

// ── Locales ──────────────────────────────────────────────────────────────────

#[test]
fn locale_names_up_to_six_bytes_are_written_in_full() {
    let base = rite("locale_ok", FIXED);
    locale(&base, "generale", "abcdef");
    locale(&base, "generale", "abc");

    let (result, written) = compile(&base);
    result.unwrap();
    for (name, field) in [
        ("abcdef.lits", b"abcdef"),
        ("abc.lits", b"abc\0\0\0"),
        ("la.lits", b"la\0\0\0\0"),
    ] {
        assert_eq!(&written[name][6..12], field, "{name}");
    }
}

#[test]
fn long_locale_name_is_rejected_before_any_artifact() {
    // `abcdeé` : 6 caractères, 7 octets.
    for (name, bad) in [("locale_7", "abcdefg"), ("locale_utf8", "abcde\u{e9}")] {
        let base = rite(name, FIXED);
        locale(&base, "generale", bad);

        let (result, written) = compile(&base);
        assert_eq!(
            result.unwrap_err(),
            format!("Parse(LocaleNameTooLong {{ locale: \"{bad}\", octets: 7 }})")
        );
        assert!(written.is_empty(), "{name}: {:?}", written.keys());
    }
}

#[test]
fn locale_outside_the_composition_chain_is_not_read() {
    let base = rite("locale_hors_chaine", FIXED);
    locale(&base, "alia/x", "abcdefg");
    write(
        &base.join("corpus/romanus/alia/x/composition.yaml"),
        "version: 1\nhistory:\n  - from: 1969\n",
    );
    compile(&base).0.unwrap();
}

#[test]
fn cli_publishes_nothing_and_cleans_staging_on_long_locale() {
    let base = rite("locale_cli", FIXED);
    let first = cli(&base);
    assert!(first.status.success(), "{first:?}");
    let published = files(&base.join("artifacts"));
    assert_eq!(published.len(), 2, "{:?}", published.keys());

    // Contenu modifié : une publication, même partielle, serait visible.
    write(
        &base.join("corpus/romanus/generale/i18n/la/f.yaml"),
        "version: 1\nhistory:\n  - label: \"Aliud festum\"\n",
    );
    locale(&base, "generale", "abcdefg");
    let second = cli(&base);

    assert_eq!(second.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&second.stderr)
            .contains("Parse(LocaleNameTooLong { locale: \"abcdefg\", octets: 7 })"),
        "{second:?}"
    );
    // Ni artefact modifié ou ajouté, ni répertoire de staging.
    assert_eq!(files(&base.join("artifacts")), published);
}
