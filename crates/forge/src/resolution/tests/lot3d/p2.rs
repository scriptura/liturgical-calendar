//! P2 — conservation exhaustive des célébrations et intégrité des destinations.

use super::*;
use crate::canonicalization::{SeasonBoundaries, compute_easter, is_leap_year};
use crate::materialization::{PoolBuilder, build_feast_registry, generate_year};
use crate::registry::{MobileAnchor, SundayOrdinal};
use liturgical_calendar_core::entry::TimelineEntry;
use std::collections::BTreeMap;

const COMMON: u16 = 2025;
const LEAP: u16 = 2024;

fn memoria(slug: &str, t: Temporality) -> FeastDef {
    feast(slug, t, 11, Sanctus, Nature::Memoria, 0)
}

fn mobile(anchor: MobileAnchor, offset: i32) -> Temporality {
    Temporality::Mobile { anchor, offset }
}

/// `f` (Festum) évincée le (month, day) par `p` (solennité), avec la règle
/// `collides → target`.
fn colliding(month: u8, day: u8, collides: &str, target: TransferTarget) -> FeastRegistry {
    let mut f = feast("f", fixed(month, day), 4, Sanctus, Festum, 0);
    f.history[0].transfers = vec![TransferDef {
        collides: vec![collides.to_string()],
        target,
    }];
    registry(&[feast("p", fixed(month, day), 2, Dominus, Sollemnitas, 0), f])
}

const LEAP_TARGET: TransferTarget = TransferTarget::Date { month: 2, day: 29 };

fn issue(f: &FeastDef, year: u16) -> Result<Pass1<'_>, ForgeError> {
    classify(
        f,
        &canonicalize_year(year, &FeastRegistry::new())?.anchors,
        year,
    )
}

// ── Exclusions légitimes (1–4) ───────────────────────────────────────────────

#[test]
fn inactive_feast_is_a_legitimate_exclusion() {
    let mut f = memoria("f", fixed(7, 1));
    f.history[0].from = 2030;
    assert!(matches!(issue(&f, COMMON), Ok(Pass1::Inactive)));
    // Aucun FeastID n'est exigé d'une célébration non applicable.
    let reg = registry(&[f]);
    let cal = resolve_year(
        canonicalize_year(COMMON, &reg).unwrap(),
        &reg,
        &FeastIdMap::new(),
    )
    .unwrap();
    assert!(cal.days.is_empty());
}

#[test]
fn mobile_date_outside_civil_year_is_a_legitimate_exclusion() {
    for offset in [-365, 365] {
        let f = memoria("f", mobile(MobileAnchor::Pascha, offset));
        assert!(matches!(issue(&f, COMMON), Ok(Pass1::OutsideCivilYear)));
        assert!(resolve(&registry(&[f])).unwrap().days.is_empty());
    }
}

#[test]
fn fixed_leap_day_is_absent_in_common_years_and_placed_in_leap_years() {
    let f = memoria("f", fixed(2, 29));
    assert!(matches!(issue(&f, COMMON), Ok(Pass1::LeapDayAbsent)));
    assert!(matches!(
        issue(&f, LEAP),
        Ok(Pass1::Candidate { doy: 59, .. })
    ));
    let reg = registry(&[f]);
    assert!(resolve_in(COMMON, &reg).unwrap().days.is_empty());
    assert_eq!(days_of(&resolve_in(LEAP, &reg).unwrap(), "f"), vec![59]);
}

// ── Données inexploitables : jamais des exclusions ───────────────────────────

