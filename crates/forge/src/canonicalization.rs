use liturgical_calendar_core::LiturgicalPeriod;
use std::collections::BTreeMap;

use crate::error::ForgeError;
use crate::registry::{FeastRegistry, SundayOrdinal, TransferTarget};

// ---------------------------------------------------------------------------
// MONTH_STARTS — table pseudo-DOY (0-indexé, Mar = 60, slot 59 = 29 fév)
// ---------------------------------------------------------------------------

pub const MONTH_STARTS: [u16; 12] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335];

/// Pseudo-DOY du 29 février ; en année commune, slot de remplissage.
pub(crate) const LEAP_DAY_DOY: u16 = MONTH_STARTS[2] - 1;

// ---------------------------------------------------------------------------
// is_leap_year
// ---------------------------------------------------------------------------

pub fn is_leap_year(year: u16) -> bool {
    let y = year as u32;
    y.is_multiple_of(4) && !y.is_multiple_of(100) || y.is_multiple_of(400)
}

// ---------------------------------------------------------------------------
// Conversions pseudo-DOY ↔ date réelle
// ---------------------------------------------------------------------------

/// Pseudo-DOY → DOY effectif (0-indexé dans l'année civile)
fn pseudo_to_actual(year: u16, pseudo: u16) -> u16 {
    if !is_leap_year(year) && pseudo >= 60 {
        pseudo - 1
    } else {
        pseudo
    }
}

/// DOY effectif (0-indexé) → (mois 1-12, jour 1-31)
fn actual_to_date(year: u16, actual: u16) -> (u8, u8) {
    let leap = is_leap_year(year);
    let month_days: [u16; 12] = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let mut rem = actual;
    for (m, &days) in month_days.iter().enumerate() {
        if rem < days {
            return ((m + 1) as u8, (rem + 1) as u8);
        }
        rem -= days;
    }
    panic!("actual_to_date: DOY {} hors plage pour {}", actual, year);
}

/// (mois, jour) → pseudo-DOY
pub fn date_to_pseudo_doy(_year: u16, month: u8, day: u8) -> u16 {
    MONTH_STARTS[(month - 1) as usize] + (day - 1) as u16
}

// ---------------------------------------------------------------------------
// weekday_of_doy — algorithme Tomohiko Sakamoto
// Retourne 0=Lun … 6=Dim (ISO 8601)
// ---------------------------------------------------------------------------

fn weekday_sakamoto(year: u16, month: u8, day: u8) -> u8 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let mut y = year as i32;
    let m = month as i32;
    let d = day as i32;
    if m < 3 {
        y -= 1;
    }
    let raw = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d) % 7;
    ((raw + 6) % 7) as u8
}

pub fn weekday_of_doy(year: u16, pseudo_doy: u16) -> u8 {
    let actual = pseudo_to_actual(year, pseudo_doy);
    let (month, day) = actual_to_date(year, actual);
    weekday_sakamoto(year, month, day)
}

// ---------------------------------------------------------------------------
// Pâques — Meeus/Jones/Butcher
// ---------------------------------------------------------------------------

pub fn meeus_jones_butcher(year: u16) -> (u8, u8) {
    let y = year as i32;
    let a = y % 19;
    let b = y / 100;
    let c = y % 100;
    let d = b / 4;
    let e = b % 4;
    let f = (b + 8) / 25;
    let g = (b - f + 1) / 3;
    let h = (19 * a + b - d - g + 15) % 30;
    let i = c / 4;
    let k = c % 4;
    let l = (32 + 2 * e + 2 * i - h - k) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = ((h + l - 7 * m + 114) / 31) as u8;
    let day = (((h + l - 7 * m + 114) % 31) + 1) as u8;
    (month, day)
}

pub fn compute_easter(year: u16) -> u16 {
    let (month, day) = meeus_jones_butcher(year);
    date_to_pseudo_doy(year, month, day)
}

/// Mercredi des Cendres : Pâques moins 46 jours civils (pseudo-DOY de `year`).
///
/// Fonction pure de l'année, définie pour tout `year`. Elle n'a de sens
/// calendaire que dans le domaine grégorien du comput (`year >= 1583`).
fn ash_wednesday_doy(year: u16) -> u16 {
    match shift_civil_days(year, compute_easter(year), -46) {
        Ok(Some(doy)) => doy,
        // Pâques est un jour réel, au plus tôt le 22 mars : reculer de
        // 46 jours reste dans l'année civile.
        _ => unreachable!("mercredi des Cendres hors de l'année {year}"),
    }
}

// ---------------------------------------------------------------------------
// Résolution des ancres temporelles
// ---------------------------------------------------------------------------

/// Premier dimanche de l'Avent = dimanche le plus proche du 30 novembre (DOY 334)
pub fn resolve_adventus(year: u16) -> u16 {
    let nov30 = 334u16;
    let wd = weekday_of_doy(year, nov30);
    let fwd: i16 = if wd == 6 { 0 } else { 6 - wd as i16 };
    let offset = if fwd <= 3 { fwd } else { fwd - 7 };
    (nov30 as i16 + offset) as u16
}

/// Dimanche dans [Dec 26, Dec 31].
pub fn resolve_nativitas(year: u16) -> u16 {
    let wd = weekday_of_doy(year, 359);
    if wd == 6 {
        return 364;
    }
    359 + (6 - wd) as u16
}

