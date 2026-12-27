#![allow(missing_docs)]

pub mod artifacts;
pub mod canonicalization;
pub mod composition;
pub mod effective;
pub mod error;
pub mod feriae;
pub mod i18n;
#[cfg(test)]
mod i18n_resolution_tests;
pub mod identity;
pub mod ingestion;
pub(crate) mod lits_writer;
pub mod lock;
pub mod materialization;
pub mod packing;
pub mod parsing;
pub mod registry;
pub mod resolution;
pub mod variant_lock;
pub mod years;

// ── Exports publics ───────────────────────────────────────────────────────────

pub use canonicalization::{
    AnchorTable, CanonicalizedYear, MONTH_STARTS, PreResolvedTransfers, build_anchor_table,
    canonicalize_year, compute_easter, is_leap_year, resolve_adventus, resolve_epiphania,
    resolve_nativitas,
};
pub use effective::build_effective_registry;
pub use error::ForgeError;
pub use identity::{FeastIdTable, IdentityUniverse, sync_feast_registry_lock};
pub use parsing::parse_source_feast;
pub use registry::FeastRegistry;
pub use variant_lock::VariantRegistryLock;
pub use years::YearRange;

// ── Imports internes ──────────────────────────────────────────────────────────

use liturgical_calendar_core::entry::TimelineEntry;
use materialization::{
    FeastRegistryBuilder, PoolBuilder, VespersProbe, generate_year, register_year,
    vespers_lookahead_pass,
};
use packing::write_kald;
use resolution::resolve_year;
use std::path::Path;

// ── Pipeline de compilation ───────────────────────────────────────────────────

/// Compile une cible et sa projection i18n : unique point d'entrée de
/// compilation de la bibliothèque.
///
/// Le `.kald` et les `.lits` (un par locale, `{lits_dir}/{locale}.lits`)
/// consomment la **même** composition : les époques qui construisent le
/// registre effectif sont celles qui sélectionnent les sources i18n. Aucune
/// découverte de sources indépendante, aucun lock lu ou écrit : `feast_ids`
/// provient de [`identity::FeastIdTable::ids_for`].
///
/// - `years` : plage sérialisée dans le `.kald` et les `.lits` (ADR-018). Le
///   registre effectif et les validations du corpus n'en dépendent pas. Aucune
///   année hors plage n'est calculée : le dernier 31 décembre reçoit les
///   premières vêpres de sainte Marie, Mère de Dieu ;
/// - `.lits` : couvre tout le registre effectif, segment par segment
///   (sur-ensemble des célébrations placées dans le `.kald`) ; une
///   célébration sans FeastID est une erreur ;
/// - latin obligatoire pour toute période structurelle (sinon erreur) ;
/// - warnings (repli latin, annotation ignorée, entrée inactive) émis sur
///   `stderr` avant la compilation, dans un ordre déterministe ;
/// - `rite` : inscrit dans l'en-tête `.kald`, validé avant tout calcul ; il
///   n'est jamais déduit de `rite_root`. Seul `romanus` est pris en charge
///   (`ForgeError::UnsupportedRite` sinon, avant toute lecture ou écriture) ;
/// - `compat_id` des `.lits` = checksum du `.kald` ; chaque couple est revalidé
///   par le Core après écriture.
#[expect(
    clippy::too_many_arguments,
    reason = "entrées indépendantes de la compilation, toutes explicites"
)]
pub fn compile_effective_with_i18n(
    rite_root: &Path,
    rite: &str,
    target: &composition::SourceId,
    feast_ids: &std::collections::BTreeMap<String, u16>,
    output: &Path,
    variant_id: u16,
    lits_dir: &Path,
    years: YearRange,
) -> Result<[u8; 32], ForgeError> {
    if !artifacts::is_valid_rite(rite) {
        return Err(ForgeError::InvalidRite {
            rite: rite.to_owned(),
        });
    }
    if !artifacts::is_supported_rite(rite) {
        return Err(ForgeError::UnsupportedRite {
            rite: rite.to_owned(),
        });
    }
    let (epochs, registry) = effective::build_effective_registry_with_epochs(rite_root, target)?;
    check_classes(&registry)?;
    let boundary = VespersProbe::following_january_1(&registry, years.to_year(), target)?;

    let dicts = i18n::load_epoch_dicts(rite_root, &epochs)?;
    let (table, langs, diagnostics) =
        i18n::resolve_label_table(&epochs, &dicts, &registry, feast_ids, years)?;
    for d in &diagnostics {
        eprintln!("{}", d.message(target));
    }

    // Féries de janvier d'avant l'Épiphanie : (FeastID, quantième).
    let ante_epiphaniam = feriae::load_catalogue(rite_root)?
        .iter()
        .flat_map(|c| c.iter())
        .filter(|d| d.family == feriae::FeriaFamily::AnteEpiphaniam)
        .filter_map(|d| Some((*feast_ids.get(&d.slug)?, d.day?)))
        .collect();

    let lits = LitsPlan {
        table,
        ante_epiphaniam,
        langs,
        lits_dir,
    };
    compile_core(
        registry, feast_ids, output, rite, variant_id, years, lits, boundary,
    )
}

