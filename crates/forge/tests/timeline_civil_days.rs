//! Tests d'intégration — jours civils dans la Timeline `.kald` : premières
//! Vêpres (`occurrence_flags[1:0]`) et `liturgical_week`.
//!
//! Toutes les assertions portent sur les entrées écrites, relues par l'API FFI
//! du Core. Les rites synthétiques et les locks vivent sous
//! `CARGO_TARGET_TMPDIR` ; le corpus réel n'est que lu.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use liturgical_calendar_core::{TimelineEntry, ffi, types::LiturgicalPeriod};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    MONTH_STARTS, build_effective_registry, compile_effective_with_i18n, compute_easter,
    is_leap_year, resolve_epiphania, sync_feast_registry_lock,
};

const VESPERAE_I: u8 = 0b01;
const VIGILIA: u8 = 0b10;

fn doy(month: u8, day: u8) -> u16 {
    MONTH_STARTS[month as usize - 1] + day as u16 - 1
}

fn entry(kald: &[u8], year: u16, d: u16) -> TimelineEntry {
    let mut e = TimelineEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, d, &mut e) };
    assert_eq!(rc, 0, "lecture {year}/{d}");
    e
}

/// Bits vespéraux de l'entrée.
fn vespers(kald: &[u8], year: u16, d: u16) -> u8 {
    entry(kald, year, d).occurrence_flags & (VESPERAE_I | VIGILIA)
}

fn assert_phantom_slots_are_zero(kald: &[u8]) {
    for year in (1969u16..=2399).filter(|&y| !is_leap_year(y)) {
        let e = entry(kald, year, 59);
        assert_eq!(
            (
                e.primary_index,
                e.secondary_offset,
                e.occurrence_flags,
                e.secondary_count,
                e.liturgical_week
            ),
            (0, 0, 0, 0, 0),
            "{year} : slot 59 non nul"
        );
    }
}

