//! Tests d'intégration — binaire `kal-read`.
//!
//! Accès par date et par position, sources conventionnelle et explicite,
//! contrôles des artefacts, formats, couverture temporelle, codes de retour.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;

use liturgical_calendar_forge::{
    build_effective_registry, compile_effective_with_i18n, composition::SourceId,
    sync_feast_registry_lock,
};
use sha2::{Digest, Sha256};

const KALD: &str = "romanus_generale.kald";
const LA: &str = "romanus_generale_la.lits";
const FR: &str = "romanus_generale_fr_FR.lits";
const TSV_HEADER: &str =
    "date\trole\tlabel\tannotation\tprecedence\tnature\tcolor\tperiod\tweek\tdisposition";

// ── Fixture ──────────────────────────────────────────────────────────────────

fn tmp() -> PathBuf {
    PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kal_read_integration")
}

/// Pâques, Dimanche II (avec annotation), et deux mémoires le 10 juin.
fn minimal_rite(base: &Path) -> PathBuf {
    let rite = base.join("rite");
    let write = |relative: &str, content: &str| {
        let path = rite.join("generale").join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    let mobile = |offset: u16, precedence: u8, nature: &str| {
        format!(
            "version: 1\nclass: dominus\nhistory:\n  - mobile:\n      anchor: pascha\n      offset: {offset}\n    precedence: {precedence}\n    nature: {nature}\n    color: albus\n"
        )
    };
    common::install_boundary_probe_feasts(&rite);
    let memoria = "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 6, day: 10 }\n    precedence: 11\n    nature: memoria\n    color: rubeus\n";
    write(
        "temporale/dominica_resurrectionis.yaml",
        &mobile(0, 2, "sollemnitas"),
    );
    write(
        "temporale/dominica_ii_paschae.yaml",
        &mobile(7, 1, "dominica"),
    );
    write("sanctorale/sanctus_a.yaml", memoria);
    write("sanctorale/sanctus_b.yaml", memoria);

    let label = |lang: &str, slug: &str, body: &str| {
        write(
            &format!("i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - from: 1969\n{body}"),
        );
    };
    label(
        "la",
        "dominica_resurrectionis",
        "    label: \"Dominica Resurrectionis\"\n",
    );
    label(
        "la",
        "dominica_ii_paschae",
        "    label: \"Dominica II Paschæ\"\n    annotation: \"*In albis*\"\n",
    );
    label("la", "sanctus_a", "    label: \"Sanctus A\"\n");
    label("la", "sanctus_b", "    label: \"Sanctus B\"\n");
    label(
        "fr_FR",
        "dominica_resurrectionis",
        "    label: \"Résurrection\"\n",
    );
    rite
}

/// Artefacts nommés selon la convention, sous `<base>/artifacts`.
fn artifacts() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| {
        let base = tmp();
        if base.exists() {
            fs::remove_dir_all(&base).unwrap();
        }
        let out = base.join("artifacts");
        let lits = base.join("lits");
        fs::create_dir_all(&out).unwrap();
        fs::create_dir_all(&lits).unwrap();

        let rite = minimal_rite(&base);
        let target = SourceId::generale();
        let table = sync_feast_registry_lock(&rite, &base.join("feast_registry.lock")).unwrap();
        let registry = build_effective_registry(&rite, &target).unwrap();
        let ids = table.ids_for(&registry).unwrap();
        compile_effective_with_i18n(
            &rite,
            "romanus",
            &target,
            &ids,
            &out.join(KALD),
            0,
            &lits,
            liturgical_calendar_forge::YearRange::DEFAULT,
        )
        .unwrap();
        fs::rename(lits.join("la.lits"), out.join(LA)).unwrap();
        fs::rename(lits.join("fr_FR.lits"), out.join(FR)).unwrap();
        out
    })
}

/// Répertoire de travail vide, propre à un test.
fn scratch(name: &str) -> PathBuf {
    artifacts();
    let dir = tmp().join("scratch").join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

// ── Exécution ────────────────────────────────────────────────────────────────

fn command() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_kal-read"));
    cmd.current_dir(artifacts().parent().unwrap());
    cmd
}