/// Premier dimanche strictement après le 6 janvier (DOY 5).
pub fn resolve_epiphania(year: u16) -> u16 {
    let wd = weekday_of_doy(year, 5);
    let days: u16 = if wd == 6 { 7 } else { (6 - wd) as u16 };
    5 + days
}

/// Premier dimanche tel que la date soit ≥ 2 janvier — plage [Jan 2, Jan 8] (DOY 1–7).
///
/// Utilisé par les propres qui déplacent l'Épiphanie au dimanche
/// le plus proche du 6 janvier dans la tradition romaine revisitée
/// (France, Italie, Allemagne, Autriche, Suisse…).
///
/// Une célébration mobile ancrée sur `epiphania_dominica` avec `offset: 7`
/// (ex. un Baptême au dimanche suivant) est un cas pris en charge par la
/// résolution des ancres ; le corpus actuel ne l'utilise pas (`galliae` ne
/// surcharge pas `in_baptismate_domini`). La fin du Temps de Noël ne dépend
/// pas de cette ancre : elle suit la date effective du Baptême résolu.
pub fn resolve_epiphania_dominica(year: u16) -> u16 {
    // Jan 2 = DOY 1. On cherche le premier dimanche dans DOY [1, 7].
    let wd = weekday_of_doy(year, 1); // jour de la semaine du 2 janvier
    if wd == 6 { 1 } else { 1 + (6 - wd) as u16 }
}

/// Nième dimanche du Temps Ordinaire en fonction du premier dimanche de l'Avent.
/// Utilisé pour le Segment II (Pentecôte → Avent).
fn resolve_tempus_ordinarium(adventus_doy: u16, ordinal: SundayOrdinal) -> u16 {
    adventus_doy.saturating_sub(7 * (35 - u16::from(ordinal.get())))
}

/// Premier lundi après le Baptême du Seigneur (= `epiphania + 1`).
///
/// Ancre du Segment I du Temps Ordinaire.  Sémantiquement, c'est le
/// début de la première semaine ordinaire ; le dimanche de cette semaine
/// (Dominica II) tombe six jours plus tard, soit `epiphania + 7`.
pub fn resolve_tempus_ordinarium_post_epiphaniam(year: u16) -> u16 {
    resolve_epiphania(year) + 1
}

/// Dispatche la résolution d'un dimanche du Temps Ordinaire (ordinal N ≥ 2)
/// entre Segment I (post-Épiphanie) et Segment II (ante-Adventum).
///
/// **Segment I** — `DOY = epiphania + 7·(N−1)`
///   équivalent à `(post_epiphaniam − 1) + 7·(N−1)`.
///
/// **Segment II** — formule à rebours depuis l'Avent.
///
/// Le seuil de basculement ([`ash_wednesday_doy`]) est calculé depuis `year`
/// — la fonction ne consulte aucun slot externe et reste conforme à
/// INV-FORGE-4 (ADR-001).
///
/// **Correction pseudo-DOY** : le slot 59 (29 fév) n'existe pas en année
/// non-bissextile.  Une séquence de dimanches issue de janvier traverse ce
/// slot sans y atterrir : tout `seg1_raw ≥ 59` est incrémenté d'un jour pour
/// rester sur un dimanche réel dans le calendrier effectif.
pub fn resolve_tempus_ordinarium_dispatch(
    year: u16,
    post_epiphaniam: u16,
    adventus_doy: u16,
    ordinal: SundayOrdinal,
) -> u16 {
    let ash_wednesday = ash_wednesday_doy(year);
    let seg1_raw = (post_epiphaniam - 1) + 7 * (u16::from(ordinal.get()) - 1);
    let seg1 = if !is_leap_year(year) && seg1_raw >= 59 {
        seg1_raw + 1
    } else {
        seg1_raw
    };
    if seg1 < ash_wednesday {
        seg1
    } else {
        resolve_tempus_ordinarium(adventus_doy, ordinal)
    }
}

// ---------------------------------------------------------------------------
// AnchorTable — INV-FORGE-2 : BTreeMap
// ---------------------------------------------------------------------------

pub type AnchorTable = BTreeMap<String, u16>;

pub fn build_anchor_table(year: u16) -> AnchorTable {
    let mut t = BTreeMap::new();
    let nativitas = resolve_nativitas(year);
    let epiphania = resolve_epiphania(year);
    let epiphania_dominica = resolve_epiphania_dominica(year);
    let adventus = resolve_adventus(year);
    let easter = compute_easter(year);
    let pentecost = easter + 49;
    let post_epiphaniam = resolve_tempus_ordinarium_post_epiphaniam(year);
    t.insert("nativitas".to_string(), nativitas);
    t.insert("epiphania".to_string(), epiphania);
    t.insert("epiphania_dominica".to_string(), epiphania_dominica);
    t.insert("adventus".to_string(), adventus);
    t.insert("pascha".to_string(), easter);
    t.insert("pentecostes".to_string(), pentecost);
    t.insert(
        "tempus_ordinarium_post_epiphaniam".to_string(),
        post_epiphaniam,
    );
    t
}

// ---------------------------------------------------------------------------
// Jours privilégiés
// ---------------------------------------------------------------------------

/// Pseudo-DOY du 25 décembre, identique en année commune et bissextile.
pub(crate) const NATIVITAS_DOY: u16 = 359;

