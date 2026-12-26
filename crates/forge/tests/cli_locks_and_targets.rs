//! Tests de bout en bout du CLI `kal-forge` — invariants des locks et de
//! l'interface `--target`.
//!
//! Vérifie :
//!   1. Séparation et idempotence de `variant_registry.lock` / `feast_registry.lock`,
//!      conservation des réservations historiques.
//!   2. Sélection explicite des cibles (invalides, dupliquées, introuvables) et
//!      propagation des erreurs en mode cible unique et en mode batch.
//!   3. Nommage ciblé des `.kald` / `.lits`, sans contamination du répertoire de sortie.
//!
//! Les corpus sont des copies synthétiques sous `CARGO_TARGET_TMPDIR` : les locks
//! lus et écrits par le CLI sont ceux de cette copie, jamais ceux du dépôt.

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use liturgical_calendar_forge::{VariantRegistryLock, lock::FeastRegistryLock};

const YAML_PASCHA: &str = "version: 1
class: dominus
history:
  - from: 1969
    mobile:
      anchor: pascha
      offset: 0
    precedence: 2
    nature: sollemnitas
    color: albus
";

struct Sandbox {
    corpus: PathBuf,
    out: PathBuf,
}

impl Sandbox {
    /// Corpus minimal : `generale` avec deux locales (`la`, `fr_FR`).
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("cli_locks_and_targets")
            .join(name);
        if base.exists() {
            fs::remove_dir_all(&base).expect("purge fixture");
        }
        let sandbox = Self {
            corpus: base.join("corpus"),
            out: base.join("artifacts"),
        };
        fs::create_dir_all(&sandbox.out).unwrap();

        sandbox.write(
            "generale/temporale/dominica_resurrectionis.yaml",
            YAML_PASCHA,
        );
        common::install_boundary_probe_feasts(&sandbox.rite());
        sandbox.label("generale", "la", "dominica_resurrectionis");
        sandbox.label("generale", "fr_FR", "dominica_resurrectionis");
        sandbox
    }

    fn rite(&self) -> PathBuf {
        self.corpus.join("romanus")
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.rite().join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn label(&self, source: &str, lang: &str, slug: &str) {
        self.write(
            &format!("{source}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - label: \"{slug} {lang}\"\n"),
        );
    }

    /// Célébration de sanctoral ; `class` est omis si `class` vaut `None`.
    fn feast_with(&self, source: &str, slug: &str, month: u8, class: Option<&str>) {
        let class = class.map_or(String::new(), |c| format!("class: {c}\n"));
        self.write(
            &format!("{source}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\n{class}history:\n  - date: {{ month: {month}, day: 10 }}\n\
                 \x20   from: 1969\n    precedence: 12\n    nature: memoria\n    color: albus\n"
            ),
        );
    }

    fn feast(&self, source: &str, slug: &str, month: u8) {
        self.feast_with(source, slug, month, Some("sanctus"));
    }

    fn composition(&self, source: &str) {
        self.write(
            &format!("{source}/composition.yaml"),
            "version: 1\nhistory:\n  - from: 1969\n",
        );
    }

    /// Ajoute un propre de conférence valide, avec son label latin.
    fn conference(&self, id: &str, slug: &str, month: u8) {
        let source = format!("conferentiarum/{id}");
        self.composition(&source);
        self.feast(&source, slug, month);
        self.label(&source, "la", slug);
    }

    fn run(&self, extra: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kal-forge"))
            .arg("--corpus")
            .arg(&self.corpus)
            .arg("--out")
            .arg(&self.out)
            .args(extra)
            .output()
            .expect("kal-forge doit s'exécuter")
    }

    fn run_ok(&self, extra: &[&str]) {
        let output = self.run(extra);
        assert!(
            output.status.success(),
            "échec {extra:?} :\n{}",
            stderr(&output)
        );
    }

    /// Réserve les `variant_id` de toutes les sources présentes.
    fn reserve(&self) {
        let output = Command::new(env!("CARGO_BIN_EXE_kal-forge"))
            .arg("--corpus")
            .arg(&self.corpus)
            .arg("--reserve-variants")
            .output()
            .expect("kal-forge doit s'exécuter");
        assert!(output.status.success(), "{}", stderr(&output));
    }

    fn variant_lock(&self) -> VariantRegistryLock {
        VariantRegistryLock::load(&self.rite().join("variant_registry.lock")).unwrap()
    }

    fn feast_lock(&self) -> FeastRegistryLock {
        FeastRegistryLock::load(&self.rite().join("feast_registry.lock")).unwrap()
    }
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Contenu du répertoire de sortie : nom → octets (`None` pour un répertoire).
fn snapshot(dir: &Path) -> BTreeMap<String, Option<Vec<u8>>> {
    fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().into_string().unwrap();
            let path = entry.path();
            let bytes = path.is_file().then(|| fs::read(&path).unwrap());
            (name, bytes)
        })
        .collect()
}

