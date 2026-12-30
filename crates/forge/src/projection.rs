//! Passes annuelles postérieures à la résolution : projection des féries, puis
//! attribution des dispositions. Aucune des deux ne passe par l'élection.
//!
//! ```text
//! resolve_year → project_ferias → assign_dispositions → matérialisation
//! ```

use std::collections::BTreeMap;

use liturgical_calendar_core::{Color, Disposition, LiturgicalPeriod, Nature};

use crate::{
    canonicalization::{
        LEAP_DAY_DOY, MONTH_STARTS, NATIVITAS_DOY, SeasonBoundaries, is_leap_year, weekday_of_doy,
    },
    error::ForgeError,
    feriae::{FeriaCatalogue, FeriaFamily, Weekday},
    materialization::liturgical_week_of,
    registry::MemorialCoincidencePolicy,
    resolution::{Cycle, FeastIdMap, PlacedFeast, ResolvedCalendar, ResolvedDay},
};

/// Identité de l'Épiphanie : sa date effective sépare les féries de Noël.
pub(crate) const EPIPHANIA_DOMINI_SLUG: &str = "in_epiphania_domini";

/// Dimensions d'une identité fériale : famille, semaine, jour férial, jour de
/// l'octave.
type Key = (FeriaFamily, Option<u8>, Option<Weekday>, Option<u8>);

/// Catalogue fériel indexé par dimensions, FeastID résolus. Construit une fois
/// par compilation.
pub(crate) struct FerialIndex<'a> {
    by_key: BTreeMap<Key, (&'a str, u16)>,
}

impl<'a> FerialIndex<'a> {
    pub fn new(catalogue: &'a FeriaCatalogue, feast_ids: &FeastIdMap) -> Result<Self, ForgeError> {
        let by_key = catalogue
            .iter()
            .map(|def| {
                let id = *feast_ids
                    .get(&def.slug)
                    .ok_or_else(|| ForgeError::MissingFeastId {
                        slug: def.slug.clone(),
                    })?;
                let key = (def.family, def.week, def.weekday, def.day);
                Ok((key, (def.slug.as_str(), id)))
            })
            .collect::<Result<_, ForgeError>>()?;
        Ok(Self { by_key })
    }
}

/// Préséance interne et couleur d'une famille.
fn descriptor(family: FeriaFamily) -> (u8, Color) {
    match family {
        FeriaFamily::PerAnnum => (12, Color::Viridis),
        FeriaFamily::Adventus => (12, Color::Violaceus),
        FeriaFamily::AdventusLate => (8, Color::Violaceus),
        FeriaFamily::NativitasOctava => (8, Color::Albus),
        FeriaFamily::AnteEpiphaniam => (12, Color::Albus),
        FeriaFamily::PostEpiphaniam => (12, Color::Albus),
        FeriaFamily::PostCineres => (8, Color::Violaceus),
        FeriaFamily::Quadragesima => (8, Color::Violaceus),
        FeriaFamily::Paschale => (12, Color::Albus),
    }
}

fn weekday(year: u16, doy: u16) -> Option<Weekday> {
    match weekday_of_doy(year, doy) {
        0 => Some(Weekday::Monday),
        1 => Some(Weekday::Tuesday),
        2 => Some(Weekday::Wednesday),
        3 => Some(Weekday::Thursday),
        4 => Some(Weekday::Friday),
        5 => Some(Weekday::Saturday),
        _ => None,
    }
}

/// Date effective de l'Épiphanie dans le calendrier résolu : occurrence unique,
/// en janvier.
fn epiphany_doy(resolved: &ResolvedCalendar) -> Result<u16, ForgeError> {
    let doys: Vec<u16> = resolved
        .days
        .iter()
        .flat_map(|(&doy, day)| {
            std::iter::once(&day.primary)
                .chain(&day.secondary_feasts)
                .filter(|f| f.slug == EPIPHANIA_DOMINI_SLUG)
                .map(move |_| doy)
        })
        .collect();
    match doys.as_slice() {
        &[doy] if doy < MONTH_STARTS[1] => Ok(doy),
        _ => Err(ForgeError::FerialAnchorInvalid {
            year: resolved.year,
            slug: EPIPHANIA_DOMINI_SLUG,
            doys,
        }),
    }
}