/// Projection `.lits` déjà résolue : tout ce dont l'empaquetage a besoin.
/// Privé au crate.
struct LitsPlan<'a> {
    table: i18n::LabelTable,
    /// Identités conservées au `.lits` seulement si leur quantième précède
    /// l'Épiphanie effective d'au moins une année compilée.
    ante_epiphaniam: Vec<(u16, u8)>,
    langs: Vec<String>,
    lits_dir: &'a Path,
}

/// Validation post-fusion : `class` obligatoire.
fn check_classes(registry: &FeastRegistry) -> Result<(), ForgeError> {
    for feast in registry.iter() {
        if feast.class.is_none() {
            return Err(ForgeError::Parse(
                crate::error::ParseError::MissingClassAfterMerge {
                    slug: feast.slug.clone(),
                },
            ));
        }
    }
    Ok(())
}

/// Étapes 3 à 6 : résolution annuelle et `.kald`, puis `.lits`.
#[expect(
    clippy::too_many_arguments,
    reason = "entrées indépendantes de la compilation, toutes explicites"
)]
fn compile_core(
    registry: FeastRegistry,
    feast_ids: &std::collections::BTreeMap<String, u16>,
    output: &Path,
    rite: &str,
    variant_id: u16,
    years: YearRange,
    mut plan: LitsPlan<'_>,
    boundary: VespersProbe,
) -> Result<[u8; 32], ForgeError> {
    // ── Étapes 3–5 — une année à la fois ─────────────────────────────────────
    //
    // Le Feast Registry et le pool sont alimentés dans l'ordre des années :
    // seules les `TimelineEntry` sont conservées (366 × 8 octets par année).

    let resolve = |year: u16| -> Result<_, ForgeError> {
        let canon = canonicalize_year(year, &registry)?;
        let sb = canon.season_boundaries.clone();
        let resolved = resolve_year(canon, &registry, feast_ids)?;
        Ok((resolved, sb))
    };

    let mut feast_registry = FeastRegistryBuilder::new();
    let mut pool = PoolBuilder::new();
    let mut all_entries: Vec<[TimelineEntry; 366]> =
        Vec::with_capacity(usize::from(years.year_count()));

    let mut latest_epiphany = 0;
    for year in years.years() {
        let (resolved, sb) = resolve(year)?;
        if !plan.ante_epiphaniam.is_empty() {
            latest_epiphany = latest_epiphany.max(resolution::epiphany_doy(&resolved)?);
        }
        // Fin du Temps de Noël, dérivée du Baptême résolu.
        let christmas_end = resolution::christmas_end_doy(&resolved)?;
        register_year(&mut feast_registry, &resolved)?;
        let entries = generate_year(&resolved, &mut pool, &sb, christmas_end, &feast_registry)?;
        all_entries.push(entries);
    }

    // Vespers lookahead — accès simultané i et i+1 via split_at_mut.
    for (i, year) in years.years().enumerate() {
        let (left, right) = all_entries.split_at_mut(i + 1);
        let next_jan1 = right.first().map_or(boundary, |next| {
            VespersProbe::of_entry(&next[0], feast_registry.as_slice())
        });
        vespers_lookahead_pass(year, &mut left[i], feast_registry.as_slice(), next_jan1)?;
    }

    // ── Étape 6 — Binary Packing `.kald` ─────────────────────────────────────
    let kald_checksum = write_kald(
        output,
        years,
        all_entries,
        &feast_registry,
        pool,
        variant_id,
        rite,
    )?;

    // ── Étape 6 — Binary Packing `.lits` (une par langue) ────────────────────
    // Le 2 janvier est le pseudo-DOY 1 : quantième `d` ⇒ DOY `d - 1`.
    let never_before: std::collections::BTreeSet<u16> = plan
        .ante_epiphaniam
        .iter()
        .filter(|&&(_, day)| u16::from(day) > latest_epiphany)
        .map(|&(id, _)| id)
        .collect();
    plan.table.retain(|(id, ..), _| !never_before.contains(id));
    for lang in &plan.langs {
        let lits_path = plan.lits_dir.join(format!("{}.lits", lang));
        crate::lits_writer::write_lits(&lits_path, &plan.table, lang, &kald_checksum)?;
    }

    // ── Revalidation de chaque couple par le Core ────────────────────────────
    for lang in &plan.langs {
        let lits_path = plan.lits_dir.join(format!("{}.lits", lang));
        let lits_compat_id = std::fs::read(&lits_path)
            .map_err(|e| e.to_string())
            .and_then(|bytes| artifacts::validate_lits(&bytes))
            .map_err(|reason| ForgeError::ArtifactVerificationFailed {
                kald_path: lits_path.clone(),
                reason,
            })?;
        if lits_compat_id != kald_checksum {
            return Err(ForgeError::ArtifactCompatIdMismatch {
                lits_path,
                lits_compat_id,
                kald_compat_id: kald_checksum,
            });
        }
    }

    Ok(kald_checksum)
}
