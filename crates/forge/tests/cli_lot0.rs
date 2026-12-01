//! Tests de bout en bout du CLI `kal-forge` — Lot 0.
//!
//! Vérifie :
//!   1. Séparation et idempotence de `variant_registry.lock` / `feast_registry.lock`.
//!   2. Propagation des erreurs en mode cible unique et en mode batch.
//!   3. Nommage ciblé des `.lits`, sans contamination du répertoire de sortie.
//!
//! Les fixtures reproduisent l'arborescence attendue par le CLI actuel
//! (`universale/`, `nationalia/`). Elles ne définissent pas le modèle cible.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use liturgical_calendar_forge::{VariantRegistryLock, lock::FeastRegistryLock};

// ---------------------------------------------------------------------------
// Fixtures
// ---------------------------------------------------------------------------

const YAML_PASCHA: &str = "version: 1
category: 0
class: lord
mobile:
  anchor: pascha
  offset: 0
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
    period: tempus_paschale
";

struct Sandbox {
    corpus: PathBuf,
    out: PathBuf,
}

impl Sandbox {
    /// Corpus minimal : `universale` avec deux locales (`la`, `fr_FR`).
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("cli_lot0")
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
            "universale/temporale/dominica_resurrectionis.yaml",
            YAML_PASCHA,
        );
        sandbox.label("universale", "la", "dominica_resurrectionis");
        sandbox.label("universale", "fr_FR", "dominica_resurrectionis");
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

    fn label(&self, scope: &str, lang: &str, slug: &str) {
        self.write(
            &format!("{scope}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - label: \"{slug} {lang}\"\n"),
        );
    }

    fn feast(&self, scope: &str, slug: &str, month: u8) {
        self.write(
            &format!("{scope}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\ncategory: 1\nclass: saint\ndate:\n  month: {month}\n  day: 10\n\
                 history:\n  - precedence: 12\n    nature: memoria\n    color: albus\n"
            ),
        );
    }

    /// Ajoute un scope national valide, avec son label latin.
    fn national(&self, id: &str, slug: &str, month: u8) {
        let scope = format!("nationalia/{id}");
        self.feast(&scope, slug, month);
        self.label(&scope, "la", slug);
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
    sb.run_ok(&["--scope", "universale"]);

    let variant = sb.variant_lock();
    assert_eq!(keys(&variant.entries), ["romanus/universale"]);
    assert_eq!(variant.entries["romanus/universale"], 1);
    assert!(variant.tombstones.is_empty());

    let feast = sb.feast_lock();
    assert_eq!(keys(&feast.entries), ["dominica_resurrectionis"]);
    assert!(feast.tombstones.is_empty());

    let read = |name: &str| fs::read(sb.rite().join(name)).unwrap();
    let variant_bytes = read("variant_registry.lock");
    let feast_bytes = read("feast_registry.lock");
    let kald = fs::read(sb.out.join("romanus_universale.kald")).unwrap();

    sb.run_ok(&["--scope", "universale"]);

    assert_eq!(read("variant_registry.lock"), variant_bytes);
    assert_eq!(read("feast_registry.lock"), feast_bytes);
    let rebuilt = fs::read(sb.out.join("romanus_universale.kald")).unwrap();
    assert_eq!(rebuilt, kald, "recompilation non déterministe");
    assert_eq!(u16::from_le_bytes([kald[6], kald[7]]), 1, "variant_id");
}

// ---------------------------------------------------------------------------
// B — Erreurs
// ---------------------------------------------------------------------------

#[test]
fn single_unknown_target_fails() {
    let sb = Sandbox::new("unknown_target");
    let output = sb.run(&["--scope", "nationalia/ZZ"]);

    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("scope introuvable"), "{err}");
    assert!(err.contains("ZZ"), "{err}");
    assert!(snapshot(&sb.out).is_empty());
    assert!(!sb.rite().join("variant_registry.lock").exists());
}

#[test]
fn batch_succeeds_when_all_targets_succeed() {
    let sb = Sandbox::new("batch_ok");
    sb.national("AA", "sanctus_aa", 5);
    sb.run_ok(&[]);

    let out = snapshot(&sb.out);
    assert_eq!(
        keys(&out),
        ["romanus_nationalia_AA.kald", "romanus_universale.kald"]
    );
}

