//! Identité portée par les formats : rite explicite, cible, reproductibilité.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::lits_provider::LitsProvider;
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    ForgeError, artifacts, build_effective_registry, compile_effective_with_i18n,
    sync_feast_registry_lock,
};

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

/// Corpus d'une célébration ; le répertoire ne porte volontairement aucun nom
/// de rite.
fn corpus(name: &str) -> PathBuf {
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("format_compat")
        .join(name);
    if base.exists() {
        fs::remove_dir_all(&base).unwrap();
    }
    write(
        &base.join("source/generale/sanctorale/f.yaml"),
        "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 7, day: 1 }\n\
         \x20   precedence: 11\n    nature: memoria\n    color: albus\n",
    );
    write(
        &base.join("source/generale/i18n/la/f.yaml"),
        "version: 1\nhistory:\n  - label: \"Festum\"\n",
    );
    common::install_boundary_probe_feasts(&base.join("source"));
    base
}

fn compile(
    base: &Path,
    rite: &str,
    variant_id: u16,
    out: &str,
) -> Result<(Vec<u8>, Vec<u8>), ForgeError> {
    let root = base.join("source");
    let target = SourceId::generale();
    let out = base.join(out);
    fs::create_dir_all(&out).unwrap();
    let registry = build_effective_registry(&root, &target)?;
    let ids = sync_feast_registry_lock(&root, &base.join("feast.lock"))?.ids_for(&registry)?;
    let kald = out.join("t.kald");
    compile_effective_with_i18n(
        &root,
        rite,
        &target,
        &ids,
        &kald,
        variant_id,
        &out,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )?;
    Ok((
        fs::read(kald).unwrap(),
        fs::read(out.join("la.lits")).unwrap(),
    ))
}

fn pairs_with(kald: &[u8], lits: &[u8]) -> bool {
    let header = artifacts::validate_kald(kald).unwrap();
    LitsProvider::new(lits).unwrap().matches(&header)
}

#[test]
fn identical_inputs_give_identical_bytes() {
    let base = corpus("reproducible");
    assert_eq!(
        compile(&base, "romanus", 3, "a").unwrap(),
        compile(&base, "romanus", 3, "b").unwrap()
    );
}

#[test]
fn variant_id_is_part_of_the_artifact_identity() {
    let base = corpus("identity");
    let a = compile(&base, "romanus", 3, "a").unwrap();
    let b = compile(&base, "romanus", 4, "b").unwrap();

    for (kald, _) in [&a, &b] {
        assert_eq!(&kald[36..52], b"romanus\0\0\0\0\0\0\0\0\0");
    }
    // Mêmes sections, mêmes libellés : seuls les en-têtes diffèrent.
    assert_ne!(a.0[..96], b.0[..96]);
    assert_eq!(a.0[96..], b.0[96..]);
    assert_eq!(a.1[88..], b.1[88..]);
    assert!(pairs_with(&a.0, &a.1));
    assert!(pairs_with(&b.0, &b.1));
    assert!(!pairs_with(&a.0, &b.1));
    assert!(!pairs_with(&b.0, &a.1));
}

#[test]
fn an_invalid_rite_is_refused_before_any_write() {
    let base = corpus("invalid_rite");
    for rite in ["", "Romanus", "ro-manus", "abcdefghijklmnopq"] {
        let err = compile(&base, rite, 0, "out").unwrap_err();
        assert!(matches!(err, ForgeError::InvalidRite { .. }), "{err:?}");
    }
    assert_eq!(fs::read_dir(base.join("out")).unwrap().count(), 0);
}

/// Un nom bien formé (16 octets compris) mais non pris en charge est une
/// erreur distincte, refusée avant toute lecture du corpus ou écriture.
#[test]
fn an_unsupported_rite_is_refused_before_any_read_or_write() {
    let base = corpus("unsupported_rite");
    for rite in ["ambrosianus", "romanus_bis", "abcdefghijklmnop"] {
        let err = compile(&base, rite, 0, "out").unwrap_err();
        assert!(
            matches!(&err, ForgeError::UnsupportedRite { rite: r } if r == rite),
            "{err:?}"
        );
    }
    assert_eq!(fs::read_dir(base.join("out")).unwrap().count(), 0);

    // Appel direct de l'API : le corpus n'est même pas lu (racine absente).
    let out = base.join("direct");
    fs::create_dir_all(&out).unwrap();
    let err = compile_effective_with_i18n(
        &base.join("absente"),
        "ambrosianus",
        &SourceId::generale(),
        &Default::default(),
        &out.join("t.kald"),
        0,
        &out,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .unwrap_err();
    assert!(matches!(err, ForgeError::UnsupportedRite { .. }), "{err:?}");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
}
