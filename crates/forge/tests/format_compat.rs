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
        "version: 1\ncategory: 1\nclass: sanctus\nhistory:\n  - date: { month: 7, day: 1 }\n\
         \x20   precedence: 11\n    nature: memoria\n    color: albus\n",
    );
    write(
        &base.join("source/generale/i18n/la/f.yaml"),
        "version: 1\nhistory:\n  - label: \"Festum\"\n",
    );
    common::install_baptisma(&base.join("source"));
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
    compile_effective_with_i18n(&root, rite, &target, &ids, &kald, variant_id, &out)?;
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
fn rite_and_target_are_part_of_the_identity() {
    let base = corpus("identity");
    let a = compile(&base, "romanus", 3, "a").unwrap();
    let other_rite = compile(&base, "ambrosianus", 3, "b").unwrap();
    let other_target = compile(&base, "romanus", 4, "c").unwrap();

    assert_eq!(&a.0[36..52], b"romanus\0\0\0\0\0\0\0\0\0");
    assert_eq!(&other_rite.0[36..47], b"ambrosianus");

    for other in [&other_rite, &other_target] {
        // Mêmes sections, mêmes libellés : seuls les en-têtes diffèrent.
        assert_eq!(a.0[96..], other.0[96..]);
        assert_eq!(a.1[88..], other.1[88..]);
        assert!(pairs_with(&a.0, &a.1));
        assert!(pairs_with(&other.0, &other.1));
        assert!(!pairs_with(&a.0, &other.1));
        assert!(!pairs_with(&other.0, &a.1));
    }
}

#[test]
fn an_invalid_rite_is_refused_before_any_write() {
    let base = corpus("invalid_rite");
    for rite in ["", "Romanus", "ro-manus", "abcdefghijklmnopq"] {
        let err = compile(&base, rite, 0, "out").unwrap_err();
        assert!(matches!(err, ForgeError::InvalidRite { .. }), "{err:?}");
    }
    assert_eq!(fs::read_dir(base.join("out")).unwrap().count(), 0);

    let (kald, _) = compile(&base, "abcdefghijklmnop", 0, "out").unwrap();
    assert_eq!(&kald[36..52], b"abcdefghijklmnop");
}