fn work_dir(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("timeline_civil_days")
        .join(name);
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn compile_generale(rite: &Path, work: &Path) -> Vec<u8> {
    let target = SourceId::generale();
    let table = sync_feast_registry_lock(rite, &work.join("feast_registry.lock")).unwrap();
    let ids = table
        .ids_for(&build_effective_registry(rite, &target).unwrap())
        .unwrap();
    let kald = work.join("generale.kald");
    compile_effective_with_i18n(
        rite,
        "romanus",
        &target,
        &ids,
        &kald,
        0,
        work,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .unwrap();
    fs::read(kald).unwrap()
}

/// Célébration synthétique à date fixe ; `prec` en précédence YAML.
struct Feast {
    slug: &'static str,
    month: u8,
    day: u8,
    prec: u8,
    vigil: bool,
}

fn feast(slug: &'static str, month: u8, day: u8, prec: u8) -> Feast {
    Feast {
        slug,
        month,
        day,
        prec,
        vigil: false,
    }
}

/// Précédences YAML : 3 > 4 (rang des premières Vêpres) ; 11 = mémoire.
fn synthetic(name: &str, feasts: &[Feast]) -> Vec<u8> {
    let work = work_dir(name);
    let rite = work.join("rite");
    let sanctorale = rite.join("generale/sanctorale");
    let labels = rite.join("generale/i18n/la");
    fs::create_dir_all(&sanctorale).unwrap();
    fs::create_dir_all(&labels).unwrap();
    common::install_boundary_probe_feasts(&rite);
    for f in feasts {
        let nature = if f.prec <= 4 {
            "sollemnitas"
        } else {
            "memoria"
        };
        fs::write(
            sanctorale.join(format!("{}.yaml", f.slug)),
            format!(
                "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: {}, day: {} }}\n    precedence: {}\n    nature: {nature}\n    color: albus\n    has_vigil_mass: {}\n",
                f.month, f.day, f.prec, f.vigil
            ),
        )
        .unwrap();
        fs::write(
            labels.join(format!("{}.yaml", f.slug)),
            format!("version: 1\nhistory:\n  - label: \"Label {}\"\n", f.slug),
        )
        .unwrap();
    }
    compile_generale(&rite, &work)
}

fn real_generale() -> &'static [u8] {
    static KALD: OnceLock<Vec<u8>> = OnceLock::new();
    KALD.get_or_init(|| {
        let rite = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/romanus")
            .canonicalize()
            .expect("corpus/romanus");
        compile_generale(&rite, &work_dir("real"))
    })
}

// ─── Premières Vêpres ────────────────────────────────────────────────────────

/// 1er mars 2026 : deuxième dimanche de Carême.
#[test]
fn real_corpus_2026_first_vespers_of_march_1_are_on_february_28() {
    let kald = real_generale();
    assert_eq!(vespers(kald, 2026, doy(2, 28)), VESPERAE_I);
    assert_phantom_slots_are_zero(kald);
}

#[test]
fn march_1_solemnity_is_announced_on_the_previous_civil_day() {
    let kald = synthetic("mar1_sol", &[feast("alpha", 3, 1, 4)]);
    assert_eq!(vespers(&kald, 2027, doy(2, 28)), VESPERAE_I);
    assert_eq!(vespers(&kald, 2028, doy(2, 28)), 0);
    assert_eq!(vespers(&kald, 2028, doy(2, 29)), VESPERAE_I);
    assert_phantom_slots_are_zero(&kald);
}

#[test]
fn march_1_memoria_raises_no_vespers() {
    let kald = synthetic("mar1_mem", &[feast("alpha", 3, 1, 11)]);
    assert_eq!(vespers(&kald, 2027, doy(2, 28)), 0);
    assert_eq!(vespers(&kald, 2028, doy(2, 29)), 0);
    assert_phantom_slots_are_zero(&kald);
}

/// La préséance du jour courant reste appliquée au 28 février.
#[test]
fn precedence_of_february_28_still_governs() {
    let higher = synthetic(
        "feb28_higher",
        &[feast("alpha", 3, 1, 4), feast("beta", 2, 28, 3)],
    );
    assert_eq!(vespers(&higher, 2027, doy(2, 28)), 0);
    assert_phantom_slots_are_zero(&higher);

    let equal = synthetic(
        "feb28_equal",
        &[feast("alpha", 3, 1, 4), feast("beta", 2, 28, 4)],
    );
    assert_eq!(vespers(&equal, 2027, doy(2, 28)), VESPERAE_I);
}

#[test]
fn march_1_vigil_is_carried_to_february_28() {
    let kald = synthetic(
        "mar1_vigil",
        &[Feast {
            vigil: true,
            ..feast("alpha", 3, 1, 4)
        }],
    );
    assert_eq!(vespers(&kald, 2027, doy(2, 28)), VESPERAE_I | VIGILIA);
    assert_phantom_slots_are_zero(&kald);
}

/// Hors franchissement du slot 59 : 29 février réel, milieu et fin d'année.
#[test]
fn days_away_from_the_phantom_slot_are_unchanged() {
    let kald = synthetic(
        "elsewhere",
        &[
            feast("alpha", 2, 29, 4),
            feast("beta", 5, 1, 4),
            feast("gamma", 1, 1, 4),
        ],
    );
    assert_eq!(vespers(&kald, 2028, doy(2, 28)), VESPERAE_I);
    assert_eq!(vespers(&kald, 2027, doy(2, 28)), 0);
    for year in [2027u16, 2028] {
        assert_eq!(vespers(&kald, year, doy(4, 30)), VESPERAE_I, "{year}");
        assert_eq!(vespers(&kald, year, doy(12, 31)), VESPERAE_I, "{year}");
    }
    assert_phantom_slots_are_zero(&kald);
}

// ─── liturgical_week ─────────────────────────────────────────────────────────

fn period_and_week(kald: &[u8], year: u16, d: u16) -> (u8, u8) {
    let e = entry(kald, year, d);
    ((e.occurrence_flags >> 2) & 0x07, e.liturgical_week)
}

/// Vérifie `week` sur chaque jour civil de l'intervalle, bornes incluses.
fn assert_weeks(kald: &[u8], year: u16, from: u16, to: u16, week: u8) {
    for d in (from..=to).filter(|&d| is_leap_year(year) || d != 59) {
        assert_eq!(
            entry(kald, year, d).liturgical_week,
            week,
            "{year}, slot {d}"
        );
    }
}

#[test]
fn lent_weeks_start_on_sunday_after_ash_wednesday() {
    let kald = real_generale();
    // 2026 : année commune, Cendres le 18/02, 1er dimanche le 22/02.
    assert_weeks(kald, 2026, doy(2, 18), doy(2, 21), 0);
    assert_weeks(kald, 2026, doy(2, 22), doy(2, 28), 1);
    assert_weeks(kald, 2026, doy(3, 1), doy(3, 7), 2);
    assert_weeks(kald, 2026, doy(3, 8), doy(3, 14), 3);
    assert_weeks(kald, 2026, doy(3, 15), doy(3, 21), 4);
    assert_weeks(kald, 2026, doy(3, 22), doy(3, 28), 5);
    // 2024 : bissextile, Cendres le 14/02 ; le 29/02 est compté.
    assert_weeks(kald, 2024, doy(2, 25), doy(3, 2), 2);
    assert_weeks(kald, 2024, doy(3, 3), doy(3, 9), 3);
    // 2028 : bissextile, Cendres le 1er mars (après le 29/02).
    assert_weeks(kald, 2028, doy(3, 1), doy(3, 4), 0);
    assert_weeks(kald, 2028, doy(3, 5), doy(3, 11), 1);
    // 2020 : Cendres le 26/02, le 29/02 précède le 1er dimanche.
    assert_weeks(kald, 2020, doy(2, 26), doy(2, 29), 0);
    assert_weeks(kald, 2020, doy(3, 1), doy(3, 7), 1);
}

/// 2038 : Cendres le 10/03, le Temps Ordinaire franchit le slot 59.
#[test]
fn ordinary_time_before_lent_counts_civil_days() {
    let kald = real_generale();
    assert_weeks(kald, 2038, doy(2, 28), doy(3, 6), 8);
    assert_weeks(kald, 2038, doy(3, 7), doy(3, 9), 9);
}

#[test]
fn period_transitions_keep_their_boundaries_in_2026() {
    use LiturgicalPeriod::{
        DiesSancti, TempusOrdinarium, TempusPaschale, TempusQuadragesimae, TriduumPaschale,
    };
    let kald = real_generale();
    for (month, day, period, week) in [
        (2, 17, TempusOrdinarium, 6),
        (2, 18, TempusQuadragesimae, 0),
        (2, 22, TempusQuadragesimae, 1),
        (3, 28, TempusQuadragesimae, 5),
        (3, 29, DiesSancti, 6),
        (4, 2, TriduumPaschale, 0),
        (4, 5, TempusPaschale, 1),
        (4, 12, TempusPaschale, 2),
    ] {
        assert_eq!(
            period_and_week(kald, 2026, doy(month, day)),
            (period as u8, week),
            "{day}/{month}"
        );
    }
}

/// Oracle indépendant sur l'horizon complet : rang civil du jour, ancres
/// issues du comput et de l'Épiphanie.
#[test]
fn full_range_weeks_match_civil_day_oracle() {
    let kald = real_generale();
    for year in 1969u16..=2399 {
        let rank = |d: u16| d - u16::from(!is_leap_year(year) && d > 59);
        let ash = rank(compute_easter(year)) - 46;
        let epiphany = rank(resolve_epiphania(year));
        for d in (0..366).filter(|&d| is_leap_year(year) || d != 59) {
            let (period, week) = period_and_week(kald, year, d);
            // Carême : numéro du dimanche courant, 1er dimanche = Cendres + 4.
            if period == LiturgicalPeriod::TempusQuadragesimae as u8 {
                let first_sunday = ash + 4;
                let expected = if rank(d) < first_sunday {
                    0
                } else {
                    (rank(d) - first_sunday) / 7 + 1
                };
                assert_eq!(u16::from(week), expected, "{year}, slot {d}");
                continue;
            }
            let anchor = if period == LiturgicalPeriod::TempusOrdinarium as u8
                && d <= compute_easter(year) + 49
            {
                epiphany
            } else {
                continue;
            };
            assert_eq!(
                u16::from(week),
                (rank(d) - anchor) / 7 + 1,
                "{year}, slot {d}"
            );
        }
    }
}