#[test]
fn batch_reports_every_failure_and_compiles_the_others() {
    let sb = Sandbox::new("batch_failure");
    sb.national("AA", "sanctus_aa", 5);
    // Échec dans `compile()` : label latin absent (staging déjà créé).
    sb.feast("nationalia/AB", "sanctus_ab", 6);
    // Échec à l'ingestion : YAML malformé.
    sb.write("nationalia/AC/sanctorale/sanctus_ac.yaml", "version: [");
    sb.national("BB", "sanctus_bb", 7);

    let output = sb.run(&["--i18n"]);
    assert_eq!(output.status.code(), Some(1));

    let err = stderr(&output);
    let summary = err
        .lines()
        .find(|line| line.contains("en échec"))
        .unwrap_or_else(|| panic!("résumé absent :\n{err}"));
    assert!(summary.contains("2 cible(s)"), "{summary}");
    assert!(summary.contains("romanus/nationalia/AB"), "{summary}");
    assert!(summary.contains("romanus/nationalia/AC"), "{summary}");
    assert!(!summary.contains("nationalia/AA"), "{summary}");
    assert!(!summary.contains("nationalia/BB"), "{summary}");

    let out = snapshot(&sb.out);
    assert_eq!(
        keys(&out),
        [
            "romanus_nationalia_AA.kald",
            "romanus_nationalia_AA_fr_FR.lits",
            "romanus_nationalia_AA_la.lits",
            "romanus_nationalia_BB.kald",
            "romanus_nationalia_BB_fr_FR.lits",
            "romanus_nationalia_BB_la.lits",
            "romanus_universale.kald",
            "romanus_universale_fr_FR.lits",
            "romanus_universale_la.lits",
        ]
    );
}

// ---------------------------------------------------------------------------
// C — Artefacts i18n
// ---------------------------------------------------------------------------

#[test]
fn lits_are_qualified_by_target_without_cross_contamination() {
    let sb = Sandbox::new("lits_targets");
    sb.national("AA", "sanctus_aa", 5);

    // Fichiers étrangers à la compilation, dont un résidu de staging.
    for name in ["la.lits", "fr_FR.lits", "autre.lits"] {
        fs::write(sb.out.join(name), name).unwrap();
    }
    let residue = sb.out.join(".staging-residu");
    fs::create_dir(&residue).unwrap();
    fs::write(residue.join("la.lits"), "residu").unwrap();

    sb.run_ok(&["--scope", "universale", "--i18n"]);
    let after_first = snapshot(&sb.out);
    sb.run_ok(&["--scope", "nationalia/AA", "--i18n"]);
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
            "romanus_nationalia_AA.kald",
            "romanus_nationalia_AA_fr_FR.lits",
            "romanus_nationalia_AA_la.lits",
            "romanus_universale.kald",
            "romanus_universale_fr_FR.lits",
            "romanus_universale_la.lits",
        ]
    );

    // Chaque `.lits` porte le build_id du `.kald` de sa cible.
    for target in ["romanus_universale", "romanus_nationalia_AA"] {
        let kald = fs::read(sb.out.join(format!("{target}.kald"))).unwrap();
        for lang in ["la", "fr_FR"] {
            let lits = fs::read(sb.out.join(format!("{target}_{lang}.lits"))).unwrap();
            assert_eq!(lits[12..20], kald[36..44], "{target}_{lang}");
        }
    }
}

#[test]
fn without_i18n_no_lits_is_created_or_touched() {
    let sb = Sandbox::new("no_i18n");
    fs::write(sb.out.join("la.lits"), "intact").unwrap();
    fs::write(sb.out.join("romanus_universale_la.lits"), "ancien").unwrap();
    let before = snapshot(&sb.out);

    sb.run_ok(&["--scope", "universale"]);

    let mut after = snapshot(&sb.out);
    assert!(after.remove("romanus_universale.kald").is_some());
    assert_eq!(after, before);
}
