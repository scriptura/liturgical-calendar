//! Registre effectif d'une cible.
//!
//! Construit un [`FeastRegistry`] dense pour une cible (`SourceId`) en
//! composant, année par année, les sources de la chaîne retournée par
//! [`CompositionGraph::chain`], puis en fusionnant champ par champ.
//!
//! # Modèle
//!
//! - **Époque de composition** : intervalle maximal d'années de chaîne
//!   identique ([`composition_epochs`]).
//! - **Existence** : un slug est actif l'année `Y` si au moins une source de
//!   la chaîne de `Y` a une entrée d'historique active pour `Y` (union, pas de
//!   tombstone).
//! - **Exclusion** (ADR-016) : à chaque niveau de la chaîne, les `exclude`
//!   actifs de la source retirent les contributions héritées avant que ses
//!   propres déclarations ne soient fusionnées. Exclusion sans contribution
//!   héritée ([`ForgeError::OrphanExclusion`]) ou slug à la fois exclu et
//!   déclaré avec un historique actif
//!   ([`ForgeError::ExcludedSlugDeclared`]) : erreurs.
//! - **Fusion** : pour chaque champ historique, la valeur de l'entrée active
//!   la plus spécifique qui le fournit ; absence = héritage. Temporalité et
//!   `transfers` sont des blocs atomiques. Défauts (`has_vigil_mass = false`,
//!   `transfers = []`) appliqués après fusion seulement.
//! - **Segmentation (sweep)** : points de rupture = bornes des époques et
//!   bornes `from` / `to + 1` des entrées des sources qui définissent le slug.
//!   Deux intervalles adjacents sont réunis si et seulement si leur ensemble
//!   actif de couples `(SourceId, indice d'entrée)` **et** leur spécificité
//!   sont identiques — jamais sur la seule égalité des valeurs fusionnées.
//! - **Spécificité** : par segment, position dans la chaîne de
//!   l'époque (`generale` = 0) de la source active la plus spécifique. Toute
//!   entrée d'historique active contribue, même sans champ surchargé (D3d-2).
//! - **Racine** : `class` immuable (déclarations explicites identiques
//!   exigées). L'identité globale est établie dans `identity.rs` ; la
//!   spécificité est portée par chaque tranche.
//!
//! # Responsabilités
//!
//! - [`build_effective_registry`] : seule fonction d'I/O (précondition
//!   `generale/`, chargement du graphe, chargement unique de chaque source).
//! - [`composition_epochs`] : fonction pure.
//! - `merge_effective` (privée, pure) : seule construction du registre
//!   effectif, exclusions comprises. Non exposée, pour qu'aucun appelant ne
//!   puisse composer des sources en les ignorant :
//!
//! ```compile_fail,E0603
//! use liturgical_calendar_forge::effective::merge_effective;
//! ```

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::composition::{CompositionError, CompositionGraph, Exclusions, SourceId};
use crate::error::{ForgeError, ParseError};
use crate::feriae::load_catalogue;
use crate::ingestion::{
    SourceRegistry, load_source, validate_collides_targets, validate_transfer_eligibility,
};
use crate::parsing::{SourceFeast, SourceHistoryEntry, validate_field_combination};
use crate::registry::{
    FeastDef, FeastHistoryEntry, FeastRegistry, LiturgicalClass, MemorialCoincidencePolicy,
};
use crate::years::MAX_CORPUS_YEAR;

// ---------------------------------------------------------------------------
// Époques de composition
// ---------------------------------------------------------------------------

/// Intervalle maximal `[from, to]` (bornes incluses) sur lequel la chaîne de
/// composition de la cible est identique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionEpoch {
    pub from: u16,
    pub to: u16,
    /// Général → spécifique ; commence toujours par `generale`.
    pub chain: Vec<SourceId>,
}

/// Découpe 1969–9999 en époques de chaîne constante.
///
/// Évalue `graph.chain(target, y)` à chaque point de rupture : toute erreur de
/// composition (cycle effectif, `include` actif vers une source non
/// applicable) remonte pour la première année fautive, comme
/// [`CompositionGraph::validate_all_years`].
pub fn composition_epochs(
    graph: &CompositionGraph,
    target: &SourceId,
) -> Result<Vec<CompositionEpoch>, CompositionError> {
    let mut epochs: Vec<CompositionEpoch> = Vec::new();
    let starts: Vec<u16> = graph.breakpoints().into_iter().collect();
    for (i, &from) in starts.iter().enumerate() {
        let to = starts.get(i + 1).map_or(MAX_CORPUS_YEAR, |&next| next - 1);
        let chain = graph.chain(target, from)?;
        match epochs.last_mut() {
            Some(last) if last.chain == chain => last.to = to,
            _ => epochs.push(CompositionEpoch { from, to, chain }),
        }
    }
    Ok(epochs)
}

// ---------------------------------------------------------------------------
// Point d'entrée (I/O)
// ---------------------------------------------------------------------------

/// Charge chaque source apparaissant dans au moins une époque, exactement une
/// fois. Aucune source hors des chaînes n'est lue.
pub fn load_epoch_sources(
    rite_root: &Path,
    epochs: &[CompositionEpoch],
) -> Result<BTreeMap<SourceId, SourceRegistry>, ForgeError> {
    let mut sources: BTreeMap<SourceId, SourceRegistry> = BTreeMap::new();
    for epoch in epochs {
        for id in &epoch.chain {
            if !sources.contains_key(id) {
                let reg = load_source(rite_root, id)?;
                sources.insert(id.clone(), reg);
            }
        }
    }
    Ok(sources)
}

