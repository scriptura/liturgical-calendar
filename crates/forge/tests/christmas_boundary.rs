//! Tests d'intégration — fin du Temps de Noël = date effective du Baptême du
//! Seigneur dans le calendrier résolu de la cible.
//!
//! Chaîne réelle : composition → registre effectif → résolution →
//! matérialisation → `.kald`, relu par l'API FFI du Core. Le corpus réel
//! (`corpus/romanus`) n'est que lu ; locks et artefacts vivent sous
//! `CARGO_TARGET_TMPDIR`. Chaque cible est compilée une seule fois.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use liturgical_calendar_core::{Color, FeastEntry, LiturgicalPeriod, Nature, TimelineEntry, ffi};
use liturgical_calendar_forge::canonicalization::resolve_epiphania_dominica;
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    build_effective_registry, compile_effective_with_i18n, resolve_epiphania,
    sync_feast_registry_lock,
};

const BAPTISM: &str = "in_baptismate_domini";
const EPIPHANY: &str = "in_epiphania_domini";
const NATIVITATIS: u8 = LiturgicalPeriod::TempusNativitatis as u8;
const ORDINARIUM: u8 = LiturgicalPeriod::TempusOrdinarium as u8;

/// Pseudo-DOY du `d` janvier.
fn jan(d: u16) -> u16 {
    d - 1
}

const TARGETS: [&str; 7] = [
    "generale",
    "conferentiarum/galliae",
    "dioecesana/sancti_stephani",
    "dioecesana/anicien",
    "dioecesana/lugdunen",
    "dioecesana/parisien",
    "dioecesana/tolosan",
];

/// Cibles diocésaines dont la composition réelle inclut `galliae` depuis 1969.
const DIOCESES_FROM_1969: [&str; 4] = [
    "dioecesana/anicien",
    "dioecesana/lugdunen",
    "dioecesana/parisien",
    "dioecesana/tolosan",
];

struct Compiled {
    kald: Vec<u8>,
    ids: BTreeMap<String, u16>,
}

