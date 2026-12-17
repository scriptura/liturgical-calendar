//! Lot 5 — CLI `kal-forge --target` sur le **corpus réel** (copie temporaire).
//!
//! Le corpus de `corpus/romanus` est copié sous `CARGO_TARGET_TMPDIR` ; le CLI
//! lit et écrit les locks de cette copie. Le `feast_registry.lock` de la copie
//! est remplacé par un lock vide canonique (le fichier du dépôt n'est pas
//! chargeable par `FeastRegistryLock::load` : tableau `[tombstones]` au lieu de
//! `[[tombstones]]`). Les fichiers du dépôt ne sont jamais ouverts en écriture ;
//! un test vérifie qu'ils sont inchangés.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use liturgical_calendar_forge::{VariantRegistryLock, lock::FeastRegistryLock};

const TARGETS: [(&str, &str); 3] = [
    ("generale", "romanus_generale"),
    ("conferentiarum/galliae", "romanus_conferentiarum_galliae"),
    (
        "dioecesana/sancti_stephani",
        "romanus_dioecesana_sancti_stephani",
    ),
];

fn repo_rite() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/romanus")
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

struct Run {
    corpus: PathBuf,
    out: PathBuf,
}

impl Run {
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("cli_lot5")
            .join(name);
        if base.exists() {
            fs::remove_dir_all(&base).unwrap();
        }
        let run = Run {
            corpus: base.join("corpus"),
            out: base.join("artifacts"),
        };
        copy_dir(&repo_rite(), &run.corpus.join("romanus"));
        FeastRegistryLock::default()
            .save(&run.corpus.join("romanus/feast_registry.lock"))
            .unwrap();
        run
    }

    fn exec(&self, targets: &[&str]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kal-forge"));
        cmd.arg("--corpus")
            .arg(&self.corpus)
            .arg("--out")
            .arg(&self.out);
        for t in targets {
            cmd.arg("--target").arg(t);
        }
        cmd.output().unwrap()
    }

    fn snapshot(&self) -> BTreeMap<String, Vec<u8>> {
        fs::read_dir(&self.out)
            .unwrap()
            .map(|e| {
                let p = e.unwrap().path();
                (
                    p.file_name().unwrap().to_str().unwrap().to_owned(),
                    fs::read(&p).unwrap(),
                )
            })
            .collect()
    }
}

#[test]
fn three_real_targets_compile_with_coherent_artifacts() {
    let run = Run::new("three_targets");
    let names: Vec<&str> = TARGETS.iter().map(|(t, _)| *t).collect();
    let output = run.exec(&names);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let files = run.snapshot();
    let mut variant_ids = Vec::new();
    for (_, flat) in TARGETS {
        let kald = &files[&format!("{flat}.kald")];
        variant_ids.push(u16::from_le_bytes([kald[6], kald[7]]));
        let mut locales = 0;
        for lang in ["en_EN", "fr_FR", "la"] {
            let lits = &files[&format!("{flat}_{lang}.lits")];
            assert_eq!(lits[24..56], kald[64..96], "{flat}_{lang} : compat_id");
            locales += 1;
        }
        assert_eq!(locales, 3);
    }
    // Un variant_id distinct par cible, issu de l'allocateur (jamais 1 : réservé historiquement).
    variant_ids.sort_unstable();
    variant_ids.dedup();
    assert_eq!(variant_ids.len(), 3);
    assert!(!variant_ids.contains(&1));
    // Les .kald diffèrent d'une cible à l'autre.
    assert_ne!(
        files["romanus_generale.kald"],
        files["romanus_conferentiarum_galliae.kald"]
    );
    // Réservation historique conservée dans la copie du lock.
    let lock =
        VariantRegistryLock::load(&run.corpus.join("romanus/variant_registry.lock")).unwrap();
    assert_eq!(lock.tombstones["romanus/universale"], 1);
}

#[test]
fn real_targets_are_deterministic_and_order_independent() {
    let a = Run::new("determinism_a");
    let b = Run::new("determinism_b");
    assert!(
        a.exec(&[
            "generale",
            "conferentiarum/galliae",
            "dioecesana/sancti_stephani"
        ])
        .status
        .success()
    );
    assert!(
        b.exec(&[
            "dioecesana/sancti_stephani",
            "generale",
            "conferentiarum/galliae"
        ])
        .status
        .success()
    );
    assert_eq!(a.snapshot(), b.snapshot());

    // Relance sur la même copie : artefacts et locks identiques.
    let before = a.snapshot();
    let lock = |r: &Run, n: &str| fs::read(r.corpus.join("romanus").join(n)).unwrap();
    let (fl, vl) = (
        lock(&a, "feast_registry.lock"),
        lock(&a, "variant_registry.lock"),
    );
    assert!(
        a.exec(&[
            "generale",
            "conferentiarum/galliae",
            "dioecesana/sancti_stephani"
        ])
        .status
        .success()
    );
    assert_eq!(a.snapshot(), before);
    assert_eq!(lock(&a, "feast_registry.lock"), fl);
    assert_eq!(lock(&a, "variant_registry.lock"), vl);
}

#[test]
fn repository_locks_and_corpus_are_not_modified_by_these_tests() {
    fn tree(dir: &Path, acc: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                tree(&p, acc);
            } else {
                acc.insert(p.clone(), fs::read(&p).unwrap());
            }
        }
    }
    let mut before = BTreeMap::new();
    tree(&repo_rite(), &mut before);
    let run = Run::new("repo_untouched");
    assert!(run.exec(&["generale"]).status.success());
    let mut after = BTreeMap::new();
    tree(&repo_rite(), &mut after);
    assert_eq!(before, after);
}
