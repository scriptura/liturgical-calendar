//! Lot 2 — registre effectif d'une cible.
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
//! - **Fusion** : pour chaque champ historique, la valeur de l'entrée active
//!   la plus spécifique qui le fournit ; absence = héritage. Temporalité et
//!   `transfers` sont des blocs atomiques. Défauts (`has_vigil_mass = false`,
//!   `transfers = []`) appliqués après fusion seulement.
//! - **Segmentation (sweep)** : points de rupture = bornes des époques et
//!   bornes `from` / `to + 1` des entrées des sources qui définissent le slug.
//!   Deux intervalles adjacents sont réunis si et seulement si leur ensemble
//!   actif de couples `(SourceId, indice d'entrée)` est identique — jamais sur
//!   la seule égalité des valeurs fusionnées.
//! - **Racine** : `class` immuable (déclarations explicites identiques
//!   exigées) ; `category` fixée par la première source introductrice
//!   (général → spécifique) ; `scope` technique dérivé de la source
//!   contributrice la plus spécifique (provisoire jusqu'au Lot 3).
//!
//! # Responsabilités
//!
//! - [`build_effective_registry`] : seule fonction d'I/O (précondition
//!   `generale/`, chargement du graphe, chargement unique de chaque source).
//! - [`composition_epochs`], [`merge_effective`] : fonctions pures.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::composition::{
    CompositionError, CompositionGraph, SourceCategory, SourceId, YEAR_MAX, YEAR_MIN,
};
use crate::error::{ForgeError, ParseError};
use crate::ingestion::{SourceRegistry, load_source, validate_collides_targets};
use crate::parsing::{SourceFeast, SourceHistoryEntry, validate_field_combination};
use crate::registry::{FeastDef, FeastHistoryEntry, FeastRegistry, LiturgicalClass, Scope};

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