fn run(args: &[&str]) -> Output {
    command().args(args).output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn ok(args: &[&str]) -> String {
    let output = run(args);
    assert!(
        output.status.success(),
        "{args:?}\n{}",
        text(&output.stderr)
    );
    text(&output.stdout)
}

/// Échec avec `code`, `message` sur `stderr`, rien sur `stdout`.
fn fails(args: &[&str], code: i32, message: &str) {
    let output = run(args);
    let err = text(&output.stderr);
    assert_eq!(output.status.code(), Some(code), "{args:?}\n{err}");
    assert!(err.contains(message), "{args:?}\n{err}");
    assert!(output.stdout.is_empty(), "{args:?} : sortie partielle");
}

fn path(p: &Path) -> &str {
    p.to_str().unwrap()
}

// ── Accès par date et par position ───────────────────────────────────────────

#[test]
fn day_by_date_uses_the_conventional_defaults() {
    // Pâques 2025 ; répertoire courant : parent de `./artifacts`.
    let s = ok(&["day", "2025-04-20"]);
    assert!(s.starts_with("2025-04-20 · "), "{s}");
    assert!(s.contains("label       : Dominica Resurrectionis"), "{s}");
    assert!(s.contains("precedence  : SollemnitatesMaiores"), "{s}");
    assert!(!s.contains("annotation"), "{s}");
    let color = s.find("color       :").unwrap();
    let disposition = s.find("disposition :").unwrap();
    assert!(color < disposition, "{s}");
}

#[test]
fn day_shows_the_annotation() {
    let s = ok(&["day", "2025-04-27"]);
    assert!(s.contains("annotation  : *In albis*"), "{s}");
}

#[test]
fn raw_adds_the_binary_fields() {
    let plain = ok(&["day", "2025-04-20"]);
    let raw = ok(&["day", "2025-04-20", "--raw"]);
    assert!(!plain.contains("feast_id"));
    assert!(raw.starts_with(&plain), "{raw}");
    for field in ["compat_id=", "doy=110", "primary_index=", "feast_id=0x"] {
        assert!(raw.contains(field), "{field}\n{raw}");
    }
}

#[test]
fn date_and_position_give_the_same_output() {
    for (date, year, doy) in [
        ("2025-04-20", "2025", "110"),
        ("2024-02-29", "2024", "59"),
        ("2025-03-01", "2025", "60"),
        ("2025-12-31", "2025", "365"),
    ] {
        assert_eq!(
            ok(&["day", date]),
            ok(&["day", "--year", year, "--doy", doy]),
            "{date}"
        );
    }
}

#[test]
fn slot_59_of_a_common_year_is_padding_without_date() {
    let s = ok(&["day", "--year", "2025", "--doy", "59"]);
    assert!(s.starts_with("year=2025 doy=59 · padding"), "{s}");
    assert!(!s.contains("2025-02"), "{s}");
    assert!(!s.contains("aucune célébration"), "{s}");

    // Un jour vide reste daté, distinct du remplissage.
    let empty = ok(&["day", "2025-02-28"]);
    assert!(empty.starts_with("2025-02-28 · "), "{empty}");
    assert!(empty.contains("aucune célébration"), "{empty}");
    assert!(!empty.contains("padding"), "{empty}");

    let leap = ok(&["day", "--year", "2024", "--doy", "59"]);
    assert!(leap.starts_with("2024-02-29 · "), "{leap}");
}

/// Recalcule l'empreinte logée en `[at..end]`, qui couvre tout le reste.
fn reseal(bytes: &mut [u8], at: usize, end: usize) {
    let mut hasher = Sha256::new();
    hasher.update(&bytes[..at]);
    hasher.update(&bytes[end..]);
    bytes[at..end].copy_from_slice(&hasher.finalize());
}

#[test]
fn padding_slot_holding_data_is_reported() {
    let dir = scratch("anomaly");
    let mut bytes = fs::read(artifacts().join(KALD)).unwrap();
    let le = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
    let (registry_offset, registry_count) = (le(&bytes, 24), le(&bytes, 28));
    let slot = (2025 - 1969) * 366 + 59;
    let at = (registry_offset + registry_count * 4) as usize + slot * 8;
    bytes[at..at + 2].copy_from_slice(&1u16.to_le_bytes());
    reseal(&mut bytes, 64, 96);
    let kald = dir.join("anomalie.kald");
    fs::write(&kald, bytes).unwrap();

    let s = ok(&[
        "day",
        "--year",
        "2025",
        "--doy",
        "59",
        "--kald",
        path(&kald),
    ]);
    assert!(s.contains("ANOMALIE"), "{s}");
    assert!(s.contains("\nprimary\n"), "{s}");
}

#[test]
fn access_modes_are_exclusive_and_complete() {
    for args in [
        vec!["day"],
        vec!["day", "--year", "2025"],
        vec!["day", "--doy", "1"],
        vec!["day", "2025-01-01", "--year", "2025", "--doy", "1"],
        vec!["day", "2025-01-01", "--doy", "1"],
        vec!["day", "--year", "2025", "--doy", "366"],
        vec!["day", "2025-02-29"],
        vec!["day", "2025-13-01"],
        vec!["day", "2025-1-1"],
        vec!["list"],
        vec!["list", "2025", "--from", "2025-01-01", "--to", "2025-01-02"],
        vec!["list", "2025", "--to", "2025-01-02"],
        vec!["list", "--from", "2025-01-01"],
        vec!["list", "--to", "2025-01-02"],
        vec!["list", "2025", "--raw"],
        vec!["list", "2025", "--doy", "1"],
    ] {
        fails(&args, 2, "");
    }
    fails(
        &["list", "--from", "2025-02-01", "--to", "2025-01-01"],
        2,
        "inversée",
    );
}

// ── Couverture ───────────────────────────────────────────────────────────────

#[test]
fn coverage_bounds_are_accepted_and_never_truncated() {
    ok(&["day", "1969-01-01"]);
    ok(&["day", "2399-12-31"]);
    ok(&["list", "1969"]);
    ok(&["list", "2399"]);
    for args in [
        vec!["day", "1968-12-31"],
        vec!["day", "2400-01-01"],
        vec!["day", "--year", "1968", "--doy", "0"],
        vec!["list", "1968"],
        vec!["list", "2400"],
        vec!["list", "--from", "1968-12-31", "--to", "1969-12-31"],
        vec!["list", "--from", "2399-01-01", "--to", "2400-01-01"],
    ] {
        fails(&args, 2, "hors de la couverture");
    }
}

// ── Sources ──────────────────────────────────────────────────────────────────

#[test]
fn explicit_files_may_be_renamed_and_moved() {
    let dir = scratch("renamed");
    let (kald, lits) = (dir.join("a.bin"), dir.join("b.bin"));
    fs::copy(artifacts().join(KALD), &kald).unwrap();
    fs::copy(artifacts().join(LA), &lits).unwrap();

    let s = ok(&[
        "day",
        "2025-04-20",
        "--kald",
        path(&kald),
        "--lits",
        path(&lits),
    ]);
    assert_eq!(s, ok(&["day", "2025-04-20"]));
}

#[test]
fn kald_alone_reads_structure_without_looking_for_a_lits() {
    let kald = artifacts().join(KALD);
    let s = ok(&["day", "2025-04-20", "--kald", path(&kald)]);
    assert!(s.contains("\nprimary\n"), "{s}");
    assert!(!s.contains("  label       :"), "{s}");
    assert_eq!(s, ok(&["day", "2025-04-20", "--no-labels"]));
}

#[test]
fn exclusivity_between_conventional_and_explicit_sources() {
    let kald = artifacts().join(KALD);
    let lits = artifacts().join(LA);
    let (k, l) = (path(&kald), path(&lits));
    let day = ["day", "2025-04-20"];
    for extra in [
        vec!["--kald", k, "--rite", "romanus"],
        vec!["--kald", k, "--target", "generale"],
        vec!["--kald", k, "--artifacts", "artifacts"],
        vec!["--kald", k, "--lang", "la"],
        vec!["--kald", k, "--no-labels"],
        vec!["--lits", l],
        vec!["--lits", l, "--rite", "romanus"],
        vec!["--lits", l, "--target", "generale"],
        vec!["--lits", l, "--lang", "la"],
        vec!["--lang", "la", "--no-labels"],
        vec!["--no-labels", "--format", "labels"],
        vec!["--kald", k, "--format", "labels"],
        vec!["--raw", "--format", "tsv"],
        vec!["--raw", "--format", "labels"],
        vec!["--target", "zz"],
        vec!["--rite", "../x"],
        vec!["--lang", "../x"],
        vec!["--lang", "la", "--lang", "la"],
    ] {
        fails(&[&day[..], &extra[..]].concat(), 2, "");
    }
}

#[test]
fn missing_artifacts_exit_1() {
    fails(
        &["day", "2025-04-20", "--kald", "nulle_part.kald"],
        1,
        "lecture",
    );
    fails(
        &["day", "2025-04-20", "--rite", "ignotus"],
        1,
        "artefact introuvable",
    );
    fails(
        &["day", "2025-04-20", "-t", "conferentiarum/zz"],
        1,
        "artefact introuvable",
    );
    fails(
        &["day", "2025-04-20", "--lang", "de"],
        1,
        "langues disponibles : fr_FR, la",
    );
}

// ── Contrôles des artefacts ──────────────────────────────────────────────────

#[test]
fn corrupt_kald_is_rejected() {
    let dir = scratch("corrupt");
    let mut bytes = fs::read(artifacts().join(KALD)).unwrap();
    *bytes.last_mut().unwrap() ^= 0xFF;
    let kald = dir.join("corrompu.kald");
    fs::write(&kald, bytes).unwrap();
    fails(&["day", "2025-04-20", "--kald", path(&kald)], 1, "SHA-256");
}

#[test]
fn compat_id_mismatch_is_rejected_even_on_an_empty_slot() {
    let dir = scratch("mismatch");
    let mut bytes = fs::read(artifacts().join(LA)).unwrap();
    bytes[24] ^= 0xFF; // compat_id, fichier par ailleurs intègre
    reseal(&mut bytes, 56, 88);
    let lits = dir.join("autre.lits");
    fs::write(&lits, bytes).unwrap();
    let kald = artifacts().join(KALD);
    for when in [
        vec!["2025-04-20"],
        vec!["2025-02-28"],
        vec!["--year", "2025", "--doy", "59"],
    ] {
        let tail = ["--kald", path(&kald), "--lits", path(&lits)];
        fails(
            &[&["day"][..], &when, &tail].concat(),
            1,
            "compat_id mismatch",
        );
    }
}

#[test]
fn conventional_mode_checks_the_declared_language() {
    let dir = scratch("language");
    fs::copy(artifacts().join(KALD), dir.join(KALD)).unwrap();
    fs::copy(artifacts().join(FR), dir.join(LA)).unwrap();
    fails(
        &["day", "2025-04-20", "--artifacts", path(&dir)],
        1,
        "la langue déclarée",
    );
}

// ── Listes, rôles, formats ───────────────────────────────────────────────────

const JUNE: [&str; 5] = ["list", "--from", "2025-06-01", "--to", "2025-06-30"];

fn june(extra: &[&str]) -> String {
    ok(&[&JUNE[..], extra].concat())
}

#[test]
fn list_omits_empty_days() {
    let all = ok(&["list", "2025"]);
    let dates: Vec<&str> = all.lines().map(|l| &l[..10]).collect();
    assert_eq!(
        dates,
        [
            "2025-01-01",
            "2025-01-12",
            "2025-04-20",
            "2025-04-27",
            "2025-06-10",
            "2025-06-10"
        ],
        "{all}"
    );
    assert_eq!(
        ok(&["list", "--from", "2025-01-13", "--to", "2025-03-31"]),
        ""
    );
}

#[test]
fn roles_split_primary_and_secondary() {
    let labels = |role| june(&["--role", role, "--format", "labels"]);
    let (primary, secondary) = (labels("primary"), labels("secondary"));
    assert_eq!(primary.lines().count(), 1);
    assert_eq!(secondary.lines().count(), 1);
    assert_eq!(labels("all"), format!("{primary}{secondary}"));

    let text = june(&["--role", "secondary"]);
    assert_eq!(
        text,
        format!(
            // Deux mémoires obligatoires sans politique : la seconde est omise.
            "2025-06-10  secondaire  {}  (Memoria, Rubeus, Omissa)\n",
            secondary.trim_end()
        )
    );
}

#[test]
fn tsv_has_stable_columns() {
    let tsv = ok(&["day", "2025-04-27", "--format", "tsv"]);
    let lines: Vec<&str> = tsv.lines().collect();
    assert_eq!(lines[0], TSV_HEADER);
    let cells: Vec<&str> = lines[1].split('\t').collect();
    assert_eq!(
        cells[..4],
        ["2025-04-27", "primary", "Dominica II Paschæ", "*In albis*"]
    );
    assert_eq!(cells.len(), 10);

    let bare = ok(&["day", "2025-04-27", "--format", "tsv", "--no-labels"]);
    let cells: Vec<&str> = bare.lines().nth(1).unwrap().split('\t').collect();
    assert_eq!(cells[2..4], ["", ""]);
    assert_eq!(cells.len(), 10);
}

#[test]
fn empty_results_succeed() {
    assert_eq!(
        ok(&["day", "2025-02-28", "--format", "tsv"]),
        format!("{TSV_HEADER}\n")
    );
    assert_eq!(ok(&["day", "2025-02-28", "--format", "labels"]), "");
    let filtered = ok(&["day", "2025-04-20", "--role", "secondary"]);
    assert!(
        filtered.contains("aucune célébration pour ce filtre"),
        "{filtered}"
    );
}

#[test]
fn another_language_is_selected_and_falls_back_to_latin() {
    assert_eq!(
        ok(&["day", "2025-04-20", "--lang", "fr_FR", "--format", "labels"]),
        "Résurrection\n"
    );
    assert_eq!(
        ok(&["day", "2025-04-27", "--lang", "fr_FR", "--format", "labels"]),
        "Dominica II Paschæ\n"
    );
}

#[test]
fn closed_pipe_is_not_an_error() {
    let mut child = command()
        .args(["list", "--from", "1969-01-01", "--to", "2399-12-31"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", text(&output.stderr));
}