/// Construit le registre effectif de `target` sous `rite_root`
/// (`corpus/<rite>/`).
///
/// 1. précondition : `generale/` est un répertoire ([`ForgeError::GeneraleMissing`]) ;
/// 2. [`CompositionGraph::load`] puis validation de chaque année (via
///    [`composition_epochs`]) ;
/// 3. chargement unique des sources des chaînes ([`load_epoch_sources`]) ;
/// 4. exclusions, fusion temporelle et validations (`merge_effective`).
pub fn build_effective_registry(
    rite_root: &Path,
    target: &SourceId,
) -> Result<FeastRegistry, ForgeError> {
    build_effective_registry_with_epochs(rite_root, target).map(|(_, registry)| registry)
}

/// Comme [`build_effective_registry`], en retournant aussi les époques de
/// composition qui ont **réellement servi** à construire le registre.
///
/// La composition n'est résolue qu'une fois : l'i18n consomme ces mêmes
/// époques, jamais une seconde découverte des sources.
pub(crate) fn build_effective_registry_with_epochs(
    rite_root: &Path,
    target: &SourceId,
) -> Result<(Vec<CompositionEpoch>, FeastRegistry), ForgeError> {
    let generale = rite_root.join(SourceId::GENERALE);
    if !generale.is_dir() {
        return Err(ForgeError::GeneraleMissing { path: generale });
    }
    let graph = CompositionGraph::load(rite_root, target)?;
    let epochs = composition_epochs(&graph, target)?;
    let sources = load_epoch_sources(rite_root, &epochs)?;
    let mut registry = merge_effective(target, &epochs, &sources, graph.exclusions())?;
    if let Some(catalogue) = load_catalogue(rite_root)? {
        registry.ferial = catalogue;
    }
    Ok((epochs, registry))
}

// ---------------------------------------------------------------------------
// Fusion (pure)
// ---------------------------------------------------------------------------

/// Fusionne les sources selon les époques, en appliquant les exclusions.
/// Fonction pure et déterministe (itération `BTreeMap` / `BTreeSet`).
///
/// `sources` doit contenir chaque source des chaînes ; les entrées
/// surnuméraires sont ignorées (aucune source hors chaîne ne contribue).
/// `target` ne sert qu'aux diagnostics d'exclusion.
fn merge_effective(
    target: &SourceId,
    epochs: &[CompositionEpoch],
    sources: &BTreeMap<SourceId, SourceRegistry>,
    exclusions: &Exclusions,
) -> Result<FeastRegistry, ForgeError> {
    for epoch in epochs {
        for id in &epoch.chain {
            if !sources.contains_key(id) {
                return Err(CompositionError::UnknownSource {
                    source: id.clone(),
                    referenced_by: None,
                }
                .into());
            }
        }
    }

    // Les slugs exclus sont visités même si aucune source ne les déclare :
    // c'est ce qui rend une exclusion d'un slug inconnu orpheline.
    let excluded_slugs = epochs
        .iter()
        .flat_map(|e| e.chain.iter())
        .filter_map(|id| exclusions.get(id))
        .flatten()
        .flat_map(|span| span.slugs.iter().map(String::as_str));
    let slugs: BTreeSet<&str> = epochs
        .iter()
        .flat_map(|e| e.chain.iter())
        .flat_map(|id| sources[id].feasts.keys().map(String::as_str))
        .chain(excluded_slugs)
        .collect();

    let mut registry = FeastRegistry::new();
    for slug in slugs {
        let merged = merge_feast(slug, target, epochs, sources, exclusions)?;
        if let Some(removed) = merged.excluded {
            registry.excluded.insert(slug.to_string(), removed);
        }
        if let Some(def) = merged.def {
            registry.insert(def);
        }
    }

    // V-T2 rejouée sur le registre effectif.
    validate_collides_targets(&registry)?;
    // V-T7 — sur les segments effectifs : la préséance ou la nature qui rend
    // une règle inopérante peut venir d'une autre source que la règle.
    validate_transfer_eligibility(&registry)?;
    Ok(registry)
}

/// Couple actif : (source, indice de l'entrée dans `history` de la source).
type Active<'a> = Vec<(&'a SourceId, usize)>;

/// Segment élémentaire ou réuni d'une célébration.
struct Segment<'a> {
    from: u16,
    to: u16,
    active: Active<'a>,
    specificity: usize,
    policy: MemorialCoincidencePolicy,
}

impl Segment<'_> {
    /// `next` est adjacent et de même contenu effectif.
    fn extends_into(&self, next: &Self) -> bool {
        self.to + 1 == next.from
            && self.active == next.active
            && self.specificity == next.specificity
            && self.policy == next.policy
    }
}

struct Merged {
    /// `None` : aucune présence effective sur 1969–9999.
    def: Option<FeastDef>,
    /// `Some` si au moins une exclusion a effectivement retiré ce slug. Porte
    /// les intervalles dont la célébration est absente du fait d'une exclusion
    /// (vide si chaque retrait est suivi d'une réintroduction).
    excluded: Option<Vec<(u16, u16)>>,
}