/// Vrai si la férie de ce jour l'emporte sur une mémoire : Carême, Semaine
/// sainte, Triduum, 17 au 24 décembre et octave de Noël (25 au 31 décembre).
/// Le 1er janvier, jour octave, relève de sa propre solennité.
///
/// Unique définition de ces jours. `period` est celle du jour `doy`, telle que
/// rendue par [`SeasonBoundaries::period_of`] ; le résultat ne dépend pas de la
/// borne de janvier du Temps de Noël.
pub(crate) fn is_privileged_day(period: LiturgicalPeriod, doy: u16) -> bool {
    match period {
        LiturgicalPeriod::TempusQuadragesimae
        | LiturgicalPeriod::DiesSancti
        | LiturgicalPeriod::TriduumPaschale => true,
        // 17 décembre = Nativité − 8 ; la borne haute est celle de la période.
        LiturgicalPeriod::TempusAdventus => doy >= NATIVITAS_DOY - 8,
        // Segment de décembre seul : l'octave.
        LiturgicalPeriod::TempusNativitatis => doy >= NATIVITAS_DOY,
        LiturgicalPeriod::TempusOrdinarium | LiturgicalPeriod::TempusPaschale => false,
    }
}

// ---------------------------------------------------------------------------
// SeasonBoundaries
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct SeasonBoundaries {
    pub adventus: u16,
    pub nativitas: u16,
    pub epiphania: u16,
    pub epiphania_dominica: u16,
    pub ash_wednesday: u16,
    pub palm_sunday: u16,
    pub easter: u16,
    pub pentecost: u16,
}

impl SeasonBoundaries {
    pub fn compute(year: u16) -> Self {
        let easter = compute_easter(year);

        Self {
            adventus: resolve_adventus(year),
            nativitas: resolve_nativitas(year),
            epiphania: resolve_epiphania(year),
            epiphania_dominica: resolve_epiphania_dominica(year),
            ash_wednesday: ash_wednesday_doy(year),
            palm_sunday: easter.saturating_sub(7),
            easter,
            pentecost: easter + 49,
        }
    }

    /// Période du jour.
    ///
    /// `christmas_end` : pseudo-DOY du dernier jour du Temps de Noël en
    /// janvier, soit la date effective du Baptême du Seigneur dans le
    /// calendrier résolu de la cible. Pour un propre sans déplacement, elle
    /// coïncide avec `self.epiphania`. Les autres bornes sont communes à
    /// toutes les cibles.
    pub fn period_of(&self, doy: u16, christmas_end: u16) -> LiturgicalPeriod {
        // Triduum Paschale : Feria V in Cena Domini → Sabbatum Sanctum.
        let triduum_start = self.easter.saturating_sub(3);
        let triduum_end = self.easter.saturating_sub(1);
        if doy >= triduum_start && doy <= triduum_end {
            return LiturgicalPeriod::TriduumPaschale;
        }

        // Dies Sancti (Semaine Sainte) : Dominica in Palmis → Feria IV.
        let dies_sancti_end = self.easter.saturating_sub(4);
        if doy >= self.palm_sunday && doy <= dies_sancti_end {
            return LiturgicalPeriod::DiesSancti;
        }

        // Tempus Paschale : Dominica Resurrectionis → Pentecostes.
        if doy >= self.easter && doy <= self.pentecost {
            return LiturgicalPeriod::TempusPaschale;
        }

        // Tempus Quadragesimae : Feria IV Cinerum → Feria IV ante Dominicam in Palmis.
        if doy >= self.ash_wednesday && doy < self.palm_sunday {
            return LiturgicalPeriod::TempusQuadragesimae;
        }

        // Tempus Adventus : Dominica I Adventus → Vigilia Nativitatis (24 déc, DOY 358).
        // Borne haute exclusive : la Nativité (359) — Dec 25 appartient au Temps de Noël.
        if doy >= self.adventus && doy < NATIVITAS_DOY {
            return LiturgicalPeriod::TempusAdventus;
        }

        // Tempus Nativitatis (deux segments, pas de condition intermédiaire) :
        //   Segment I  — Nativitas Domini (25 déc, DOY 359) → fin d'année civile.
        //   Segment II — 1er janvier (DOY 0) → Baptisma Domini (`christmas_end`, inclus).
        // Le jour suivant le Baptême → TempusOrdinarium.
        if doy >= NATIVITAS_DOY || doy <= christmas_end {
            return LiturgicalPeriod::TempusNativitatis;
        }

        LiturgicalPeriod::TempusOrdinarium
    }
}

// ---------------------------------------------------------------------------
// Arithmétique en jours civils
// ---------------------------------------------------------------------------

/// Décale le jour `origin` (pseudo-DOY) de `n` jours civils dans `year`.
///
/// Unique primitive de translation des temporalités mobiles et des transferts.
/// En année commune, le slot 59 n'est pas un jour : il n'est ni compté ni
/// atteint.
///
/// - `Ok(None)` : la destination sort de l'année civile ; l'appelant décide
///   du sens de ce résultat.
/// - `Err` : `origin` ne désigne aucun jour de `year`.
pub(crate) fn shift_civil_days(year: u16, origin: u16, n: i32) -> Result<Option<u16>, ForgeError> {
    let is_leap = is_leap_year(year);
    if origin > 365 || (!is_leap && origin == 59) {
        return Err(ForgeError::InvalidDayOrigin { year, doy: origin });
    }

    // Rang du jour dans l'année civile (0 = 1er janvier).
    let rank = i32::from(origin) - i32::from(!is_leap && origin > 59);
    let last_rank = if is_leap { 365 } else { 364 };

    Ok(rank
        .checked_add(n)
        .filter(|dst| (0..=last_rank).contains(dst))
        .map(|dst| dst + i32::from(!is_leap && dst >= 59))
        .and_then(|doy| u16::try_from(doy).ok()))
}