fn keys<V>(map: &BTreeMap<String, V>) -> Vec<&str> {
    map.keys().map(String::as_str).collect()
}

// ---------------------------------------------------------------------------
// A — Séparation des locks
// ---------------------------------------------------------------------------

#[test]
fn locks_keep_their_own_entries_and_stay_stable() {
    let sb = Sandbox::new("locks");
    sb.reserve();
    sb.run_ok(&["--target", "generale"]);

    let variant = sb.variant_lock();
    assert_eq!(keys(&variant.entries), ["romanus/generale"]);
    assert_eq!(variant.entries["romanus/generale"], 1);
    assert!(variant.tombstones.is_empty());

    let feast = sb.feast_lock();
    assert_eq!(
        keys(&feast.entries),
        [
            "dominica_resurrectionis",
            "in_baptismate_domini",
            "sanctae_dei_genetricis_mariae"
        ]
    );
    assert!(feast.tombstones.is_empty());

    let read = |name: &str| fs::read(sb.rite().join(name)).unwrap();
    let variant_bytes = read("variant_registry.lock");
    let feast_bytes = read("feast_registry.lock");
    let kald = fs::read(sb.out.join("romanus_generale.kald")).unwrap();

    sb.run_ok(&["--target", "generale"]);

    assert_eq!(read("variant_registry.lock"), variant_bytes);
    assert_eq!(read("feast_registry.lock"), feast_bytes);
    let rebuilt = fs::read(sb.out.join("romanus_generale.kald")).unwrap();
    assert_eq!(rebuilt, kald, "recompilation non déterministe");
    assert_eq!(u16::from_le_bytes([kald[6], kald[7]]), 1, "variant_id");
}

#[test]
fn historical_variant_reservation_is_kept_and_not_reused() {
    let sb = Sandbox::new("historical_reservation");
    // Réservation historique : identifiant 1 tombstoné sous une ancienne clé.
    let mut seed = VariantRegistryLock::default();
    seed.pin("romanus/universale", 1);
    seed.tombstone("romanus/universale");
    fs::create_dir_all(sb.rite()).unwrap();
    seed.save(&sb.rite().join("variant_registry.lock")).unwrap();

    sb.reserve();
    sb.run_ok(&["--target", "generale"]);

    let variant = sb.variant_lock();
    assert_eq!(variant.tombstones["romanus/universale"], 1);
    assert_eq!(keys(&variant.entries), ["romanus/generale"]);
    assert_eq!(variant.entries["romanus/generale"], 2);
    let kald = fs::read(sb.out.join("romanus_generale.kald")).unwrap();
    assert_eq!(u16::from_le_bytes([kald[6], kald[7]]), 2, "variant_id");
}

#[test]
fn batch_shares_one_global_feast_table_across_targets() {
    let sb = Sandbox::new("shared_ids");
    sb.conference("aa", "sanctus_aa", 5);
    sb.reserve();
    sb.run_ok(&["-t", "generale", "-t", "conferentiarum/aa"]);

    let feast = sb.feast_lock();
    assert_eq!(
        keys(&feast.entries),
        [
            "dominica_resurrectionis",
            "in_baptismate_domini",
            "sanctae_dei_genetricis_mariae",
            "sanctus_aa"
        ]
    );
    let variant = sb.variant_lock();
    assert_eq!(
        keys(&variant.entries),
        ["romanus/conferentiarum/aa", "romanus/generale"]
    );
    // Ordre de traitement trié : `conferentiarum/aa` précède `generale`.
    assert_eq!(variant.entries["romanus/conferentiarum/aa"], 1);
    assert_eq!(variant.entries["romanus/generale"], 2);
}