fn merge_feast(
    slug: &str,
    target: &SourceId,
    epochs: &[CompositionEpoch],
    sources: &BTreeMap<SourceId, SourceRegistry>,
    exclusions: &Exclusions,
) -> Result<Merged, ForgeError> {
    let def_in = |id: &SourceId| -> Option<&SourceFeast> { sources[id].feasts.get(slug) };
    let history_in = |id: &SourceId| -> Option<&Vec<SourceHistoryEntry>> {
        def_in(id).and_then(|f| f.history.as_ref())
    };

    // ── Introduction, deltas sans history ───────────────────────────────────
    //
    // Par époque : la première source (général → spécifique) qui définit le
    // slug avec un historique l'introduit. Un delta sans historique doit être
    // précédé dans la chaîne d'une source introductrice.
    let mut introduced_somewhere = false;
    for epoch in epochs {
        let mut introduced = false;
        for id in &epoch.chain {
            let Some(feast) = def_in(id) else { continue };
            if feast.history.is_some() {
                introduced = true;
            } else if !introduced {
                return Err(ForgeError::FeastWithoutHistory {
                    source: id.clone(),
                    slug: slug.to_string(),
                    year: epoch.from,
                });
            }
        }
        introduced_somewhere |= introduced;
    }
    // Périodes pendant lesquelles `id` exclut ce slug.
    let excluding = |id: &SourceId| {
        exclusions
            .get(id)
            .into_iter()
            .flatten()
            .filter(|span| span.slugs.contains(slug))
    };
    let has_exclusion = epochs
        .iter()
        .flat_map(|e| e.chain.iter())
        .any(|id| excluding(id).next().is_some());
    let mut excluded = false;
    let mut removed: Vec<(u16, u16)> = Vec::new();

    if !introduced_somewhere && !has_exclusion {
        // Slug défini uniquement par des sources hors chaîne : impossible par
        // construction de `merge_effective`, mais rien à produire.
        return Ok(Merged {
            def: None,
            excluded: excluded.then_some(removed),
        });
    }

    // ── class : immuable, déclarations explicites identiques ────────────────
    let mut class: Option<(&SourceId, LiturgicalClass)> = None;
    let mut visited: BTreeSet<&SourceId> = BTreeSet::new();
    for id in epochs.iter().flat_map(|e| e.chain.iter()) {
        if !visited.insert(id) {
            continue;
        }
        let Some(c) = def_in(id).and_then(|f| f.class) else {
            continue;
        };
        match class {
            None => class = Some((id, c)),
            Some((first, c0)) if c0 != c => {
                return Err(ForgeError::ClassConflict {
                    slug: slug.to_string(),
                    first_source: first.clone(),
                    first_class: c0,
                    second_source: id.clone(),
                    second_class: c,
                });
            }
            Some(_) => {}
        }
    }

    // ── Sweep : points de rupture ───────────────────────────────────────────
    let mut cuts: BTreeSet<u16> = BTreeSet::new();
    for epoch in epochs {
        cuts.insert(epoch.from);
        cuts.insert(epoch.to + 1);
        for id in &epoch.chain {
            if let Some(h) = history_in(id) {
                for e in h {
                    cuts.insert(e.from);
                    cuts.insert(e.to + 1);
                }
            }
            for span in excluding(id) {
                cuts.insert(span.from);
                cuts.insert(span.to + 1);
            }
        }
    }
    let cuts: Vec<u16> = cuts.into_iter().collect();

    // Intervalles élémentaires → segments. Réunion si ensemble actif ET
    // spécificité identiques : une même source peut changer de position quand
    // la chaîne change à ensemble actif constant.
    let mut segments: Vec<Segment<'_>> = Vec::new();
    for w in cuts.windows(2) {
        let (from, to) = (w[0], w[1] - 1);
        let Some(epoch) = epochs.iter().find(|e| e.from <= from && from <= e.to) else {
            continue;
        };
        let mut active: Active<'_> = Vec::new();
        let mut specificity = 0usize;
        // Dernière déclaration de la chaîne ; `None` = aucune.
        let mut policy = None;
        let mut cleared = false;
        for (position, id) in epoch.chain.iter().enumerate() {
            let declared =
                history_in(id).and_then(|h| h.iter().position(|e| e.from <= from && from <= e.to));
            let declared_policy = def_in(id).and_then(|f| f.memorial_coincidence_policy);
            // ADR-016 — l'exclusion précède la fusion des déclarations de `id`.
            if excluding(id).any(|span| span.from <= from && from <= span.to) {
                if declared.is_some() || declared_policy.is_some() {
                    return Err(ForgeError::ExcludedSlugDeclared {
                        target: target.clone(),
                        source: id.clone(),
                        slug: slug.to_string(),
                        from,
                        to,
                    });
                }
                if active.is_empty() {
                    return Err(ForgeError::OrphanExclusion {
                        target: target.clone(),
                        source: id.clone(),
                        slug: slug.to_string(),
                        from,
                        to,
                    });
                }
                active.clear();
                policy = None;
                excluded = true;
                cleared = true;
                continue;
            }
            // Une politique racine compte même sans entrée `history` active.
            policy = declared_policy.or(policy);
            let Some(idx) = declared else {
                continue;
            };
            active.push((id, idx));
            // Chaîne ordonnée général → spécifique : la dernière source
            // active est la plus spécifique (D3d-2 : toute entrée active
            // contribue, même sans champ surchargé).
            specificity = position;
        }
        if active.is_empty() {
            if cleared {
                removed.push((from, to));
            }
            continue;
        }
        let segment = Segment {
            from,
            to,
            active,
            specificity,
            policy: policy.unwrap_or_default(),
        };
        match segments.last_mut() {
            Some(last) if last.extends_into(&segment) => last.to = segment.to,
            _ => segments.push(segment),
        }
    }

    if segments.is_empty() {
        // Jamais actif sur 1969–9999 pour cette cible : aucune contribution.
        return Ok(Merged {
            def: None,
            excluded: excluded.then_some(removed),
        });
    }

    let Some((_, class)) = class else {
        return Err(ParseError::MissingClassAfterMerge {
            slug: slug.to_string(),
        }
        .into());
    };

    // ── Fusion champ par champ, validation ──────────────────────────────────
    let mut history: Vec<FeastHistoryEntry> = Vec::with_capacity(segments.len());

    for segment in &segments {
        let Segment {
            from,
            to,
            ref active,
            specificity,
            policy,
        } = *segment;
        let mut temporality = None;
        let mut precedence = None;
        let mut nature = None;
        let mut color = None;
        let mut has_vigil_mass = None;
        let mut transfers = None;

        for &(id, idx) in active {
            let e = &history_in(id).expect("couple actif sans historique")[idx];
            if e.temporality.is_some() {
                temporality.clone_from(&e.temporality);
            }
            if e.precedence.is_some() {
                precedence = e.precedence;
            }
            if e.nature.is_some() {
                nature.clone_from(&e.nature);
            }
            if e.color.is_some() {
                color.clone_from(&e.color);
            }
            if e.has_vigil_mass.is_some() {
                has_vigil_mass = e.has_vigil_mass;
            }
            if e.transfers.is_some() {
                transfers.clone_from(&e.transfers);
            }
        }

        let missing = |field: &'static str| ForgeError::MissingEffectiveField {
            slug: slug.to_string(),
            from,
            to,
            field,
        };
        let Some(temporality) = temporality else {
            return Err(ForgeError::MissingTemporality {
                slug: slug.to_string(),
                from,
                to,
            });
        };
        let precedence = precedence.ok_or_else(|| missing("precedence"))?;
        let nature = nature.ok_or_else(|| missing("nature"))?;
        let color = color.ok_or_else(|| missing("color"))?;
        let has_vigil_mass = has_vigil_mass.unwrap_or(false);
        let transfers = transfers.unwrap_or_default();

        // V-Natura-Memoria / V-Vigilia rejouées sur les valeurs fusionnées.
        validate_field_combination(slug, from, Some(precedence), Some(&nature), has_vigil_mass)?;

        history.push(FeastHistoryEntry {
            from,
            to,
            temporality: Some(temporality),
            precedence: Some(precedence),
            nature: Some(nature),
            color: Some(color),
            has_vigil_mass,
            transfers,
            specificity,
            memorial_coincidence_policy: policy,
        });
    }

    Ok(Merged {
        def: Some(FeastDef {
            slug: slug.to_string(),
            class: Some(class),
            history,
        }),
        excluded: excluded.then_some(removed),
    })
}

