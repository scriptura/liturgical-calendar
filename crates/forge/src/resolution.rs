//! Étape 4 — Conflict Resolution : pipeline 5 passes.
//!
//! Les jours sans fête propre (y compris le 29 février des années bissextiles)
//! n'ont pas d'entrée dans le Feast Registry : `generate_year` les matérialise
//! en slots portant uniquement `LiturgicalPeriod` et `liturgical_week`, sans
//! férie fictive.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

// --- Imports Core (Types binaires optimisés) ---
use liturgical_calendar_core::{
    Color as CoreColor, Disposition, LiturgicalPeriod as CorePeriod, Nature as CoreNature,
};

use crate::{
    canonicalization::{
        CanonicalizedYear, LEAP_DAY_DOY, MONTH_STARTS, SeasonBoundaries, is_leap_year,
        is_privileged_day, resolve_tempus_ordinarium_dispatch,
        resolve_tempus_ordinarium_post_epiphaniam, shift_civil_days,
    },
    error::ForgeError,
    registry::{
        FeastDef, FeastHistoryEntry, FeastRegistry, MemorialCoincidencePolicy,
        Temporality as RegistryTemporality, TransferTarget,
    },
};

// ─── FeastIdMap ───────────────────────────────────────────────────────────────

/// `slug → FeastID` alloué. INV-FORGE-2 : BTreeMap.
pub(crate) type FeastIdMap = BTreeMap<String, u16>;

// ─── Conversions registry → Core ─────────────────────────────────────────────

fn color_to_core(c: &crate::registry::Color) -> CoreColor {
    use crate::registry::Color as R;
    match c {
        R::Albus => CoreColor::Albus,
        R::Rubeus => CoreColor::Rubeus,
        R::Viridis => CoreColor::Viridis,
        R::Violaceus => CoreColor::Violaceus,
        R::Rosaceus => CoreColor::Rosaceus,
        R::Niger => CoreColor::Niger,
    }
}

fn nature_to_core(n: &crate::registry::Nature) -> CoreNature {
    use crate::registry::Nature as R;
    match n {
        R::Sollemnitas => CoreNature::Sollemnitas,
        R::Festum => CoreNature::Festum,
        R::Dominica => CoreNature::Dominica,
        R::Memoria => CoreNature::Memoria,
        R::Commemoratio => CoreNature::Commemoratio,
        R::Feria => CoreNature::Feria,
    }
}

// ─── Cycle ────────────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Cycle {
    Temporal = 0,
    Sanctoral = 1,
}

// ─── ResolutionKey ────────────────────────────────────────────────────────────

/// Clé de classement général — ordre total, lexicographique :
///
/// 1. `sort_weight` = `(precedence << 2) | class` (ADR-012) : la précédence
///    domine toujours, puis la classe ;
/// 2. spécificité **décroissante** (source la plus spécifique d'abord) ;
/// 3. `slug` croissant (déterminisme final, A7).
///
/// Aucun FeastID : le classement est indépendant de l'allocation et de
/// l'ordre d'insertion des candidats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ResolutionKey<'a> {
    pub sort_weight: u8,
    pub specificity: std::cmp::Reverse<usize>,
    pub slug: &'a str,
}

/// Poids de tri composite — ADR-012 §2.2 :
/// `sort_weight = (internal_precedence << 2) | class_weight` (6 bits).
///
/// Valeur plus faible = priorité plus haute. Domaine : `precedence ∈ [0, 15]`,
/// `class ∈ [0, 3]` ; aucune troncature silencieuse en debug.
///
/// La borne 15 est la largeur du champ (4 bits de préséance dans les flags et
/// dans ce poids), non le domaine produit : le parseur ne génère que 0–12
/// (YAML 1–13) ; 13–15 sont réservés et n'arrivent jamais ici.
#[inline]
pub(crate) const fn sort_weight(precedence: u8, class: u8) -> u8 {
    debug_assert!(precedence <= 15 && class <= 3);
    (precedence << 2) | class
}

// ─── PlacedFeast ──────────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PlacedFeast {
    pub slug: String,
    pub feast_id: u16,
    /// Spécificité de la source effective (tranche active). Relative
    /// à la chaîne de la cible pour l'année résolue ; plus grand = plus
    /// spécifique. Jamais dérivée du FeastID.
    pub specificity: usize,
    /// Date naturelle (pseudo-DOY) fixée au placement de la passe 1 et
    /// conservée à travers tous les déplacements. Distincte de
    /// `TransferEntry::doy_current` (position courante dans la file) et de
    /// la date finale, qui est la clé du jour dans `ResolvedCalendar::days`.
    /// Interne à la Forge : jamais sérialisée.
    pub origin_doy: u16,
    pub precedence: u8,
    pub class: u8,
    pub nature: CoreNature,
    pub color: CoreColor,
    pub has_vigil_mass: bool,
    pub cycle: Cycle,
    /// Statut calendaire ; `Celebranda` jusqu'à `assign_dispositions`.
    pub disposition: Disposition,
    /// Politique effective de la tranche ; jamais sérialisée.
    pub memorial_coincidence_policy: MemorialCoincidencePolicy,
    /// Préséance antérieure à l'optionalisation, restaurée à chaque réélection.
    pub optionalized_from: Option<u8>,
}

impl PlacedFeast {
    #[inline]
    fn key(&self) -> ResolutionKey<'_> {
        ResolutionKey {
            sort_weight: sort_weight(self.precedence, self.class),
            specificity: std::cmp::Reverse(self.specificity),
            slug: &self.slug,
        }
    }
}

impl PartialOrd for PlacedFeast {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for PlacedFeast {
    fn cmp(&self, other: &Self) -> Ordering {
        self.key().cmp(&other.key())
    }
}

// ─── ResolvedDay / ResolvedCalendar ──────────────────────────────────────────

#[derive(Debug, Clone)]
pub(crate) struct ResolvedDay {
    pub primary: PlacedFeast,
    pub secondary_feasts: Vec<PlacedFeast>,
}

pub(crate) struct ResolvedCalendar {
    pub year: u16,
    pub days: BTreeMap<u16, ResolvedDay>,
}

// ─── Fin du Temps de Noël ────────────────────────────────────────────────────

/// Identité canonique du Baptême du Seigneur dans la Forge (slug du registre).
pub(crate) const BAPTISMA_DOMINI_SLUG: &str = "in_baptismate_domini";

/// Identité de la solennité du 1er janvier, lue par la sonde de bord des
/// vêpres ; ses propriétés restent au corpus. Invariant du seul calendrier
/// romain et de ses propres, non une règle commune aux rites : la compilation
/// refuse tout autre rite avant la sonde
/// ([`SUPPORTED_RITE`](crate::artifacts::SUPPORTED_RITE)).
pub(crate) const DEI_GENETRIX_SLUG: &str = "sanctae_dei_genetricis_mariae";

/// Dernier jour du Temps de Noël : date effective du Baptême du Seigneur dans
/// le calendrier résolu de la cible, après composition et transferts.
///
/// Le Baptême est reconnu par son slug, jamais par ses propriétés. Il doit
/// apparaître exactement une fois, en janvier : une absence, une multiplicité
/// ou une position hors de janvier est une erreur, sans repli sur la borne
/// dominicale générique (`SeasonBoundaries::epiphania`).
pub(crate) fn christmas_end_doy(resolved: &ResolvedCalendar) -> Result<u16, ForgeError> {
    let doys: Vec<u16> = resolved
        .days
        .iter()
        .flat_map(|(&doy, day)| {
            std::iter::once(&day.primary)
                .chain(&day.secondary_feasts)
                .filter(|f| f.slug == BAPTISMA_DOMINI_SLUG)
                .map(move |_| doy)
        })
        .collect();
    match doys.as_slice() {
        &[doy] if doy < MONTH_STARTS[1] => Ok(doy),
        _ => Err(ForgeError::ChristmasEndInvalid {
            year: resolved.year,
            slug: BAPTISMA_DOMINI_SLUG,
            doys,
        }),
    }
}

/// Période du jour consommée par l'élection (déclassement saisonnier, §3.4).
///
/// La fin du Temps de Noël dépend du calendrier résolu et n'existe donc pas
/// encore pendant les Passes 3 et 4. Elle n'a aucune influence ici : cette
/// borne ne départage que des jours de janvier, où
/// `should_demote_memorial` est faux en `TempusNativitatis` comme en
/// `TempusOrdinarium` (seul le segment de décembre de Noël est privilégié).
/// Le test
/// `demotion_is_blind_to_christmas_end` établit cette indépendance pour toute
/// borne possible, de sorte que la période matérialisée
/// (`period_of(doy, christmas_end_doy(..))`) et celle de l'élection ne
/// peuvent diverger que sur ces deux valeurs.
fn election_period(sb: &SeasonBoundaries, doy: u16) -> CorePeriod {
    sb.period_of(doy, sb.epiphania)
}

// ─── TransferQueue ────────────────────────────────────────────────────────────

/// Entrée de la file générique. Ordre de traitement `(doy_current, slug)` :
/// indépendant des FeastID et de l'ordre d'insertion.
#[derive(Debug, Clone, Eq, PartialEq)]
struct TransferEntry {
    doy_current: u16,
    depth: u8,
    feast: PlacedFeast,
}

impl Ord for TransferEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.doy_current, self.feast.slug.as_str())
            .cmp(&(other.doy_current, other.feast.slug.as_str()))
    }
}
impl PartialOrd for TransferEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

const MAX_TRANSFER_DEPTH: u8 = 7;

/// Profondeur courante d'une célébration évincée en passe 3 : aucune entrée
/// de file n'a encore été consommée. C'est la profondeur des évincées
/// confiées à la file générique en passe 3 (`enqueue(.., 0, ..)`) et celle
/// des insertions rétrogrades (règle déclarée), qui ne sont produites qu'en
/// passe 3.
const PASS3_DEPTH: u8 = 0;

struct TransferQueue {
    pending: BTreeSet<TransferEntry>,
}

impl TransferQueue {
    fn new() -> Self {
        Self {
            pending: BTreeSet::new(),
        }
    }

    fn enqueue(
        &mut self,
        doy_src: u16,
        feast: PlacedFeast,
        depth: u8,
        year: u16,
    ) -> Result<(), ForgeError> {
        if depth > MAX_TRANSFER_DEPTH {
            return Err(ForgeError::TransferFailed {
                slug: feast.slug.clone(),
                origin_doy: feast.origin_doy,
                blocked_at: doy_src,
                year,
            });
        }
        self.pending.insert(TransferEntry {
            doy_current: doy_src,
            depth,
            feast,
        });
        Ok(())
    }

    fn pop_first(&mut self) -> Option<TransferEntry> {
        let e = self.pending.iter().next()?.clone();
        self.pending.remove(&e);
        Some(e)
    }

    fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }
}

// ─── Déclassement saisonnier — §3.4 ─────────────────────────────────────────

/// Mémoire rétrogradée par un jour privilégié : sa préséance passe à 11, sa
/// `nature` reste `Memoria` (le statut de l'occurrence est porté par la
/// disposition).
pub(crate) fn should_demote_memorial(feast: &PlacedFeast, period: CorePeriod, doy: u16) -> bool {
    feast.nature == CoreNature::Memoria && is_privileged_day(period, doy)
}

// ─── Passe 1 : issue de chaque célébration du registre ───────────────────────
//
// La temporalité est historisée : elle est lue sur la tranche `history[]`
// active pour l'année, pas sur `FeastDef`.

/// Issue de la passe 1 pour une célébration et une année. Seule `Candidate`
/// entre dans l'univers soumis à la conservation ; les trois autres issues sont
/// les seules exclusions légitimes. Une donnée inexploitable n'est pas une
/// issue : c'est une erreur.
#[derive(Debug, Clone, Copy)]
enum Pass1<'r> {
    /// Aucune version historique applicable à l'année.
    Inactive,
    /// Date mobile calculée hors de l'année civile.
    OutsideCivilYear,
    /// Date fixe du 29 février en année commune.
    LeapDayAbsent,
    Candidate {
        version: &'r FeastHistoryEntry,
        doy: u16,
    },
}

fn classify<'r>(
    feast: &'r FeastDef,
    anchors: &BTreeMap<String, u16>,
    year: u16,
) -> Result<Pass1<'r>, ForgeError> {
    let Some(version) = feast.active_version_for(year) else {
        return Ok(Pass1::Inactive);
    };
    let Some(temporality) = version.temporality.as_ref() else {
        return Err(ForgeError::MissingTemporality {
            slug: feast.slug.clone(),
            from: version.from,
            to: version.to,
        });
    };
    let anchor_doy = |anchor: &str| {
        anchors
            .get(anchor)
            .copied()
            .ok_or_else(|| ForgeError::UnresolvedAnchor {
                anchor: anchor.to_string(),
            })
    };
    let doy = match temporality {
        RegistryTemporality::Fixed { month, day } => {
            let doy = MONTH_STARTS[*month as usize - 1] + *day as u16 - 1;
            if doy == LEAP_DAY_DOY && !is_leap_year(year) {
                return Ok(Pass1::LeapDayAbsent);
            }
            doy
        }
        RegistryTemporality::Mobile { anchor, offset } => {
            match shift_civil_days(year, anchor_doy(anchor.key())?, *offset)? {
                Some(doy) => doy,
                None => return Ok(Pass1::OutsideCivilYear),
            }
        }
        RegistryTemporality::Ordinal { ordinal } => {
            let adventus = anchor_doy("adventus")?;
            let post_epiphaniam = resolve_tempus_ordinarium_post_epiphaniam(year);
            resolve_tempus_ordinarium_dispatch(year, post_epiphaniam, adventus, *ordinal)
        }
    };
    Ok(Pass1::Candidate { version, doy })
}

