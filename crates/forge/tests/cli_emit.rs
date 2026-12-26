//! `kal-forge` — sélection, `--emit` et cohérence des couples `.kald` / `.lits`.
//!
//! Corpus synthétiques sous `CARGO_TARGET_TMPDIR`.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

mod common;

struct Sandbox {
    base: PathBuf,
    corpus: PathBuf,
    out: PathBuf,
}

impl Sandbox {
    /// `generale` : une célébration, libellés `la` et `fr_FR`.
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("cli_emit")
            .join(name);
        if base.exists() {
            fs::remove_dir_all(&base).unwrap();
        }
        fs::create_dir_all(&base).unwrap();
        let sb = Self {
            corpus: base.join("corpus"),
            out: base.join("artifacts"),
            base,
        };
        sb.feast("generale", "sanctus_g", 10);
        common::install_boundary_probe_feasts(&sb.corpus.join("romanus"));
        sb.label("generale", "la", "sanctus_g", "Sanctus G");
        sb.label("generale", "fr_FR", "sanctus_g", "Saint G");
        sb
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.corpus.join("romanus").join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    /// Mémoire du `day` mai : changer `day` change le `.kald`.
    fn feast(&self, source: &str, slug: &str, day: u8) {
        self.write(
            &format!("{source}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: 5, day: {day} }}\n\
                 \x20   from: 1969\n    precedence: 11\n    nature: memoria\n    color: albus\n"
            ),
        );
    }

    fn label(&self, source: &str, lang: &str, slug: &str, text: &str) {
        self.write(
            &format!("{source}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - label: \"{text}\"\n"),
        );
    }

    fn composition(&self, source: &str) {
        self.write(
            &format!("{source}/composition.yaml"),
            "version: 1\nhistory:\n  - from: 1969\n",
        );
    }

    fn conference(&self, id: &str, slug: &str, day: u8) {
        let source = format!("conferentiarum/{id}");
        self.composition(&source);
        self.feast(&source, slug, day);
        self.label(&source, "la", slug, slug);
    }

    /// Ces tests ne portent pas sur les réservations : elles sont posées avant
    /// chaque exécution.
    fn run(&self, args: &[&str]) -> Output {
        let reserved = Command::new(env!("CARGO_BIN_EXE_kal-forge"))
            .current_dir(&self.base)
            .arg("--reserve-variants")
            .output()
            .unwrap();
        assert!(reserved.status.success(), "{}", stderr(&reserved));

        self.run_raw(args)
    }

    fn run_raw(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kal-forge"))
            .current_dir(&self.base)
            .args(args)
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) {
        let output = self.run(args);
        assert!(output.status.success(), "{args:?}\n{}", stderr(&output));
    }

    /// Refus de publication : code 1, `out` identique octet pour octet.
    fn refused(&self, args: &[&str], cause: &str) {
        let before = self.snapshot();
        let output = self.run(args);
        let err = stderr(&output);
        assert_eq!(output.status.code(), Some(1), "{args:?}\n{err}");
        assert!(err.contains("publication refusée"), "{err}");
        assert!(err.contains(cause), "cause « {cause} » absente :\n{err}");
        assert_eq!(self.snapshot(), before, "{args:?} a modifié la sortie");
    }

    /// Nom → octets ; un répertoire vaut `None`.
    fn snapshot(&self) -> BTreeMap<String, Option<Vec<u8>>> {
        let Ok(entries) = fs::read_dir(&self.out) else {
            return BTreeMap::new();
        };
        entries
            .map(|e| {
                let path = e.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap().to_owned();
                (name, path.is_file().then(|| fs::read(&path).unwrap()))
            })
            .collect()
    }

    fn names(&self) -> Vec<String> {
        self.snapshot().into_keys().collect()
    }