// ---------------------------------------------------------------------------
// Tests unitaires (fonctions pures, sans I/O)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsing::parse_source_feast;
    use crate::registry::{Color, Nature, Temporality, TransferTarget};
    use crate::years::MIN_SUPPORTED_YEAR;

    const G: &str = "generale";
    const C: &str = "conferentiarum/c";
    const D: &str = "dioecesana/d";

    fn sid(s: &str) -> SourceId {
        SourceId::parse(s).unwrap()
    }

    type Sources = BTreeMap<SourceId, SourceRegistry>;

    /// Fusion sans exclusion (celles-ci sont testées de bout en bout dans
    /// `tests/composition_exclusions.rs`).
    fn merge_effective(
        epochs: &[CompositionEpoch],
        sources: &Sources,
    ) -> Result<FeastRegistry, ForgeError> {
        super::merge_effective(&sid(G), epochs, sources, &Exclusions::new())
    }

    fn sources(defs: &[(&str, &[(&str, &str)])]) -> Sources {
        defs.iter()
            .map(|(id, feasts)| {
                let id = sid(id);
                let feasts = feasts
                    .iter()
                    .map(|(slug, yaml)| (slug.to_string(), parse_source_feast(slug, yaml).unwrap()))
                    .collect();
                (id.clone(), SourceRegistry { source: id, feasts })
            })
            .collect()
    }

    fn ep(from: u16, to: u16, chain: &[&str]) -> CompositionEpoch {
        CompositionEpoch {
            from,
            to,
            chain: chain.iter().map(|s| sid(s)).collect(),
        }
    }

    fn whole(chain: &[&str]) -> Vec<CompositionEpoch> {
        vec![ep(MIN_SUPPORTED_YEAR, MAX_CORPUS_YEAR, chain)]
    }

    fn bounds(def: &FeastDef) -> Vec<(u16, u16)> {
        def.history.iter().map(|e| (e.from, e.to)).collect()
    }

    /// Spécificité de chaque segment.
    fn spec(def: &FeastDef) -> Vec<usize> {
        def.history.iter().map(|e| e.specificity).collect()
    }

    /// Precedence YAML (1–13) → interne.
    fn p(yaml: u8) -> Option<u8> {
        Some(yaml - 1)
    }

    const FULL_G: &str = r#"
version: 1
class: sanctus
history:
  - date: { month: 5, day: 1 }
    precedence: 10
    nature: memoria
    color: albus