/// Découpe 1969–2399 en époques de chaîne constante.
///
/// Évalue `graph.chain(target, y)` pour chaque année : toute erreur de
/// composition (cycle effectif, `include` actif vers une source non
/// applicable) remonte pour la première année fautive, comme
/// [`CompositionGraph::validate_all_years`].
pub fn composition_epochs(
    graph: &CompositionGraph,
    target: &SourceId,
) -> Result<Vec<CompositionEpoch>, CompositionError> {
    let mut epochs: Vec<CompositionEpoch> = Vec::new();
    for year in YEAR_MIN..=YEAR_MAX {
        let chain = graph.chain(target, year)?;
        match epochs.last_mut() {
            Some(last) if last.chain == chain => last.to = year,
            _ => epochs.push(CompositionEpoch {
                from: year,
                to: year,
                chain,
            }),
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
/// 4. fusion temporelle et validations ([`merge_effective`]).
///
/// Non raccordé au CLI (Lot 5).
pub fn build_effective_registry(
    rite_root: &Path,
    target: &SourceId,
) -> Result<FeastRegistry, ForgeError> {
    let generale = rite_root.join(SourceId::GENERALE);
    if !generale.is_dir() {
        return Err(ForgeError::GeneraleMissing { path: generale });
    }
    let graph = CompositionGraph::load(rite_root, target)?;
    let epochs = composition_epochs(&graph, target)?;
    let sources = load_epoch_sources(rite_root, &epochs)?;
    merge_effective(&epochs, &sources)
}

// ---------------------------------------------------------------------------
// Fusion (pure)
// ---------------------------------------------------------------------------

/// Fusionne les sources selon les époques. Fonction pure et déterministe
/// (itération `BTreeMap` / `BTreeSet`).
///
/// `sources` doit contenir chaque source des chaînes ; les entrées
/// surnuméraires sont ignorées (aucune source hors chaîne ne contribue).
pub fn merge_effective(
    epochs: &[CompositionEpoch],
    sources: &BTreeMap<SourceId, SourceRegistry>,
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

    let slugs: BTreeSet<&str> = epochs
        .iter()
        .flat_map(|e| e.chain.iter())
        .flat_map(|id| sources[id].feasts.keys().map(String::as_str))
        .collect();

    let mut registry = FeastRegistry::new();
    for slug in slugs {
        if let Some(def) = merge_feast(slug, epochs, sources)? {
            registry.insert(def);
        }
    }

    // V-T2 rejouée sur le registre effectif.
    validate_collides_targets(&registry)?;
    Ok(registry)
}

/// Couple actif : (source, indice de l'entrée dans `history` de la source).
type Active<'a> = Vec<(&'a SourceId, usize)>;

fn scope_rank(id: &SourceId) -> u8 {
    match id.category() {
        SourceCategory::Generale => 0,
        SourceCategory::Conferentiarum => 1,
        SourceCategory::Dioecesana | SourceCategory::Alia => 2,
    }
}

/// Compartiment **provisoire de résolution** (`FeastDef.scope`, lu par
/// `resolution.rs` pour V7b et §3.1) jusqu'à la spécificité par segment du
/// Lot 3d. Ne participe pas à l'identité : le compartiment des FeastID est
/// établi par l'univers global (`identity.rs`). Pour `alia/`, `Diocesan`
/// n'est qu'un compartiment technique.
fn technical_scope(id: &SourceId) -> Scope {
    let slug = || {
        id.as_str()
            .split_once('/')
            .map(|(_, s)| s.to_string())
            .unwrap_or_default()
    };
    match id.category() {
        SourceCategory::Generale => Scope::Universal,
        SourceCategory::Conferentiarum => Scope::National(slug()),
        SourceCategory::Dioecesana | SourceCategory::Alia => Scope::Diocesan(slug()),
    }
}

fn merge_feast(
    slug: &str,
    epochs: &[CompositionEpoch],
    sources: &BTreeMap<SourceId, SourceRegistry>,
) -> Result<Option<FeastDef>, ForgeError> {
    let def_in = |id: &SourceId| -> Option<&SourceFeast> { sources[id].feasts.get(slug) };
    let history_in = |id: &SourceId| -> Option<&Vec<SourceHistoryEntry>> {
        def_in(id).and_then(|f| f.history.as_ref())
    };

    // ── Introduction, deltas sans history ───────────────────────────────────
    //
    // Par époque : la première source (général → spécifique) qui définit le
    // slug avec un historique l'introduit. Un delta sans historique doit être
    // précédé dans la chaîne d'une source introductrice.
    //
    // Lot 3c : aucune catégorie n'est calculée ni contrôlée ici. La catégorie
    // d'identité relève exclusivement de l'univers global du rite
    // (`identity.rs`, règle A3) ; le registre effectif porte `category: None`.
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
    if !introduced_somewhere {
        // Slug défini uniquement par des sources hors chaîne : impossible par
        // construction de `merge_effective`, mais rien à produire.
        return Ok(None);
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
        }
    }
    let cuts: Vec<u16> = cuts.into_iter().collect();

    // Intervalles élémentaires → segments (réunion sur ensemble actif identique).
    let mut segments: Vec<(u16, u16, Active<'_>)> = Vec::new();
    for w in cuts.windows(2) {
        let (from, to) = (w[0], w[1] - 1);
        let Some(epoch) = epochs.iter().find(|e| e.from <= from && from <= e.to) else {
            continue;
        };
        let active: Active<'_> = epoch
            .chain
            .iter()
            .filter_map(|id| {
                history_in(id)?
                    .iter()
                    .position(|e| e.from <= from && from <= e.to)
                    .map(|idx| (id, idx))
            })
            .collect();
        if active.is_empty() {
            continue;
        }
        match segments.last_mut() {
            Some(last) if last.1 + 1 == from && last.2 == active => last.1 = to,
            _ => segments.push((from, to, active)),
        }
    }

    if segments.is_empty() {
        // Jamais actif sur 1969–2399 pour cette cible : aucune contribution.
        return Ok(None);
    }

    let Some((_, class)) = class else {
        return Err(ParseError::MissingClassAfterMerge {
            slug: slug.to_string(),
        }
        .into());
    };

    // ── Fusion champ par champ, validation, scope ───────────────────────────
    let mut history: Vec<FeastHistoryEntry> = Vec::with_capacity(segments.len());
    let mut scope_src: Option<&SourceId> = None;

    for (from, to, active) in &segments {
        let (from, to) = (*from, *to);
        let mut temporality = None;
        let mut precedence = None;
        let mut nature = None;
        let mut color = None;
        let mut period = None;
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
            if e.period.is_some() {
                period.clone_from(&e.period);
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

        // Scope technique (arbitrage Lot 2, Q2) : rang maximal parmi les
        // sources contributrices ; à rang égal, la première chronologiquement
        // puis, dans une même époque, la première dans l'ordre de la chaîne
        // (général → spécifique). Comparaison stricte : une source de même
        // rang rencontrée plus tard ne remplace jamais la valeur retenue.
        for &(id, _) in active {
            if scope_src.is_none_or(|s| scope_rank(id) > scope_rank(s)) {
                scope_src = Some(id);
            }
        }

        history.push(FeastHistoryEntry {
            from,
            to,
            temporality: Some(temporality),
            precedence: Some(precedence),
            nature: Some(nature),
            color: Some(color),
            period,
            has_vigil_mass,
            transfers,
        });
    }

    let scope = technical_scope(scope_src.expect("au moins un segment"));

    Ok(Some(FeastDef {
        slug: slug.to_string(),
        scope,
        category: None,
        class: Some(class),
        history,
    }))
}

// ---------------------------------------------------------------------------
// Tests unitaires (fonctions pures, sans I/O)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsing::parse_source_feast;
    use crate::registry::{Color, Nature, Temporality, TransferTarget};

    const G: &str = "generale";
    const C: &str = "conferentiarum/c";
    const D: &str = "dioecesana/d";

    fn sid(s: &str) -> SourceId {
        SourceId::parse(s).unwrap()
    }

    type Sources = BTreeMap<SourceId, SourceRegistry>;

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
        vec![ep(YEAR_MIN, YEAR_MAX, chain)]
    }

    fn bounds(def: &FeastDef) -> Vec<(u16, u16)> {
        def.history.iter().map(|e| (e.from, e.to)).collect()
    }

    /// Precedence YAML (1–13) → interne.
    fn p(yaml: u8) -> Option<u8> {
        Some(yaml - 1)
    }

    const FULL_G: &str = r#"
version: 1
category: 1
class: saint
history:
  - date: { month: 5, day: 1 }
    precedence: 10
    nature: memoria
    color: albus
    period: tempus_paschale
"#;

    // ── 7.1 Fusion non temporelle et présence ───────────────────────────────

    #[test]
    fn generale_only_reproduces_source() {
        let iosephi = r#"
version: 1
category: 1
class: saint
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
        assert_eq!(bounds(f), vec![(1969, 2007), (2008, 2399)]);
        assert_eq!(f.scope, Scope::Universal);
        // Lot 3c : le registre effectif ne porte pas de catégorie.
        assert_eq!(f.category, None);
        assert_eq!(f.history[0].transfers.len(), 1);
        assert!(f.history[1].transfers.is_empty());
        assert!(!f.history[0].has_vigil_mass);
    }

    #[test]
    fn chain_g_c_d_single_field_override_keeps_inherited() {
        let c = "version: 1\ncategory: 3\nhistory:\n  - color: rubeus\n";
        let d = "version: 1\ncategory: 2\nhistory:\n  - precedence: 11\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (C, &[("s", c)]), (D, &[("s", d)])]);
        let reg = merge_effective(&whole(&[G, C, D]), &srcs).unwrap();
        let e = &reg.get("s").unwrap().history[0];
        assert_eq!(e.temporality, Some(Temporality::Fixed { month: 5, day: 1 }));
        assert_eq!(e.precedence, p(11)); // D
        assert_eq!(e.nature, Some(Nature::Memoria)); // G
        assert_eq!(e.color, Some(Color::Rubeus)); // C
        assert_eq!(
            e.period,
            Some(crate::registry::LiturgicalPeriod::TempusPaschale)
        ); // G
        let f = reg.get("s").unwrap();
        assert_eq!(f.category, None, "catégorie : univers global (Lot 3c)");
        assert_eq!(f.scope, Scope::Diocesan("d".into()));
    }

    #[test]
    fn feast_only_in_generale_and_feast_introduced_locally() {
        let local = r#"
version: 1
category: 2
class: proper
history:
  - date: { month: 9, day: 9 }
    precedence: 4
    nature: sollemnitas
    color: albus
"#;
        let srcs = sources(&[(G, &[("g_only", FULL_G)]), (D, &[("local", local)])]);
        let reg = merge_effective(&whole(&[G, D]), &srcs).unwrap();
        assert_eq!(reg.get("g_only").unwrap().scope, Scope::Universal);
        let l = reg.get("local").unwrap();
        assert_eq!(l.category, None);
        assert_eq!(l.scope, Scope::Diocesan("d".into()));
        assert_eq!(bounds(l), vec![(1969, 2399)]);
    }

    #[test]
    fn explicit_false_and_empty_list_override_absence_inherits() {
        let g = r#"
version: 1
category: 1
class: lord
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
        let d_override =
            "version: 1\ncategory: 1\nhistory:\n  - has_vigil_mass: false\n    transfers: []\n";
        let d_absent = "version: 1\ncategory: 1\nhistory:\n  - color: aureus\n";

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
        assert_eq!(e.color, Some(Color::Aureus));
    }

    #[test]
    fn deterministic_output() {
        let c =
            "version: 1\ncategory: 3\nhistory:\n  - from: 1980\n    to: 1990\n    color: rubeus\n";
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
        let c = "version: 1\ncategory: 1\nhistory:\n  - color: rubeus\n";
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
category: 1
class: saint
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
category: 1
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
            vec![(1969, 1984), (1985, 1999), (2000, 2009), (2010, 2399)]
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
        // G : 1969–1979 et 1990–2399 (trou 1980–1989) ; D comble 1983–1985 seul.
        let g = r#"
version: 1
category: 1
class: saint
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
category: 1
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
        assert_eq!(bounds(&f), vec![(1969, 1979), (1983, 1985), (1990, 2399)]);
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
        let d = "version: 1\ncategory: 1\nhistory:\n  - from: 2000\n    color: albus\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(bounds(&f), vec![(1969, 1999), (2000, 2399)]);
        assert_eq!(f.history[0].color, f.history[1].color);
    }

    #[test]
    fn temporality_can_change_and_come_back() {
        let g = r#"
version: 1
category: 0
class: lord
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
category: 0
class: lord
history:
  - date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let epi_c = r#"
version: 1
category: 0
history:
  - mobile: { anchor: epiphania, offset: 0 }
"#;
        let ben_c = "version: 1\ncategory: 1\nhistory:\n  - precedence: 8\n    nature: festum\n";
        let adal_g = r#"
version: 1
category: 1
class: saint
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
        assert_eq!(epi.scope, Scope::National("c".into()));

        let ben = reg.get("ben").unwrap();
        assert_eq!(bounds(ben), vec![(1969, 1969), (1970, 2399)]);
        assert_eq!(ben.history[1].nature, Some(Nature::Festum));
        assert_eq!(
            ben.history[1].temporality,
            Some(Temporality::Fixed { month: 5, day: 1 })
        );

        // Aucune coupure en 1970 : ensemble actif inchangé pour ce slug.
        let adal = reg.get("adal").unwrap();
        assert_eq!(bounds(adal), vec![(1996, 2399)]);
        assert_eq!(adal.scope, Scope::Universal);
    }

    #[test]
    fn composition_change_same_year_as_feast_version() {
        let g = r#"
version: 1
category: 1
class: saint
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
        let c = "version: 1\ncategory: 1\nhistory:\n  - color: rubeus\n";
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

    // ── Racine : class, category, history absent ────────────────────────────

    #[test]
    fn class_absent_inherits_and_identical_is_accepted() {
        let d_same = "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d_same)])]);
        let reg = merge_effective(&whole(&[G, D]), &srcs).unwrap();
        assert_eq!(reg.get("s").unwrap().class, Some(LiturgicalClass::Saint));
    }

    #[test]
    fn class_conflict_is_an_error() {
        let d = "version: 1\ncategory: 1\nclass: lord\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::ClassConflict {
                first_class: LiturgicalClass::Saint,
                second_class: LiturgicalClass::Lord,
                ..
            }
        ));
    }

    #[test]
    fn new_slug_without_class_is_an_error() {
        let d = r#"
version: 1
category: 2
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

    /// Lot 3c (réécriture de `category_first_introduction_not_overridden`) :
    /// cas stephani, 1 dans generale et 2 dans le propre diocésain. Le
    /// registre se construit et ne porte aucune catégorie ; le non-remplacement
    /// de la catégorie de l'introductrice est prouvé globalement
    /// (`identity::tests::min_rank_category_wins_over_more_specific_reintroduction`).
    #[test]
    fn delta_category_is_not_carried_by_effective_registry() {
        let d = "version: 1\ncategory: 2\nhistory:\n  - precedence: 4\n    nature: sollemnitas\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d)])]);
        let reg = merge_effective(&whole(&[G, D]), &srcs).unwrap();
        assert_eq!(reg.get("s").unwrap().category, None);
    }

    /// Lot 3c (réécriture de `category_conflict_between_epoch_introducers`) :
    /// le contrôle par chaîne (Lot 2, Q1) est supersédé par la règle globale
    /// A3. Un changement d'introductrice entre époques ne produit plus, à lui
    /// seul, d'erreur dans le registre effectif. Le même scénario (deux
    /// introductrices de rang 1 aux catégories 3 et 1) est détecté par
    /// l'univers global :
    /// `identity::tests::former_epoch_conflict_scenario_is_detected_globally`.
    #[test]
    fn epoch_introducer_change_with_different_category_is_accepted() {
        let c2 = "conferentiarum/c2";
        let c_def = |cat: u8| {
            format!(
                "version: 1\ncategory: {cat}\nclass: saint\nhistory:\n  - date: {{ month: 4, day: 4 }}\n    precedence: 12\n    nature: memoria\n    color: albus\n"
            )
        };
        let (a, b) = (c_def(3), c_def(1));
        let srcs = sources(&[
            (G, &[]),
            (C, &[("x", a.as_str())]),
            (c2, &[("x", b.as_str())]),
            (D, &[]),
        ]);
        let epochs = vec![ep(1969, 1999, &[G, C, D]), ep(2000, 2399, &[G, c2, D])];
        let reg = merge_effective(&epochs, &srcs).unwrap();
        let f = reg.get("x").unwrap();
        assert_eq!(f.category, None);
        assert_eq!(bounds(f), vec![(1969, 1999), (2000, 2399)]);
    }

    #[test]
    fn history_absent_delta_accepted_when_introduced_before() {
        let d = "version: 1\ncategory: 3\nclass: saint\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (D, &[("s", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("s")
            .unwrap()
            .clone();
        assert_eq!(f.category, None);
        // Le delta sans historique ne contribue à aucun segment.
        assert_eq!(f.scope, Scope::Universal);
    }

    #[test]
    fn new_slug_without_history_is_an_error() {
        let d = "version: 1\ncategory: 3\nclass: saint\n";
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
        let g = "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - from: 1990\n    precedence: 12\n    nature: memoria\n    color: albus\n";
        let srcs = sources(&[(G, &[("f", g)])]);
        let err = merge_effective(&whole(&[G]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::MissingTemporality {
                from: 1990,
                to: 2399,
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
                "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - to: 2000\n    date: {{ month: 1, day: 2 }}\n{body}"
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
        let g = "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - to: 1999\n    date: { month: 1, day: 2 }\n    precedence: 12\n    nature: memoria\n    color: albus\n";
        let d = "version: 1\ncategory: 1\nhistory:\n  - from: 2000\n    date: { month: 1, day: 2 }\n    precedence: 12\n    nature: memoria\n";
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
        let g = "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - date: { month: 1, day: 2 }\n    precedence: 7\n    nature: festum\n    color: albus\n";
        let d = "version: 1\ncategory: 1\nhistory:\n  - nature: memoria\n";
        let srcs = sources(&[(G, &[("f", g)]), (D, &[("f", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidMemoriaPrecedence { .. })
        ));
    }

    #[test]
    fn vigil_with_inherited_non_sollemnitas_rejected_after_merge() {
        let d = "version: 1\ncategory: 1\nhistory:\n  - has_vigil_mass: true\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", d)])]);
        let err = merge_effective(&whole(&[G, D]), &srcs).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::VigiliaNonSollemnitas { .. })
        ));
    }

    #[test]
    fn unknown_collides_target_rejected_on_effective_registry() {
        let d = "version: 1\ncategory: 1\nhistory:\n  - transfers:\n      - collides: absent\n        offset: 1\n";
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

    // ── Scope technique provisoire ──────────────────────────────────────────

    #[test]
    fn technical_scope_mapping() {
        assert_eq!(technical_scope(&sid(G)), Scope::Universal);
        assert_eq!(technical_scope(&sid(C)), Scope::National("c".into()));
        assert_eq!(technical_scope(&sid(D)), Scope::Diocesan("d".into()));
        assert_eq!(technical_scope(&sid("alia/z")), Scope::Diocesan("z".into()));
    }

    #[test]
    fn scope_is_most_specific_contributor_over_whole_range() {
        // D ne contribue qu'en 2050–2060 : scope Diocesan pour tout le slug.
        let d =
            "version: 1\ncategory: 1\nhistory:\n  - from: 2050\n    to: 2060\n    color: rubeus\n";
        let srcs = sources(&[(G, &[("f", FULL_G)]), (D, &[("f", d)])]);
        let f = merge_effective(&whole(&[G, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(f.scope, Scope::Diocesan("d".into()));
        assert_eq!(bounds(&f), vec![(1969, 2049), (2050, 2060), (2061, 2399)]);
    }

    /// Q2 — même rang à des époques différentes : la première
    /// chronologiquement est conservée.
    #[test]
    fn scope_same_rank_across_epochs_first_chronologically() {
        let c2 = "conferentiarum/c2";
        let delta = "version: 1\ncategory: 1\nhistory:\n  - color: rubeus\n";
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
        assert_eq!(f.scope, Scope::National("c".into()));
    }

    /// Q2 — même rang dans une même époque : ordre de la chaîne,
    /// général → spécifique (la première rencontrée est conservée).
    #[test]
    fn scope_same_rank_within_epoch_follows_chain_order() {
        let alia = "alia/x";
        let delta = "version: 1\ncategory: 1\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[
            (G, &[("f", FULL_G)]),
            (alia, &[("f", delta)]),
            (D, &[("f", delta)]),
        ]);
        let f = merge_effective(&whole(&[G, alia, D]), &srcs)
            .unwrap()
            .get("f")
            .unwrap()
            .clone();
        assert_eq!(f.scope, Scope::Diocesan("x".into()));
    }

    // ── Q1 — stabilité de category entre époques (règles 1 à 3) ─────────────

    /// Règles 1 et 2 sur plusieurs époques : l'introductrice (generale) reste
    /// la même, la divergence des sources plus spécifiques (cas stephani)
    /// n'est jamais une erreur. Lot 3c : le registre effectif ne porte plus de
    /// catégorie ; la catégorie globale est prouvée dans `identity.rs`.
    #[test]
    fn category_stephani_divergence_across_epochs_is_not_a_conflict() {
        let d = "version: 1\ncategory: 2\nhistory:\n  - precedence: 4\n    nature: sollemnitas\n";
        let c = "version: 1\ncategory: 3\nhistory:\n  - color: rubeus\n";
        let srcs = sources(&[(G, &[("s", FULL_G)]), (C, &[("s", c)]), (D, &[("s", d)])]);
        let epochs = vec![
            ep(1969, 1969, &[G]),
            ep(1970, 1999, &[G, C, D]),
            ep(2000, 2399, &[G, D]),
        ];
        let f = merge_effective(&epochs, &srcs)
            .unwrap()
            .get("s")
            .unwrap()
            .clone();
        assert_eq!(f.category, None);
    }

    /// Règle 3, cas négatif : l'introductrice change d'une époque à l'autre
    /// mais déclare la même catégorie — aucune erreur. Lot 3c : pendant
    /// global, `identity::tests::introducer_change_between_ranks_without_category_change_gives_one_identity`.
    #[test]
    fn category_introducer_change_with_same_category_is_accepted() {
        let c2 = "conferentiarum/c2";
        let def = "version: 1\ncategory: 3\nclass: saint\nhistory:\n  - date: { month: 4, day: 4 }\n    precedence: 12\n    nature: memoria\n    color: albus\n";
        let srcs = sources(&[(G, &[]), (C, &[("x", def)]), (c2, &[("x", def)]), (D, &[])]);
        let epochs = vec![ep(1969, 1999, &[G, C, D]), ep(2000, 2399, &[G, c2, D])];
        let f = merge_effective(&epochs, &srcs)
            .unwrap()
            .get("x")
            .unwrap()
            .clone();
        assert_eq!(f.category, None);
    }

    // ── Époques ─────────────────────────────────────────────────────────────

    #[test]
    fn epochs_of_generale_cover_whole_range() {
        let g = CompositionGraph::load(std::path::Path::new("/nonexistent"), &sid(G)).unwrap();
        let e = composition_epochs(&g, &sid(G)).unwrap();
        assert_eq!(e, vec![ep(YEAR_MIN, YEAR_MAX, &[G])]);
    }
}