/// Une ancre inconnue n'est plus représentable ; reste l'invariant interne
/// « toute ancre typée figure dans l'`AnchorTable` ».
#[test]
fn anchor_missing_from_table_is_an_error() {
    let f = memoria("f", mobile(MobileAnchor::Pascha, 0));
    match classify(&f, &BTreeMap::new(), COMMON) {
        Err(ForgeError::UnresolvedAnchor { anchor }) => assert_eq!(anchor, "pascha"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn missing_temporality_is_an_error() {
    let mut f = memoria("f", fixed(7, 1));
    f.history[0].temporality = None;
    assert!(matches!(
        resolve(&registry(&[f])),
        Err(ForgeError::MissingTemporality { slug, .. }) if slug == "f"
    ));
}

/// 14.
#[test]
fn missing_feast_id_is_an_error_not_an_exclusion() {
    let reg = registry(&[memoria("a", fixed(7, 1)), memoria("b", fixed(7, 2))]);
    let mut ids = ids_sequential(&reg);
    ids.remove("b");
    let result = resolve_year(canonicalize_year(COMMON, &reg).unwrap(), &reg, &ids);
    assert!(matches!(
        result,
        Err(ForgeError::MissingFeastId { slug }) if slug == "b"
    ));
}

// ── Cible explicite au 29 février (5) ────────────────────────────────────────

#[test]
fn explicit_leap_day_target_is_a_typed_error_in_common_years() {
    // Avant (insertion en attente) et après (insertion rétrograde) le 29/02.
    for (month, day) in [(1, 10), (3, 10)] {
        let reg = colliding(month, day, "p", LEAP_TARGET);
        match resolve_in(COMMON, &reg) {
            Err(ForgeError::TransferTargetLeapDayAbsent {
                slug,
                year,
                origin_doy,
                collision_doy,
                target,
            }) => {
                assert_eq!(
                    (slug.as_str(), year, origin_doy, collision_doy),
                    ("f", COMMON, doy(month, day), doy(month, day))
                );
                assert_eq!(target, LEAP_TARGET);
            }
            other => panic!("{:?}", other.err()),
        }
        let cal = resolve_in(LEAP, &reg).unwrap();
        assert_eq!(days_of(&cal, "f"), vec![59]);
    }
}

#[test]
fn leap_day_target_of_an_untriggered_rule_is_ignored() {
    // La règle vise `q`, absente : `f` suit la fenêtre automatique.
    let cal = resolve_in(COMMON, &colliding(3, 10, "q", LEAP_TARGET)).unwrap();
    assert_eq!(days_of(&cal, "f"), vec![doy(3, 11)]);
}

// ── Cardinalité de bout en bout (6–9) ────────────────────────────────────────

#[test]
fn every_authorized_outcome_has_cardinality_one() {
    let reg = registry(&[
        feast("principal", fixed(7, 13), 2, Dominus, Sollemnitas, 0),
        memoria("secondaire", fixed(7, 13)),
        feast("transferee", fixed(7, 13), 4, Sanctus, Festum, 0),
        // D1 : ni placée ni transférée ; `Ok` impose exactement une omission.
        feast("omise", fixed(7, 13), 5, Dominus, Dominica, 0),
    ]);
    let cal = resolve(&reg).unwrap();
    assert_eq!(primary_at(&cal, doy(7, 13)), "principal");
    assert_eq!(secondaries_at(&cal, doy(7, 13)), vec!["secondaire"]);
    assert_eq!(days_of(&cal, "principal"), vec![doy(7, 13)]);
    assert_eq!(days_of(&cal, "secondaire"), vec![doy(7, 13)]);
    assert_eq!(days_of(&cal, "transferee"), vec![doy(7, 14)]);
    assert!(days_of(&cal, "omise").is_empty());
}

// ── Postcondition (10–13, 15) ────────────────────────────────────────────────

fn check(
    year: u16,
    candidates: &[&str],
    omitted: &[&str],
    days: &[(u16, ResolvedDay)],
) -> Result<(), ForgeError> {
    let mut candidates: Vec<(&str, u16)> = candidates.iter().map(|s| (*s, 10)).collect();
    let mut omitted = omitted.to_vec();
    let days = days
        .iter()
        .map(|(d, v)| {
            let copy = ResolvedDay {
                primary: v.primary.clone(),
                secondary_feasts: v.secondary_feasts.clone(),
            };
            (*d, copy)
        })
        .collect();
    check_conservation(year, &mut candidates, &mut omitted, &days)
}

/// `(placements, omissions)` de la violation attendue.
fn counts(result: Result<(), ForgeError>) -> (String, usize, usize) {
    match result {
        Err(ForgeError::CelebrationCardinalityViolation {
            slug,
            occurrences,
            omissions,
            ..
        }) => (slug, occurrences, omissions),
        other => panic!("{other:?}"),
    }
}

#[test]
fn candidate_without_outcome_is_rejected() {
    assert_eq!(counts(check(COMMON, &["a"], &[], &[])), ("a".into(), 0, 0));
}

#[test]
fn candidate_with_two_outcomes_is_rejected() {
    let days = [(10, day(pf("a"), vec![pf("a")]))];
    assert_eq!(
        counts(check(COMMON, &["a"], &[], &days)),
        ("a".into(), 2, 0)
    );
}

#[test]
fn duplicate_omission_is_rejected() {
    check(COMMON, &["a"], &["a"], &[]).expect("une omission : conforme");
    assert_eq!(
        counts(check(COMMON, &["a"], &["a", "a"], &[])),
        ("a".into(), 0, 2)
    );
}

#[test]
fn candidate_both_placed_and_omitted_is_rejected() {
    let days = [(10, day(pf("a"), vec![]))];
    assert_eq!(
        counts(check(COMMON, &["a"], &["a"], &days)),
        ("a".into(), 1, 1)
    );
}

#[test]
fn unknown_slug_is_rejected_whether_placed_or_omitted() {
    let days = [(10, day(pf("x"), vec![]))];
    assert_eq!(counts(check(COMMON, &[], &[], &days)), ("x".into(), 1, 0));
    assert_eq!(counts(check(COMMON, &[], &["x"], &[])), ("x".into(), 0, 1));
}

#[test]
fn slot_59_of_a_common_year_is_rejected() {
    for days in [
        [(59, day(pf("a"), vec![]))],
        [(59, day(pf("a"), vec![pf("b")]))],
    ] {
        let candidates: &[&str] = if days[0].1.secondary_feasts.is_empty() {
            &["a"]
        } else {
            &["a", "b"]
        };
        assert!(matches!(
            check(COMMON, candidates, &[], &days),
            Err(ForgeError::LeapSlotOccupied { year: COMMON, slug }) if slug == "a"
        ));
        check(LEAP, candidates, &[], &days).expect("jour réel en année bissextile");
    }
}

// ── Matérialisation (16) ─────────────────────────────────────────────────────

#[test]
fn materialization_refuses_content_in_the_common_year_slot_59() {
    let tampered = ResolvedCalendar {
        year: COMMON,
        days: BTreeMap::from([(59, day(pf("a"), vec![]))]),
    };
    let sb = SeasonBoundaries::compute(COMMON);

    assert!(matches!(
        build_feast_registry(&[(&tampered, &sb)]),
        Err(ForgeError::LeapSlotOccupied { year: COMMON, slug }) if slug == "a"
    ));
    let empty = ResolvedCalendar {
        year: COMMON,
        days: BTreeMap::new(),
    };
    let fr = build_feast_registry(&[(&empty, &sb)]).unwrap();
    assert!(matches!(
        generate_year(&tampered, &mut PoolBuilder::new(), &sb, sb.epiphania, &fr),
        Err(ForgeError::LeapSlotOccupied { year: COMMON, slug }) if slug == "a"
    ));
}

#[test]
fn common_year_slot_59_materializes_as_all_zero() {
    let reg = registry(&[
        memoria("fev28", fixed(2, 28)),
        memoria("fev29", fixed(2, 29)),
        memoria("mar1", fixed(3, 1)),
    ]);
    let cal = resolve_in(COMMON, &reg).unwrap();
    let sb = SeasonBoundaries::compute(COMMON);
    let fr = build_feast_registry(&[(&cal, &sb)]).unwrap();
    let entries = generate_year(&cal, &mut PoolBuilder::new(), &sb, sb.epiphania, &fr).unwrap();

    let raw = |e: &TimelineEntry| format!("{e:?}");
    assert_eq!(raw(&entries[59]), raw(&TimelineEntry::zeroed()));
    assert_ne!(entries[58].primary_index, 0);
    assert_ne!(entries[60].primary_index, 0);
}

// ── Régressions DOY 59 (17–18) ───────────────────────────────────────────────

/// Pâques le 4 avril (1999, 2010, 2021) : le IIᵉ dimanche de Carême est le
/// 28 février ; compté en slots, il tombait sur le slot 59.
#[test]
fn second_sunday_of_lent_stays_on_february_28() {
    let reg = registry(&[feast(
        "dominica_ii_quadragesimae",
        mobile(MobileAnchor::Pascha, -35),
        1,
        Dominus,
        Dominica,
        0,
    )]);
    for year in [1999, 2010, 2021] {
        let cal = resolve_in(year, &reg).unwrap();
        assert_eq!(days_of(&cal, "dominica_ii_quadragesimae"), vec![doy(2, 28)]);
    }
}

#[test]
fn transfers_around_february_never_reach_slot_59() {
    for (month, day, target, expected) in [
        (2, 28, TransferTarget::Offset(1), doy(3, 1)),
        (3, 1, TransferTarget::Offset(-1), doy(2, 28)),
        // Règle non déclenchée : fenêtre automatique J+1.
        (2, 28, TransferTarget::Offset(30), doy(3, 1)),
    ] {
        let collides = if matches!(target, TransferTarget::Offset(30)) {
            "q"
        } else {
            "p"
        };
        let cal = resolve_in(COMMON, &colliding(month, day, collides, target)).unwrap();
        assert_eq!(days_of(&cal, "f"), vec![expected]);
        assert!(!cal.days.contains_key(&59));
    }
}

// ── Oracle indépendant sur le domaine complet ────────────────────────────────

/// Pour chaque année 1969–2399, l'ensemble des slugs présents est exactement
/// celui que prédit le calendrier civil, calculé sans la passe 1. Couvre les
/// trois temporalités (fixe, mobile pascale, ordinale) ; une exclusion nouvelle
/// de l'une d'elles dans `classify` rompt l'égalité. Les évictions sont hors
/// champ : elles relèvent des tests de cardinalité ci-dessus.
#[test]
fn resolved_slugs_match_a_civil_calendar_oracle() {
    // Aucune éviction : mémoires facultatives uniquement.
    let mut defs = Vec::new();
    let lengths = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    for (month, len) in (1u8..).zip(lengths) {
        for day in 1..=len {
            defs.push(memoria(
                &format!("fix_{month:02}_{day:02}"),
                fixed(month, day),
            ));
        }
    }
    let offsets: Vec<i32> = (-365..=365).step_by(5).collect();
    for (i, offset) in offsets.iter().enumerate() {
        defs.push(memoria(
            &format!("mob_{i:03}"),
            mobile(MobileAnchor::Pascha, *offset),
        ));
    }
    // Les dimanches du Temps Ordinaire II à XXXIV ont une date chaque année.
    for ordinal in 2..=34 {
        defs.push(memoria(
            &format!("ord_{ordinal:02}"),
            Temporality::Ordinal {
                ordinal: SundayOrdinal::new(ordinal).expect("2..=34"),
            },
        ));
    }
    let mut late = memoria("late", fixed(7, 1));
    late.history[0].from = 2100;
    defs.push(late);
    let reg = registry(&defs);
    let ids = ids_sequential(&reg);

    for year in 1969u16..=2399 {
        let cal = resolve_year(canonicalize_year(year, &reg).unwrap(), &reg, &ids).unwrap();
        let mut found: Vec<&str> = cal
            .days
            .values()
            .flat_map(|d| std::iter::once(&d.primary).chain(&d.secondary_feasts))
            .map(|f| f.slug.as_str())
            .collect();
        found.sort_unstable();

        let leap = is_leap_year(year);
        let easter = i32::from(compute_easter(year)) - i32::from(!leap);
        let last = if leap { 365 } else { 364 };
        let expected: Vec<&str> = defs
            .iter()
            .filter(|f| match f.slug.as_str() {
                "fix_02_29" => leap,
                "late" => year >= 2100,
                slug => match slug.strip_prefix("mob_") {
                    Some(i) => {
                        (0..=last).contains(&(easter + offsets[i.parse::<usize>().unwrap()]))
                    }
                    None => true,
                },
            })
            .map(|f| f.slug.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        assert_eq!(found, expected, "année {year}");
    }
}
