//! Étape 5 — Day Materialization : Timeline + vespers lookahead.
//!
//! - `encode_feast_flags` n'encode pas la période : `FeastEntry.flags[10:8]` sont nuls.
//! - `build_feast_registry` n'utilise pas `season_boundaries`.
//! - `generate_year` écrit `occurrence_flags[4:2]` (period) et `liturgical_week`
//!   pour tous les slots sauf le DOY 59 des années non bissextiles, y compris les
//!   jours sans fête propre ; aucune férie fictive n'est insérée.
//! - `vespers_lookahead_pass` : `prec_of` retourne `0xFF` pour les slots
//!   `primary_index == 0`, afin que `0` ne soit pas lu comme `TriduumSacrum`.

#![allow(missing_docs)]

use std::collections::BTreeMap;

use liturgical_calendar_core::{
    entry::{FeastEntry, TimelineEntry},
    types::{Color, LiturgicalPeriod, Nature},
};

use crate::{
    canonicalization::{
        LEAP_DAY_DOY, SeasonBoundaries, civil_days_between, is_leap_year, shift_civil_days,
    },
    composition::SourceId,
    error::{BoundaryAnomaly, ForgeError},
    registry::{self, FeastRegistry, Temporality},
    resolution::{DEI_GENETRIX_SLUG, ResolvedCalendar},
    years::MAX_CORPUS_YEAR,
};

// ─── FeastRegistryBuilder ─────────────────────────────────────────────────────

/// Constructeur du Feast Registry AOT.
///
/// Maintient `feast_id → registry_index` (1-based).
/// Index `0` = sentinel Padding, jamais assigné.
/// Déterministe : le premier `get_or_insert` pour un `feast_id` donné fixe son index.
pub(crate) struct FeastRegistryBuilder {
    index: BTreeMap<(u16, u16), u16>,
    pub entries: Vec<FeastEntry>,
}

impl FeastRegistryBuilder {
    pub fn new() -> Self {
        Self {
            index: BTreeMap::new(),
            entries: Vec::new(),
        }
    }

    /// Retourne le `registry_index` existant ou insère et assigne le suivant (1-based).
    pub fn get_or_insert(&mut self, feast_id: u16, flags: u16) -> Result<u16, ForgeError> {
        let key = (feast_id, flags);
        if let Some(&idx) = self.index.get(&key) {
            return Ok(idx);
        }
        if self.entries.len() >= u16::MAX as usize {
            return Err(ForgeError::RegistryOverflow);
        }
        let idx = self.entries.len() as u16 + 1;
        self.index.insert(key, idx);
        self.entries.push(FeastEntry { feast_id, flags });
        Ok(idx)
    }

    pub fn index_of(&self, feast_id: u16, flags: u16) -> Option<u16> {
        self.index.get(&(feast_id, flags)).copied()
    }

    pub fn registry_count(&self) -> u32 {
        self.entries.len() as u32
    }

    /// Slice pour `vespers_lookahead_pass` et la sérialisation.
    /// `entries[registry_index − 1]` = FeastEntry pour `registry_index` donné.
    pub fn as_slice(&self) -> &[FeastEntry] {
        &self.entries
    }
}

// ─── PoolBuilder ─────────────────────────────────────────────────────────────

/// Secondary Pool — stocke des séquences de `registry_index` (1-based).
///
/// L'ordre d'une séquence est l'ordre canonique de résolution (ADR-012) : il est
/// écrit tel quel. Seules les séquences identiques, ordre compris, partagent un
/// offset.
pub(crate) struct PoolBuilder {
    index: BTreeMap<Vec<u16>, u16>,
    pub data: Vec<u16>,
}

impl PoolBuilder {
    pub fn new() -> Self {
        Self {
            index: BTreeMap::new(),
            data: Vec::new(),
        }
    }

    /// Insère une séquence de `registry_index` et retourne son offset (en u16).
    pub fn insert(&mut self, indices: Vec<u16>) -> Result<u16, ForgeError> {
        if let Some(&existing) = self.index.get(&indices) {
            return Ok(existing);
        }
        if self.data.len() + indices.len() > u16::MAX as usize {
            return Err(ForgeError::SecondaryPoolOverflow {
                pool_len: self.data.len() as u32,
                max_capacity: u16::MAX as u32,
            });
        }
        let offset = self.data.len() as u16;
        self.index.insert(indices.clone(), offset);
        self.data.extend_from_slice(&indices);
        Ok(offset)
    }
}