/// Dimensions de la férie du jour ; `None` = le jour n'a pas de férie
/// (dimanche, Semaine sainte, Triduum, octave de Pâques, etc.).
fn ferial_key(
    resolved: &ResolvedCalendar,
    doy: u16,
    sb: &SeasonBoundaries,
    christmas_end: u16,
) -> Result<Option<Key>, ForgeError> {
    use FeriaFamily as F;
    let year = resolved.year;
    let Some(day) = weekday(year, doy) else {
        return Ok(None);
    };
    let period = sb.period_of(doy, christmas_end);
    let week = liturgical_week_of(year, doy, period, sb);
    let weekly = |family| Some((family, Some(week), Some(day), None));
    let daily = |family| Some((family, None, Some(day), None));

    Ok(match period {
        LiturgicalPeriod::TempusOrdinarium => weekly(F::PerAnnum),
        // 17 décembre = Nativité − 8.
        LiturgicalPeriod::TempusAdventus if doy >= NATIVITAS_DOY - 8 => weekly(F::AdventusLate),
        LiturgicalPeriod::TempusAdventus => weekly(F::Adventus),
        LiturgicalPeriod::TempusQuadragesimae if week == 0 => (day >= Weekday::Thursday)
            .then_some(daily(F::PostCineres))
            .flatten(),
        LiturgicalPeriod::TempusQuadragesimae => weekly(F::Quadragesima),
        LiturgicalPeriod::TempusPaschale if week >= 2 => weekly(F::Paschale),
        LiturgicalPeriod::TempusNativitatis if doy >= NATIVITAS_DOY => {
            let octave_day = (doy - NATIVITAS_DOY + 1) as u8;
            (octave_day >= 5).then_some((F::NativitasOctava, None, None, Some(octave_day)))
        }
        // 2 janvier → Baptême, l'Épiphanie et le Baptême exclus.
        LiturgicalPeriod::TempusNativitatis if doy > 0 && doy < christmas_end => {
            let epiphany = epiphany_doy(resolved)?;
            if doy < epiphany {
                daily(F::AnteEpiphaniam)
            } else if doy > epiphany {
                daily(F::PostEpiphaniam)
            } else {
                None
            }
        }
        LiturgicalPeriod::TempusNativitatis
        | LiturgicalPeriod::TempusPaschale
        | LiturgicalPeriod::DiesSancti
        | LiturgicalPeriod::TriduumPaschale => None,
    })
}

/// Place la férie de chaque jour où elle est principale : jour sans
/// célébration, ou principale de préséance inférieure à la sienne. L'ancienne
/// principale passe en tête des secondaires. Une férie n'est jamais secondaire.
pub(crate) fn project_ferias(
    resolved: &mut ResolvedCalendar,
    index: &FerialIndex<'_>,
    sb: &SeasonBoundaries,
    christmas_end: u16,
) -> Result<(), ForgeError> {
    // Rite sans déclaration fériale.
    if index.by_key.is_empty() {
        return Ok(());
    }
    let year = resolved.year;
    for doy in 0u16..=365 {
        if doy == LEAP_DAY_DOY && !is_leap_year(year) {
            continue;
        }
        let Some(key) = ferial_key(resolved, doy, sb, christmas_end)? else {
            continue;
        };
        let family = key.0;
        let (precedence, color) = descriptor(family);
        if resolved
            .days
            .get(&doy)
            .is_some_and(|d| precedence >= d.primary.precedence)
        {
            continue;
        }
        let &(slug, feast_id) = index
            .by_key
            .get(&key)
            .ok_or(ForgeError::FerialIdentityMissing { year, doy, family })?;
        let feria = PlacedFeast {
            slug: slug.to_owned(),
            feast_id,
            specificity: 0,
            origin_doy: doy,
            precedence,
            // Sans effet : une férie n'est jamais classée par l'élection.
            class: 3,
            nature: Nature::Feria,
            color,
            has_vigil_mass: false,
            cycle: Cycle::Temporal,
            disposition: Disposition::Celebranda,
            memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
            optionalized_from: None,
        };
        match resolved.days.get_mut(&doy) {
            Some(day) => {
                let former = std::mem::replace(&mut day.primary, feria);
                day.secondary_feasts.insert(0, former);
            }
            None => {
                resolved.days.insert(
                    doy,
                    ResolvedDay {
                        primary: feria,
                        secondary_feasts: Vec::new(),
                    },
                );
            }
        }
    }
    Ok(())
}

