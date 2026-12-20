#![allow(missing_docs)]

pub mod artifacts;
pub mod canonicalization;
pub mod composition;
pub mod effective;
pub mod error;
pub mod i18n;
#[cfg(test)]
mod i18n_lot4_tests;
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

// ── Imports internes ──────────────────────────────────────────────────────────

use liturgical_calendar_core::entry::TimelineEntry;
use materialization::{PoolBuilder, build_feast_registry, generate_year, vespers_lookahead_pass};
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
pub fn compile_effective_with_i18n(
    rite_root: &Path,
    rite: &str,
    target: &composition::SourceId,
    feast_ids: &std::collections::BTreeMap<String, u16>,
    output: &Path,
    variant_id: u16,
    lits_dir: &Path,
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

    let dicts = i18n::load_epoch_dicts(rite_root, &epochs)?;
    let (table, langs, diagnostics) =
        i18n::resolve_label_table(&epochs, &dicts, &registry, feast_ids)?;
    for d in &diagnostics {
        eprintln!("{}", d.message(target));
    }

    let lits = LitsPlan {
        table,
        langs,
        lits_dir,
    };
    compile_core(registry, feast_ids, output, rite, variant_id, lits)
}

/// Projection `.lits` déjà résolue : tout ce dont l'empaquetage a besoin.
/// Privé au crate.
struct LitsPlan<'a> {
    table: i18n::LabelTable,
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
fn compile_core(
    registry: FeastRegistry,
    feast_ids: &std::collections::BTreeMap<String, u16>,
    output: &Path,
    rite: &str,
    variant_id: u16,
    plan: LitsPlan<'_>,
) -> Result<[u8; 32], ForgeError> {
    // ── Étapes 3–5a — Canonicalization → Resolution (toutes les années) ──────
    //
    // Les `ResolvedCalendar` sont accumulés en mémoire : la Pass 1 (build_feast_registry)
    // requiert la vue complète du corpus avant de pouvoir générer les TimelineEntry.

    let mut all_resolved: Vec<(
        resolution::ResolvedCalendar,
        canonicalization::SeasonBoundaries,
    )> = Vec::with_capacity(431);
    // Fin du Temps de Noël de chaque année, dérivée du Baptême résolu.
    let mut christmas_ends: Vec<u16> = Vec::with_capacity(431);

    for year in 1969u16..=2399 {
        let canon = canonicalize_year(year, &registry)?;
        let sb = canon.season_boundaries.clone();
        let resolved = resolve_year(canon, &registry, feast_ids)?;
        christmas_ends.push(resolution::christmas_end_doy(&resolved)?);
        all_resolved.push((resolved, sb));
    }

    // ── Étape 5b — Pass 1 : Feast Registry ───────────────────────────────────

    let refs: Vec<(
        &resolution::ResolvedCalendar,
        &canonicalization::SeasonBoundaries,
    )> = all_resolved.iter().map(|(r, s)| (r, s)).collect();

    let feast_registry = build_feast_registry(&refs)?;

    // ── Étape 5c — Pass 2 : Timeline + Pool + vespers lookahead ──────────────

    let mut pool = PoolBuilder::new();
    let mut all_entries: Vec<[TimelineEntry; 366]> = Vec::with_capacity(431);

    for ((resolved, sb), &christmas_end) in all_resolved.iter().zip(&christmas_ends) {
        let entries = generate_year(resolved, &mut pool, sb, christmas_end, &feast_registry)?;
        all_entries.push(entries);
    }

    // Vespers lookahead — accès simultané i et i+1 via split_at_mut.
    for (i, (resolved, _)) in all_resolved.iter().enumerate() {
        let (left, right) = all_entries.split_at_mut(i + 1);
        let next_jan1 = right.first().map(|e| &e[0]);
        vespers_lookahead_pass(
            resolved.year,
            &mut left[i],
            feast_registry.as_slice(),
            next_jan1,
        )?;
    }

    // ── Étape 6 — Binary Packing `.kald` ─────────────────────────────────────
    let kald_checksum = write_kald(output, all_entries, &feast_registry, pool, variant_id, rite)?;

    // ── Étape 6 — Binary Packing `.lits` (une par langue) ────────────────────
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
