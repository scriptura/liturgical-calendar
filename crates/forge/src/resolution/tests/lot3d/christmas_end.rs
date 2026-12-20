//! Fin du Temps de Noël : date effective du Baptême du Seigneur résolu.

use super::*;
use crate::canonicalization::SeasonBoundaries;
use crate::materialization::{PoolBuilder, build_feast_registry, generate_year};
use crate::registry::MobileAnchor;
use liturgical_calendar_core::LiturgicalPeriod;

const LEAP: u16 = 2024;

fn baptism_at(doys: &[u16]) -> ResolvedCalendar {
    ResolvedCalendar {
        year: LEAP,
        days: doys
            .iter()
            .map(|&d| (d, day(pf(BAPTISMA_DOMINI_SLUG), vec![])))
            .collect(),
    }
}

/// Aucun repli silencieux : absence, multiplicité, hors de janvier.
#[test]
fn christmas_end_requires_exactly_one_january_baptism() {
    assert_eq!(christmas_end_doy(&baptism_at(&[7])).unwrap(), 7);

    for doys in [&[][..], &[6, 7][..], &[90][..], &[31][..]] {
        match christmas_end_doy(&baptism_at(doys)) {
            Err(ForgeError::ChristmasEndInvalid {
                year,
                slug,
                doys: found,
            }) => {
                assert_eq!((year, slug), (LEAP, BAPTISMA_DOMINI_SLUG));
                assert_eq!(found, doys);
            }
            other => panic!("{doys:?} : {other:?}"),
        }
    }

    // Reconnu par son slug seul : les propriétés d'un Festum albus ne comptent pas.
    let other = ResolvedCalendar {
        year: LEAP,
        days: BTreeMap::from([(7, day(pf("autre_festum"), vec![]))]),
    };
    assert!(christmas_end_doy(&other).is_err());

    // Secondaire comptée comme occurrence.
    let secondary = ResolvedCalendar {
        year: LEAP,
        days: BTreeMap::from([(7, day(pf("a"), vec![pf(BAPTISMA_DOMINI_SLUG)]))]),
    };
    assert_eq!(christmas_end_doy(&secondary).unwrap(), 7);
}

/// La résolution n'a pas besoin de la fin de Noël : le déclassement saisonnier
/// est constant sur les deux périodes que cette borne départage, pour toute
/// borne de janvier possible.
#[test]
fn demotion_is_blind_to_christmas_end() {
    let memoria = pf("m");
    for year in 1969u16..=2399 {
        let sb = SeasonBoundaries::compute(year);
        for end in 0..MONTH_STARTS[1] {
            for doy in 0u16..=365 {
                assert_eq!(
                    should_demote_to_commemoratio(&memoria, sb.period_of(doy, end), doy),
                    should_demote_to_commemoratio(&memoria, election_period(&sb, doy), doy),
                    "{year}, fin de Noël {end}, slot {doy}"
                );
            }
        }
    }
}

/// Épiphanie au dimanche 7 janvier 2024 (ancre `epiphania_dominica`), Baptême
/// à l'ancre `epiphania` : évincé, transféré au lundi 8. La fin de Noël suit
/// la date résolue ; les semaines gardent la base dominicale.
#[test]
fn displaced_baptism_ends_christmas_time_on_its_effective_date() {
    let mobile = |anchor| Temporality::Mobile { anchor, offset: 0 };
    let reg = registry(&[
        feast(
            "in_epiphania_domini",
            mobile(MobileAnchor::EpiphaniaDominica),
            2,
            Dominus,
            Sollemnitas,
            1,
        ),
        feast(
            BAPTISMA_DOMINI_SLUG,
            mobile(MobileAnchor::Epiphania),
            4,
            Dominus,
            Festum,
            0,
        ),
    ]);
    let cal = resolve_in(LEAP, &reg).unwrap();
    assert_eq!(days_of(&cal, BAPTISMA_DOMINI_SLUG), vec![doy(1, 8)]);

    let end = christmas_end_doy(&cal).unwrap();
    assert_eq!(end, doy(1, 8));

    let sb = SeasonBoundaries::compute(LEAP);
    assert_eq!(
        sb.epiphania,
        doy(1, 7),
        "ancre dominicale générique inchangée"
    );
    let fr = build_feast_registry(&[(&cal, &sb)]).unwrap();
    let entries = generate_year(&cal, &mut PoolBuilder::new(), &sb, end, &fr).unwrap();
    let at = |m, d| {
        let e = &entries[doy(m, d) as usize];
        ((e.occurrence_flags >> 2) & 0x07, e.liturgical_week)
    };
    let nat = LiturgicalPeriod::TempusNativitatis as u8;
    let ord = LiturgicalPeriod::TempusOrdinarium as u8;
    assert_eq!(at(1, 7), (nat, 1));
    assert_eq!(at(1, 8), (nat, 1));
    assert_eq!(at(1, 9), (ord, 1));
    assert_eq!(at(1, 13), (ord, 1));
    // Dominica II per annum : semaine 2, base `sb.epiphania` = 7 janvier.
    assert_eq!(at(1, 14), (ord, 2));
}

/// Mécanisme générique : une célébration ancrée sur `epiphania_dominica` avec
/// `offset: 7` est résolue sept jours après le dimanche du 2 au 8 janvier
/// (cas pris en charge, non utilisé par le corpus actuel).
#[test]
fn epiphania_dominica_anchor_supports_offset_7() {
    let reg = registry(&[feast(
        "dimanche_suivant",
        Temporality::Mobile {
            anchor: MobileAnchor::EpiphaniaDominica,
            offset: 7,
        },
        4,
        Dominus,
        Festum,
        0,
    )]);
    // 2024 : dimanche 7 janvier → 14 janvier ; 2025 : 5 → 12 janvier.
    for (year, expected) in [(2024, doy(1, 14)), (2025, doy(1, 12))] {
        let cal = resolve_in(year, &reg).unwrap();
        assert_eq!(days_of(&cal, "dimanche_suivant"), vec![expected], "{year}");
    }
}