/// Disposition de chaque occurrence, d'après la préséance effective de la
/// principale. Toute combinaison hors table est une erreur.
pub(crate) fn assign_dispositions(resolved: &mut ResolvedCalendar) -> Result<(), ForgeError> {
    let year = resolved.year;
    for (&doy, day) in &mut resolved.days {
        let top = day.primary.precedence;
        let out_of_table = |f: &PlacedFeast| ForgeError::DispositionOutOfTable {
            year,
            doy,
            slug: f.slug.clone(),
            primary_precedence: top,
        };
        day.primary.disposition = match top {
            0..=10 | 12 => Disposition::Celebranda,
            11 => Disposition::Alternativa,
            _ => return Err(out_of_table(&day.primary)),
        };
        for secondary in &mut day.secondary_feasts {
            secondary.disposition = match top {
                0..=7 | 9 | 10 => Disposition::Omissa,
                8 if secondary.nature == Nature::Memoria => Disposition::Commemorabilis,
                11 if secondary.nature == Nature::Memoria && secondary.precedence == 11 => {
                    Disposition::Alternativa
                }
                _ => return Err(out_of_table(secondary)),
            };
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feast(precedence: u8, nature: Nature) -> PlacedFeast {
        PlacedFeast {
            slug: format!("s{precedence}"),
            feast_id: 1,
            specificity: 0,
            origin_doy: 0,
            precedence,
            class: 2,
            nature,
            color: Color::Albus,
            has_vigil_mass: false,
            cycle: Cycle::Sanctoral,
            disposition: Disposition::Celebranda,
            memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
            optionalized_from: None,
        }
    }

    fn assign(
        primary: u8,
        secondary: Option<(u8, Nature)>,
    ) -> Result<Vec<Disposition>, ForgeError> {
        let mut resolved = ResolvedCalendar {
            year: 2026,
            days: BTreeMap::from([(
                100,
                ResolvedDay {
                    primary: feast(primary, Nature::Memoria),
                    secondary_feasts: secondary.map(|(p, n)| feast(p, n)).into_iter().collect(),
                },
            )]),
        };
        assign_dispositions(&mut resolved)?;
        let day = &resolved.days[&100];
        Ok(std::iter::once(&day.primary)
            .chain(&day.secondary_feasts)
            .map(|f| f.disposition)
            .collect())
    }

    #[test]
    fn disposition_table() {
        use Disposition::{Alternativa as A, Celebranda as C, Commemorabilis as M, Omissa as O};
        let memoria = |p| Some((p, Nature::Memoria));
        for p in 0..=7 {
            assert_eq!(assign(p, memoria(11)).unwrap(), [C, O], "{p}");
        }
        assert_eq!(assign(8, memoria(11)).unwrap(), [C, M]);
        for p in [9, 10] {
            assert_eq!(assign(p, memoria(11)).unwrap(), [C, O], "{p}");
        }
        assert_eq!(assign(11, memoria(11)).unwrap(), [A, A]);
        assert_eq!(assign(12, None).unwrap(), [C]);
    }

    #[test]
    fn combinations_outside_the_table_are_errors() {
        for (primary, secondary) in [
            (8, Some((6, Nature::Festum))),
            (11, Some((12, Nature::Memoria))),
            (12, Some((12, Nature::Memoria))),
            (13, None),
        ] {
            assert!(
                matches!(
                    assign(primary, secondary),
                    Err(ForgeError::DispositionOutOfTable { .. })
                ),
                "{primary}"
            );
        }
    }
}