fn feast_cycle(version: &FeastHistoryEntry) -> Cycle {
    match version
        .temporality
        .as_ref()
        .expect("temporality absente après merge")
    {
        RegistryTemporality::Fixed { .. } => Cycle::Sanctoral,
        RegistryTemporality::Mobile { .. } | RegistryTemporality::Ordinal { .. } => Cycle::Temporal,
    }
}

// ─── Élection canonique ───────────────────────────────────────────────────────

/// Résultat d'`elect`. Tout candidat d'entrée se retrouve dans exactement un
/// des quatre champs.
#[derive(Debug)]
struct Election {
    primary: PlacedFeast,
    /// Précédence ≥ 6, ordre canonique ascendant.
    secondaries: Vec<PlacedFeast>,
    /// Précédence < 6 hors `Dominica`/`Feria` : à transférer par l'appelant.
    displaced: Vec<PlacedFeast>,
    /// Exception D1 : `Dominica` / `Feria` évincées, à toute préséance. Intentionnellement ni transférées ni secondaires ; seule
    /// exception à l'invariant de conservation. Restituées à l'appelant pour
    /// que la postcondition les compte comme omissions attendues.
    omitted: Vec<PlacedFeast>,
}

/// Élit la célébration principale du jour et répartit les autres candidats.
///
/// Règle de la Notification Prot. 2671/98/L (8 décembre 1998) : deux mémoires
/// obligatoires dont une au moins est en `BothOptional` deviennent toutes deux
/// facultatives. Aucune politique sous la préséance 9. À trois obligatoires ou
/// plus dont une en `BothOptional` : erreur.
fn apply_coincidence_policy(
    candidates: &mut [PlacedFeast],
    year: u16,
    doy: u16,
) -> Result<(), ForgeError> {
    fn obligatory(f: &PlacedFeast) -> bool {
        matches!(f.precedence, 9 | 10)
    }
    let applies = !candidates.iter().any(|f| f.precedence < 9)
        && candidates.iter().any(|f| {
            obligatory(f)
                && f.memorial_coincidence_policy == MemorialCoincidencePolicy::BothOptional
        });
    if !applies {
        return Ok(());
    }
    let count = candidates.iter().filter(|f| obligatory(f)).count();
    if count == 1 {
        return Ok(());
    }
    if count > 2 {
        let mut slugs: Vec<String> = candidates
            .iter()
            .filter(|f| obligatory(f))
            .map(|f| f.slug.clone())
            .collect();
        slugs.sort_unstable();
        return Err(ForgeError::TooManyObligatoryMemorials { year, doy, slugs });
    }
    for feast in candidates.iter_mut().filter(|f| obligatory(f)) {
        if feast.nature != CoreNature::Memoria {
            return Err(ForgeError::CoincidenceOnNonMemorial {
                year,
                doy,
                slug: feast.slug.clone(),
            });
        }
        feast.optionalized_from = Some(feast.precedence);
        feast.precedence = 11;
    }
    Ok(())
}

/// Élit la célébration principale du jour et répartit les autres candidats.
///
/// Précondition : `candidates` est non vide. Garantie par les trois appelants
/// (passe 3 après `is_empty`, passe 4 et insertion rétrograde qui y ajoutent
/// toujours une célébration) ; non vérifiable par le type, d'où le `expect`.
fn elect(
    mut candidates: Vec<PlacedFeast>,
    period: CorePeriod,
    doy: u16,
    year: u16,
) -> Result<Election, ForgeError> {
    // §3.4 — Mutation in-place avant tri canonique. Une réélection repart de la
    // préséance antérieure à l'optionalisation.
    for feast in &mut candidates {
        if let Some(precedence) = feast.optionalized_from.take() {
            feast.precedence = precedence;
        }
        if should_demote_memorial(feast, period, doy) {
            feast.precedence = 11;
        }
    }
    apply_coincidence_policy(&mut candidates, year, doy)?;

    // Tri descendant : le candidat de clé minimale (priorité canonique maximale)
    // se retrouve en queue — extraction via .pop() en O(1) strict, zéro memmove.
    candidates.sort_unstable_by(|a, b| b.key().cmp(&a.key()));
    let primary = candidates.pop().expect("elect: vecteur de candidats vide");

    // Exception D1 (intentionnelle) : un `Dominica` ou une `Feria` qui perd sa
    // place n'est ni transféré ni conservé en secondaire, à toute préséance ;
    // il est restitué dans `omitted`. L'exception ne s'applique à aucune autre
    // nature. `partition` est stable : l'ordre descendant est préservé.
    let (omitted, mut candidates): (Vec<PlacedFeast>, Vec<PlacedFeast>) = candidates
        .into_iter()
        .partition(|f| f.nature == CoreNature::Dominica || f.nature == CoreNature::Feria);

    // Avec tri descendant, secondaires (prec. ≥ 6, clé haute) précèdent les
    // candidats au transfert (prec. 0–5, clé basse). Le prédicat est vrai sur
    // un préfixe contigu (`sort_weight` ADR-012, monotone en précédence).
    let split = candidates.partition_point(|f| f.precedence >= 6);
    let displaced = candidates.split_off(split);

    // Inversion O(n) in-place : restitue l'ordre canonique ascendant
    // (clé minimale en tête) attendu par le sérialiseur .kald.
    candidates.reverse();

    Ok(Election {
        primary,
        secondaries: candidates,
        displaced,
        omitted,
    })
}

// ─── Insertion rétrograde (R-a) ───────────────────────────────────────────────

/// Insère `feast` (profondeur courante `depth`) au jour déjà résolu
/// `doy_dst` et réélit ce jour. Réélection rétrograde : tout perdant de précédence
/// < 6 — l'entrante battue par le primaire existant, ou l'ancien primaire
/// battu par l'entrante — est réinjecté dans la file générique depuis
/// `doy_dst` avec la profondeur `depth + 1`, comme un évincé de la passe 4.
/// Retourne les omissions D1 de la réélection.
fn apply_retrograde_insert(
    days: &mut BTreeMap<u16, ResolvedDay>,
    queue: &mut TransferQueue,
    period: CorePeriod,
    doy_dst: u16,
    depth: u8,
    feast: PlacedFeast,
    year: u16,
) -> Result<Vec<PlacedFeast>, ForgeError> {
    let Some(day) = days.get_mut(&doy_dst) else {
        days.insert(
            doy_dst,
            ResolvedDay {
                primary: feast,
                secondary_feasts: Vec::new(),
            },
        );
        return Ok(Vec::new());
    };
    let mut all = vec![day.primary.clone(), feast];
    all.extend(day.secondary_feasts.clone());
    let election = elect(all, period, doy_dst, year)?;
    day.primary = election.primary;
    day.secondary_feasts = election.secondaries;
    for d in election.displaced {
        queue.enqueue(doy_dst, d, depth + 1, year)?;
    }
    Ok(election.omitted)
}

// ─── Postcondition de conservation ───────────────────────────────────────────

/// Invariant de conservation : tout candidat de l'univers a exactement une
/// issue, soit un placement dans `days` (primaire ou secondaire, à sa date ou à
/// sa destination de transfert), soit une omission D1 (`Dominica` / `Feria`
/// évincée). Aucun slug hors univers n'apparaît dans l'une ou l'autre. En année
/// commune, le slot 59 ne porte aucune célébration.
///
/// `candidates` : `(slug, origin_doy)` de la passe 1 (slugs uniques par année).
/// `omitted` : slugs écartés par l'exception D1, multiplicité conservée.
/// Coût O(n log n) par année, sur des vecteurs de références empruntées.
fn check_conservation(
    year: u16,
    candidates: &mut [(&str, u16)],
    omitted: &mut [&str],
    days: &BTreeMap<u16, ResolvedDay>,
) -> Result<(), ForgeError> {
    if !is_leap_year(year)
        && let Some(day) = days.get(&LEAP_DAY_DOY)
    {
        return Err(ForgeError::LeapSlotOccupied {
            year,
            slug: day.primary.slug.clone(),
        });
    }

    let mut found: Vec<&str> = days
        .values()
        .flat_map(|d| {
            std::iter::once(d.primary.slug.as_str())
                .chain(d.secondary_feasts.iter().map(|f| f.slug.as_str()))
        })
        .collect();
    found.sort_unstable();
    candidates.sort_unstable();
    omitted.sort_unstable();

    // Cardinalité d'un slug dans un vecteur trié.
    fn count(sorted: &[&str], slug: &str) -> usize {
        sorted.partition_point(|s| *s <= slug) - sorted.partition_point(|s| *s < slug)
    }
    let violation = |slug: &str, origin_doy: u16| ForgeError::CelebrationCardinalityViolation {
        slug: slug.to_string(),
        year,
        origin_doy,
        occurrences: count(&found, slug),
        omissions: count(omitted, slug),
    };

    for &(slug, origin_doy) in candidates.iter() {
        if count(&found, slug) + count(omitted, slug) != 1 {
            return Err(violation(slug, origin_doy));
        }
    }
    // Aucune célébration hors univers, placée ou omise.
    if let Some(extra) = found
        .iter()
        .chain(omitted.iter())
        .find(|s| candidates.binary_search_by(|(c, _)| c.cmp(s)).is_err())
    {
        return Err(violation(extra, u16::MAX));
    }
    Ok(())
}

/// Slugs empruntés au registre (durée de vie de `resolve_year`) pour des
/// célébrations omises par l'exception D1.
fn registry_slugs<'r>(
    registry: &'r FeastRegistry,
    feasts: &[PlacedFeast],
) -> impl Iterator<Item = &'r str> {
    feasts
        .iter()
        .filter_map(move |f| registry.get(&f.slug).map(|d| d.slug.as_str()))
}

// ─── resolve_year ─────────────────────────────────────────────────────────────