/// Nombre de jours civils de `from` à `to` (pseudo-DOY de `year`), `0` si
/// `to <= from`.
///
/// `from` et `to` désignent des jours réels : le slot 59 d'une année commune,
/// quand l'intervalle le franchit, n'est pas compté.
pub(crate) fn civil_days_between(year: u16, from: u16, to: u16) -> u16 {
    let crosses_phantom_slot = !is_leap_year(year) && from < 59 && to > 59;
    to.saturating_sub(from) - u16::from(crosses_phantom_slot)
}

// ---------------------------------------------------------------------------
// PreResolvedTransfers
// ---------------------------------------------------------------------------

/// `(slug, collides)` → destination. `None` : hors de l'année civile, ce qui
/// n'est une erreur que si la règle s'applique.
pub type PreResolvedTransfers = BTreeMap<(String, String), Option<u16>>;

/// Pré-résout les cibles `transfers[].mobile` de l'année `year`.
///
/// Seule la tranche `active_version_for(year)` de chaque fête est considérée :
/// une règle d'une autre période ne doit pas écraser la clé `(slug, collides)`.
fn resolve_mobile_transfer_targets(
    registry: &FeastRegistry,
    anchors: &AnchorTable,
    year: u16,
) -> Result<PreResolvedTransfers, ForgeError> {
    let mut result = BTreeMap::new();

    for feast in registry.iter() {
        if let Some(entry) = feast.active_version_for(year) {
            for transfer in &entry.transfers {
                if let TransferTarget::Mobile { anchor, offset } = &transfer.target {
                    let anchor_doy =
                        anchors
                            .get(anchor.key())
                            .ok_or_else(|| ForgeError::UnresolvedAnchor {
                                anchor: anchor.key().to_string(),
                            })?;
                    let doy_dst = shift_civil_days(year, *anchor_doy, *offset)?;
                    for c in &transfer.collides {
                        result.insert((feast.slug.clone(), c.clone()), doy_dst);
                    }
                }
            }
        }
    }

    Ok(result)
}

// ---------------------------------------------------------------------------
// CanonicalizedYear
// ---------------------------------------------------------------------------

pub struct CanonicalizedYear {
    pub year: u16,
    pub anchors: AnchorTable,
    pub season_boundaries: SeasonBoundaries,
    pub pre_resolved_transfers: PreResolvedTransfers,
}

pub fn canonicalize_year(
    year: u16,
    registry: &FeastRegistry,
) -> Result<CanonicalizedYear, ForgeError> {
    let anchors = build_anchor_table(year);
    let season_boundaries = SeasonBoundaries::compute(year);
    let pre_resolved_transfers = resolve_mobile_transfer_targets(registry, &anchors, year)?;

    Ok(CanonicalizedYear {
        year,
        anchors,
        season_boundaries,
        pre_resolved_transfers,
    })
}