// ─── encode_feast_flags ───────────────────────────────────────────────────────

/// Encode les invariants d'une fête dans `FeastEntry.flags`.
///
/// Layout :
/// - bits [3:0]   → `precedence`
/// - bits [7:4]   → `color`
/// - bits [10:8]  → réservés, nuls
/// - bits [13:11] → `nature`
/// - bit  [14]    → `has_vigil_mass`
/// - bit  [15]    → réservé, nul
pub(crate) fn encode_feast_flags(
    precedence: u8,
    color: Color,
    nature: Nature,
    has_vigil_mass: bool,
) -> u16 {
    (precedence as u16)
        | ((color as u16)          << 4)
        // bits [10:8] réservés nuls
        | ((nature as u16)         << 11)
        | ((has_vigil_mass as u16) << 14)
}

// ─── liturgical_week_of ───────────────────────────────────────────────────────

/// Calcule l'ordinal de semaine liturgique pour un DOY dans une période.
///
/// Les distances à l'ancre comptent des jours civils. Seuls le Carême et le
/// segment I du Temps Ordinaire peuvent franchir le slot 59 ; les autres
/// intervalles débutent après lui.
///
/// | Période             | Retour      | Base de calcul                      |
/// |---------------------|-------------|-------------------------------------|
/// | TempusOrdinarium SI | 1–8 (env.)  | `⌊(doy − epiphania) / 7⌋ + 1`       |
/// | TempusOrdinarium SII| N–34        | `34 − ⌊(adventus − 1 − doy) / 7⌋`   |
/// | TempusAdventus      | 1–4         | `⌊(doy − adventus) / 7⌋ + 1`        |
/// | TempusNativitatis   | 1           | fixe                                |
/// | TempusQuadragesimae | 0–5         | `⌊(doy − ash_wednesday + 3) / 7⌋`   |
/// | DiesSancti          | 6           | fixe (Hebdomada VI Quadragesimae)   |
/// | TriduumPaschale     | 0           | pas d'ordinal applicable            |
/// | TempusPaschale      | 1–7         | `⌊(doy − easter) / 7⌋ + 1`          |
fn liturgical_week_of(year: u16, doy: u16, period: LiturgicalPeriod, sb: &SeasonBoundaries) -> u8 {
    match period {
        LiturgicalPeriod::TempusOrdinarium => {
            if doy > sb.pentecost {
                // Segment II — ordinal des semaines du Temps Ordinaire, compté à rebours
                // depuis l'Avent.
                // La semaine 34 correspond au dernier dimanche du Temps Ordinaire,
                // célébré comme la solennité du Christ-Roi
                34u8.saturating_sub((sb.adventus.saturating_sub(1).saturating_sub(doy) / 7) as u8)
            } else {
                // Segment I — ordinal depuis le Baptême du Seigneur (epiphania).
                // Dominica I = epiphania → semaine 1; Dominica II = epiphania+7 → semaine 2.
                (civil_days_between(year, sb.epiphania, doy) / 7 + 1) as u8
            }
        }
        LiturgicalPeriod::TempusAdventus => (doy.saturating_sub(sb.adventus) / 7 + 1) as u8,
        LiturgicalPeriod::TempusNativitatis => 1,
        // La semaine commence le dimanche : Dominica I = Cendres + 4. Du
        // mercredi des Cendres au samedi suivant, aucun ordinal (0).
        LiturgicalPeriod::TempusQuadragesimae => {
            ((civil_days_between(year, sb.ash_wednesday, doy) + 3) / 7) as u8
        }
        LiturgicalPeriod::DiesSancti => 6, // Semaine Sainte = Hebdomada VI Quadragesimae
        LiturgicalPeriod::TriduumPaschale => 0,
        LiturgicalPeriod::TempusPaschale => (doy.saturating_sub(sb.easter) / 7 + 1) as u8,
    }
}

// ─── build_feast_registry (Pass 1) ────────────────────────────────────────────