"#;

    // ── 7.1 Fusion non temporelle et présence ───────────────────────────────

    #[test]
    fn generale_only_reproduces_source() {
        let iosephi = r#"
version: 1
class: sanctus
history:
  - from: 1969
    to: 2007
    date: { month: 3, day: 19 }
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      - collides: x
        offset: 1
  - from: 2008
    date: { month: 3, day: 19 }
    precedence: 3
    nature: sollemnitas
    color: albus
"#;
        let srcs = sources(&[(G, &[("iosephi", iosephi), ("x", FULL_G)])]);
        let reg = merge_effective(&whole(&[G]), &srcs).unwrap();
        let f = reg.get("iosephi").unwrap();
        assert_eq!(bounds(f), vec![(1969, 2007), (2008, 9999)]);
        // `generale` = position 0.
        assert_eq!(spec(f), vec![0, 0]);
        assert_eq!(f.history[0].transfers.len(), 1);
        assert!(f.history[1].transfers.is_empty());
        assert!(!f.history[0].has_vigil_mass);
    }

    #[test]
    fn chain_g_c_d_single_field_override_keeps_inherited() {
        let c = "version: 1\nhistory:\n  - color: rubeus\n";
        let d = "version: 1\nhistory:\n  - precedence: 11\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (C, &[("s", c)]), (D, &[("s", d)])]);
        let reg = merge_effective(&whole(&[G, C, D]), &srcs).unwrap();
        let e = &reg.get("s").unwrap().history[0];
        assert_eq!(e.temporality, Some(Temporality::Fixed { month: 5, day: 1 }));
        assert_eq!(e.precedence, p(11)); // D
        assert_eq!(e.nature, Some(Nature::Memoria)); // G
        assert_eq!(e.color, Some(Color::Rubeus)); // C
        let f = reg.get("s").unwrap();
        assert_eq!(spec(f), vec![2], "D en position 2 de [G, C, D]");
    }

    #[test]
    fn feast_only_in_generale_and_feast_introduced_locally() {
        let local = r#"
version: 1
class: proprium
history:
  - date: { month: 9, day: 9 }
    precedence: 4
    nature: sollemnitas
    color: albus
"#;
        let srcs = sources(&[(G, &[("g_only", FULL_G)]), (D, &[("local", local)])]);
        let reg = merge_effective(&whole(&[G, D]), &srcs).unwrap();
        assert_eq!(spec(reg.get("g_only").unwrap()), vec![0]);
        let l = reg.get("local").unwrap();
        assert_eq!(spec(l), vec![1], "D en position 1 de [G, D]");
        assert_eq!(bounds(l), vec![(1969, 9999)]);
    }

    #[test]
    fn explicit_false_and_empty_list_override_absence_inherits() {
        let g = r#"
version: 1
class: dominus
history:
  - date: { month: 8, day: 15 }
    precedence: 3
    nature: sollemnitas
    color: albus
    has_vigil_mass: true
    transfers:
      - collides: s
        offset: 1
"#;
        let d_override = "version: 1\nhistory:\n  - has_vigil_mass: false\n    transfers: []\n";
        let d_absent = "version: 1\nhistory:\n  - color: rubeus\n";

        let srcs = sources(&[(G, &[("f", g), ("s", FULL_G)]), (D, &[("f", d_override)])]);
        let e = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .history[0]
            .clone();
        assert!(!e.has_vigil_mass);
        assert!(e.transfers.is_empty());

        let srcs = sources(&[(G, &[("f", g), ("s", FULL_G)]), (D, &[("f", d_absent)])]);
        let e = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .history[0]
            .clone();
        assert!(e.has_vigil_mass);
        assert_eq!(e.transfers.len(), 1);
        assert_eq!(e.transfers[0].target, TransferTarget::Offset(1));
        assert_eq!(e.color, Some(Color::Rubeus));
    }

    #[test]
    fn deterministic_output() {
        let c = "version: 1\nhistory:\n  - from: 1980\n    to: 1990\n    color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G), ("t", FULL_G)]), (C, &[("s", c)])]);
        let epochs = vec![ep(1969, 1975, &[G]), ep(1976, 2399, &[G, C])];
        let a = merge_effective(&epochs, &srcs).unwrap();
        let b = merge_effective(&epochs, &srcs).unwrap();
        let ka: Vec<_> = a.iter().collect();
        let kb: Vec<_> = b.iter().collect();
        assert_eq!(ka, kb);
        assert_eq!(
            a.iter().map(|f| f.slug.as_str()).collect::<Vec<_>>(),
            vec!["s", "t"]
        );
    }

    #[test]
    fn source_outside_chain_does_not_contribute() {
        let c = "version: 1\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (C, &[("s", c), ("c_only", FULL_G)])]);
        let reg = merge_effective(&whole(&[G]), &srcs).unwrap();
        assert_eq!(reg.get("s").unwrap().history[0].color, Some(Color::Albus));
        assert!(!reg.contains("c_only"));
    }

    // ── 7.2 Historiques — exemple 1 du rapport ──────────────────────────────

    #[test]
    fn example_1_temporal_field_merge() {
        let g = r#"
version: 1
class: sanctus
history:
  - from: 1969
    to: 1999
    date: { month: 6, day: 1 }
    precedence: 10
    nature: memoria
    color: albus
  - from: 2000
    date: { month: 6, day: 1 }
    precedence: 7
    nature: festum
    color: albus
"#;
        let d = r#"
version: 1
history:
  - from: 1985
    to: 2009
    precedence: 4
    nature: sollemnitas
  - from: 2010
    color: rubeus
"#;
        let srcs = sources(&[(G, &[("f", g)]), (D, &[("f", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(
            bounds(&f),
            vec![(1969, 1984), (1985, 1999), (2000, 2009), (2010, 9999)]
        );
        let row = |i: usize| {
            let e = &f.history[i];
            (e.precedence, e.nature.clone(), e.color.clone())
        };
        assert_eq!(row(0), (p(10), Some(Nature::Memoria), Some(Color::Albus)));
        assert_eq!(
            row(1),
            (p(4), Some(Nature::Sollemnitas), Some(Color::Albus))
        );
        assert_eq!(
            row(2),
            (p(4), Some(Nature::Sollemnitas), Some(Color::Albus))
        );
        // Fin de la surcharge locale de precedence/nature : reprise de l'héritage.
        assert_eq!(row(3), (p(7), Some(Nature::Festum), Some(Color::Rubeus)));
    }

    #[test]
    fn gaps_and_union_of_sources() {
        // G : 1969–1979 et 1990–9999 (trou 1980–1989) ; D comble 1983–1985 seul.
        let g = r#"
version: 1
class: sanctus
history:
  - from: 1969
    to: 1979
    date: { month: 7, day: 1 }
    precedence: 12
    nature: memoria
    color: albus
  - from: 1990
    date: { month: 7, day: 1 }
    precedence: 12
    nature: memoria
    color: albus
"#;
        let d = r#"
version: 1
history:
  - from: 1983
    to: 1985
    date: { month: 7, day: 2 }
    precedence: 11
    nature: memoria
    color: rubeus
"#;
        let srcs = sources(&[(G, &[("f", g)]), (D, &[("f", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 1979), (1983, 1985), (1990, 9999)]);
        assert_eq!(f.active_version_for(1981), None);
        assert_eq!(
            f.history[1].temporality,
            Some(Temporality::Fixed { month: 7, day: 2 })
        );
    }

    #[test]
    fn identical_values_with_different_active_set_not_merged() {
        // D redéclare exactement les valeurs de G à partir de 2000 :
        // ensemble actif différent → frontière conservée.
        let d = "version: 1\nhistory:\n  - from: 2000\n    color: albus\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 1999), (2000, 9999)]);
        assert_eq!(f.history[0].color, f.history[1].color);
    }

    #[test]
    fn temporality_can_change_and_come_back() {
        let g = r#"
version: 1
class: dominus
history:
  - from: 1969
    to: 1979
    date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: albus
  - from: 1980
    to: 1999
    mobile: { anchor: epiphania, offset: 0 }
    precedence: 2
    nature: sollemnitas
    color: albus
  - from: 2000
    date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let srcs = sources(&[(G, &[("e", g)])]);
        let f = merge_effective(&whole(&[G]), &srcs)
            .unwrap()
            .get("e")
            .unwrap()
            .clone();
        assert!(matches!(
            f.history[0].temporality,
            Some(Temporality::Fixed { .. })
        ));
        assert!(matches!(
            f.history[1].temporality,
            Some(Temporality::Mobile { .. })
        ));
        assert!(matches!(
            f.history[2].temporality,
            Some(Temporality::Fixed { .. })
        ));
    }

    // ── 7.3 Composition — exemple 2 du rapport ──────────────────────────────

    #[test]
    fn example_2_composition_change() {
        let epi_g = r#"
version: 1
class: dominus
history:
  - date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let epi_c = r#"
version: 1
history:
  - mobile: { anchor: epiphania, offset: 0 }
"#;
        let ben_c = "version: 1\nhistory:\n  - precedence: 8\n    nature: festum\n";
        let adal_g = r#"
version: 1
class: sanctus
history:
  - from: 1996
    date: { month: 4, day: 23 }
    precedence: 12
    nature: memoria
    color: rubeus
"#;
        let srcs = sources(&[
            (G, &[("epi", epi_g), ("ben", FULL_G), ("adal", adal_g)]),
            (C, &[("epi", epi_c), ("ben", ben_c)]),
            (D, &[]),
        ]);
        let epochs = vec![ep(1969, 1969, &[G]), ep(1970, 2399, &[G, C, D])];
        let reg = merge_effective(&epochs, &srcs).unwrap();

        let epi = reg.get("epi").unwrap();
        assert_eq!(bounds(epi), vec![(1969, 1969), (1970, 2399)]);
        assert!(matches!(
            epi.history[0].temporality,
            Some(Temporality::Fixed { .. })
        ));
        assert!(matches!(
            epi.history[1].temporality,
            Some(Temporality::Mobile { .. })
        ));
        assert_eq!(epi.history[1].precedence, p(2), "hérité de generale");
        assert_eq!(spec(epi), vec![0, 1], "C contribue à partir de 1970");

        let ben = reg.get("ben").unwrap();
        assert_eq!(bounds(ben), vec![(1969, 1969), (1970, 2399)]);
        assert_eq!(ben.history[1].nature, Some(Nature::Festum));
        assert_eq!(
            ben.history[1].temporality,
            Some(Temporality::Fixed { month: 5, day: 1 })
        );

        // Aucune coupure en 1970 : ensemble actif et spécificité (G en
        // position 0 dans les deux chaînes) inchangés pour ce slug.
        let adal = reg.get("adal").unwrap();
        assert_eq!(bounds(adal), vec![(1996, 2399)]);
        assert_eq!(spec(adal), vec![0]);
    }

    #[test]
    fn composition_change_same_year_as_feast_version() {
        let g = r#"
version: 1
class: sanctus
history:
  - from: 1969
    to: 1999
    date: { month: 3, day: 3 }
    precedence: 12
    nature: memoria
    color: albus
  - from: 2000
    date: { month: 3, day: 3 }
    precedence: 10
    nature: memoria
    color: albus
"#;
        let c = "version: 1\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("f", g)]), (C, &[("f", c)])]);
        let epochs = vec![ep(1969, 1999, &[G]), ep(2000, 2399, &[G, C])];
        let f = merge_effective(&epochs, &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 1999), (2000, 2399)]);
        assert_eq!(f.history[1].precedence, p(10));
        assert_eq!(f.history[1].color, Some(Color::Rubeus));
    }

    // ── Racine : class, history absent ────────────────────────────────────────

    #[test]
    fn class_absent_inherits_and_identical_is_accepted() {
        let d_same = "version: 1\nclass: sanctus\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d_same)])]);
        let reg = merge_effective(&whole(&[G, D]), &srcs).unwrap();
        assert_eq!(reg.get("s").unwrap().class, Some(LiturgicalClass::Sanctus));
    }

    #[test]
    fn class_conflict_is_an_error() {
        let d = "version: 1\nclass: dominus\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::ClassConflict {
                first_class: LiturgicalClass::Sanctus,
                second_class: LiturgicalClass::Dominus,
                ..
            }
        ));
    }

    #[test]
    fn new_slug_without_class_is_an_error() {
        let d = r#"
version: 1
history:
  - date: { month: 9, day: 9 }
    precedence: 4
    nature: sollemnitas
    color: albus
"#;
        let srcs = sources(&[(G, &[]), (D, &[("n", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::MissingClassAfterMerge { .. })
        ));
    }

    #[test]
    fn history_absent_delta_accepted_when_introduced_before() {
        let d = "version: 1\nclass: sanctus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("s")
            .unwrap()
            .clone();
        // Le delta sans historique ne contribue à aucun segment.
        assert_eq!(spec(&f), vec![0]);
    }

    #[test]
    fn new_slug_without_history_is_an_error() {
        let d = "version: 1\nclass: sanctus\n";
        let srcs = sources(&[(G, &[]), (D, &[("arcadii", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::FeastWithoutHistory { year: 1969, .. }
        ));
    }

    // ── Champs requis et validations après fusion ───────────────────────────

    #[test]
    fn missing_temporality_reports_segment_bounds() {
        let g = "version: 1\nclass: sanctus\nhistory:\n  - from: 1990\n    precedence: 12\n    nature: memoria\n    color: albus\n";
        let srcs = sources(&[(G, &[("f", g)])]);
        let err = merge_effective(&whole(&[G]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::MissingTemporality {
                from: 1990,
                to: 9999,
                ..
            }
        ));
    }

    #[test]
    fn missing_required_fields_report_field_and_bounds() {
        for (field, body) in [
            ("precedence", "    nature: memoria\n    color: albus\n"),
            ("nature", "    precedence: 12\n    color: albus\n"),
            ("color", "    precedence: 12\n    nature: memoria\n"),
        ] {
            let g = format!(
                "version: 1\nclass: sanctus\nhistory:\n  - to: 2000\n    date: {{ month: 1, day: 2 }}\n{body}"
            );
            let srcs = sources(&[(G, &[("f", g.as_str())])]);
            let err = merge_effective(&whole(&[G]), &srcs).unwrap_err();
            match err {
                ForgeError::MissingEffectiveField {
                    field: f, from, to, ..
                } => assert_eq!((f, from, to), (field, 1969, 2000)),
                other => panic!("{field} : {other:?}"),
            }
        }
    }

    #[test]
    fn local_only_segment_missing_fields_fails() {
        // Union : D actif seul (G inactif) sans couleur → erreur.
        let g = "version: 1\nclass: sanctus\nhistory:\n  - to: 1999\n    date: { month: 1, day: 2 }\n    precedence: 12\n    nature: memoria\n    color: albus\n";
        let d = "version: 1\nhistory:\n  - from: 2000\n    date: { month: 1, day: 2 }\n    precedence: 12\n    nature: memoria\n";
        let srcs = sources(&[(G, &[("f", g)]), (D, &[("f", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::MissingEffectiveField {
                field: "color",
                from: 2000,
                ..
            }
        ));
    }

    #[test]
    fn memoria_with_inherited_precedence_rejected_after_merge() {
        let g = "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 1, day: 2 }\n    precedence: 7\n    nature: festum\n    color: albus\n";
        let d = "version: 1\nhistory:\n  - nature: memoria\n";
        let srcs = sources(&[(G, &[("f", g)]), (D, &[("f", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidMemoriaPrecedence { .. })
        ));
    }

    #[test]
    fn vigil_with_inherited_non_sollemnitas_rejected_after_merge() {
        let d = "version: 1\nhistory:\n  - has_vigil_mass: true\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::VigiliaNonSollemnitas { .. })
        ));
    }

    #[test]
    fn unknown_collides_target_rejected_on_effective_registry() {
        let d =
            "version: 1\nhistory:\n  - transfers:\n      - collides: absent\n        offset: 1\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::UnknownCollidesTarget { .. })
        ));
    }

    #[test]
    fn missing_chain_source_is_an_error() {
        let srcs = sources(&[(G, &[])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Composition(CompositionError::UnknownSource { .. })
        ));
    }

    // ── Spécificité par segment ────────────────────────────────

    /// La spécificité n'est pas le maximum sur toute la plage mais la position
    /// du contributeur le plus spécifique de chaque segment (E2).
    #[test]
    fn specificity_is_per_segment_max_chain_position() {
        let d = "version: 1\nhistory:\n  - from: 2050\n    to: 2060\n    color: rubeus\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (C, &[]), (D, &[("f", d)])]);
        let f = merge_effective(&whole(&[G, C, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 2049), (2050, 2060), (2061, 9999)]);
        assert_eq!(
            spec(&f),
            vec![0, 2, 0],
            "D (position 2) seulement en 2050–2060"
        );
    }

    /// E1 — la chaîne change sans que l'ensemble actif du slug change : la
    /// position de D passe de 1 à 2 ; le segment est coupé.
    #[test]
    fn chain_change_shifts_position_and_splits_segment() {
        let delta = "version: 1\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (C, &[]), (D, &[("f", delta)])]);
        let epochs = vec![ep(1969, 1999, &[G, D]), ep(2000, 2399, &[G, C, D])];
        let f = merge_effective(&epochs, &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 1999), (2000, 2399)]);
        assert_eq!(spec(&f), vec![1, 2]);
        // Valeurs fusionnées identiques : seule la spécificité justifie la coupure.
        assert_eq!(f.history[0].color, f.history[1].color);
    }

    /// E4 — remplace `technical_scope_mapping` et `scope_same_rank_*` : deux
    /// sources de même type ont des spécificités distinctes, données par
    /// leur position dans la chaîne (jamais par leur type).
    #[test]
    fn sibling_sources_have_distinct_specificity() {
        let d2 = "dioecesana/d2";
        let delta = "version: 1\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[
            (G, &[("f", FULL_G), ("g", FULL_G)]),
            (D, &[("f", delta)]),
            (d2, &[("g", delta)]),
        ]);
        let reg = merge_effective(&whole(&[G, D, d2]), &srcs).unwrap();
        assert_eq!(spec(reg.get("f").unwrap()), vec![1]);
        assert_eq!(spec(reg.get("g").unwrap()), vec![2]);

        // Même type à des époques différentes : position de l'époque.
        let c2 = "conferentiarum/c2";
        let srcs = sources(&[
            (G, &[("f", FULL_G)]),
            (C, &[("f", delta)]),
            (c2, &[("f", delta)]),
            (D, &[]),
        ]);
        let epochs = vec![ep(1969, 1999, &[G, C, D]), ep(2000, 2399, &[G, c2, D])];
        let f = merge_effective(&epochs, &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(spec(&f), vec![1, 1]);
        assert_eq!(
            bounds(&f),
            vec![(1969, 1999), (2000, 2399)],
            "sources actives différentes"
        );
    }

    /// D3d-2 — une entrée active sans aucun champ surchargé contribue.
    #[test]
    fn empty_local_entry_counts_as_contribution() {
        let empty = "version: 1\nhistory:\n  - from: 1990\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", empty)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 1989), (1990, 9999)]);
        assert_eq!(spec(&f), vec![0, 1]);
        assert_eq!(
            f.history[0].color, f.history[1].color,
            "aucune valeur surchargée"
        );
    }

    // ── Introductrices et surcharges entre époques ───────────────────────────

    /// L'introductrice (generale) reste la même ; les surcharges plus
    /// spécifiques varient d'une époque à l'autre.
    #[test]
    fn overrides_varying_across_epochs_build_one_entry() {
        let d = "version: 1\nhistory:\n  - precedence: 4\n    nature: sollemnitas\n";
        let c = "version: 1\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (C, &[("s", c)]), (D, &[("s", d)])]);
        let epochs = vec![
            ep(1969, 1969, &[G]),
            ep(1970, 1999, &[G, C, D]),
            ep(2000, 2399, &[G, D]),
        ];
        let reg = merge_effective(&epochs, &srcs).unwrap();
        assert!(reg.get("s").is_some());
    }

    /// L'introductrice change d'une époque à l'autre. Pendant global :
    /// `identity::tests::introducers_of_several_sources_give_one_identity`.
    #[test]
    fn introducer_change_between_epochs_builds_one_entry() {
        let c2 = "conferentiarum/c2";
        let def = "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 4, day: 4 }\n    precedence: 12\n    nature: memoria\n    color: albus\n";
        let srcs = sources(&[(G, &[]), (C, &[("x", def)]), (c2, &[("x", def)]), (D, &[])]);
        let epochs = vec![ep(1969, 1999, &[G, C, D]), ep(2000, 2399, &[G, c2, D])];
        let reg = merge_effective(&epochs, &srcs).unwrap();
        assert!(reg.get("x").is_some());
    }

    // ── Époques ─────────────────────────────────────────────────────────────

    #[test]
    fn epochs_of_generale_cover_whole_range() {
        let g = CompositionGraph::load(std::path::Path::new("/nonexistent"), &sid(G)).unwrap();
        let e = composition_epochs(&g, &sid(G)).unwrap();
        assert_eq!(e, vec![ep(MIN_SUPPORTED_YEAR, MAX_CORPUS_YEAR, &[G])]);
    }

    // ── V-T7 — règles de transfert sur segment non transférable ─────────────

    fn with_rule(precedence: u8, nature: &str, transfers: &str) -> String {
        format!(
            "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: 8, day: 15 }}\n    \
             precedence: {precedence}\n    nature: {nature}\n    color: albus\n    transfers: {transfers}\n"
        )
    }

    const RULE: &str = "[{ collides: s, offset: 1 }]";

    fn merge_one(yaml: &str) -> Result<FeastRegistry, ForgeError> {
        let srcs = sources(&[(G, &[("f", yaml), ("s", FULL_G)])]);
        merge_effective(&whole(&[G]), &srcs)
    }

    #[test]
    fn transfer_rule_on_non_transferable_segment_is_rejected() {
        for (precedence, nature) in [
            (7, "festum"),
            (8, "festum"),
            (10, "memoria"),
            (12, "commemoratio"),
            (13, "feria"),
            (6, "dominica"),
            (3, "feria"),
        ] {
            let err = merge_one(&with_rule(precedence, nature, RULE)).unwrap_err();
            assert!(
                matches!(
                    &err,
                    ForgeError::TransferOnNonTransferable { slug, from: 1969, to: 9999, precedence: p, .. }
                        if slug == "f" && *p == precedence
                ),
                "{precedence} {nature} : {err:?}"
            );
        }
    }

    #[test]
    fn transfer_rule_on_transferable_segment_is_accepted() {
        for (precedence, nature) in [(1, "sollemnitas"), (3, "sollemnitas"), (6, "festum")] {
            let reg = merge_one(&with_rule(precedence, nature, RULE)).unwrap();
            assert_eq!(reg.get("f").unwrap().history[0].transfers.len(), 1);
        }
    }

    #[test]
    fn empty_transfer_list_is_valid_on_non_transferable_segment() {
        let reg = merge_one(&with_rule(8, "festum", "[]")).unwrap();
        assert!(reg.get("f").unwrap().history[0].transfers.is_empty());
    }

    #[test]
    fn transfer_eligibility_is_checked_on_effective_segments() {
        let g = with_rule(3, "sollemnitas", RULE);
        // La surcharge rend la règle héritée inopérante, à partir de 2000.
        let demoted =
            "version: 1\nhistory:\n  - from: 2000\n    precedence: 8\n    nature: festum\n";
        let neutralized = "version: 1\nhistory:\n  - from: 2000\n    precedence: 8\n    nature: festum\n    transfers: []\n";

        let srcs = sources(&[(G, &[("f", &g), ("s", FULL_G)]), (D, &[("f", demoted)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(
            matches!(
                err,
                ForgeError::TransferOnNonTransferable {
                    from: 2000,
                    to: 9999,
                    precedence: 8,
                    ..
                }
            ),
            "{err:?}"
        );

        let srcs = sources(&[(G, &[("f", &g), ("s", FULL_G)]), (D, &[("f", neutralized)])]);
        assert!(merge_effective(&whole(&[G, D]), &srcs).is_ok());
    }
}