fn compiled(target: &'static str) -> &'static Compiled {
    static CACHE: OnceLock<BTreeMap<&'static str, Compiled>> = OnceLock::new();
    &CACHE.get_or_init(|| {
        let rite = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/romanus")
            .canonicalize()
            .expect("corpus/romanus");
        let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("christmas_boundary");
        if work.exists() {
            fs::remove_dir_all(&work).unwrap();
        }
        fs::create_dir_all(&work).unwrap();
        let table = sync_feast_registry_lock(&rite, &work.join("feast_registry.lock")).unwrap();
        TARGETS
            .into_iter()
            .map(|t| {
                let source = SourceId::parse(t).unwrap();
                let ids = table
                    .ids_for(&build_effective_registry(&rite, &source).unwrap())
                    .unwrap();
                let dir = work.join(t.replace('/', "_"));
                fs::create_dir_all(&dir).unwrap();
                let kald = dir.join("calendar.kald");
                compile_effective_with_i18n(
                    &rite,
                    "romanus",
                    &source,
                    &ids,
                    &kald,
                    0,
                    &dir,
                    liturgical_calendar_forge::YearRange::DEFAULT,
                )
                .unwrap();
                (
                    t,
                    Compiled {
                        kald: fs::read(kald).unwrap(),
                        ids,
                    },
                )
            })
            .collect()
    })[target]
}

fn entry(c: &Compiled, year: u16, doy: u16) -> TimelineEntry {
    let mut e = TimelineEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc = unsafe { ffi::kal_read_entry(c.kald.as_ptr(), c.kald.len(), year, doy, &mut e) };
    assert_eq!(rc, 0, "lecture {year}/{doy}");
    e
}

fn primary(c: &Compiled, year: u16, doy: u16) -> Option<FeastEntry> {
    let e = entry(c, year, doy);
    if e.primary_index == 0 {
        return None;
    }
    let mut f = FeastEntry::zeroed();
    // SAFETY : idem.
    let rc = unsafe { ffi::kal_read_feast(c.kald.as_ptr(), c.kald.len(), e.primary_index, &mut f) };
    assert_eq!(rc, 0);
    Some(f)
}

fn period_and_week(c: &Compiled, year: u16, doy: u16) -> (u8, u8) {
    let e = entry(c, year, doy);
    ((e.occurrence_flags >> 2) & 0x07, e.liturgical_week)
}

/// Jours de janvier dont la principale est la célébration `slug`.
fn days_of(c: &Compiled, year: u16, slug: &str) -> Vec<u16> {
    let id = c.ids[slug];
    (0..=jan(31))
        .filter(|&d| primary(c, year, d).is_some_and(|f| f.feast_id == id))
        .collect()
}

/// Contrat d'une année : Baptême à `baptism`, Noël jusqu'à ce jour inclus,
/// Temps ordinaire ensuite ; semaines sur l'ancienne base dominicale.
fn check_year(c: &Compiled, year: u16, epiphany: u16, baptism: u16, with_properties: bool) {
    assert_eq!(
        days_of(c, year, EPIPHANY),
        vec![epiphany],
        "{year} : Épiphanie"
    );
    assert_eq!(days_of(c, year, BAPTISM), vec![baptism], "{year} : Baptême");
    if with_properties {
        let f = primary(c, year, baptism).unwrap();
        assert_eq!(f.nature().unwrap(), Nature::Festum, "{year}");
        assert_eq!(f.color().unwrap(), Color::Albus, "{year}");
    }
    let sunday = resolve_epiphania(year); // base dominicale des semaines
    for d in 0..=jan(31) {
        let (period, week) = period_and_week(c, year, d);
        let expected_period = if d <= baptism {
            NATIVITATIS
        } else {
            ORDINARIUM
        };
        assert_eq!(period, expected_period, "{year}, slot {d} : période");
        let expected_week = if d <= baptism {
            1
        } else {
            (d - sunday) / 7 + 1
        };
        assert_eq!(week as u16, expected_week, "{year}, slot {d} : semaine");
    }
}

/// Fin de Noël attendue pour la période de composition de `galliae` (1973,
/// 1984, 2024, 2395 : Épiphanie française le 7 ou le 8 janvier).
#[test]
fn galliae_matrix_1973_1984_2024_2395() {
    let c = compiled("conferentiarum/galliae");
    for (year, epiphany, baptism) in [(1973, 7, 8), (1984, 8, 9), (2024, 7, 8), (2395, 8, 9)] {
        check_year(c, year, jan(epiphany), jan(baptism), true);
    }
}

/// `sancti_stephani` hérite de `galliae` depuis 1970 : même résultat, par la
/// composition effective et non par la lecture directe de `galliae`.
#[test]
fn sancti_stephani_follows_its_effective_composition() {
    let c = compiled("dioecesana/sancti_stephani");
    for (year, epiphany, baptism) in [(2024, 7, 8), (1973, 7, 8), (1984, 8, 9), (2395, 8, 9)] {
        check_year(c, year, jan(epiphany), jan(baptism), true);
    }
    // 1969 : avant son rattachement, retombe sur le général (Baptême = ancre).
    let g = resolve_epiphania(1969);
    check_year(c, 1969, jan(6), g, true);
}

/// Contrôle : le calendrier général garde sa borne.
#[test]
fn generale_2024_keeps_its_boundary() {
    let c = compiled("generale");
    check_year(c, 2024, jan(6), jan(7), true);
    assert_eq!(period_and_week(c, 2024, jan(7)).0, NATIVITATIS);
    assert_eq!(period_and_week(c, 2024, jan(8)).0, ORDINARIUM);
}

/// 2024 entière : seul le jour de la borne française change par rapport au
/// général ; les semaines ne changent nulle part.
#[test]
fn year_2024_differs_between_galliae_and_generale_only_on_the_boundary_day() {
    let fr = compiled("conferentiarum/galliae");
    let gen_ = compiled("generale");
    let mut differing = Vec::new();
    for d in 0u16..=365 {
        let (f, g) = (period_and_week(fr, 2024, d), period_and_week(gen_, 2024, d));
        assert_eq!(f.1, g.1, "2024, slot {d} : semaine");
        if f.0 != g.0 {
            differing.push((d, f.0, g.0));
        }
    }
    assert_eq!(differing, vec![(jan(8), NATIVITATIS, ORDINARIUM)]);
}

/// 1969–2399, trois cibles : le Baptême est à l'ancre dominicale générique,
/// sauf si l'Épiphanie française tombe le 7 ou le 8 janvier (lundi suivant).
/// Noël finit toujours au Baptême inclus.
#[test]
fn full_range_follows_the_effective_baptism() {
    let mut shifted = 0;
    for (target, from) in [
        ("generale", 1969u16),
        ("conferentiarum/galliae", 1969),
        ("dioecesana/sancti_stephani", 1970),
    ] {
        let c = compiled(target);
        for year in 1969u16..=2399 {
            let generic = resolve_epiphania(year);
            let french = resolve_epiphania_dominica(year);
            let (epiphany, baptism) = if target == "generale" || year < from {
                (jan(6), generic)
            } else if french == jan(7) || french == jan(8) {
                if target == "conferentiarum/galliae" {
                    shifted += 1;
                }
                (french, french + 1)
            } else {
                (french, generic)
            };
            check_year(c, year, epiphany, baptism, false);
        }
    }
    assert_eq!(shifted, 122);
}

fn composition_lines(target: &str) -> Vec<String> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/romanus")
        .join(target)
        .join("composition.yaml");
    fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// Les cinq cibles diocésaines ont la même chaîne : `galliae`, puis le
/// général. Seule la date d'effet de `sancti_stephani` (1970) diffère.
#[test]
fn diocesan_targets_share_the_galliae_chain() {
    let reference = composition_lines(DIOCESES_FROM_1969[0]);
    for target in &DIOCESES_FROM_1969[1..] {
        assert_eq!(composition_lines(target), reference, "{target}");
    }
    let stephani: Vec<String> = composition_lines("dioecesana/sancti_stephani")
        .into_iter()
        .map(|l| l.replace("1970", "1969"))
        .collect();
    assert_eq!(stephani, reference);
    assert!(
        reference
            .iter()
            .any(|l| l.contains("conferentiarum/galliae"))
    );
}

/// Les quatre autres cibles diocésaines, par leur propre composition réelle :
/// les quatre années de la matrice, Épiphanie les 7 et 8 janvier.
#[test]
fn other_diocesan_targets_follow_their_effective_composition() {
    for target in DIOCESES_FROM_1969 {
        let c = compiled(target);
        for (year, epiphany, baptism) in [(2024, 7, 8), (1973, 7, 8), (1984, 8, 9), (2395, 8, 9)] {
            check_year(c, year, jan(epiphany), jan(baptism), true);
        }
    }
}