/// En année commune, la résolution ne doit confier aucun contenu au slot 59,
/// que la matérialisation laisse entièrement nul.
fn ensure_leap_slot_empty(resolved: &ResolvedCalendar) -> Result<(), ForgeError> {
    if !is_leap_year(resolved.year)
        && let Some(day) = resolved.days.get(&LEAP_DAY_DOY)
    {
        return Err(ForgeError::LeapSlotOccupied {
            year: resolved.year,
            slug: day.primary.slug.clone(),
        });
    }
    Ok(())
}

/// Pass 1 — collecte tous les `feast_id` du corpus et construit le Feast Registry.
///
/// `season_boundaries` n'est pas utilisé : `encode_feast_flags` ignore la période.
pub(crate) fn register_year(
    builder: &mut FeastRegistryBuilder,
    resolved: &ResolvedCalendar,
) -> Result<(), ForgeError> {
    ensure_leap_slot_empty(resolved)?;

    for day in resolved.days.values() {
        let primary_flags = encode_feast_flags(
            day.primary.precedence,
            day.primary.color,
            day.primary.nature,
            day.primary.has_vigil_mass,
        );
        builder.get_or_insert(day.primary.feast_id, primary_flags)?;

        for secondary in &day.secondary_feasts {
            let sec_flags = encode_feast_flags(
                secondary.precedence,
                secondary.color,
                secondary.nature,
                secondary.has_vigil_mass,
            );
            builder.get_or_insert(secondary.feast_id, sec_flags)?;
        }
    }

    Ok(())
}

/// [`register_year`] sur une suite d'années.
#[cfg(test)]
pub(crate) fn build_feast_registry<'a>(
    all_inputs: &[(&'a ResolvedCalendar, &'a SeasonBoundaries)],
) -> Result<FeastRegistryBuilder, ForgeError> {
    let mut builder = FeastRegistryBuilder::new();
    for &(resolved, _season_boundaries) in all_inputs {
        register_year(&mut builder, resolved)?;
    }
    Ok(builder)
}

// ─── generate_year (Pass 2) ───────────────────────────────────────────────────

/// Pass 2 — génère les 366 `TimelineEntry` pour une année résolue.
///
/// Pour tout slot sauf le DOY 59 des années non bissextiles, écrit
/// `occurrence_flags[4:2]` (LiturgicalPeriod) et `liturgical_week`, y compris
/// pour les jours sans fête propre (`primary_index = 0`).
/// Le DOY 59 des années non-bissextiles reste entièrement nul (sentinel Padding pur).
///
/// `christmas_end` : dernier jour du Temps de Noël de la cible, dérivé de la
/// date effective du Baptême résolu ([`crate::resolution::christmas_end_doy`]).
/// Il ne sert qu'à la période ; `liturgical_week` garde pour base l'ancre
/// dominicale `season_boundaries.epiphania`.
///
/// `occurrence_flags[1:0]` (vesperae_i, vigilia) sont laissés à 0 ici ;
/// `vespers_lookahead_pass` les positionne en passe ultérieure (OR-safe).
pub(crate) fn generate_year(
    resolved: &ResolvedCalendar,
    pool: &mut PoolBuilder,
    season_boundaries: &SeasonBoundaries,
    christmas_end: u16,
    feast_registry: &FeastRegistryBuilder,
) -> Result<[TimelineEntry; 366], ForgeError> {
    let year = resolved.year;
    let is_leap = is_leap_year(year);
    // Défense en profondeur : le saut du slot 59 ci-dessous ne doit rien perdre.
    ensure_leap_slot_empty(resolved)?;

    let mut entries = [TimelineEntry::zeroed(); 366];

    for doy in 0u16..=365u16 {
        // DOY 59 non-bissextile : sentinel Padding pur — aucune donnée écrite.
        if !is_leap && doy == 59 {
            continue;
        }

        let period = season_boundaries.period_of(doy, christmas_end);
        let week = liturgical_week_of(year, doy, period, season_boundaries);
        let period_bits = (period as u8 & 0x07) << 2;

        let day = match resolved.days.get(&doy) {
            Some(d) => d,
            None => {
                // Slot sans fête propre — primitives temporelles uniquement.
                // primary_index = 0 ; period et week renseignés pour le Runtime.
                entries[doy as usize] = TimelineEntry {
                    primary_index: 0,
                    secondary_offset: 0,
                    occurrence_flags: period_bits,
                    secondary_count: 0,
                    liturgical_week: week,
                    _reserved: 0,
                };
                continue;
            }
        };

        let secondary_count = day.secondary_feasts.len();
        if secondary_count > u8::MAX as usize {
            return Err(ForgeError::SecondaryCountOverflow {
                doy,
                year,
                count: secondary_count,
            });
        }

        let primary_flags = encode_feast_flags(
            day.primary.precedence,
            day.primary.color,
            day.primary.nature,
            day.primary.has_vigil_mass,
        );
        let primary_index = feast_registry
            .index_of(day.primary.feast_id, primary_flags)
            .ok_or(ForgeError::FeastNotInRegistry {
                feast_id: day.primary.feast_id,
                year,
                doy,
            })?;

        let (secondary_offset, sc) = if secondary_count > 0 {
            let indices: Vec<u16> = day
                .secondary_feasts
                .iter()
                .map(|f| {
                    let sec_flags =
                        encode_feast_flags(f.precedence, f.color, f.nature, f.has_vigil_mass);
                    feast_registry.index_of(f.feast_id, sec_flags).ok_or(
                        ForgeError::FeastNotInRegistry {
                            feast_id: f.feast_id,
                            year,
                            doy,
                        },
                    )
                })
                .collect::<Result<_, _>>()?;
            let offset = pool.insert(indices)?;
            (offset, secondary_count as u8)
        } else {
            (0u16, 0u8)
        };

        entries[doy as usize] = TimelineEntry {
            primary_index,
            secondary_offset,
            occurrence_flags: period_bits, // bits [1:0] à 0 — écrits par vespers_lookahead_pass
            secondary_count: sc,
            liturgical_week: week,
            _reserved: 0,
        };
    }

    // Invariant Padding : DOY 59 doit être entièrement nul pour les années non-bissextiles.
    if !is_leap {
        let e = &entries[59];
        if e.primary_index != 0
            || e.secondary_count != 0
            || e.occurrence_flags != 0
            || e.liturgical_week != 0
        {
            return Err(ForgeError::PaddingEntryMissing { year, doy: 59 });
        }
    }

    Ok(entries)
}