// ---------------------------------------------------------------------------
// Tests unitaires
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // --- MONTH_STARTS ---

    #[test]
    fn month_starts_jan_mar() {
        assert_eq!(MONTH_STARTS[0], 0);
        assert_eq!(MONTH_STARTS[2], 60);
    }

    // --- Mercredi des Cendres ---

    /// Oracle civil, sans pseudo-DOY ni `shift_civil_days` : recul jour par
    /// jour dans les mois depuis la date de Pâques.
    fn ash_wednesday_civil(year: u16) -> (u8, u8) {
        let february = if is_leap_year(year) { 29 } else { 28 };
        let (mut month, mut day) = meeus_jones_butcher(year);
        for _ in 0..46 {
            day -= 1;
            if day == 0 {
                month -= 1;
                day = match month {
                    2 => february,
                    4 | 6 | 9 | 11 => 30,
                    _ => 31,
                };
            }
        }
        (month, day)
    }

    /// Position d'une date dans les 366 slots, écrite indépendamment de
    /// `MONTH_STARTS`.
    fn oracle_doy((month, day): (u8, u8)) -> u16 {
        let before: u16 = (1..month)
            .map(|m| match m {
                2 => 29,
                4 | 6 | 9 | 11 => 30,
                _ => 31,
            })
            .sum();
        before + u16::from(day) - 1
    }

    /// Jour de la semaine (0 = lundi), par comptage de jours depuis le
    /// 1er janvier de l'an 1 (un lundi).
    fn oracle_weekday(year: u16, (month, day): (u8, u8)) -> u32 {
        let y = u32::from(year) - 1;
        let mut ordinal = oracle_doy((month, day));
        if !is_leap_year(year) && month > 2 {
            ordinal -= 1;
        }
        (365 * y + y / 4 - y / 100 + y / 400 + u32::from(ordinal)) % 7
    }

    #[test]
    fn ash_wednesday_matches_civil_oracle_over_gregorian_domain() {
        for year in 1583u16..=u16::MAX {
            let date = ash_wednesday_civil(year);
            assert_eq!(oracle_weekday(year, date), 2, "mercredi, année {year}");
            assert_eq!(ash_wednesday_doy(year), oracle_doy(date), "année {year}");
        }
    }

    #[test]
    fn ash_wednesday_known_dates() {
        for (year, month, day) in [
            (1981u16, 3u8, 4u8),
            (2000, 3, 8),
            (2024, 2, 14),
            (2025, 3, 5),
            (2026, 2, 18),
            (2027, 2, 10),
            (2038, 3, 10), // au plus tard
            (2285, 2, 4),  // au plus tôt
        ] {
            assert_eq!(
                ash_wednesday_doy(year),
                date_to_pseudo_doy(year, month, day),
                "année {year}"
            );
        }
    }

    /// Années où `Pâques − 46` en pseudo-DOY brut encadre le slot 59.
    #[test]
    fn ash_wednesday_around_leap_slot() {
        for (year, raw, expected) in [
            // communes : franchissement jusqu'à un résultat brut de 59
            (2031u16, 57u16, 56u16),
            (1974, 58, 57),
            (1979, 59, 58),
            (1995, 60, 60),
            (2022, 61, 61),
            // bissextiles : aucune correction
            (2036, 57, 57),
            (2120, 58, 58),
            (2096, 59, 59),
            (2028, 60, 60),
            (2044, 61, 61),
        ] {
            assert_eq!(compute_easter(year) - 46, raw, "brut, année {year}");
            assert_eq!(ash_wednesday_doy(year), expected, "année {year}");
        }
    }

    /// Le segment retenu et la position suivent la frontière civile des
    /// Cendres, pour tous les ordinaux.
    #[test]
    fn ordinary_sunday_segment_matches_civil_oracle() {
        for year in 1583u16..=u16::MAX {
            let ash = oracle_doy(ash_wednesday_civil(year));
            let adventus = resolve_adventus(year);
            let post = resolve_tempus_ordinarium_post_epiphaniam(year);
            // Premier dimanche (6) strictement après le 6 janvier.
            let epiphany = (7..=13u8)
                .find(|&d| oracle_weekday(year, (1, d)) == 6)
                .unwrap();
            for n in SundayOrdinal::MIN..=SundayOrdinal::MAX {
                let ordinal = SundayOrdinal::new(n).unwrap();
                let mut segment_1 = u16::from(epiphany) - 1 + 7 * (u16::from(n) - 1);
                if !is_leap_year(year) && segment_1 >= 59 {
                    segment_1 += 1;
                }
                let expected = if segment_1 < ash {
                    segment_1
                } else {
                    adventus - 7 * (35 - u16::from(n))
                };
                assert_eq!(
                    resolve_tempus_ordinarium_dispatch(year, post, adventus, ordinal),
                    expected,
                    "année {year}, ordinal {n}"
                );
            }
        }
    }

    // --- is_leap_year ---

    #[test]
    fn leap_year() {
        assert!(is_leap_year(2024));
        assert!(!is_leap_year(2025));
        assert!(!is_leap_year(2100));
        assert!(is_leap_year(2000));
    }

    // --- Pâques ---

    #[test]
    fn easter_2025() {
        assert_eq!(compute_easter(2025), 110);
    }

    #[test]
    fn easter_2000() {
        assert_eq!(compute_easter(2000), 113);
    }

    #[test]
    fn easter_bounds_all_years() {
        for year in 1969u16..=2399 {
            let doy = compute_easter(year);
            assert!(
                (81..=115).contains(&doy) && doy != 59,
                "year {}: DOY {} hors [81,115] ou == 59",
                year,
                doy
            );
        }
    }

    // --- Tempus Ordinarium ---

    #[test]
    fn tempus_ordinarium_34th() {
        assert_eq!(resolve_tempus_ordinarium(333, sunday(34)), 326);
    }

    #[test]
    fn tempus_ordinarium_2nd() {
        assert_eq!(resolve_tempus_ordinarium(333, sunday(2)), 102);
    }

    // --- Tempus Ordinarium — Segment I (post-Épiphanie) ---

    #[test]
    fn post_epiphaniam_2026() {
        // epiphania(2026) = DOY 10 (Jan 11) → post_epiphaniam = DOY 11 (lun. Jan 12)
        assert_eq!(resolve_tempus_ordinarium_post_epiphaniam(2026), 11);
    }

    #[test]
    fn post_epiphaniam_is_monday() {
        // Le lundi suit immédiatement le dimanche du Baptême.
        // Donc post_epiphaniam − 1 = epiphania = dimanche (wd 6).
        // post_epiphaniam doit être un lundi (wd 0).
        for year in 1969u16..=2399 {
            let doy = resolve_tempus_ordinarium_post_epiphaniam(year);
            assert_eq!(
                weekday_of_doy(year, doy),
                0,
                "year {}: post_epiphaniam DOY {} n'est pas un lundi",
                year,
                doy
            );
        }
    }

    #[test]
    fn dispatch_2026_segment_i_ordinaux_ii_vi() {
        // 2026 : epiphania = 10, ash_wednesday = 48 (corrigé phantom slot), adventus = 333
        // Dominica II–VI restent dans le Segment I.
        let post_ep = resolve_tempus_ordinarium_post_epiphaniam(2026);
        let adventus = resolve_adventus(2026);
        let expected = [17u16, 24, 31, 38, 45]; // ordinaux II–VI
        for (i, &exp) in expected.iter().enumerate() {
            let ord = (i + 2) as u8;
            assert_eq!(
                resolve_tempus_ordinarium_dispatch(2026, post_ep, adventus, sunday(ord)),
                exp,
                "Dominica {} per annum 2026",
                ord
            );
        }
    }

    fn sunday(ordinal: u8) -> SundayOrdinal {
        SundayOrdinal::new(ordinal).expect("ordinal 2..=34")
    }

    #[test]
    fn dispatch_2026_segment_i_boundary() {
        // Dominica VII 2026 : DOY seg1 = 10 + 42 = 52 ≥ ash(48) → Segment II.
        let post_ep = resolve_tempus_ordinarium_post_epiphaniam(2026);
        let adventus = resolve_adventus(2026);
        let seg2 = resolve_tempus_ordinarium_dispatch(2026, post_ep, adventus, sunday(7));
        assert_eq!(seg2, resolve_tempus_ordinarium(adventus, sunday(7)));
        assert_ne!(seg2, 52);
    }

    #[test]
    fn dispatch_2003_pseudo_doy_gap_ordinal_8() {
        // 2003 (non-bissextile) : epiphania = DOY 11, ordinal 8 → seg1_raw = 60.
        // Le slot DOY 59 (29 fév fictif) est traversé sans y atterrir : +1 de correction.
        // seg1 = 61 (2 mars) < ash_wednesday(63) → Segment I.
        // Sans correction : DOY 60 = 1er mars = samedi (décalage d'un jour après le gap).
        let post_ep = resolve_tempus_ordinarium_post_epiphaniam(2003);
        let adventus = resolve_adventus(2003);
        let doy = resolve_tempus_ordinarium_dispatch(2003, post_ep, adventus, sunday(8));
        assert_eq!(doy, 61, "Dominica VIII 2003 : DOY 61 attendu (2 mars)");
        assert_eq!(weekday_of_doy(2003, doy), 6, "DOY 61 doit être un dimanche");
    }

    #[test]
    fn dispatch_segment_i_invariant_all_years() {
        // Pour tout ordinal en Segment I, le DOY résolu doit être un dimanche.
        for year in 1969u16..=2399 {
            let post_ep = resolve_tempus_ordinarium_post_epiphaniam(year);
            let adventus = resolve_adventus(year);
            for ord in 2u8..=8 {
                let doy = resolve_tempus_ordinarium_dispatch(year, post_ep, adventus, sunday(ord));
                assert_eq!(
                    weekday_of_doy(year, doy),
                    6,
                    "year {} ord {}: DOY {} n'est pas un dimanche",
                    year,
                    ord,
                    doy
                );
            }
        }
    }

    // --- Epiphania (Baptême du Seigneur) ---

    #[test]
    fn epiphania_2025_after_jan6() {
        // Jan 6 2025 = lundi (wd=0) → premier dimanche après = Jan 12 = DOY 11
        assert_eq!(resolve_epiphania(2025), 11);
    }

    // --- Epiphania Dominica (Épiphanie au dimanche, propres locaux) ---

    #[test]
    fn epiphania_dominica_range_is_jan2_jan8() {
        // Doit toujours tomber dans [DOY 1, DOY 7] = [Jan 2, Jan 8]
        for year in 1969u16..=2399 {
            let doy = resolve_epiphania_dominica(year);
            assert!(
                (1..=7).contains(&doy),
                "year {}: epiphania_dominica DOY {} hors [1, 7]",
                year,
                doy
            );
        }
    }

    #[test]
    fn epiphania_dominica_is_always_sunday() {
        for year in 1969u16..=2399 {
            let doy = resolve_epiphania_dominica(year);
            assert_eq!(
                weekday_of_doy(year, doy),
                6,
                "year {}: epiphania_dominica DOY {} n'est pas un dimanche",
                year,
                doy
            );
        }
    }

    #[test]
    fn epiphania_dominica_2025_is_jan5() {
        // Jan 2 2025 = jeudi (wd=3) → premier dimanche ≥ Jan 2 = Jan 5 = DOY 4
        assert_eq!(resolve_epiphania_dominica(2025), 4);
    }

    #[test]
    fn epiphania_dominica_2026_is_jan4() {
        // Jan 2 2026 = vendredi (wd=4) → premier dimanche = Jan 4 = DOY 3
        assert_eq!(resolve_epiphania_dominica(2026), 3);
    }

    #[test]
    fn epiphania_dominica_when_jan2_is_sunday() {
        // Trouver une année où Jan 2 est un dimanche → DOY doit être 1
        // Jan 2 = dimanche si Jan 1 = samedi
        // 2021 : Jan 1 = vendredi → Jan 2 = samedi → non
        // 2000 : Jan 1 = samedi → Jan 2 = dimanche → DOY 1
        assert_eq!(resolve_epiphania_dominica(2000), 1);
        assert_eq!(weekday_of_doy(2000, 1), 6);
    }

    #[test]
    fn adventus_2025_is_nov30() {
        assert_eq!(resolve_adventus(2025), 334);
    }

    // --- ash_wednesday --- correction pseudo-DOY phantom slot

    #[test]
    fn ash_wednesday_2026_is_feb18() {
        // Easter 2026 = DOY 95 (April 5). raw = 95−46 = 49 = Feb 19 (jeudi).
        // Correction phantom : !leap && 49 ≤ 59 → ash_wednesday = 48 = Feb 18 (mercredi).
        let sb = SeasonBoundaries::compute(2026);
        assert_eq!(
            sb.ash_wednesday, 48,
            "Mercredi des Cendres 2026 doit être DOY 48 (18 fév)"
        );
        assert_eq!(
            weekday_of_doy(2026, sb.ash_wednesday),
            2,
            "DOY 48 doit être un mercredi"
        );
    }

    #[test]
    fn ash_wednesday_is_always_wednesday() {
        for year in 1969u16..=2399 {
            let sb = SeasonBoundaries::compute(year);
            assert_eq!(
                weekday_of_doy(year, sb.ash_wednesday),
                2,
                "year {}: ash_wednesday DOY {} n'est pas un mercredi",
                year,
                sb.ash_wednesday
            );
        }
    }

    // --- period_of --- Semaine Sainte : période calculée, jamais déclarée

    #[test]
    fn palm_sunday_is_dies_sancti_computed_from_date() {
        for year in 1969u16..=2399 {
            let sb = SeasonBoundaries::compute(year);
            assert_eq!(
                sb.period_of(sb.palm_sunday, sb.epiphania),
                LiturgicalPeriod::DiesSancti,
                "{year}"
            );
            assert_eq!(
                sb.period_of(sb.palm_sunday - 1, sb.epiphania),
                LiturgicalPeriod::TempusQuadragesimae,
                "{year}"
            );
            assert_eq!(
                sb.period_of(sb.easter - 3, sb.epiphania),
                LiturgicalPeriod::TriduumPaschale,
                "{year}"
            );
            assert_eq!(
                sb.period_of(sb.easter, sb.epiphania),
                LiturgicalPeriod::TempusPaschale,
                "{year}"
            );
        }
    }

    // --- period_of --- bornes TempusNativitatis

    #[test]
    fn period_nativitas_domini_is_tempus_nativitatis() {
        // Dec 25 = DOY 359 doit toujours être TempusNativitatis, jamais TempusAdventus.
        for year in 1969u16..=2399 {
            let sb = SeasonBoundaries::compute(year);
            assert_eq!(
                sb.period_of(359, sb.epiphania),
                LiturgicalPeriod::TempusNativitatis,
                "year {}: DOY 359 (25 déc) doit être TempusNativitatis",
                year
            );
        }
    }

    #[test]
    fn period_dominica_ii_per_annum_is_tempus_ordinarium() {
        // Dominica II per annum = epiphania + 7.
        // Doit être TempusOrdinarium, pas TempusNativitatis.
        for year in 1969u16..=2399 {
            let sb = SeasonBoundaries::compute(year);
            let dominica_ii = sb.epiphania + 7;
            assert_eq!(
                sb.period_of(dominica_ii, sb.epiphania),
                LiturgicalPeriod::TempusOrdinarium,
                "year {}: Dominica II per annum (DOY {}) doit être TempusOrdinarium",
                year,
                dominica_ii
            );
        }
    }

    #[test]
    fn period_ash_wednesday_is_tempus_quadragesimae() {
        for year in 1969u16..=2399 {
            let sb = SeasonBoundaries::compute(year);
            assert_eq!(
                sb.period_of(sb.ash_wednesday, sb.epiphania),
                LiturgicalPeriod::TempusQuadragesimae,
                "year {}: ash_wednesday DOY {} doit être TempusQuadragesimae",
                year,
                sb.ash_wednesday
            );
        }
    }

    #[test]
    fn period_epiphania_is_tempus_nativitatis() {
        // Le Baptême du Seigneur (epiphania) est le dernier jour du Temps de Noël.
        for year in 1969u16..=2399 {
            let sb = SeasonBoundaries::compute(year);
            assert_eq!(
                sb.period_of(sb.epiphania, sb.epiphania),
                LiturgicalPeriod::TempusNativitatis,
                "year {}: epiphania DOY {} doit être TempusNativitatis",
                year,
                sb.epiphania
            );
        }
    }

    // --- date_to_pseudo_doy ---

    #[test]
    fn date_to_doy_april_20() {
        assert_eq!(date_to_pseudo_doy(2025, 4, 20), 110);
    }

    #[test]
    fn date_to_doy_march_1_invariant() {
        assert_eq!(date_to_pseudo_doy(2025, 3, 1), 60);
        assert_eq!(date_to_pseudo_doy(2024, 3, 1), 60);
    }

    // --- weekday_of_doy ---

    #[test]
    fn weekday_nov30_2025_is_sunday() {
        assert_eq!(weekday_of_doy(2025, 334), 6);
    }

    #[test]
    fn weekday_easter_2025_is_sunday() {
        assert_eq!(weekday_of_doy(2025, compute_easter(2025)), 6);
    }

    /// Registre effectif d'un rite temporaire réduit à `generale`.
    fn effective_generale(tag: &str, feasts: &[(&str, &str)]) -> crate::registry::FeastRegistry {
        let root = std::env::temp_dir().join(format!("canon_{}_{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = root.join("generale/temporale");
        std::fs::create_dir_all(&dir).unwrap();
        for (slug, yaml) in feasts {
            std::fs::write(dir.join(format!("{slug}.yaml")), yaml).unwrap();
        }
        let registry = crate::effective::build_effective_registry(
            &root,
            &crate::composition::SourceId::generale(),
        )
        .unwrap();
        std::fs::remove_dir_all(&root).unwrap();
        registry
    }

    // --- PreResolvedTransfers ---
    //
    // YAML precedence: 2 → interne 1 (SollemnitatesFixaeMaior).

    #[test]
    fn pre_resolved_transfer_pascha_offset() {
        let yaml_iosephi = r#"
version: 1
class: dominus
history:
  - date:
      month: 3
      day: 19
    precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: dominica_in_palmis_de_passione_domini
        mobile:
          anchor: pascha
          offset: -8
"#;
        let yaml_palmis = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: pascha
      offset: -7
    precedence: 2
    nature: sollemnitas
    color: rubeus
"#;

        let registry = effective_generale(
            "pascha_offset",
            &[
                ("iosephi", yaml_iosephi),
                ("dominica_in_palmis_de_passione_domini", yaml_palmis),
            ],
        );

        // 2016 : Pâques = 27 mars = DOY 86
        let easter_2016 = compute_easter(2016);
        assert_eq!(easter_2016, 86, "Pâques 2016 doit être DOY 86 (27 mars)");

        let cy = canonicalize_year(2016, &registry).unwrap();
        let key = (
            "iosephi".to_string(),
            "dominica_in_palmis_de_passione_domini".to_string(),
        );
        let doy_dst = cy.pre_resolved_transfers[&key].unwrap();
        // pascha(86) + (−8) = 78 = Mar 19
        assert_eq!(doy_dst, 78);
    }

    /// Non-régression : seule la tranche active de l'année est
    /// pré-résolue. Saint Joseph : +8 avant 2008, −8 à partir de 2008.
    #[test]
    fn pre_resolved_transfer_uses_active_version_only_iosephi() {
        let yaml_iosephi = r#"
version: 1
class: sanctus
history:
  - date:
      month: 3
      day: 19
    from: 1969
    to: 2007
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      - collides: sabbato_sancto
        mobile:
          anchor: pascha
          offset: 8
  - date:
      month: 3
      day: 19
    from: 2008
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      - collides: sabbato_sancto
        mobile:
          anchor: pascha
          offset: -8
"#;
        let yaml_sabbato = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: pascha
      offset: -1
    precedence: 1
    nature: feria
    color: violaceus
"#;
        let registry = effective_generale(
            "active_version",
            &[("iosephi", yaml_iosephi), ("sabbato_sancto", yaml_sabbato)],
        );
        let key = ("iosephi".to_string(), "sabbato_sancto".to_string());

        for (year, offset) in [
            (1969u16, 8i32),
            (2000, 8),
            (2007, 8),
            (2008, -8),
            (2016, -8),
        ] {
            let cy = canonicalize_year(year, &registry).unwrap();
            let easter = cy.anchors["pascha"] as i32;
            assert_eq!(
                cy.pre_resolved_transfers[&key].unwrap() as i32,
                easter + offset,
                "année {year} : offset attendu {offset}"
            );
        }
    }

    // --- Arithmétique en jours civils ---

    /// Oracle indépendant : la liste ordonnée des pseudo-DOY qui sont des
    /// jours réels de l'année.
    fn civil_days(year: u16) -> Vec<u16> {
        (0..366)
            .filter(|&d| is_leap_year(year) || d != 59)
            .collect()
    }

    #[test]
    fn shift_civil_days_matches_exhaustive_oracle() {
        for year in [2000u16, 2027, 2028, 2100] {
            let days = civil_days(year);
            for (rank, &origin) in days.iter().enumerate() {
                for n in -414i32..=414 {
                    let expected = usize::try_from(rank as i32 + n)
                        .ok()
                        .and_then(|r| days.get(r).copied());
                    assert_eq!(
                        shift_civil_days(year, origin, n).unwrap(),
                        expected,
                        "year={year} origin={origin} n={n}"
                    );
                }
            }
        }
    }

    #[test]
    fn shift_civil_days_rejects_invalid_origin() {
        for (year, origin) in [(2027u16, 59u16), (2100, 59), (2027, 366), (2028, 366)] {
            assert!(
                matches!(
                    shift_civil_days(year, origin, 0),
                    Err(ForgeError::InvalidDayOrigin { year: y, doy }) if y == year && doy == origin
                ),
                "year={year} origin={origin}"
            );
        }
        assert_eq!(shift_civil_days(2028, 59, 0).unwrap(), Some(59));
    }

    #[test]
    fn shift_civil_days_extreme_offsets_leave_the_year() {
        for n in [i32::MIN, i32::MAX, 65_536 + 1] {
            assert_eq!(shift_civil_days(2027, 100, n).unwrap(), None, "n={n}");
        }
    }

    #[test]
    fn civil_days_between_matches_exhaustive_oracle() {
        for year in [2000u16, 2027, 2028, 2100] {
            let days = civil_days(year);
            for (from_rank, &from) in days.iter().enumerate() {
                for (to_rank, &to) in days.iter().enumerate() {
                    assert_eq!(
                        usize::from(civil_days_between(year, from, to)),
                        to_rank.saturating_sub(from_rank),
                        "year={year} from={from} to={to}"
                    );
                }
            }
        }
    }
}