// ---------------------------------------------------------------------------
// B — Sélection et erreurs
// ---------------------------------------------------------------------------

#[test]
fn invalid_variant_lock_aborts_and_is_never_rewritten() {
    let sb = Sandbox::new("invalid_variant_lock");
    let path = sb.rite().join("variant_registry.lock");
    let content = "[entries]\n\"romanus/a\" = 5\n\"romanus/b\" = 5\n[tombstones]\n";
    fs::write(&path, content).unwrap();

    let output = sb.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("en double"), "{}", stderr(&output));
    assert_eq!(fs::read_to_string(&path).unwrap(), content);
    assert!(snapshot(&sb.out).is_empty());
}

#[test]
fn target_defaults_to_generale_only() {
    let sb = Sandbox::new("default_target");
    sb.conference("aa", "sanctus_aa", 5);
    sb.reserve();
    sb.run_ok(&[]);

    assert_eq!(
        keys(&snapshot(&sb.out)),
        [
            "romanus_generale.kald",
            "romanus_generale_fr_FR.lits",
            "romanus_generale_la.lits",
        ]
    );
}

#[test]
fn legacy_scope_option_is_rejected() {
    let sb = Sandbox::new("legacy_scope");
    let output = sb.run(&["--scope", "generale"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(snapshot(&sb.out).is_empty());
}

#[test]
fn single_unknown_target_fails() {
    let sb = Sandbox::new("unknown_target");
    let output = sb.run(&["--target", "conferentiarum/zz"]);

    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("cible introuvable"), "{err}");
    assert!(err.contains("conferentiarum/zz"), "{err}");
    assert!(snapshot(&sb.out).is_empty());
    assert!(!sb.rite().join("variant_registry.lock").exists());
    assert!(!sb.rite().join("feast_registry.lock").exists());
}

#[test]
fn invalid_and_duplicate_targets_reject_the_whole_invocation() {
    let sb = Sandbox::new("selection_errors");
    let output = sb.run(&[
        "-t",
        "generale",
        "-t",
        "universale",
        "-t",
        "generale",
        "-t",
        "nationalia/fr",
        "-t",
        "dioecesana/Bad Slug",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let err = stderr(&output);
    assert!(err.contains("cible invalide « universale »"), "{err}");
    assert!(err.contains("cible invalide « nationalia/fr »"), "{err}");
    assert!(
        err.contains("cible invalide « dioecesana/Bad Slug »"),
        "{err}"
    );
    assert!(err.contains("cible dupliquée : generale"), "{err}");
    // Aucune cible valide n'est compilée, aucun lock n'est créé.
    assert!(snapshot(&sb.out).is_empty());
    assert!(!sb.rite().join("variant_registry.lock").exists());
    assert!(!sb.rite().join("feast_registry.lock").exists());
}

#[test]
fn batch_succeeds_when_all_targets_succeed() {
    let sb = Sandbox::new("batch_ok");
    sb.conference("aa", "sanctus_aa", 5);
    sb.reserve();
    sb.run_ok(&["-t", "generale", "-t", "conferentiarum/aa"]);

    let out = snapshot(&sb.out);
    assert_eq!(
        keys(&out),
        [
            "romanus_conferentiarum_aa.kald",
            "romanus_conferentiarum_aa_fr_FR.lits",
            "romanus_conferentiarum_aa_la.lits",
            "romanus_generale.kald",
            "romanus_generale_fr_FR.lits",
            "romanus_generale_la.lits",
        ]
    );
}

#[test]
fn batch_outputs_do_not_depend_on_target_order() {
    let forward = Sandbox::new("order_forward");
    forward.conference("aa", "sanctus_aa", 5);
    forward.reserve();
    forward.run_ok(&["-t", "generale", "-t", "conferentiarum/aa"]);

    let backward = Sandbox::new("order_backward");
    backward.conference("aa", "sanctus_aa", 5);
    backward.reserve();
    backward.run_ok(&["-t", "conferentiarum/aa", "-t", "generale"]);

    assert_eq!(snapshot(&forward.out), snapshot(&backward.out));
    assert_eq!(
        fs::read(forward.rite().join("variant_registry.lock")).unwrap(),
        fs::read(backward.rite().join("variant_registry.lock")).unwrap()
    );
}

#[test]
fn batch_reports_every_failure_and_compiles_the_others() {
    let sb = Sandbox::new("batch_failure");
    sb.conference("aa", "sanctus_aa", 5);
    // Échec dans la compilation effective : label latin absent (staging déjà créé).
    sb.composition("conferentiarum/ab");
    sb.feast("conferentiarum/ab", "sanctus_ab", 6);
    // Échec structurel : `class` absente après fusion.
    sb.composition("conferentiarum/ac");
    sb.feast_with("conferentiarum/ac", "sanctus_ac", 6, None);
    sb.label("conferentiarum/ac", "la", "sanctus_ac");
    sb.conference("bb", "sanctus_bb", 7);

    sb.reserve();
    let output = sb.run(&[
        "-t",
        "generale",
        "-t",
        "conferentiarum/bb",
        "-t",
        "conferentiarum/ac",
        "-t",
        "conferentiarum/ab",
        "-t",
        "conferentiarum/aa",
    ]);
    assert_eq!(output.status.code(), Some(1));

    let err = stderr(&output);
    let summary = err
        .lines()
        .find(|line| line.contains("en échec"))
        .unwrap_or_else(|| panic!("résumé absent :\n{err}"));
    assert!(summary.contains("2 cible(s)"), "{summary}");
    // Ordre déterministe (trié), indépendant de la ligne de commande.
    assert!(
        summary.ends_with("romanus/conferentiarum/ab, romanus/conferentiarum/ac"),
        "{summary}"
    );
    assert!(!summary.contains("conferentiarum/aa"), "{summary}");
    assert!(!summary.contains("conferentiarum/bb"), "{summary}");

    // Aucun artefact, ni résidu de staging, pour les cibles en échec.
    let out = snapshot(&sb.out);
    assert_eq!(
        keys(&out),
        [
            "romanus_conferentiarum_aa.kald",
            "romanus_conferentiarum_aa_fr_FR.lits",
            "romanus_conferentiarum_aa_la.lits",
            "romanus_conferentiarum_bb.kald",
            "romanus_conferentiarum_bb_fr_FR.lits",
            "romanus_conferentiarum_bb_la.lits",
            "romanus_generale.kald",
            "romanus_generale_fr_FR.lits",
            "romanus_generale_la.lits",
        ]
    );
}

#[test]
fn global_identity_scan_failure_aborts_without_artifacts() {
    let sb = Sandbox::new("scan_failure");
    // YAML malformé : rejeté dès le scan global d'identités, avant toute cible.
    sb.composition("conferentiarum/ad");
    sb.write("conferentiarum/ad/sanctorale/sanctus_ad.yaml", "version: [");

    sb.reserve();
    let reserved = fs::read(sb.rite().join("variant_registry.lock")).unwrap();
    let output = sb.run(&["--target", "generale"]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("table globale des FeastID"), "{err}");
    assert!(snapshot(&sb.out).is_empty());
    assert_eq!(
        fs::read(sb.rite().join("variant_registry.lock")).unwrap(),
        reserved
    );
    assert!(!sb.rite().join("feast_registry.lock").exists());
}

#[test]
fn unreached_source_without_composition_aborts_without_artifacts() {
    let sb = Sandbox::new("unreached_no_composition");
    sb.conference("aa", "sanctus_aa", 5);
    sb.reserve();
    let lock = sb.rite().join("variant_registry.lock");
    let reserved = fs::read(&lock).unwrap();
    // Découverte mais non atteinte par `generale`.
    sb.feast("alia/zz", "sanctus_zz", 6);

    let compile = sb.run(&["--target", "generale"]);
    // `--reserve-variants` refuse `--out` : invocation sans `sb.run`.
    let reserve = Command::new(env!("CARGO_BIN_EXE_kal-forge"))
        .arg("--corpus")
        .arg(&sb.corpus)
        .arg("--reserve-variants")
        .output()
        .expect("kal-forge doit s'exécuter");
    for output in [compile, reserve] {
        assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
        let err = stderr(&output);
        assert!(err.contains("MissingComposition"), "{err}");
        assert!(err.contains("alia/zz"), "{err}");
    }
    assert!(snapshot(&sb.out).is_empty());
    assert_eq!(fs::read(&lock).unwrap(), reserved);
    assert!(!sb.rite().join("feast_registry.lock").exists());

    // Hors de la cible, seule la présence est contrôlée, pas le schéma.
    sb.write(
        "alia/zz/composition.yaml",
        "version: 1\nhistory:\n  - from: 1969\n    unknown: []\n",
    );
    sb.run_ok(&["--target", "generale"]);
}

// ---------------------------------------------------------------------------
// C — Artefacts i18n
// ---------------------------------------------------------------------------

#[test]
fn lits_are_qualified_by_target_without_cross_contamination() {
    let sb = Sandbox::new("lits_targets");
    sb.conference("aa", "sanctus_aa", 5);

    // Fichiers étrangers à la compilation, dont un résidu de staging.
    for name in ["la.lits", "fr_FR.lits", "autre.lits"] {
        fs::write(sb.out.join(name), name).unwrap();
    }
    let residue = sb.out.join(".staging-residu");
    fs::create_dir(&residue).unwrap();
    fs::write(residue.join("la.lits"), "residu").unwrap();

    sb.reserve();
    sb.run_ok(&["--target", "generale"]);
    let after_first = snapshot(&sb.out);
    sb.run_ok(&["--target", "conferentiarum/aa"]);
    let after_second = snapshot(&sb.out);

    // Rien de ce qui précédait la seconde cible n'est modifié.
    for (name, bytes) in &after_first {
        assert_eq!(after_second.get(name), Some(bytes), "{name} modifié");
    }
    for name in ["la.lits", "fr_FR.lits", "autre.lits"] {
        assert_eq!(after_second[name].as_deref(), Some(name.as_bytes()));
    }
    assert_eq!(fs::read(residue.join("la.lits")).unwrap(), b"residu");

    assert_eq!(
        keys(&after_second),
        [
            ".staging-residu",
            "autre.lits",
            "fr_FR.lits",
            "la.lits",
            "romanus_conferentiarum_aa.kald",
            "romanus_conferentiarum_aa_fr_FR.lits",
            "romanus_conferentiarum_aa_la.lits",
            "romanus_generale.kald",
            "romanus_generale_fr_FR.lits",
            "romanus_generale_la.lits",
        ]
    );

    // Chaque `.lits` porte le compat_id du `.kald` de sa cible.
    for target in ["romanus_generale", "romanus_conferentiarum_aa"] {
        let kald = fs::read(sb.out.join(format!("{target}.kald"))).unwrap();
        for lang in ["la", "fr_FR"] {
            let lits = fs::read(sb.out.join(format!("{target}_{lang}.lits"))).unwrap();
            assert_eq!(lits[24..56], kald[64..96], "{target}_{lang}");
        }
    }
}

#[test]
fn stale_artifacts_of_the_same_target_are_replaced_not_reused() {
    let sb = Sandbox::new("stale_artifacts");
    fs::write(sb.out.join("romanus_generale_la.lits"), "ancien").unwrap();
    fs::write(sb.out.join("romanus_generale_de.lits"), "ancienne locale").unwrap();

    sb.reserve();
    sb.run_ok(&["--target", "generale"]);

    let out = snapshot(&sb.out);
    let kald = fs::read(sb.out.join("romanus_generale.kald")).unwrap();
    let la = fs::read(sb.out.join("romanus_generale_la.lits")).unwrap();
    assert_eq!(la[24..56], kald[64..96], "ancien .lits repris");
    // Seules les locales de la composition sont publiées ; l'ancien fichier étranger reste.
    assert_eq!(
        out["romanus_generale_de.lits"].as_deref(),
        Some(&b"ancienne locale"[..])
    );
}
