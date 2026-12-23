//! Réservations strictes des `variant_id` : `--reserve-variants` alloue, la
//! compilation lit seulement.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use liturgical_calendar_forge::identity::list_rite_sources;
use liturgical_calendar_forge::variant_lock::VariantRegistryLock;

const FEAST: &str = "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 5, day: 10 }\n    from: 1969\n    precedence: 11\n    nature: memoria\n    color: albus\n";
const LABEL: &str = "version: 1\nhistory:\n  - label: \"Sanctus G\"\n";

struct Sandbox {
    base: PathBuf,
}

impl Sandbox {
    /// `generale` compilable ; `alia/zz` (sans célébration) et
    /// `conferentiarum/draft` (marqueur `DRAFT`) ne sont pas compilés mais sont
    /// des sources.
    fn new(name: &str) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("variant_reservations")
            .join(name);
        if base.exists() {
            fs::remove_dir_all(&base).unwrap();
        }
        let sb = Self { base };
        common::install_baptisma(&sb.rite());
        sb.write("generale/sanctorale/sanctus_g.yaml", FEAST);
        sb.write("generale/i18n/la/sanctus_g.yaml", LABEL);
        sb.write("alia/zz/sanctorale/sanctus_z.yaml", "");
        sb.write("conferentiarum/draft/DRAFT", "");
        sb.write(
            "alia/zz/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        );
        sb.write(
            "conferentiarum/draft/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        );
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

    fn lock_path(&self) -> PathBuf {
        self.rite().join("variant_registry.lock")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kal-forge"))
            .current_dir(&self.base)
            .args(args)
            .output()
            .unwrap()
    }

    fn reserve(&self) {
        let output = self.run(&["--reserve-variants"]);
        assert!(output.status.success(), "{}", stderr(&output));
    }

    /// Tous les fichiers sous la racine du bac à sable.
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
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn a_missing_reservation_is_an_error_without_any_write() {
    let sb = Sandbox::new("missing");
    let before = sb.tree();

    let output = sb.run(&[]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(
        err.contains("variant_id non réservé : romanus/generale"),
        "{err}"
    );
    assert_eq!(sb.tree(), before);
}

#[test]
fn one_unreserved_target_rejects_the_whole_invocation() {
    let sb = Sandbox::new("partial");
    fs::write(
        sb.lock_path(),
        "[entries]\n\"romanus/generale\" = 7\n\n[tombstones]\n",
    )
    .unwrap();
    let before = sb.tree();

    let output = sb.run(&["-t", "generale", "-t", "alia/zz"]);
    assert_eq!(output.status.code(), Some(1));
    let err = stderr(&output);
    assert!(err.contains("non réservé : romanus/alia/zz\n"), "{err}");
    assert_eq!(sb.tree(), before);
}

#[test]
fn reserve_covers_every_source_in_sorted_order_and_only_writes_the_lock() {
    let sb = Sandbox::new("all_sources");
    fs::write(
        sb.lock_path(),
        "[entries]\n\"romanus/generale\" = 2\n\n[tombstones]\n\"romanus/universale\" = 1\n",
    )
    .unwrap();
    let mut before = sb.tree();

    sb.reserve();

    let lock = VariantRegistryLock::load(&sb.lock_path()).unwrap();
    let entries: Vec<(&str, u16)> = lock.entries.iter().map(|(k, &v)| (k.as_str(), v)).collect();
    assert_eq!(
        entries,
        [
            ("romanus/alia/zz", 3),
            ("romanus/conferentiarum/draft", 4),
            ("romanus/generale", 2),
        ]
    );
    assert_eq!(lock.tombstones["romanus/universale"], 1);

    // Seul le lock des variantes a changé : ni FeastID, ni artefacts.
    let mut after = sb.tree();
    before.remove(&sb.lock_path());
    after.remove(&sb.lock_path());
    assert_eq!(after, before);

    let bytes = fs::read(sb.lock_path()).unwrap();
    sb.reserve();
    assert_eq!(fs::read(sb.lock_path()).unwrap(), bytes, "non idempotent");
}

#[test]
fn compilation_never_rewrites_the_lock() {
    let sb = Sandbox::new("compile_read_only");
    // Mise en forme non canonique : toute réécriture serait visible.
    let content = "# commentaire\n[entries]\n\"romanus/generale\" = 9\n[tombstones]\n";
    fs::write(sb.lock_path(), content).unwrap();

    let output = sb.run(&[]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(fs::read_to_string(sb.lock_path()).unwrap(), content);
}

#[test]
fn reserve_excludes_compilation_options() {
    let sb = Sandbox::new("conflicts");
    let before = sb.tree();
    for extra in [["-t", "generale"], ["--emit", "kald"], ["--out", "x"]] {
        let output = sb.run(&["--reserve-variants", extra[0], extra[1]]);
        assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    }
    assert_eq!(sb.tree(), before);
}

#[test]
fn every_source_of_the_repository_corpus_is_reserved() {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus");
    let rite = corpus.join("romanus");
    let lock = VariantRegistryLock::load(&rite.join("variant_registry.lock")).unwrap();

    let expected: BTreeSet<String> = list_rite_sources(&rite)
        .unwrap()
        .iter()
        .map(|s| format!("romanus/{}", s.as_str()))
        .collect();
    let missing: Vec<&String> = expected
        .iter()
        .filter(|key| !lock.entries.contains_key(*key))
        .collect();
    assert!(
        missing.is_empty(),
        "exécutez kal-forge --reserve-variants : {missing:?}"
    );
}