// ─── vespers_lookahead_pass ────────────────────────────────────────────────────

/// Ce que les vêpres de la veille lisent d'un jour : préséance de la
/// principale (`0xFF` sans célébration) et messe de la veille.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct VespersProbe {
    precedence: u8,
    vigil: bool,
}

impl VespersProbe {
    const EMPTY: Self = Self {
        precedence: 0xFF,
        vigil: false,
    };

    /// Sonde de bord : le 1er janvier qui suit `last_year`, dernière année
    /// compilée (ADR-018). Aucune année supplémentaire n'est calculée.
    ///
    /// Seule l'**identité** de ce jour est connue par invariant
    /// ([`DEI_GENETRIX_SLUG`]). Préséance et messe de vigile sont lues dans le
    /// registre effectif de la cible, sur l'entrée `history` applicable à
    /// l'année de bord ; aucune n'est codée ici.
    ///
    /// `MAX_CORPUS_YEAR + 1` n'est pas une année du domaine : seule une entrée
    /// ouverte (borne `MAX_CORPUS_YEAR`) s'y prolonge. Aucune entrée ne peut
    /// commencer au-delà.
    ///
    /// Une célébration absente, inactive ou qui ne peut garantir la principale
    /// du 1er janvier est une erreur, sans valeur de repli.
    pub(crate) fn following_january_1(
        registry: &FeastRegistry,
        last_year: u16,
        target: &SourceId,
    ) -> Result<Self, ForgeError> {
        let year = last_year + 1;
        let invalid = |anomaly| ForgeError::BoundaryProbeInvalid {
            target: target.as_str().to_owned(),
            year,
            slug: DEI_GENETRIX_SLUG,
            anomaly,
        };
        let feast = registry
            .get(DEI_GENETRIX_SLUG)
            .ok_or_else(|| invalid(BoundaryAnomaly::Absent))?;
        let entry = if year > MAX_CORPUS_YEAR {
            feast.history.iter().find(|e| e.to == MAX_CORPUS_YEAR)
        } else {
            feast.active_version_for(year)
        }
        .ok_or_else(|| invalid(BoundaryAnomaly::Inactive))?;

        if entry.temporality != Some(Temporality::Fixed { month: 1, day: 1 }) {
            return Err(invalid(BoundaryAnomaly::NotFixedJanuary1));
        }
        if entry.nature != Some(registry::Nature::Sollemnitas) {
            return Err(invalid(BoundaryAnomaly::NotSollemnitas));
        }
        // Domaine interne 0–1 : une seule célébration par jour peut l'occuper
        // (`SolemnityCollision`), donc elle est nécessairement la principale.
        match entry.precedence {
            Some(precedence @ 0..=1) => Ok(Self {
                precedence,
                vigil: entry.has_vigil_mass,
            }),
            _ => Err(invalid(BoundaryAnomaly::Outrankable)),
        }
    }