pub(crate) fn resolve_year(
    canonicalized: CanonicalizedYear,
    registry: &FeastRegistry,
    feast_ids: &FeastIdMap,
) -> Result<ResolvedCalendar, ForgeError> {
    let year = canonicalized.year;
    let is_leap = is_leap_year(year);

    // ── PASSE 1 ───────────────────────────────────────────────────────────────

    // Univers des candidats, formé avant toute insertion : le `match` est
    // exhaustif et la postcondition porte sur cet univers, non sur ce que la
    // suite de la passe aura effectivement placé.
    let mut universe: Vec<(&FeastDef, &FeastHistoryEntry, u16)> = Vec::new();
    for feast_def in registry.iter() {
        match classify(feast_def, &canonicalized.anchors, year)? {
            Pass1::Inactive | Pass1::OutsideCivilYear | Pass1::LeapDayAbsent => {}
            Pass1::Candidate { version, doy } => universe.push((feast_def, version, doy)),
        }
    }
    let mut candidates: Vec<(&str, u16)> = universe
        .iter()
        .map(|&(def, _, doy)| (def.slug.as_str(), doy))
        .collect();

    let mut slots: BTreeMap<u16, Vec<PlacedFeast>> = BTreeMap::new();
    let mut omitted: Vec<&str> = Vec::new();

    for (feast_def, version, doy) in universe {
        let Some(&feast_id) = feast_ids.get(&feast_def.slug) else {
            return Err(ForgeError::MissingFeastId {
                slug: feast_def.slug.clone(),
            });
        };

        let cycle = feast_cycle(version);

        let precedence = version.precedence.ok_or(ForgeError::MissingResolvedField {
            feast_id,
            year,
            doy,
            field: "precedence",
        })?;

        let nature_val = version
            .nature
            .as_ref()
            .ok_or(ForgeError::MissingResolvedField {
                feast_id,
                year,
                doy,
                field: "nature",
            })?;

        let color_val = version
            .color
            .as_ref()
            .ok_or(ForgeError::MissingResolvedField {
                feast_id,
                year,
                doy,
                field: "color",
            })?;

        let class: u8 = feast_def.class.ok_or(ForgeError::MissingResolvedField {
            feast_id,
            year,
            doy,
            field: "class",
        })? as u8;

        slots.entry(doy).or_default().push(PlacedFeast {
            slug: feast_def.slug.clone(),
            feast_id,
            specificity: version.specificity,
            origin_doy: doy,
            precedence,
            class,
            nature: nature_to_core(nature_val),
            color: color_to_core(color_val),
            has_vigil_mass: version.has_vigil_mass,
            cycle,
            disposition: Disposition::Celebranda,
            memorial_coincidence_policy: version.memorial_coincidence_policy,
            optionalized_from: None,
        });
    }

    // ── PASSE 2 ───────────────────────────────────────────────────────────────

    for (&doy, candidates) in slots.iter_mut() {
        // V7a : TriduumSacrum (0) et SollemnitatesMaiores (1) — uniques par construction.
        {
            let very_high: Vec<_> = candidates.iter().filter(|f| f.precedence <= 1).collect();
            if very_high.len() >= 2 {
                return Err(ForgeError::SolemnityCollision {
                    slug_a: very_high[0].slug.clone(),
                    slug_b: very_high[1].slug.clone(),
                    precedence: very_high[0].precedence,
                    doy,
                    year,
                });
            }
        }

        // V7b : SollemnitatesGenerales (2) et SollemnitatesPropria (3).
        // Collision si et seulement si même précédence exacte, même classe et
        // même source effective (même spécificité ; dans une année, position
        // et source sont en bijection). Toute autre différence est ordonnée
        // par la hiérarchie precedence → class → specificity.
        {
            let solemn: Vec<_> = candidates
                .iter()
                .filter(|f| f.precedence >= 2 && f.precedence <= 3)
                .collect();
            for i in 0..solemn.len() {
                for j in (i + 1)..solemn.len() {
                    if solemn[i].precedence == solemn[j].precedence
                        && solemn[i].class == solemn[j].class
                        && solemn[i].specificity == solemn[j].specificity
                    {
                        return Err(ForgeError::SolemnityCollision {
                            slug_a: solemn[i].slug.clone(),
                            slug_b: solemn[j].slug.clone(),
                            precedence: solemn[i].precedence,
                            doy,
                            year,
                        });
                    }
                }
            }
        }

        // Aucun filtre préalable par spécificité. Les surcharges d'une même
        // célébration sont fusionnées en amont (registre effectif) ; des
        // célébrations distinctes passent toutes par le classement général
        // puis `elect`.
    }

    // ── PASSE 3 ───────────────────────────────────────────────────────────────

    let mut resolved_days: BTreeMap<u16, ResolvedDay> = BTreeMap::new();
    let mut transfer_queue = TransferQueue::new();
    let mut pending_inserts: BTreeMap<u16, Vec<PlacedFeast>> = BTreeMap::new();
    // `(doy_dst, profondeur courante, célébration)`.
    let mut retrograde_inserts: Vec<(u16, u8, PlacedFeast)> = Vec::new();

    for doy in 0u16..=365u16 {
        let mut candidates: Vec<PlacedFeast> = slots.remove(&doy).unwrap_or_default();
        if let Some(fwd) = pending_inserts.remove(&doy) {
            candidates.extend(fwd);
        }
        if candidates.is_empty() {
            continue;
        }

        let period = election_period(&canonicalized.season_boundaries, doy);
        let Election {
            primary,
            secondaries: secondary_feasts,
            displaced: to_transfer,
            omitted: dropped,
        } = elect(candidates, period, doy, year)?;
        omitted.extend(registry_slugs(registry, &dropped));

        for feast in to_transfer {
            let active_rule = registry
                .get(&feast.slug)
                .and_then(|def| def.active_version_for(year))
                .and_then(|ver| {
                    ver.transfers
                        .iter()
                        .find(|t| t.collides.iter().any(|c| c == &primary.slug))
                });

            if let Some(rule) = active_rule {
                let matched_collides = rule
                    .collides
                    .iter()
                    .find(|c| *c == &primary.slug)
                    .cloned()
                    .unwrap();
                let pre_key = (feast.slug.clone(), matched_collides);
                let out_of_year = || ForgeError::TransferDestinationOutOfYear {
                    slug: feast.slug.clone(),
                    year,
                    origin_doy: feast.origin_doy,
                    collision_doy: doy,
                    target: rule.target.clone(),
                };
                if let Some(&pre_resolved) = canonicalized.pre_resolved_transfers.get(&pre_key) {
                    let doy_dst = pre_resolved.ok_or_else(out_of_year)?;
                    if doy_dst <= doy {
                        retrograde_inserts.push((doy_dst, PASS3_DEPTH, feast));
                    } else {
                        pending_inserts.entry(doy_dst).or_default().push(feast);
                    }
                    continue;
                }

                let doy_dst: u16 = match &rule.target {
                    TransferTarget::Offset(n) => {
                        shift_civil_days(year, doy, *n)?.ok_or_else(out_of_year)?
                    }
                    TransferTarget::Date { month, day } => {
                        let doy_dst = MONTH_STARTS[*month as usize - 1] + *day as u16 - 1;
                        // Cible explicite au 29 février : aucun report implicite.
                        if doy_dst == LEAP_DAY_DOY && !is_leap {
                            return Err(ForgeError::TransferTargetLeapDayAbsent {
                                slug: feast.slug.clone(),
                                year,
                                origin_doy: feast.origin_doy,
                                collision_doy: doy,
                                target: rule.target.clone(),
                            });
                        }
                        doy_dst
                    }
                    TransferTarget::Mobile { .. } => {
                        transfer_queue.enqueue(doy, feast, PASS3_DEPTH, year)?;
                        continue;
                    }
                };

                if doy_dst <= doy {
                    retrograde_inserts.push((doy_dst, PASS3_DEPTH, feast));
                } else {
                    pending_inserts.entry(doy_dst).or_default().push(feast);
                }
            } else {
                transfer_queue.enqueue(doy, feast, PASS3_DEPTH, year)?;
            }
        }

        resolved_days.insert(
            doy,
            ResolvedDay {
                primary,
                secondary_feasts,
            },
        );
    }

    // Ordre `(doy_dst, slug)` : indépendant des FeastID et de l'ordre
    // d'insertion.
    retrograde_inserts.sort_unstable_by(|(da, _, fa), (db, _, fb)| {
        (*da, fa.slug.as_str()).cmp(&(*db, fb.slug.as_str()))
    });
    for (doy_dst, depth, feast) in retrograde_inserts {
        let period = election_period(&canonicalized.season_boundaries, doy_dst);
        let dropped = apply_retrograde_insert(
            &mut resolved_days,
            &mut transfer_queue,
            period,
            doy_dst,
            depth,
            feast,
            year,
        )?;
        omitted.extend(registry_slugs(registry, &dropped));
    }

    // ── PASSE 4 ───────────────────────────────────────────────────────────────

    while let Some(entry) = transfer_queue.pop_first() {
        let TransferEntry {
            doy_current,
            feast,
            depth,
            ..
        } = entry;
        let mut placed = false;

        // Sept jours civils après `doy_current`, sans franchir le 31 décembre.
        for step in 1..=7 {
            let Some(doy_dst) = shift_civil_days(year, doy_current, step)? else {
                break;
            };
            let slot_free = match resolved_days.get(&doy_dst) {
                Some(day) => day.primary.precedence > feast.precedence,
                None => true,
            };
            if !slot_free {
                continue;
            }

            let period = election_period(&canonicalized.season_boundaries, doy_dst);
            let mut all = vec![feast.clone()];
            if let Some(existing) = resolved_days.remove(&doy_dst) {
                all.push(existing.primary);
                all.extend(existing.secondary_feasts);
            }
            let election = elect(all, period, doy_dst, year)?;
            for d in election.displaced {
                transfer_queue.enqueue(doy_dst, d, depth + 1, year)?;
            }
            omitted.extend(registry_slugs(registry, &election.omitted));
            resolved_days.insert(
                doy_dst,
                ResolvedDay {
                    primary: election.primary,
                    secondary_feasts: election.secondaries,
                },
            );
            placed = true;
            break;
        }

        if !placed {
            return Err(ForgeError::TransferFailed {
                slug: feast.slug.clone(),
                origin_doy: feast.origin_doy,
                blocked_at: doy_current,
                year,
            });
        }
    }

    debug_assert!(
        transfer_queue.is_empty(),
        "TransferQueue non vide après Passe 4"
    );

    // ── Postcondition de conservation ───────────────────────────────
    //
    // Après consommation de toutes les insertions et de la file. Détecte les
    // pertes silencieuses (insertion non consommée, réélection) et les
    // duplications. `TransferFailed` reste une erreur distincte, levée plus
    // tôt.
    check_conservation(year, &mut candidates, &mut omitted, &resolved_days)?;

    // ── PASSE 5 ───────────────────────────────────────────────────────────────
    //
    // Les jours sans fête (DOY 59 bissextile inclus) restent absents de
    // `resolved_days`. `generate_year` les matérialise comme slots padding
    // portant `LiturgicalPeriod` et `liturgical_week` — sans entrée Registre.

    for (&doy, day) in &resolved_days {
        if let Some(&expected_id) = feast_ids.get(&day.primary.slug)
            && expected_id != day.primary.feast_id
        {
            return Err(ForgeError::FeastIDMutated {
                slug: day.primary.slug.clone(),
                expected_id,
                found_id: day.primary.feast_id,
                doy,
                year,
            });
        }
    }

    Ok(ResolvedCalendar {
        year,
        days: resolved_days,
    })
}