    fn file(&self, name: &str) -> Vec<u8> {
        fs::read(self.out.join(name)).unwrap()
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

const KALD: &str = "romanus_generale.kald";
const LA: &str = "romanus_generale_la.lits";
const FR: &str = "romanus_generale_fr_FR.lits";

// ── Sélection ────────────────────────────────────────────────────────────────

#[test]
fn defaults_are_relative_to_the_current_directory() {
    let sb = Sandbox::new("defaults");
    sb.ok(&[]);
    assert_eq!(sb.names(), [KALD, FR, LA]);
}

#[test]
fn explicit_targets_do_not_add_generale() {
    let sb = Sandbox::new("explicit");
    sb.conference("aa", "sanctus_aa", 11);
    sb.ok(&["-t", "conferentiarum/aa"]);
    assert!(sb.names().iter().all(|n| n.contains("conferentiarum_aa")));
}

#[test]
fn invocation_errors_exit_2_without_side_effect() {
    let sb = Sandbox::new("usage");
    for (args, message) in [
        (vec!["--corpus", "nulle_part"], "corpus introuvable"),
        (vec!["--rite", "ignotus"], "rite non pris en charge"),
        (vec!["--corpus", "."], "rite introuvable"),
        (vec!["--rite", "../romanus"], "nom de rite invalide"),
        (vec!["-t", "dioecesana/zz"], "cible introuvable"),
        (vec!["-t", "zz"], "cible invalide"),
        (vec!["-t", "generale", "-t", "generale"], "cible dupliquée"),
        (vec!["--rite", "romanus", "--rite", "romanus"], "--rite"),
        (vec!["--out", "a", "--out", "b"], "--out"),
        (vec!["--emit", "tout"], "tout"),
        (vec!["generale"], "generale"),
    ] {
        let output = sb.run_raw(&args);
        let err = stderr(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}\n{err}");
        assert!(err.contains(message), "{args:?}\n{err}");
    }
    assert!(!sb.out.exists());
    assert!(!sb.base.join("nulle_part").exists());
    assert!(!sb.corpus.join("romanus/feast_registry.lock").exists());
    assert!(!sb.corpus.join("romanus/variant_registry.lock").exists());
}

#[test]
fn unusable_output_directory_exits_1() {
    let sb = Sandbox::new("out_is_file");
    fs::write(&sb.out, "fichier").unwrap();
    assert_eq!(sb.run(&[]).status.code(), Some(1));
}

// ── --emit ───────────────────────────────────────────────────────────────────

#[test]
fn emit_kald_publishes_the_kald_only() {
    let sb = Sandbox::new("kald_only");
    sb.ok(&["--emit", "kald"]);
    assert_eq!(sb.names(), [KALD]);
}

#[test]
fn emit_lits_requires_an_existing_kald() {
    let sb = Sandbox::new("lits_without_kald");
    sb.refused(&["--emit", "lits"], "est absent");
    assert!(sb.names().is_empty());
}

#[test]
fn emit_lits_republishes_labels_next_to_a_matching_kald() {
    let sb = Sandbox::new("lits_matching");
    sb.ok(&[]);
    let (kald, la) = (sb.file(KALD), sb.file(LA));
    // Un libellé modifié ne change pas le `compat_id` : le `.kald` reste compatible.
    sb.label("generale", "la", "sanctus_g", "Sanctus G, correctus");
    sb.ok(&["--emit", "lits"]);
    assert_eq!(sb.file(KALD), kald);
    assert_ne!(sb.file(LA), la);
    assert_eq!(sb.file(LA)[24..56], kald[64..96]);
}

#[test]
fn emit_lits_refuses_an_incompatible_or_corrupt_kald() {
    let sb = Sandbox::new("lits_mismatch");
    sb.ok(&[]);
    sb.feast("generale", "sanctus_g", 12);
    sb.refused(&["--emit", "lits"], "compat_id");

    let mut bytes = sb.file(KALD);
    *bytes.last_mut().unwrap() ^= 0xFF;
    fs::write(sb.out.join(KALD), bytes).unwrap();
    sb.refused(&["--emit", "lits"], "SHA-256");
}

#[test]
fn emit_kald_refuses_incompatible_or_corrupt_lits() {
    let sb = Sandbox::new("kald_mismatch");
    sb.ok(&[]);
    sb.ok(&["--emit", "kald"]); // couple inchangé

    sb.feast("generale", "sanctus_g", 12);
    sb.refused(&["--emit", "kald"], LA);

    fs::write(sb.out.join(LA), "corrompu").unwrap();
    sb.refused(&["--emit", "kald"], "invalide");

    // La publication complète remplace le couple.
    sb.ok(&[]);
    assert_eq!(sb.file(LA)[24..56], sb.file(KALD)[64..96]);
}

#[test]
fn orphan_locale_blocks_a_new_incompatible_kald() {
    let sb = Sandbox::new("orphan");
    sb.ok(&[]);
    fs::remove_dir_all(sb.corpus.join("romanus/generale/i18n/fr_FR")).unwrap();

    // Même `.kald` : l'orphelin reste compatible et intact.
    let fr = sb.file(FR);
    sb.ok(&[]);
    assert_eq!(sb.file(FR), fr);

    sb.feast("generale", "sanctus_g", 12);
    sb.refused(&[], FR);
    sb.refused(&["--emit", "kald"], FR);
}

#[test]
fn emit_lits_refuses_an_incompatible_orphan_locale() {
    let sb = Sandbox::new("orphan_lits");
    sb.ok(&[]);
    let old_fr = sb.file(FR);
    fs::remove_dir_all(sb.corpus.join("romanus/generale/i18n/fr_FR")).unwrap();

    // Même `.kald` : l'orphelin reste compatible et intact.
    sb.ok(&["--emit", "lits"]);
    assert_eq!(sb.file(FR), old_fr);

    sb.feast("generale", "sanctus_g", 12);
    fs::remove_dir_all(&sb.out).unwrap();
    sb.ok(&["--emit", "kald"]);
    fs::write(sb.out.join(FR), &old_fr).unwrap();
    sb.refused(&["--emit", "lits"], FR);
}

/// `.lits` v1 minimal (32 octets, aucune entrée).
fn lits_v1(locale: &str) -> Vec<u8> {
    let mut b = vec![0u8; 32];
    b[0..4].copy_from_slice(b"LITS");
    b[4] = 1;
    b[6..6 + locale.len()].copy_from_slice(locale.as_bytes());
    b[24] = 32;
    b
}

/// En-tête `.kald` d'une version antérieure : la version suffit au refus.
fn as_kald_v6(mut kald: Vec<u8>) -> Vec<u8> {
    kald[4] = 6;
    kald
}

#[test]
fn a_previous_format_companion_blocks_partial_emissions() {
    let sb = Sandbox::new("previous_format");
    sb.ok(&[]);
    let (kald, la) = (sb.file(KALD), sb.file(LA));

    fs::write(sb.out.join(LA), lits_v1("la")).unwrap();
    sb.refused(&["--emit", "kald"], "UnsupportedVersion(1)");

    fs::write(sb.out.join(LA), &la).unwrap();
    fs::write(sb.out.join(KALD), as_kald_v6(kald.clone())).unwrap();
    sb.refused(&["--emit", "lits"], "version de format non supportée");

    // La publication complète remplace les deux.
    sb.ok(&[]);
    assert_eq!((sb.file(KALD), sb.file(LA)), (kald, la));
}

#[test]
fn a_previous_format_orphan_locale_blocks_every_mode() {
    let sb = Sandbox::new("previous_orphan");
    sb.ok(&[]);
    fs::write(sb.out.join("romanus_generale_en_EN.lits"), lits_v1("en_EN")).unwrap();
    for args in [&[][..], &["--emit", "kald"], &["--emit", "lits"]] {
        sb.refused(args, "romanus_generale_en_EN.lits");
    }
}

#[test]
fn a_rite_longer_than_16_bytes_is_refused_without_side_effect() {
    let sb = Sandbox::new("long_rite");
    let output = sb.run_raw(&["--rite", "abcdefghijklmnopq", "--reserve-variants"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(stderr(&output).contains("16 octets"), "{}", stderr(&output));
    assert!(!sb.out.exists());
}

/// Un rite bien formé mais non pris en charge est refusé en erreur
/// d'invocation (2), avant tout effet de bord, y compris pour la réservation.
#[test]
fn an_unsupported_rite_is_refused_before_any_side_effect() {
    let sb = Sandbox::new("unsupported_rite");
    let other = sb.corpus.join("ambrosianus");
    fs::create_dir_all(other.join("generale")).unwrap();
    for args in [
        vec!["--rite", "ambrosianus"],
        vec!["--rite", "ambrosianus", "--reserve-variants"],
        vec!["-r", "abcdefghijklmnop", "-t", "generale", "--emit", "kald"],
    ] {
        let output = sb.run_raw(&args);
        let err = stderr(&output);
        assert_eq!(output.status.code(), Some(2), "{args:?}\n{err}");
        assert!(err.contains("rite non pris en charge"), "{args:?}\n{err}");
        assert!(!err.contains("nom de rite invalide"), "{args:?}\n{err}");
    }
    assert!(!sb.out.exists());
    for rite_root in [&other, &sb.corpus.join("romanus")] {
        assert!(!rite_root.join("variant_registry.lock").exists());
        assert!(!rite_root.join("feast_registry.lock").exists());
    }
    // Seul le dossier créé par le test existe dans le corpus de l'autre rite.
    assert_eq!(fs::read_dir(&other).unwrap().count(), 1);
}

#[test]
fn a_target_does_not_own_the_lits_of_a_longer_name() {
    let sb = Sandbox::new("prefix");
    sb.conference("aa", "sanctus_aa", 11);
    sb.conference("aa_bb", "sanctus_bb", 12);
    sb.ok(&["-t", "conferentiarum/aa_bb"]);
    // `…_aa_bb_la.lits` commence par le radical de `aa` sans lui appartenir.
    sb.ok(&["-t", "conferentiarum/aa", "--emit", "kald"]);
    sb.ok(&["-t", "conferentiarum/aa"]);
}

#[test]
fn a_directory_in_place_of_an_artifact_refuses_the_whole_publication() {
    let sb = Sandbox::new("destination_directory");
    fs::create_dir_all(sb.out.join(KALD)).unwrap();
    sb.refused(&[], "est un répertoire");
}

#[test]
fn a_refused_target_does_not_stop_the_others() {
    let sb = Sandbox::new("batch_refusal");
    sb.conference("aa", "sanctus_aa", 11);
    sb.ok(&["-t", "generale"]);

    let output = sb.run(&[
        "-t",
        "conferentiarum/aa",
        "-t",
        "generale",
        "--emit",
        "lits",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("1 cible(s) en échec : romanus/conferentiarum/aa"),
        "{}",
        stderr(&output)
    );
    assert_eq!(sb.names(), [KALD, FR, LA]);
}