    pub(crate) fn of_entry(e: &TimelineEntry, registry: &[FeastEntry]) -> Self {
        if e.primary_index == 0 {
            return Self::EMPTY;
        }
        registry
            .get(e.primary_index as usize - 1)
            .map_or(Self::EMPTY, |fe| Self {
                precedence: (fe.flags & 0x0F) as u8,
                vigil: fe.flags & (1 << 14) != 0,
            })
    }
}

/// Passe vespérale — positionne `occurrence_flags[1:0]` de chaque `TimelineEntry`.
///
/// Opère APRÈS `generate_year`. Les bits [7:2] (`LiturgicalPeriod` + réservés)
/// sont préservés par l'opérateur `|=`.
///
/// `prec_of` retourne `0xFF` (hors domaine [0,12]) pour les slots
/// `primary_index == 0` : `0` serait sinon lu comme TriduumSacrum et corromprait
/// les `occurrence_flags` du 28 février en année commune.
///
/// Règles (inchangées) :
///   - bit 0 (HAS_VESPERAE_I) : si `tomorrow_prec ≤ 3 || tomorrow_prec == 5`
///     ET `today_prec ≥ tomorrow_prec || today_prec == 0` (Triduum).
///   - bit 1 (HAS_VIGILIA)    : reporté depuis `FeastEntry.has_vigil_mass()` de demain.
///
/// « Demain » est le jour civil suivant : en année commune, le 1er mars suit le
/// 28 février et le slot 59 n'est ni lu comme lendemain ni modifié.
pub(crate) fn vespers_lookahead_pass(
    year: u16,
    entries: &mut [TimelineEntry; 366],
    feast_registry: &[FeastEntry],
    next_year_jan1: VespersProbe,
) -> Result<(), ForgeError> {
    let is_leap = is_leap_year(year);

    for doy in 0u16..=365u16 {
        if !is_leap && doy == 59 {
            continue;
        }

        // `None` : `doy` est le 31 décembre.
        let tomorrow = match shift_civil_days(year, doy, 1)? {
            Some(next) => VespersProbe::of_entry(&entries[next as usize], feast_registry),
            None => next_year_jan1,
        };

        let has_first_vespers = tomorrow.precedence <= 3 || tomorrow.precedence == 5;
        if !has_first_vespers {
            continue;
        }

        let today_prec = VespersProbe::of_entry(&entries[doy as usize], feast_registry).precedence;
        // Condition de blocage : aujourd'hui a une fête plus importante que demain
        // (today_prec < tomorrow.precedence, i.e. numéro plus faible = rang plus élevé),
        // SAUF TriduumSacrum (today_prec == 0) qui cède toujours ses Vêpres.
        // 0xFF (padding) ne bloque jamais : 0xFF < tomorrow_prec est false (0xFF > 12).
        if today_prec != 0 && today_prec < tomorrow.precedence {
            continue;
        }

        // Préserve les bits [7:2], positionne les bits [1:0].
        let mut occ = entries[doy as usize].occurrence_flags;
        occ |= 1 << 0;
        if tomorrow.vigil {
            occ |= 1 << 1;
        }
        entries[doy as usize].occurrence_flags = occ;
    }

    Ok(())
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::PoolBuilder;

    #[test]
    fn pool_preserves_order_and_deduplicates_exact_sequences() {
        let mut pool = PoolBuilder::new();
        let first = pool.insert(vec![7, 3, 5]).unwrap();
        let permuted = pool.insert(vec![3, 5, 7]).unwrap();
        let repeated = pool.insert(vec![7, 3, 5]).unwrap();

        assert_eq!(first, repeated);
        assert_ne!(first, permuted);
        assert_eq!(pool.data, [7, 3, 5, 3, 5, 7]);
    }
}