// ─── Tests ────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    /// Élection attendue sans erreur.
    fn elect(candidates: Vec<PlacedFeast>, period: CorePeriod, doy: u16) -> Election {
        super::elect(candidates, period, doy, 2025).unwrap()
    }

    /// Correspondance exhaustive et injective vers le Core ; valeurs binaires
    /// inchangées (0–5), aucune dégradation silencieuse.
    #[test]
    fn color_to_core_is_exact_and_injective() {
        use crate::registry::Color as R;
        let table = [
            (R::Albus, CoreColor::Albus, 0u8),
            (R::Rubeus, CoreColor::Rubeus, 1),
            (R::Viridis, CoreColor::Viridis, 2),
            (R::Violaceus, CoreColor::Violaceus, 3),
            (R::Rosaceus, CoreColor::Rosaceus, 4),
            (R::Niger, CoreColor::Niger, 5),
        ];
        let mut seen = std::collections::BTreeSet::new();
        for (internal, core, bits) in table {
            assert_eq!(color_to_core(&internal), core);
            assert_eq!(color_to_core(&internal) as u8, bits);
            assert!(seen.insert(bits));
        }
        assert_eq!(seen.len(), 6);
    }
    use crate::canonicalization::MONTH_STARTS;

    /// Construit une PlacedFeast de nature Memoria avec la precedence donnée.
    /// Zéro-allocation hors du String du slug.
    fn make_memoria(slug: &str, feast_id: u16, precedence: u8) -> PlacedFeast {
        PlacedFeast {
            slug: slug.to_string(),
            feast_id,
            specificity: 0,
            origin_doy: 0,
            precedence,
            class: 0,
            nature: CoreNature::Memoria,
            color: CoreColor::Albus,
            has_vigil_mass: false,
            cycle: Cycle::Sanctoral,
            disposition: Disposition::Celebranda,
            memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
            optionalized_from: None,
        }
    }

    // ── Avent tardif — borne basse : 14 déc. hors plage → pas de mutation ────

    /// Saint Jean de la Croix (14 déc.) est AVANT la plage 17–24 déc.
    /// Invariant : aucune mutation de precedence ni de nature.
    #[test]
    fn test_adventus_tardivus_boundary_ioannis_a_cruce() {
        // DOY = MONTH_STARTS[11] + 14 - 1 — identique bissextile et non-bissextile.
        // DOY 59 absent en non-bissextile ; les autres slots ne sont pas décalés.
        let doy_dec_14 = MONTH_STARTS[11] + 14 - 1;

        let ioannis = make_memoria("ioannis_a_cruce", 1, 9);
        let primary = elect(vec![ioannis], CorePeriod::TempusAdventus, doy_dec_14).primary;

        assert_eq!(
            primary.precedence, 9u8,
            "Invariant brisé : precedence dégradée hors de la plage 17–24 déc."
        );
        assert_eq!(
            primary.nature,
            CoreNature::Memoria,
            "Invariant brisé : nature mutée en Commemoratio hors de la plage 17–24 déc."
        );
    }

    // ── Avent tardif — borne haute : 17 déc. inclus → mutation obligatoire ───

    /// Premier jour de la plage canonique : doit déclencher le déclassement.
    #[test]
    fn test_adventus_tardivus_dec17_demoted() {
        let doy_dec_17 = MONTH_STARTS[11] + 17 - 1; // borne inférieure inclusive
        let feast = make_memoria("o_sapientia", 2, 9);
        let primary = elect(vec![feast], CorePeriod::TempusAdventus, doy_dec_17).primary;

        assert_eq!(
            primary.precedence, 11u8,
            "Invariant brisé : precedence non mutée à 11 au 17 déc."
        );
        assert_eq!(primary.nature, CoreNature::Memoria);
    }

    // ── Octave de Noël — bornes ──────────────────────────────────────────────

    /// Du 25 au 31 décembre : déclassement ; en janvier, aucun.
    #[test]
    fn test_nativitas_octave_demotion_bounds() {
        let demoted = |doy| {
            let feast = make_memoria("thomae_becket", 5, 9);
            let primary = elect(vec![feast], CorePeriod::TempusNativitatis, doy).primary;
            assert_eq!(primary.nature, CoreNature::Memoria);
            primary.precedence == 11
        };
        for day in 25..=31 {
            assert!(demoted(MONTH_STARTS[11] + day - 1), "{day} décembre");
        }
        for doy in 0..=12 {
            assert!(!demoted(doy), "slot {doy}");
        }
    }

    // ── Carême — déclassement MemoriaeObligatoriaGenerales (prec. 9) ─────────

    /// Perpétue et Félicité (7 mars, TempusQuadragesimae).
    /// Invariant : precedence → 11, nature conservée.
    #[test]
    fn test_quadragesimae_demotion_perpetua_et_felicitas() {
        // DOY = MONTH_STARTS[2] + 7 - 1 = 66. Pas de correction bissextile.
        let doy_mar_7 = MONTH_STARTS[2] + 7 - 1;
        let perpetua = make_memoria("perpetua_et_felicitas", 3, 9);
        let primary = elect(vec![perpetua], CorePeriod::TempusQuadragesimae, doy_mar_7).primary;

        assert_eq!(
            primary.precedence, 11u8,
            "Invariant brisé : precedence non dégradée à 11 (MemoriaeAdLibitum) en Carême."
        );
        assert_eq!(primary.nature, CoreNature::Memoria);
    }

    // ── Carême — déclassement MemoriaeObligatoriaePropria (prec. 10) ─────────

    /// Même règle pour les mémoires propres : prec. 10 → 11.
    #[test]
    fn test_quadragesimae_demotion_propria() {
        let doy_mar_7 = MONTH_STARTS[2] + 7 - 1;
        let feast = make_memoria("test_propria", 4, 10);
        let primary = elect(vec![feast], CorePeriod::TempusQuadragesimae, doy_mar_7).primary;

        assert_eq!(
            primary.precedence, 11u8,
            "Invariant brisé : MemoriaeObligatoriaePropria non dégradée en Carême."
        );
        assert_eq!(primary.nature, CoreNature::Memoria);
    }

    // ── Carême — Déclassement des MemoriaeAdLibitum (prec. 11) ───────────────

    /// Une mémoire facultative (11) en Carême reste une `Memoria` à 11.
    #[test]
    fn test_ad_libitum_stays_memoria_in_lnt() {
        let doy_mar_7 = MONTH_STARTS[2] + 7 - 1;
        let feast = make_memoria("test_ad_libitum", 5, 11);
        let primary = elect(vec![feast], CorePeriod::TempusQuadragesimae, doy_mar_7).primary;

        assert_eq!(
            primary.precedence, 11u8,
            "Invariant : la précédence d'une mémoire facultative reste fixée à 11."
        );
        assert_eq!(primary.nature, CoreNature::Memoria);
    }

    // ─── Exception D1 étendue ────────────────────────────────────────────────

    /// Un `Dominica` ou une `Feria` évincé est omis à toute préséance.
    #[test]
    fn evicted_sunday_or_feria_is_omitted_at_any_precedence() {
        for nature in [CoreNature::Dominica, CoreNature::Feria] {
            for precedence in [1u8, 5, 8, 12] {
                let mut loser = make_memoria("perdant", 2, precedence);
                loser.nature = nature;
                let winner = make_memoria("gagnant", 1, 0);
                let e = elect(vec![loser, winner], CorePeriod::TempusOrdinarium, 200);
                assert_eq!(e.primary.slug, "gagnant");
                assert!(e.secondaries.is_empty() && e.displaced.is_empty());
                assert_eq!(e.omitted.len(), 1, "{nature:?} {precedence}");
            }
        }
    }

    // ─── Politique de coïncidence des mémoires ───────────────────────────────

    fn obligatory(slug: &str, precedence: u8, class: u8, policy: bool) -> PlacedFeast {
        let mut f = make_memoria(slug, 1, precedence);
        f.class = class;
        if policy {
            f.memorial_coincidence_policy = MemorialCoincidencePolicy::BothOptional;
        }
        f
    }

    fn run(c: Vec<PlacedFeast>) -> Result<Election, ForgeError> {
        super::elect(c, CorePeriod::TempusOrdinarium, 178, 2003)
    }

    fn precedences(e: &Election) -> Vec<(&str, u8)> {
        std::iter::once(&e.primary)
            .chain(&e.secondaries)
            .map(|f| (f.slug.as_str(), f.precedence))
            .collect()
    }

    /// A + O et A + A : les deux passent à 11, le tri reste celui des classes.
    #[test]
    fn both_optional_lowers_the_two_obligatory_memorials() {
        for other in [false, true] {
            let e = run(vec![
                obligatory("irenaei", 9, 2, other),
                obligatory("cor", 10, 1, true),
            ])
            .unwrap();
            assert_eq!(precedences(&e), [("cor", 11), ("irenaei", 11)]);
        }
    }

    /// O + O : préséances d'origine ; A + facultative : rien ; A facultative :
    /// sans effet (avant 1996).
    #[test]
    fn policy_is_inert_outside_two_obligatory_memorials() {
        let e = run(vec![
            obligatory("a", 9, 2, false),
            obligatory("b", 9, 1, false),
        ])
        .unwrap();
        assert_eq!(precedences(&e), [("b", 9), ("a", 9)]);
        let e = run(vec![
            obligatory("a", 10, 1, true),
            obligatory("b", 11, 2, false),
        ])
        .unwrap();
        assert_eq!(precedences(&e), [("a", 10), ("b", 11)]);
        let e = run(vec![
            obligatory("a", 11, 1, true),
            obligatory("b", 9, 2, false),
        ])
        .unwrap();
        assert_eq!(precedences(&e), [("b", 9), ("a", 11)]);
    }

    /// Un candidat de préséance inférieure à 9 court-circuite la règle.
    #[test]
    fn policy_is_skipped_below_precedence_nine() {
        let e = run(vec![
            obligatory("a", 10, 1, true),
            obligatory("b", 9, 2, false),
            obligatory("festum", 6, 2, false),
        ])
        .unwrap();
        assert_eq!(precedences(&e), [("festum", 6), ("b", 9), ("a", 10)]);
    }

    /// Trois obligatoires : erreur seulement si un membre est en `BothOptional`.
    #[test]
    fn three_obligatory_memorials_fail_only_with_a_policy() {
        let three = |policy| {
            run(vec![
                obligatory("c", 10, 2, false),
                obligatory("a", 10, 1, policy),
                obligatory("b", 10, 2, false),
            ])
        };
        assert!(three(false).is_ok());
        assert!(matches!(
            three(true),
            Err(ForgeError::TooManyObligatoryMemorials { year: 2003, doy: 178, ref slugs })
                if slugs == &["a", "b", "c"]
        ));
    }

    /// La préséance domine la classe : une mémoire générale (9) l'emporte sur
    /// une mémoire propre (10) même mariale.
    #[test]
    fn general_memorial_outranks_a_proper_marian_memorial() {
        let e = run(vec![
            obligatory("virgo_propria", 10, 1, false),
            obligatory("sanctus_generalis", 9, 2, false),
        ])
        .unwrap();
        assert_eq!(
            precedences(&e),
            [("sanctus_generalis", 9), ("virgo_propria", 10)]
        );
    }

    /// Réélection : la préséance antérieure est restaurée avant réévaluation.
    #[test]
    fn re_election_restores_the_precedence_before_optionalisation() {
        let first = run(vec![
            obligatory("a", 10, 1, true),
            obligatory("b", 9, 2, false),
        ])
        .unwrap();
        let mut again: Vec<PlacedFeast> = first.secondaries;
        again.push(first.primary);
        again.push(obligatory("festum", 6, 2, false));
        let e = run(again).unwrap();
        assert_eq!(precedences(&e), [("festum", 6), ("b", 9), ("a", 10)]);
    }

    // ─── Transferts Rétrogrades (Offset i32) ─────────────────────────────────

    #[test]
    fn test_backward_transfer_passe_3() {
        use crate::canonicalization::{CanonicalizedYear, SeasonBoundaries};
        use crate::registry::{
            FeastDef, FeastHistoryEntry, Temporality, TransferDef, TransferTarget,
        };
        use std::collections::BTreeMap;

        // 1. Initialisation du Registre
        let mut registry = crate::registry::FeastRegistry::new();

        // Cible (Sacré-Cœur) : DOY fixe = 175
        let sc_history = FeastHistoryEntry {
            from: 0,
            to: u16::MAX,
            temporality: Some(Temporality::Fixed { month: 6, day: 24 }),
            precedence: Some(3),
            nature: Some(crate::registry::Nature::Sollemnitas),
            color: Some(crate::registry::Color::Albus),
            has_vigil_mass: false,
            transfers: Vec::new(), // Zéro-allocation à l'initialisation
            specificity: 0,
            memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
        };

        // 2. Assemblage de l'entité avec ses métadonnées
        let sc_def = FeastDef {
            slug: "sacratissimi_cordis_iesu".to_string(), // Identifiant textuel
            class: Some(crate::registry::LiturgicalClass::Dominus),
            history: vec![sc_history],
        };
        registry.insert(sc_def);

        // Source évincée (Jean-Baptiste) : DOY fixe = 175, Transfert = -1
        let jb_history = FeastHistoryEntry {
            from: 0,
            to: u16::MAX,
            temporality: Some(Temporality::Fixed { month: 6, day: 24 }),
            precedence: Some(3),
            nature: Some(crate::registry::Nature::Sollemnitas),
            color: Some(crate::registry::Color::Albus),
            has_vigil_mass: false,
            transfers: vec![TransferDef {
                collides: vec!["sacratissimi_cordis_iesu".to_string()],
                target: TransferTarget::Offset(-1),
            }],
            specificity: 0,
            memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
        };

        // 2. Assemblage de l'entité avec ses métadonnées
        let jb_def = FeastDef {
            slug: "nativitas_ioannis_baptistae".to_string(),
            class: Some(crate::registry::LiturgicalClass::Sanctus),
            history: vec![jb_history],
        };
        registry.insert(jb_def);

        // 2. Mocking CanonicalizedYear et FeastIdMap
        let canonicalized = CanonicalizedYear {
            year: 2022,
            anchors: BTreeMap::new(),
            pre_resolved_transfers: BTreeMap::new(),
            season_boundaries: SeasonBoundaries::compute(2022),
        };

        let mut feast_ids = BTreeMap::new();
        feast_ids.insert("sacratissimi_cordis_iesu".to_string(), 101);
        feast_ids.insert("nativitas_ioannis_baptistae".to_string(), 102);

        // 3. Exécution de la fonction cible
        let result = crate::resolution::resolve_year(canonicalized, &registry, &feast_ids)
            .expect("La résolution AOT doit réussir sans erreur de bornes");

        // 4. Assertions (Passe 3 : validation du vecteur retrograde_inserts)
        let day_174 = result
            .days
            .get(&174)
            .expect("DOY 174 (23 juin) doit être instancié");
        assert_eq!(
            day_174.primary.slug, "nativitas_ioannis_baptistae",
            "Invariant brisé : Jean-Baptiste n'a pas été inséré rétrogradement au DOY 174"
        );

        let day_175 = result
            .days
            .get(&175)
            .expect("DOY 175 (24 juin) doit être instancié");
        assert_eq!(
            day_175.primary.slug, "sacratissimi_cordis_iesu",
            "Invariant brisé : Le Sacré-Cœur doit dominer le DOY 175"
        );
    }

    // ═════════════════════════════════════════════════════════════════════════
    // Hiérarchie precedence → class → specificity → slug, absence de filtre
    // par spécificité (préséances 2–3, même classe), V7b, indépendance FeastID.
    // ═════════════════════════════════════════════════════════════════════════
    mod lot3d {
        use super::super::*;

        fn elect(candidates: Vec<PlacedFeast>, period: CorePeriod, doy: u16) -> Election {
            super::super::elect(candidates, period, doy, 2025).unwrap()
        }
        use crate::canonicalization::canonicalize_year;
        use crate::registry::{
            Color, FeastDef, FeastHistoryEntry, FeastRegistry, LiturgicalClass, MobileAnchor,
            Nature, Temporality, TransferAnchor, TransferDef, TransferTarget,
        };

        const YEAR: u16 = 2025; // Pâques le 20 avril.

        /// Pseudo-DOY d'une date fixe.
        fn doy(month: u8, day: u8) -> u16 {
            MONTH_STARTS[month as usize - 1] + day as u16 - 1
        }

        /// Fête synthétique ; `prec` en précédence interne, `spec` en
        /// position dans la chaîne effective.
        fn feast(
            slug: &str,
            t: Temporality,
            prec: u8,
            class: LiturgicalClass,
            nature: Nature,
            spec: usize,
        ) -> FeastDef {
            FeastDef {
                slug: slug.to_string(),
                class: Some(class),
                history: vec![FeastHistoryEntry {
                    from: 1969,
                    to: 2399,
                    temporality: Some(t),
                    precedence: Some(prec),
                    nature: Some(nature),
                    color: Some(Color::Albus),
                    has_vigil_mass: false,
                    transfers: Vec::new(),
                    specificity: spec,
                    memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
                }],
            }
        }

        fn fixed(month: u8, day: u8) -> Temporality {
            Temporality::Fixed { month, day }
        }

        fn registry(defs: &[FeastDef]) -> FeastRegistry {
            let mut r = FeastRegistry::new();
            for d in defs {
                r.insert(d.clone());
            }
            r
        }

        /// IDs séquentiels dans l'ordre des slugs (valeurs arbitraires).
        fn ids_sequential(reg: &FeastRegistry) -> FeastIdMap {
            reg.iter()
                .enumerate()
                .map(|(i, f)| (f.slug.clone(), 0x0100 + i as u16))
                .collect()
        }

        fn resolve(reg: &FeastRegistry) -> Result<ResolvedCalendar, ForgeError> {
            let ids = ids_sequential(reg);
            resolve_year(canonicalize_year(YEAR, reg)?, reg, &ids)
        }

        /// Résultat normalisé par slug : DOY → (primaire, secondaires ordonnées),
        /// sans FeastID. L'égalité de deux vues implique l'égalité des
        /// transferts (dates finales).
        type View = BTreeMap<u16, (String, Vec<String>)>;
        fn view(cal: &ResolvedCalendar) -> View {
            cal.days
                .iter()
                .map(|(d, day)| {
                    (
                        *d,
                        (
                            day.primary.slug.clone(),
                            day.secondary_feasts
                                .iter()
                                .map(|f| f.slug.clone())
                                .collect(),
                        ),
                    )
                })
                .collect()
        }

        fn primary_at(cal: &ResolvedCalendar, d: u16) -> &str {
            &cal.days[&d].primary.slug
        }
        fn secondaries_at(cal: &ResolvedCalendar, d: u16) -> Vec<&str> {
            cal.days[&d]
                .secondary_feasts
                .iter()
                .map(|f| f.slug.as_str())
                .collect()
        }
        /// Tous les DOY où le slug apparaît (primaire ou secondaire).
        fn days_of(cal: &ResolvedCalendar, slug: &str) -> Vec<u16> {
            cal.days
                .iter()
                .filter(|(_, day)| {
                    day.primary.slug == slug || day.secondary_feasts.iter().any(|f| f.slug == slug)
                })
                .map(|(d, _)| *d)
                .collect()
        }

        use LiturgicalClass::{Dominus, Proprium, Sanctus};
        use Nature::{Dominica, Festum, Memoria, Sollemnitas};

        // ── 8.1 Clé et P2 ──────────────────────────────────────────────────────

        #[test]
        fn sort_weight_adr_012_values() {
            // Table ADR-012 §5 (précédence interne, classe).
            assert_eq!(sort_weight(0, 0), 0x00);
            assert_eq!(sort_weight(2, 0), 0x08);
            assert_eq!(sort_weight(2, 1), 0x09);
            assert_eq!(sort_weight(2, 2), 0x0A);
            assert_eq!(sort_weight(5, 0), 0x14);
            assert_eq!(sort_weight(15, 3), 63, "6 bits, tient dans u8");
        }

        #[test]
        fn sort_weight_order_equivalent_exhaustive() {
            let old = |p: u8, c: u8| (p as u16) * 256 + c as u16;
            let domain: Vec<(u8, u8)> = (0u8..=15)
                .flat_map(|p| (0u8..=3).map(move |c| (p, c)))
                .collect();
            let mut seen = std::collections::BTreeSet::new();
            for &(p1, c1) in &domain {
                assert!(seen.insert(sort_weight(p1, c1)), "formule injective");
                for &(p2, c2) in &domain {
                    assert_eq!(
                        sort_weight(p1, c1).cmp(&sort_weight(p2, c2)),
                        old(p1, c1).cmp(&old(p2, c2)),
                        "({p1},{c1}) vs ({p2},{c2})"
                    );
                }
            }
            assert_eq!(seen.len(), 64);
        }

        // ── 8.2 Mécanisme A — classement général ───────────────────────────────

        /// `dominus > virgo > sanctus > proprium` à précédence égale. Slugs et
        /// spécificités sont inversés pour que seule la classe départage.
        #[test]
        fn class_order_dominus_virgo_sanctus_proprium() {
            let ranked = [
                ("d", Dominus, 0usize),
                ("c", LiturgicalClass::Virgo, 1),
                ("b", Sanctus, 2),
                ("a", Proprium, 3),
            ];
            for (i, (high, high_class, high_spec)) in ranked.iter().enumerate() {
                for (low, low_class, low_spec) in &ranked[i + 1..] {
                    let reg = registry(&[
                        feast(low, fixed(7, 10), 9, *low_class, Memoria, *low_spec),
                        feast(high, fixed(7, 10), 9, *high_class, Memoria, *high_spec),
                    ]);
                    let cal = resolve(&reg).unwrap();
                    assert_eq!(primary_at(&cal, doy(7, 10)), *high, "{high} > {low}");
                    assert_eq!(secondaries_at(&cal, doy(7, 10)), vec![*low]);
                }
            }
        }

        /// À classe identique, la classe ne départage pas : le slug tranche.
        #[test]
        fn equal_class_falls_through_to_next_criteria() {
            for class in [Dominus, LiturgicalClass::Virgo, Sanctus, Proprium] {
                let reg = registry(&[
                    feast("z", fixed(7, 10), 9, class, Memoria, 1),
                    feast("a", fixed(7, 10), 9, class, Memoria, 1),
                ]);
                let cal = resolve(&reg).unwrap();
                assert_eq!(primary_at(&cal, doy(7, 10)), "a", "{class:?}");
            }
        }

        #[test]
        fn precedence_dominates_class() {
            // Précédence 2 en `proprium` contre précédence 3 en `dominus`.
            let d = doy(7, 10);
            let reg = registry(&[
                feast("a_p3_dominus", fixed(7, 10), 3, Dominus, Sollemnitas, 0),
                feast("z_p2_proprium", fixed(7, 10), 2, Proprium, Sollemnitas, 0),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "z_p2_proprium");
            let moved = days_of(&cal, "a_p3_dominus");
            assert_eq!(moved.len(), 1);
            assert_ne!(moved[0], d, "perdant transféré (elect), pas exclu");
        }

        #[test]
        fn precedence_dominates_specificity() {
            // Générale de précédence 2 contre locale plus spécifique de 3.
            let d = doy(7, 10);
            let reg = registry(&[
                feast("general_p2", fixed(7, 10), 2, Sanctus, Sollemnitas, 0),
                feast("local_p3", fixed(7, 10), 3, Sanctus, Sollemnitas, 2),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "general_p2");
            assert_eq!(days_of(&cal, "local_p3").len(), 1, "transférée, pas exclue");
        }

        #[test]
        fn class_dominates_specificity_at_equal_precedence() {
            // Même précédence ; la générale a la classe la plus prioritaire,
            // la locale une classe moindre mais une spécificité supérieure.
            for (prec, nature) in [(3u8, Sollemnitas), (4, Festum)] {
                let d = doy(7, 10);
                let reg = registry(&[
                    feast(
                        "general_dominus",
                        fixed(7, 10),
                        prec,
                        Dominus,
                        nature.clone(),
                        0,
                    ),
                    feast(
                        "local_sanctus",
                        fixed(7, 10),
                        prec,
                        Sanctus,
                        nature.clone(),
                        2,
                    ),
                ]);
                let cal = resolve(&reg).unwrap();
                assert_eq!(primary_at(&cal, d), "general_dominus", "précédence {prec}");
                let moved = days_of(&cal, "local_sanctus");
                assert_eq!(moved.len(), 1, "précédence {prec} : transférée, pas exclue");
                assert_ne!(moved[0], d);
            }
        }

        /// Précédence 4 : à classe égale, la plus spécifique gagne ; la
        /// perdante est **transférée** (elect, précédence ≤ 5).
        #[test]
        fn specificity_orders_above_precedence_3_transfer_at_4() {
            let d = doy(7, 10);
            let reg = registry(&[
                feast("a_general", fixed(7, 10), 4, Sanctus, Festum, 0),
                feast("z_local", fixed(7, 10), 4, Sanctus, Festum, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "z_local", "spécificité avant slug");
            assert!(secondaries_at(&cal, d).is_empty());
            let moved = days_of(&cal, "a_general");
            assert_eq!(moved.len(), 1);
            assert!(moved[0] > d, "transférée vers un jour ultérieur");
        }

        /// Précédence 9 : à classe égale, la plus spécifique gagne ; la
        /// perdante devient **secondaire** (elect, précédence ≥ 6).
        #[test]
        fn specificity_orders_above_precedence_3_secondary_at_9() {
            let d = doy(7, 10);
            let reg = registry(&[
                feast("a_general", fixed(7, 10), 9, Sanctus, Memoria, 0),
                feast("z_local", fixed(7, 10), 9, Sanctus, Memoria, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "z_local", "spécificité avant slug");
            assert_eq!(secondaries_at(&cal, d), vec!["a_general"]);
            assert_eq!(
                days_of(&cal, "a_general"),
                vec![d],
                "ni transfert ni exclusion"
            );
        }

        #[test]
        fn specificity_orders_secondaries() {
            // Primaire de précédence 2 ; deux mémoires égales en précédence et
            // classe : la plus spécifique d'abord, malgré l'ordre des slugs.
            let d = doy(7, 10);
            let reg = registry(&[
                feast("p", fixed(7, 10), 2, Dominus, Sollemnitas, 0),
                feast("a_general", fixed(7, 10), 9, Sanctus, Memoria, 0),
                feast("z_local", fixed(7, 10), 9, Sanctus, Memoria, 2),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "p");
            assert_eq!(secondaries_at(&cal, d), vec!["z_local", "a_general"]);
        }

        #[test]
        fn slug_decides_last() {
            let d = doy(7, 10);
            let reg = registry(&[
                feast("p", fixed(7, 10), 2, Dominus, Sollemnitas, 0),
                feast("c", fixed(7, 10), 9, Sanctus, Memoria, 1),
                feast("b", fixed(7, 10), 9, Sanctus, Memoria, 1),
                feast("a", fixed(7, 10), 10, Sanctus, Memoria, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(secondaries_at(&cal, d), vec!["b", "c", "a"]);

            let reg = registry(&[
                feast("y", fixed(7, 11), 9, Sanctus, Memoria, 1),
                feast("x", fixed(7, 11), 9, Sanctus, Memoria, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 11)), "x");
            assert_eq!(secondaries_at(&cal, doy(7, 11)), vec!["y"]);
        }

        /// Les ré-élections (insertion rétrograde, Passe 4) appliquent la même
        /// clé : l'ordre des secondaires du jour d'arrivée suit la spécificité.
        #[test]
        fn reelection_uses_same_key() {
            // Rétrograde : `r` (4) chassée du 25/07 par `p25` (2), règle
            // Offset(-1) → 24/07, où `m_a` (spéc. 0) et `m_z` (spéc. 1) existent.
            let mut r = feast("r", fixed(7, 25), 4, Sanctus, Festum, 0);
            r.history[0].transfers = vec![TransferDef {
                collides: vec!["p25".into()],
                target: TransferTarget::Offset(-1),
            }];
            // Passe 4 : `q` (4) chassée du 10/08 par `p10` (2), sans règle →
            // file générique → 11/08, où `n_a` (spéc. 0) et `n_z` (spéc. 1).
            let reg = registry(&[
                r,
                feast("p25", fixed(7, 25), 2, Dominus, Sollemnitas, 0),
                feast("m_a", fixed(7, 24), 9, Sanctus, Memoria, 0),
                feast("m_z", fixed(7, 24), 9, Sanctus, Memoria, 1),
                feast("q", fixed(8, 10), 4, Sanctus, Festum, 0),
                feast("p10", fixed(8, 10), 2, Dominus, Sollemnitas, 0),
                feast("n_a", fixed(8, 11), 9, Sanctus, Memoria, 0),
                feast("n_z", fixed(8, 11), 9, Sanctus, Memoria, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 24)), "r");
            assert_eq!(secondaries_at(&cal, doy(7, 24)), vec!["m_z", "m_a"]);
            assert_eq!(primary_at(&cal, doy(8, 11)), "q");
            assert_eq!(secondaries_at(&cal, doy(8, 11)), vec!["n_z", "n_a"]);
        }

        // ── 8.3 Aucune exclusion par spécificité ──────────────────────────────

        /// Même précédence ∈ {2, 3}, même classe : la plus spécifique gagne par
        /// le classement ; la moins spécifique est **transférée** (elect) et
        /// présente exactement une fois à sa destination.
        #[test]
        fn less_specific_same_precedence_same_class_is_transferred() {
            for prec in [2u8, 3] {
                let d = doy(7, 10);
                let reg = registry(&[
                    feast("a_general", fixed(7, 10), prec, Sanctus, Sollemnitas, 0),
                    feast("z_local", fixed(7, 10), prec, Sanctus, Sollemnitas, 1),
                ]);
                let cal = resolve(&reg).unwrap();
                assert_eq!(primary_at(&cal, d), "z_local", "précédence {prec}");
                assert_eq!(
                    days_of(&cal, "a_general"),
                    vec![doy(7, 11)],
                    "précédence {prec} : transférée au premier jour libre"
                );
                assert_eq!(primary_at(&cal, doy(7, 11)), "a_general");
                let moved = &cal.days[&doy(7, 11)].primary;
                assert_eq!(moved.origin_doy, d, "origin_doy conservé");
            }
        }

        /// Même cas, avec une règle de transfert déclarée visant le gagnant :
        /// la règle s'applique (aucun filtre préalable ne l'intercepte).
        #[test]
        fn less_specific_follows_declared_transfer_rule() {
            let mut g = feast("a_general", fixed(7, 10), 3, Sanctus, Sollemnitas, 0);
            g.history[0].transfers = vec![TransferDef {
                collides: vec!["z_local".into()],
                target: TransferTarget::Offset(-1),
            }];
            let reg = registry(&[
                g,
                feast("z_local", fixed(7, 10), 3, Sanctus, Sollemnitas, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 10)), "z_local");
            assert_eq!(days_of(&cal, "a_general"), vec![doy(7, 9)]);
        }

        #[test]
        fn no_exclusion_different_classes() {
            // Précédence 3 ; la plus spécifique a la classe la plus
            // prioritaire : elle gagne par la classe, l'autre est transférée.
            let d = doy(7, 10);
            let reg = registry(&[
                feast("general_sanctus", fixed(7, 10), 3, Sanctus, Sollemnitas, 0),
                feast("local_dominus", fixed(7, 10), 3, Dominus, Sollemnitas, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "local_dominus");
            let moved = days_of(&cal, "general_sanctus");
            assert_eq!(moved.len(), 1, "non exclue");
            assert_ne!(moved[0], d);
        }

        #[test]
        fn no_exclusion_different_precedences() {
            // Générale de précédence 3 contre locale de 2 plus spécifique : la
            // locale gagne par la précédence ; la générale n'est pas exclue.
            let d = doy(7, 10);
            let reg = registry(&[
                feast("general_p3", fixed(7, 10), 3, Sanctus, Sollemnitas, 0),
                feast("local_p2", fixed(7, 10), 2, Sanctus, Sollemnitas, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, d), "local_p2");
            assert_eq!(
                days_of(&cal, "general_p3").len(),
                1,
                "transférée, pas exclue"
            );
        }

        #[test]
        fn no_exclusion_at_precedences_0_and_1() {
            // Pâques (précédence 0, mobile) et dimanche de Carême (1) face à
            // une solennité propre locale (3, spécificité 2) le même jour.
            let easter = doy(4, 20);
            let lent_v = doy(4, 6);
            let reg = registry(&[
                feast(
                    "pascha",
                    Temporality::Mobile {
                        anchor: MobileAnchor::Pascha,
                        offset: 0,
                    },
                    0,
                    Dominus,
                    Sollemnitas,
                    0,
                ),
                feast(
                    "dominica_v_quadragesimae",
                    Temporality::Mobile {
                        anchor: MobileAnchor::Pascha,
                        offset: -14,
                    },
                    1,
                    Dominus,
                    Dominica,
                    0,
                ),
                feast("local_easter", fixed(4, 20), 3, Proprium, Sollemnitas, 2),
                feast("local_lent", fixed(4, 6), 3, Proprium, Sollemnitas, 2),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, easter), "pascha");
            assert_eq!(primary_at(&cal, lent_v), "dominica_v_quadragesimae");
            for local in ["local_easter", "local_lent"] {
                assert_eq!(
                    days_of(&cal, local).len(),
                    1,
                    "{local} transférée, pas exclue"
                );
            }
        }

        #[test]
        fn no_exclusion_above_3() {
            for (prec, nature) in [(4u8, Festum), (9, Memoria)] {
                let reg = registry(&[
                    feast("a_general", fixed(7, 10), prec, Sanctus, nature.clone(), 0),
                    feast("z_local", fixed(7, 10), prec, Sanctus, nature.clone(), 1),
                ]);
                let cal = resolve(&reg).unwrap();
                assert_eq!(
                    days_of(&cal, "a_general").len(),
                    1,
                    "précédence {prec} : jamais exclue"
                );
            }
        }

        // ── Réélection rétrograde ─────────────────────────────────────────────

        fn retro(slug: &str, prec: u8, class: LiturgicalClass, nature: Nature) -> FeastDef {
            let mut r = feast(slug, fixed(7, 25), prec, class, nature, 0);
            r.history[0].transfers = vec![TransferDef {
                collides: vec!["p25".into()],
                target: TransferTarget::Offset(-1),
            }];
            r
        }

        /// Scénario A : l'entrante (Festum, 4) perd au 24/07 face au primaire
        /// existant (solennité propre, 3) ; elle est réinjectée dans la file
        /// depuis le 24/07 et placée au premier jour libre (26/07).
        #[test]
        fn retrograde_incoming_loser_is_requeued() {
            let reg = registry(&[
                retro("r", 4, Sanctus, Festum),
                feast("p25", fixed(7, 25), 2, Dominus, Sollemnitas, 0),
                feast("s24", fixed(7, 24), 3, Proprium, Sollemnitas, 0),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 24)), "s24");
            assert_eq!(primary_at(&cal, doy(7, 25)), "p25");
            assert_eq!(days_of(&cal, "r"), vec![doy(7, 26)]);
            assert_eq!(cal.days[&doy(7, 26)].primary.origin_doy, doy(7, 25));
        }

        /// Scénario B : l'entrante (solennité, 2) gagne au 24/07 ; l'ancien
        /// primaire (Festum, 4) est réinjecté et placé au premier jour libre.
        #[test]
        fn retrograde_displaced_primary_is_requeued() {
            let reg = registry(&[
                retro("r", 2, Sanctus, Sollemnitas),
                feast("p25", fixed(7, 25), 2, Dominus, Sollemnitas, 0),
                feast("f24", fixed(7, 24), 4, Sanctus, Festum, 0),
                feast("m24", fixed(7, 24), 9, Sanctus, Memoria, 0),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 24)), "r");
            assert_eq!(
                secondaries_at(&cal, doy(7, 24)),
                vec!["m24"],
                "secondaire conservée"
            );
            assert_eq!(days_of(&cal, "f24"), vec![doy(7, 26)]);
            assert_eq!(cal.days[&doy(7, 26)].primary.origin_doy, doy(7, 24));
        }

        /// Tous les perdants sont réinjectés : deux insertions rétrogrades
        /// visent le même jour (24/07) occupé par une Festum. Chaque réélection
        /// produit un perdant (f24, puis la moins prioritaire des deux
        /// entrantes) ; les deux sont placés par la file.
        #[test]
        fn retrograde_requeues_every_loser() {
            let reg = registry(&[
                retro("r1", 2, Sanctus, Sollemnitas),
                retro("r2", 3, Sanctus, Sollemnitas),
                feast("p25", fixed(7, 25), 2, Dominus, Sollemnitas, 0),
                feast("f24", fixed(7, 24), 4, Sanctus, Festum, 0),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 24)), "r1");
            assert_eq!(
                days_of(&cal, "r2"),
                vec![doy(7, 26)],
                "r2 (3) avant f24 (4)"
            );
            assert_eq!(days_of(&cal, "f24"), vec![doy(7, 27)]);
            assert_eq!(cal.days[&doy(7, 26)].primary.origin_doy, doy(7, 25));
            assert_eq!(cal.days[&doy(7, 27)].primary.origin_doy, doy(7, 24));
        }

        /// R-a : la profondeur de réinjection est `profondeur courante + 1`,
        /// pour l'ancien primaire évincé (B) comme pour l'entrante battue
        /// (A) ; au-delà de `MAX_TRANSFER_DEPTH`, `TransferFailed`.
        #[test]
        fn retrograde_requeue_depth_is_current_plus_one() {
            let at = |slug: &str, prec: u8, nature: CoreNature| {
                let mut f = super::make_memoria(slug, 1, prec);
                f.nature = nature;
                f.origin_doy = 200;
                f
            };
            let ord = CorePeriod::TempusOrdinarium;
            let day = |p: PlacedFeast| {
                let mut d = BTreeMap::new();
                d.insert(
                    200u16,
                    ResolvedDay {
                        primary: p,
                        secondary_feasts: vec![],
                    },
                );
                d
            };
            for depth in [0u8, 3, MAX_TRANSFER_DEPTH - 1] {
                // B : l'entrante (2) évince l'ancien primaire (Festum, 4).
                let mut days = day(at("old", 4, CoreNature::Festum));
                let mut q = TransferQueue::new();
                let new = at("new", 2, CoreNature::Sollemnitas);
                apply_retrograde_insert(&mut days, &mut q, ord, 200, depth, new, 2025).unwrap();
                let e = q.pop_first().unwrap();
                assert_eq!(
                    (e.feast.slug.as_str(), e.depth, e.doy_current),
                    ("old", depth + 1, 200)
                );
                assert!(q.is_empty());

                // A : l'entrante (Festum, 4) battue par le primaire (2).
                let mut days = day(at("old", 2, CoreNature::Sollemnitas));
                let mut q = TransferQueue::new();
                let new = at("new", 4, CoreNature::Festum);
                apply_retrograde_insert(&mut days, &mut q, ord, 200, depth, new, 2025).unwrap();
                let e = q.pop_first().unwrap();
                assert_eq!((e.feast.slug.as_str(), e.depth), ("new", depth + 1));
            }
            let mut days = day(at("old", 4, CoreNature::Festum));
            let mut q = TransferQueue::new();
            let new = at("new", 2, CoreNature::Sollemnitas);
            match apply_retrograde_insert(
                &mut days,
                &mut q,
                ord,
                200,
                MAX_TRANSFER_DEPTH,
                new,
                2025,
            ) {
                Err(ForgeError::TransferFailed {
                    slug, origin_doy, ..
                }) => {
                    assert_eq!((slug.as_str(), origin_doy), ("old", 200));
                }
                other => panic!("TransferFailed attendu, obtenu {other:?}"),
            }
        }

        /// `MAX_TRANSFER_DEPTH` et `TransferFailed` conservés ; l'erreur porte
        /// la date naturelle (`origin_doy`), pas une estimation.
        #[test]
        fn transfer_failed_reports_origin_doy() {
            // 28/12 : `f` (4) chassée par `p` (2) ; 29–31/12 occupés par des
            // solennités : aucune place avant la fin d'année.
            let reg = registry(&[
                feast("p", fixed(12, 28), 2, Dominus, Sollemnitas, 0),
                feast("f", fixed(12, 28), 4, Sanctus, Festum, 0),
                feast("s29", fixed(12, 29), 3, Proprium, Sollemnitas, 1),
                feast("s30", fixed(12, 30), 3, Proprium, Sollemnitas, 1),
                feast("s31", fixed(12, 31), 3, Proprium, Sollemnitas, 1),
            ]);
            match resolve(&reg) {
                Err(ForgeError::TransferFailed {
                    slug, origin_doy, ..
                }) => {
                    assert_eq!(slug, "f");
                    assert_eq!(origin_doy, doy(12, 28));
                }
                other => panic!("TransferFailed attendu, obtenu {:?}", other.err()),
            }
        }

        /// Une destination de transfert hors de l'année civile est rejetée avec
        /// son contexte, avant toute conversion vers `u16`.
        #[test]
        fn out_of_year_transfer_destination_is_a_typed_error() {
            let mobile = |offset| TransferTarget::Mobile {
                anchor: TransferAnchor::Pascha,
                offset,
            };
            // `f` (4) est chassée par `p` (2) à la date (month, day).
            let run = |month, day, target: TransferTarget| {
                let mut f = feast("f", fixed(month, day), 4, Sanctus, Festum, 0);
                f.history[0].transfers = vec![TransferDef {
                    collides: vec!["p".to_string()],
                    target,
                }];
                resolve(&registry(&[
                    feast("p", fixed(month, day), 2, Dominus, Sollemnitas, 0),
                    f,
                ]))
            };

            // Témoin : même montage, destination dans l'année.
            let cal = run(12, 28, TransferTarget::Offset(2)).expect("destination valide");
            assert_eq!(primary_at(&cal, doy(12, 30)), "f");

            for (label, month, day, target) in [
                ("offset après le 31/12", 12, 28, TransferTarget::Offset(10)),
                ("offset avant le 01/01", 1, 3, TransferTarget::Offset(-10)),
                ("mobile après le 31/12", 12, 28, mobile(365)),
                ("mobile avant le 01/01", 12, 28, mobile(-365)),
            ] {
                match run(month, day, target) {
                    Err(ForgeError::TransferDestinationOutOfYear {
                        slug,
                        year,
                        origin_doy,
                        collision_doy,
                        ..
                    }) => assert_eq!(
                        (slug.as_str(), year, origin_doy, collision_doy),
                        ("f", YEAR, doy(month, day), doy(month, day)),
                        "{label}"
                    ),
                    other => panic!("{label} : {:?}", other.err()),
                }
            }
        }

        // ── Exception D1 (Dominica / Feria) ───────────────────────────────────

        /// D1 positif : un `Dominica` ou une `Feria` de précédence < 6 évincé
        /// n'est ni transféré ni secondaire, et la postcondition l'accepte.
        #[test]
        fn dominica_and_feria_below_6_are_intentionally_omitted() {
            let reg = registry(&[
                feast("sol", fixed(7, 13), 2, Dominus, Sollemnitas, 0),
                feast("dominica", fixed(7, 13), 5, Dominus, Dominica, 0),
                feast("sol2", fixed(7, 14), 2, Dominus, Sollemnitas, 0),
                feast("feria", fixed(7, 14), 5, Dominus, Nature::Feria, 0),
            ]);
            let cal =
                resolve(&reg).expect("omission D1 attendue, pas CelebrationCardinalityViolation");
            assert!(days_of(&cal, "dominica").is_empty());
            assert!(days_of(&cal, "feria").is_empty());
        }

        /// L'exception ne se généralise pas : une mémoire (ou une Festum)
        /// supplantée par un dimanche reste secondaire (ou est transférée).
        #[test]
        fn d1_exception_does_not_extend_to_other_natures() {
            let reg = registry(&[
                feast("dominica", fixed(7, 13), 5, Dominus, Dominica, 0),
                feast("memoria_ad_lib", fixed(7, 13), 11, Sanctus, Memoria, 0),
                feast("memoria_obl", fixed(7, 13), 9, Sanctus, Memoria, 0),
                feast("festum", fixed(7, 13), 6, Sanctus, Festum, 0),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 13)), "dominica");
            assert_eq!(
                secondaries_at(&cal, doy(7, 13)),
                vec!["festum", "memoria_obl", "memoria_ad_lib"]
            );
        }

        // ── Postcondition de conservation ─────────────────────────────────────

        fn day(primary: PlacedFeast, secondaries: Vec<PlacedFeast>) -> ResolvedDay {
            ResolvedDay {
                primary,
                secondary_feasts: secondaries,
            }
        }

        fn pf(slug: &str) -> PlacedFeast {
            super::make_memoria(slug, 1, 9)
        }

        /// Mutation simulée : retirer une secondaire, dupliquer une
        /// célébration, ou faire apparaître une omission D1 fait échouer le
        /// contrôle ; l'état conforme passe.
        #[test]
        fn conservation_check_detects_loss_and_duplication() {
            let ok = || {
                let mut d = BTreeMap::new();
                d.insert(10, day(pf("a"), vec![pf("b")]));
                d.insert(11, day(pf("c"), vec![]));
                d
            };
            let placed = || vec![("a", 10u16), ("b", 10), ("c", 9), ("dom", 10)];
            let run = |days: &BTreeMap<u16, ResolvedDay>, omitted: &mut Vec<&str>| {
                check_conservation(2025, &mut placed(), omitted, days)
            };
            run(&ok(), &mut vec!["dom"]).expect("état conforme");

            // Perte : `b` retirée.
            let mut lost = ok();
            lost.get_mut(&10).unwrap().secondary_feasts.clear();
            match run(&lost, &mut vec!["dom"]) {
                Err(ForgeError::CelebrationCardinalityViolation {
                    slug,
                    occurrences: 0,
                    omissions: 0,
                    origin_doy: 10,
                    year: 2025,
                }) => assert_eq!(slug, "b"),
                other => panic!("{other:?}"),
            }
            // Perte non déclarée D1 : `dom` sans omission enregistrée.
            assert!(matches!(
                run(&ok(), &mut vec![]),
                Err(ForgeError::CelebrationCardinalityViolation { occurrences: 0, .. })
            ));
            // Duplication (cardinalité 2).
            let mut dup = ok();
            dup.get_mut(&11).unwrap().secondary_feasts.push(pf("a"));
            assert!(matches!(
                run(&dup, &mut vec!["dom"]),
                Err(ForgeError::CelebrationCardinalityViolation { occurrences: 2, .. })
            ));
            // Omission D1 qui réapparaît.
            let mut back = ok();
            back.get_mut(&11).unwrap().secondary_feasts.push(pf("dom"));
            assert!(matches!(
                run(&back, &mut vec!["dom"]),
                Err(ForgeError::CelebrationCardinalityViolation { occurrences: 1, .. })
            ));
        }

        /// Offset déclaré au-delà du 31/12 : rejeté avant toute insertion en
        /// attente.
        #[test]
        fn offset_past_year_end_is_rejected_before_insertion() {
            let mut f = feast("f", fixed(12, 28), 4, Sanctus, Festum, 0);
            f.history[0].transfers = vec![TransferDef {
                collides: vec!["p".into()],
                target: TransferTarget::Offset(10),
            }];
            let reg = registry(&[f, feast("p", fixed(12, 28), 2, Dominus, Sollemnitas, 0)]);
            match resolve(&reg) {
                Err(ForgeError::TransferDestinationOutOfYear {
                    slug, origin_doy, ..
                }) => {
                    assert_eq!(slug, "f");
                    assert_eq!(origin_doy, doy(12, 28));
                }
                other => panic!(
                    "TransferDestinationOutOfYear attendu, obtenu {:?}",
                    other.err()
                ),
            }
        }

        mod christmas_end;
        mod p2;

        // ── YAML réels (tests/fixtures/lot3d_rite) ────────────────────────────

        const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/lot3d_rite");

        fn resolve_fixture(target: &str, year: u16) -> ResolvedCalendar {
            let root = std::path::Path::new(FIXTURE);
            let target = crate::composition::SourceId::parse(target).unwrap();
            let reg = crate::effective::build_effective_registry(root, &target).unwrap();
            let ids = ids_sequential(&reg);
            resolve_year(canonicalize_year(year, &reg).unwrap(), &reg, &ids).unwrap()
        }

        /// 2027 : mémoires empêchées par un dimanche, conservées en secondaires
        /// au même jour (ni exclues, ni déplacées).
        #[test]
        fn impeded_memorials_2027_are_kept_as_secondaries() {
            let g = resolve_fixture("generale", 2027);
            let (jan3, jan31) = (doy(1, 3), doy(1, 31));
            assert_eq!(primary_at(&g, jan3), "dominica_ii_post_nativitatem");
            assert_eq!(secondaries_at(&g, jan3), vec!["sanctissimi_nominis_iesu"]);
            assert_eq!(days_of(&g, "sanctissimi_nominis_iesu"), vec![jan3]);
            assert_eq!(primary_at(&g, jan31), "dominica_iv_per_annum");
            assert_eq!(secondaries_at(&g, jan31), vec!["ioannis_bosco"]);
            assert_eq!(days_of(&g, "ioannis_bosco"), vec![jan31]);

            // `galliae` : Épiphanie le dimanche 3/01 ; le dimanche II après la
            // Nativité est omis (D1), le Saint Nom reste secondaire.
            let c = resolve_fixture("conferentiarum/galliae", 2027);
            assert_eq!(primary_at(&c, jan3), "in_epiphania_domini");
            assert_eq!(secondaries_at(&c, jan3), vec!["sanctissimi_nominis_iesu"]);
            assert!(days_of(&c, "dominica_ii_post_nativitatem").is_empty());
        }

        /// Nativité de saint Jean-Baptiste (YAML réel) : la règle déclarée vise
        /// le Sacré-Cœur (2022 → 23/06), pas le Saint-Sacrement ; une collision
        /// avec ce dernier suit la file générique (→ 25/06), sans exclusion.
        #[test]
        fn nativity_of_john_declared_transfer_and_corpus_christi_collision() {
            let ioannis = "in_nativitate_ioannis_baptistae";
            for target in ["generale", "conferentiarum/galliae"] {
                let cal = resolve_fixture(target, 2022);
                assert_eq!(primary_at(&cal, doy(6, 24)), "sacratissimi_cordis_iesu");
                assert_eq!(
                    days_of(&cal, ioannis),
                    vec![doy(6, 23)],
                    "{target} : règle déclarée"
                );
                assert_eq!(cal.days[&doy(6, 23)].primary.origin_doy, doy(6, 24));
            }
            // 1973 : Saint-Sacrement reporté au dimanche 24/06 par `galliae`.
            let c = resolve_fixture("conferentiarum/galliae", 1973);
            assert_eq!(
                primary_at(&c, doy(6, 24)),
                "sanctissimi_corporis_et_sanguinis_christi"
            );
            assert_eq!(days_of(&c, ioannis), vec![doy(6, 25)], "file générique");
            let g = resolve_fixture("generale", 1973);
            assert_eq!(days_of(&g, ioannis), vec![doy(6, 24)], "pas de collision");
            // 2038 : Saint-Sacrement (jeudi) le 24/06 au calendrier général.
            let g = resolve_fixture("generale", 2038);
            assert_eq!(
                primary_at(&g, doy(6, 24)),
                "sanctissimi_corporis_et_sanguinis_christi"
            );
            assert_eq!(days_of(&g, ioannis), vec![doy(6, 25)]);
        }

        // ── 8.4 V7b ─────────────────────────────────────────────────────────────

        #[test]
        fn v7b_same_precedence_class_source_collides() {
            for prec in [2u8, 3] {
                let reg = registry(&[
                    feast("a", fixed(7, 10), prec, Sanctus, Sollemnitas, 1),
                    feast("b", fixed(7, 10), prec, Sanctus, Sollemnitas, 1),
                ]);
                assert!(
                    matches!(resolve(&reg), Err(ForgeError::SolemnityCollision { .. })),
                    "précédence {prec}"
                );
            }
        }

        #[test]
        fn v7b_distinct_sources_no_collision() {
            let reg = registry(&[
                feast("a", fixed(7, 10), 3, Sanctus, Sollemnitas, 0),
                feast("b", fixed(7, 10), 3, Sanctus, Sollemnitas, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(
                primary_at(&cal, doy(7, 10)),
                "b",
                "la spécificité départage"
            );
        }

        #[test]
        fn v7b_distinct_classes_no_collision() {
            let reg = registry(&[
                feast("a", fixed(7, 10), 3, Sanctus, Sollemnitas, 1),
                feast("b", fixed(7, 10), 3, Dominus, Sollemnitas, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 10)), "b", "la classe départage");
        }

        #[test]
        fn v7b_distinct_precedences_no_collision() {
            let reg = registry(&[
                feast("a", fixed(7, 10), 3, Sanctus, Sollemnitas, 1),
                feast("b", fixed(7, 10), 2, Sanctus, Sollemnitas, 1),
            ]);
            let cal = resolve(&reg).unwrap();
            assert_eq!(primary_at(&cal, doy(7, 10)), "b", "la précédence départage");
        }

        // ── 8.5 Indépendance FeastID et ordre d'insertion (R1) ─────────────────

        /// Scénario : deux transferts depuis le même DOY (file générique),
        /// une cascade (déplacement d'un jour déjà occupé), une insertion
        /// rétrograde et des secondaires à départager.
        fn permutation_scenario() -> Vec<FeastDef> {
            let mut r = feast("r", fixed(7, 25), 4, Sanctus, Festum, 0);
            r.history[0].transfers = vec![TransferDef {
                collides: vec!["p25".into()],
                target: TransferTarget::Offset(-1),
            }];
            vec![
                // 10/07 : f_a et f_b (4, même classe, même spécificité)
                // chassées par p (2) → file : (doy, slug) → f_a 11/07, f_b 12/07.
                feast("p", fixed(7, 10), 2, Dominus, Sollemnitas, 0),
                feast("f_a", fixed(7, 10), 4, Sanctus, Festum, 1),
                feast("f_b", fixed(7, 10), 4, Sanctus, Festum, 1),
                feast("m1", fixed(7, 10), 9, Sanctus, Memoria, 0),
                feast("m2", fixed(7, 10), 9, Sanctus, Memoria, 0),
                // Cascade : s3 (3) chassée du 20/07 arrive le 21/07 et en
                // déplace fe4 (4), réinjectée dans la file.
                feast("p20", fixed(7, 20), 2, Dominus, Sollemnitas, 0),
                feast("s3", fixed(7, 20), 3, Sanctus, Sollemnitas, 0),
                feast("fe4", fixed(7, 21), 4, Sanctus, Festum, 0),
                // Rétrograde vers le 24/07, déjà occupé par deux mémoires.
                r,
                feast("p25", fixed(7, 25), 2, Dominus, Sollemnitas, 0),
                feast("m_a", fixed(7, 24), 9, Sanctus, Memoria, 0),
                feast("m_b", fixed(7, 24), 9, Sanctus, Memoria, 0),
            ]
        }

        #[test]
        fn resolution_invariant_under_feast_id_permutation() {
            let defs = permutation_scenario();
            let reg = registry(&defs);
            let slugs: Vec<String> = reg.iter().map(|f| f.slug.clone()).collect();
            let n = slugs.len() as u16;

            // Trois tables : séquentielle, inversée, mélangée (LCG).
            let seq: FeastIdMap = slugs.iter().cloned().zip(1u16..).collect();
            let rev: FeastIdMap = slugs.iter().cloned().zip((1..=n).rev()).collect();
            let mut perm: Vec<u16> = (1..=n).collect();
            let mut x: u32 = 0x2545_F491;
            for i in (1..perm.len()).rev() {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                perm.swap(i, (x as usize) % (i + 1));
            }
            let shuffled: FeastIdMap = slugs.iter().cloned().zip(perm).collect();

            let run = |ids: &FeastIdMap| {
                view(&resolve_year(canonicalize_year(YEAR, &reg).unwrap(), &reg, ids).unwrap())
            };
            let reference = run(&seq);
            assert_eq!(run(&rev), reference, "IDs inversés");
            assert_eq!(run(&shuffled), reference, "IDs mélangés");

            // Résultat attendu (dates finales et ordres), indépendant des IDs.
            let at = |m, d| reference[&doy(m, d)].clone();
            assert_eq!(at(7, 10), ("p".into(), vec!["m1".into(), "m2".into()]));
            assert_eq!(at(7, 11).0, "f_a");
            assert_eq!(at(7, 12).0, "f_b");
            assert_eq!(at(7, 21).0, "s3");
            assert_eq!(at(7, 22).0, "fe4", "cascade");
            assert_eq!(at(7, 24), ("r".into(), vec!["m_a".into(), "m_b".into()]));

            // Indépendance 2 : ordre initial d'insertion, croisé avec chaque
            // table d'IDs. L'ordre d'arrivée des candidats *dans un jour* est
            // couvert exhaustivement par `day_pipeline_invariant_under_candidate_permutation`.
            let mut reversed = defs.clone();
            reversed.reverse();
            let mut rotated = defs.clone();
            rotated.rotate_left(5);
            for order in [&reversed, &rotated] {
                let reg2 = registry(order);
                for ids in [&seq, &rev, &shuffled] {
                    let v = view(
                        &resolve_year(canonicalize_year(YEAR, &reg2).unwrap(), &reg2, ids).unwrap(),
                    );
                    assert_eq!(v, reference, "ordre d'insertion × table d'IDs");
                }
            }
        }

        /// Permutation exhaustive de l'ordre d'arrivée des candidats d'un jour
        /// (Passe 2 + elect) : la clé `(sort_weight, Reverse(spec), slug)`
        /// est un ordre total.
        #[test]
        fn day_pipeline_invariant_under_candidate_permutation() {
            let mk = |slug: &str, id: u16, prec: u8, class: u8, spec: usize| PlacedFeast {
                slug: slug.into(),
                feast_id: id,
                specificity: spec,
                origin_doy: doy(7, 10),
                precedence: prec,
                class,
                nature: if prec <= 3 {
                    CoreNature::Sollemnitas
                } else {
                    CoreNature::Memoria
                },
                color: CoreColor::Albus,
                has_vigil_mass: false,
                cycle: Cycle::Sanctoral,
                disposition: Disposition::Celebranda,
                memorial_coincidence_policy: MemorialCoincidencePolicy::DefaultPrecedence,
                optionalized_from: None,
            };
            let base = vec![
                mk("s_general", 9, 3, 2, 0), // moins spécifique : transférée, jamais exclue
                mk("s_local", 1, 3, 2, 2),
                mk("dominus_p3", 5, 3, 0, 0),
                mk("m_x", 7, 9, 2, 1),
                mk("m_y", 2, 9, 2, 1),
                mk("m_local", 8, 9, 2, 3),
            ];
            let run = |c: Vec<PlacedFeast>| {
                let e = elect(c, CorePeriod::TempusOrdinarium, doy(7, 10));
                let names =
                    |v: &[PlacedFeast]| v.iter().map(|f| f.slug.clone()).collect::<Vec<_>>();
                assert!(e.omitted.is_empty());
                (e.primary.slug, names(&e.secondaries), names(&e.displaced))
            };
            let expected = run(base.clone());
            assert_eq!(
                expected,
                (
                    "dominus_p3".to_string(),
                    vec!["m_local".to_string(), "m_x".to_string(), "m_y".to_string()],
                    vec!["s_general".to_string(), "s_local".to_string()],
                )
            );
            // Heap : les 720 permutations.
            let mut a = base;
            let n = a.len();
            let mut c = vec![0usize; n];
            let mut i = 0;
            let mut count = 1;
            while i < n {
                if c[i] < i {
                    if i % 2 == 0 {
                        a.swap(0, i)
                    } else {
                        a.swap(c[i], i)
                    }
                    assert_eq!(run(a.clone()), expected);
                    count += 1;
                    c[i] += 1;
                    i = 0;
                } else {
                    c[i] = 0;
                    i += 1;
                }
            }
            assert_eq!(count, 720);
        }

        // ── Arithmétique en jours civils ─────────────────────────────────────

        fn resolve_in(year: u16, reg: &FeastRegistry) -> Result<ResolvedCalendar, ForgeError> {
            let ids = ids_sequential(reg);
            resolve_year(canonicalize_year(year, reg)?, reg, &ids)
        }

        /// Date fixe désignée par son pseudo-DOY.
        fn at(d: u16) -> Temporality {
            let month = MONTH_STARTS.iter().rposition(|&start| start <= d).unwrap();
            fixed(month as u8 + 1, (d - MONTH_STARTS[month] + 1) as u8)
        }

        /// `f` (prec 4) chassée par `p` (2) le jour `origin`, avec la règle
        /// de transfert déclarée `target` s'il y en a une ; `blocked` liste
        /// les jours occupés par des solennités.
        fn evicted(origin: u16, target: Option<TransferTarget>, blocked: &[u16]) -> FeastRegistry {
            let mut f = feast("f", at(origin), 4, Sanctus, Festum, 0);
            if let Some(target) = target {
                f.history[0].transfers = vec![TransferDef {
                    collides: vec!["p".to_string()],
                    target,
                }];
            }
            let mut defs = vec![feast("p", at(origin), 2, Dominus, Sollemnitas, 0), f];
            for &d in blocked {
                let slug = format!("s{d}");
                defs.push(feast(&slug, at(d), 3, Proprium, Sollemnitas, 1));
            }
            registry(&defs)
        }

        #[test]
        fn declared_offset_counts_civil_days_across_february() {
            for (year, origin, n, expected) in [
                (2027u16, doy(2, 28), 1, 60u16),
                (2027, doy(3, 1), -1, 58),
                (2028, doy(2, 28), 1, 59),
                (2028, doy(3, 1), -1, 59),
            ] {
                let reg = evicted(origin, Some(TransferTarget::Offset(n)), &[]);
                let cal = resolve_in(year, &reg).expect("transfert déclaré");
                assert_eq!(
                    days_of(&cal, "f"),
                    vec![expected],
                    "year={year} origin={origin} n={n}"
                );
            }
        }

        #[test]
        fn automatic_transfer_from_28_february_lands_on_a_civil_day() {
            for (year, expected) in [(2027u16, 60u16), (2028, 59)] {
                let cal = resolve_in(year, &evicted(doy(2, 28), None, &[])).unwrap();
                assert_eq!(days_of(&cal, "f"), vec![expected], "year={year}");
            }
        }

        /// La fenêtre J+1..J+7 couvre exactement sept jours réels.
        #[test]
        fn automatic_window_spans_seven_civil_days() {
            // Les sept jours réels suivant le 25/02 (pseudo-DOY 55).
            for (year, window) in [
                (2027u16, [56u16, 57, 58, 60, 61, 62, 63]),
                (2028, [56, 57, 58, 59, 60, 61, 62]),
            ] {
                let cal = resolve_in(year, &evicted(55, None, &window[..6])).unwrap();
                assert_eq!(days_of(&cal, "f"), vec![window[6]], "year={year}");

                match resolve_in(year, &evicted(55, None, &window)) {
                    Err(ForgeError::TransferFailed {
                        slug, origin_doy, ..
                    }) => assert_eq!((slug.as_str(), origin_doy), ("f", 55)),
                    other => panic!("year={year} : {:?}", other.err()),
                }
            }
        }

        #[test]
        fn declared_offset_respects_civil_year_limits() {
            for year in [2027u16, 2028] {
                for (origin, n, expected) in [
                    (doy(12, 28), 3, Some(doy(12, 31))),
                    (doy(12, 28), 4, None),
                    (doy(1, 3), -2, Some(doy(1, 1))),
                    (doy(1, 3), -3, None),
                ] {
                    let reg = evicted(origin, Some(TransferTarget::Offset(n)), &[]);
                    match (resolve_in(year, &reg), expected) {
                        (Ok(cal), Some(d)) => assert_eq!(days_of(&cal, "f"), vec![d]),
                        (
                            Err(ForgeError::TransferDestinationOutOfYear {
                                slug,
                                year: y,
                                origin_doy,
                                collision_doy,
                                target: TransferTarget::Offset(got),
                            }),
                            None,
                        ) => assert_eq!(
                            (slug.as_str(), y, origin_doy, collision_doy, got),
                            ("f", year, origin, origin, n)
                        ),
                        (other, _) => {
                            panic!("year={year} origin={origin} n={n} : {:?}", other.err())
                        }
                    }
                }
            }
        }

        #[test]
        fn automatic_window_does_not_carry_into_next_year() {
            let cal = resolve_in(2027, &evicted(doy(12, 28), None, &[363, 364])).unwrap();
            assert_eq!(days_of(&cal, "f"), vec![doy(12, 31)]);
        }

        /// Une cible mobile de transfert et la même temporalité mobile
        /// désignent le même jour, ancre par ancre, y compris hors année.
        #[test]
        fn mobile_transfer_target_equals_mobile_temporality() {
            for year in 2025u16..=2040 {
                let anchors = canonicalize_year(year, &FeastRegistry::new())
                    .unwrap()
                    .anchors;
                // Ancres communes aux deux domaines ; `pentecostes` est
                // couverte par `pascha` + 49.
                for (mobile_anchor, anchor) in [
                    (MobileAnchor::Pascha, TransferAnchor::Pascha),
                    (MobileAnchor::Adventus, TransferAnchor::Adventus),
                    (MobileAnchor::Nativitas, TransferAnchor::Nativitas),
                    (MobileAnchor::Epiphania, TransferAnchor::Epiphania),
                ] {
                    for offset in -400i32..=400 {
                        let temporality = Temporality::Mobile {
                            anchor: mobile_anchor,
                            offset,
                        };
                        let target = TransferTarget::Mobile { anchor, offset };
                        let reg = evicted(doy(7, 1), Some(target), &[]);
                        let pre = canonicalize_year(year, &reg)
                            .unwrap()
                            .pre_resolved_transfers[&("f".to_string(), "p".to_string())];
                        let t = feast("t", temporality, 4, Sanctus, Festum, 0);
                        let natural = match classify(&t, &anchors, year).unwrap() {
                            Pass1::Candidate { doy, .. } => Some(doy),
                            Pass1::OutsideCivilYear => None,
                            other => panic!("issue inattendue : {other:?}"),
                        };
                        assert_eq!(
                            pre, natural,
                            "year={year} anchor={anchor:?} offset={offset}"
                        );
                    }
                }
            }
        }

        #[test]
        fn mobile_transfer_target_crosses_february_in_common_year() {
            // Épiphanie + 60 jours civils en 2027 : pseudo-DOY 70, pas 69.
            let target = TransferTarget::Mobile {
                anchor: TransferAnchor::Epiphania,
                offset: 60,
            };
            let reg = evicted(doy(7, 1), Some(target), &[]);
            let anchor = canonicalize_year(2027, &reg).unwrap().anchors["epiphania"];
            assert!(anchor < 59);
            let cal = resolve_in(2027, &reg).unwrap();
            assert_eq!(days_of(&cal, "f"), vec![anchor + 61]);
        }

        /// Une cible hors année n'est une erreur que si la règle s'applique.
        #[test]
        fn out_of_year_mobile_target_without_collision_is_ignored() {
            let mut f = feast("f", fixed(7, 1), 4, Sanctus, Festum, 0);
            f.history[0].transfers = vec![TransferDef {
                collides: vec!["p".to_string()],
                target: TransferTarget::Mobile {
                    anchor: TransferAnchor::Pascha,
                    offset: 365,
                },
            }];
            let reg = registry(&[feast("p", fixed(8, 1), 2, Dominus, Sollemnitas, 0), f]);
            let cal = resolve_in(2027, &reg).expect("règle jamais déclenchée");
            assert_eq!(days_of(&cal, "f"), vec![doy(7, 1)]);
        }

        /// Régression : deuxième dimanche de Carême (Pâques − 35), dont
        /// l'intervalle franchit le slot 59.
        #[test]
        fn second_sunday_of_lent_stays_on_sunday_across_february() {
            let lent_ii = Temporality::Mobile {
                anchor: MobileAnchor::Pascha,
                offset: -35,
            };
            let reg = registry(&[feast(
                "dominica_ii_quadragesimae",
                lent_ii,
                2,
                Dominus,
                Dominica,
                0,
            )]);
            // 21 février 2027 et 12 mars 2028.
            for (year, expected) in [(2027u16, doy(2, 21)), (2028, doy(3, 12))] {
                let cal = resolve_in(year, &reg).unwrap();
                assert_eq!(
                    days_of(&cal, "dominica_ii_quadragesimae"),
                    vec![expected],
                    "year={year}"
                );
            }
        }
    }
}
