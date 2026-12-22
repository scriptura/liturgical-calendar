//! Univers d'identité du rite et allocation globale des FeastID.
//!
//! L'identité d'une célébration (slug → FeastID) est commune à toutes les
//! cibles d'un rite. Elle est établie à partir de **toutes** les sources de
//! `corpus/<rite>/` (`generale`, `conferentiarum/*`, `dioecesana/*`,
//! `alia/*`, sources `DRAFT` comprises), indépendamment de toute chaîne de
//! composition, de toute cible et de toute année.
//!
//! # Étages
//!
//! 1. [`scan_identity_sources`] — seule fonction d'I/O de lecture : inventaire
//!    des sources et extraction d'un **probe minimal** par fichier de
//!    célébration (D1). Aucune validation liturgique du contenu des entrées
//!    `history`.
//! 2. [`resolve_identities`] — fonction pure : sources introductrices,
//!    compartiment initial, cohérence globale de `class`.
//! 3. [`assign_feast_ids`] — fonction pure sur le lock : l'ID épinglé fait
//!    autorité, résurrection des slugs réintroduits, allocation des nouveaux
//!    slugs, tombstoning des slugs absents de tout le rite.
//!
//! [`sync_feast_registry_lock`] enchaîne les trois étages et persiste le lock
//! à un chemin **explicite** (jamais `variant_registry.lock`).
//! [`FeastIdTable::ids_for`] est la projection en lecture seule consommée par
//! la compilation d'une cible.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::composition::{SourceCategory, SourceId};
use crate::error::{ForgeError, ParseError};
use crate::ingestion::collect_yaml_recursive;
use crate::lock::FeastRegistryLock;
use crate::parsing::{parse_class, validate_slug};
use crate::registry::{FeastRegistry, LiturgicalClass};

// ---------------------------------------------------------------------------
// Probe minimal (D1)
// ---------------------------------------------------------------------------

/// Données d'identité extraites d'un fichier de célébration d'une source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityProbe {
    pub source: SourceId,
    pub slug: String,
    /// `class` explicitement déclarée.
    pub class: Option<LiturgicalClass>,
    /// `history` présent et non vide : la source introduit le slug.
    pub introduces: bool,
}

/// Schéma racine du contrat YAML v1 réduit au minimum d'identité.
///
/// `deny_unknown_fields` : les clés racine interdites par le contrat v1
/// (`id`, `scope`, `date`, `mobile`) et toute clé inconnue sont rejetées.
/// Les entrées de `history` ne sont vérifiées que dans leur forme (mappings) ;
/// leur contenu liturgique n'est pas interprété.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlIdentityProbe {
    version: u32,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    history: Option<Vec<serde_yml::Mapping>>,
}

/// Extrait le probe d'identité d'un fichier de célébration (fonction pure).
///
/// Contrôles (D1, D4) : slug, YAML lisible, `version: 1`, `class` valide si
/// déclarée, `history` absent ou séquence non vide de mappings.
pub fn parse_identity_probe(
    source: &SourceId,
    slug: &str,
    content: &str,
) -> Result<IdentityProbe, ForgeError> {
    validate_slug(slug)?;
    let yaml: YamlIdentityProbe =
        serde_yml::from_str(content).map_err(|e| ParseError::MalformedYaml(e.to_string()))?;
    if yaml.version != 1 {
        return Err(ParseError::UnsupportedSchemaVersion(yaml.version).into());
    }
    let class = yaml.class.as_deref().map(parse_class).transpose()?;
    let introduces = match yaml.history {
        None => false,
        Some(entries) if entries.is_empty() => {
            return Err(ParseError::EmptyFeastHistory {
                slug: slug.to_string(),
            }
            .into());
        }
        Some(_) => true,
    };
    Ok(IdentityProbe {
        source: source.clone(),
        slug: slug.to_string(),
        class,
        introduces,
    })
}

// ---------------------------------------------------------------------------
// Inventaire (I/O)
// ---------------------------------------------------------------------------

/// Énumère les sources du rite, triées par `SourceId`.
///
/// `generale/` est obligatoire ([`ForgeError::GeneraleMissing`]). Sous
/// `conferentiarum/`, `dioecesana/` et `alia/` (facultatifs), chaque
/// sous-répertoire est une source et doit former un `SourceId` valide ; les
/// fichiers ordinaires sont ignorés. Le marqueur `DRAFT` n'est pas consulté.
pub fn list_rite_sources(rite_root: &Path) -> Result<Vec<SourceId>, ForgeError> {
    let generale = rite_root.join(SourceId::GENERALE);
    if !generale.is_dir() {
        return Err(ForgeError::GeneraleMissing { path: generale });
    }
    let mut sources = vec![SourceId::generale()];
    for category in ["conferentiarum", "dioecesana", "alia"] {
        let dir = rite_root.join(category);
        if !dir.is_dir() {
            continue;
        }
        for entry in fs::read_dir(&dir)? {
            let path = entry?.path();
            if !path.is_dir() {
                continue;
            }
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            sources.push(SourceId::parse(&format!("{category}/{name}"))?);
        }
    }
    sources.sort();
    Ok(sources)
}

/// Inventaire global : un probe par fichier de célébration non vide de
/// chaque source (`temporale/**` et `sanctorale/**`, `.yaml`/`.yml`).
///
/// Ni `composition.yaml`, ni `i18n/`, ni les autres fichiers ne sont lus.
/// Sortie triée par `(source, slug)`, indépendante de l'ordre du système de
/// fichiers. Un même slug présent deux fois dans une source produit
/// [`ForgeError::DuplicateSlugInSource`].
pub fn scan_identity_sources(rite_root: &Path) -> Result<Vec<IdentityProbe>, ForgeError> {
    let mut probes: Vec<IdentityProbe> = Vec::new();
    for source in list_rite_sources(rite_root)? {
        let dir = rite_root.join(source.as_str());
        let mut origins: BTreeMap<String, std::path::PathBuf> = BTreeMap::new();
        let mut source_probes: Vec<IdentityProbe> = Vec::new();
        for sub in ["temporale", "sanctorale"] {
            let sub_dir = dir.join(sub);
            if !sub_dir.is_dir() {
                continue;
            }
            let mut files = Vec::new();
            collect_yaml_recursive(&sub_dir, &mut files)?;
            files.sort();
            for path in files {
                let slug = path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                validate_slug(&slug)?;
                let content = fs::read_to_string(&path)?;
                if content.trim().is_empty() {
                    continue;
                }
                if let Some(first) = origins.get(&slug) {
                    return Err(ForgeError::DuplicateSlugInSource {
                        source: source.clone(),
                        slug,
                        first: first.clone(),
                        second: path,
                    });
                }
                source_probes.push(parse_identity_probe(&source, &slug, &content)?);
                origins.insert(slug, path);
            }
        }
        source_probes.sort_by(|a, b| a.slug.cmp(&b.slug));
        probes.extend(source_probes);
    }
    Ok(probes)
}

// ---------------------------------------------------------------------------
// Résolution des identités (pure)
// ---------------------------------------------------------------------------

/// Identité globale d'un slug.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    /// Compartiment initial (bits 15..14) : rang minimal des introductrices.
    /// N'est utilisé que pour allouer un **nouveau** slug.
    pub rank_bits: u8,
}

/// Univers d'identité du rite : slug → identité, ordre lexicographique.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IdentityUniverse {
    pub identities: BTreeMap<String, Identity>,
}

impl IdentityUniverse {
    pub fn get(&self, slug: &str) -> Option<&Identity> {
        self.identities.get(slug)
    }
    pub fn len(&self) -> usize {
        self.identities.len()
    }
    pub fn is_empty(&self) -> bool {
        self.identities.is_empty()
    }
}

/// Rang technique d'une catégorie de source (compartiment d'allocation, sans
/// sémantique canonique ni priorité de résolution).
pub fn source_rank(source: &SourceId) -> u8 {
    match source.category() {
        SourceCategory::Generale => 0,
        SourceCategory::Conferentiarum => 1,
        SourceCategory::Dioecesana | SourceCategory::Alia => 2,
    }
}

/// Établit l'univers d'identité (fonction pure, indépendante de l'ordre des
/// probes).
///
/// Pour chaque slug, en ordre lexicographique, déclarations triées par
/// `SourceId` :
///
/// - `class` : toutes les déclarations explicites doivent être identiques
///   ([`ForgeError::ClassConflict`]) ; l'absence n'est pas une erreur ici ;
/// - au moins une introductrice (`history` non vide), sinon
///   [`ForgeError::IdentityWithoutIntroducer`] ;
/// - compartiment = rang minimal des introductrices.
pub fn resolve_identities(probes: &[IdentityProbe]) -> Result<IdentityUniverse, ForgeError> {
    let mut by_slug: BTreeMap<&str, Vec<&IdentityProbe>> = BTreeMap::new();
    for p in probes {
        by_slug.entry(p.slug.as_str()).or_default().push(p);
    }

    let mut identities = BTreeMap::new();
    for (slug, mut decls) in by_slug {
        decls.sort_by(|a, b| a.source.cmp(&b.source));

        let mut first_class: Option<(&SourceId, LiturgicalClass)> = None;
        for d in &decls {
            if let Some(class) = d.class {
                match first_class {
                    None => first_class = Some((&d.source, class)),
                    Some((src, c)) if c != class => {
                        return Err(ForgeError::ClassConflict {
                            slug: slug.to_string(),
                            first_source: src.clone(),
                            first_class: c,
                            second_source: d.source.clone(),
                            second_class: class,
                        });
                    }
                    Some(_) => {}
                }
            }
        }

        let Some(min_rank) = decls
            .iter()
            .filter(|d| d.introduces)
            .map(|d| source_rank(&d.source))
            .min()
        else {
            return Err(ForgeError::IdentityWithoutIntroducer {
                slug: slug.to_string(),
                sources: decls.iter().map(|d| d.source.clone()).collect(),
            });
        };

        identities.insert(
            slug.to_string(),
            Identity {
                rank_bits: min_rank,
            },
        );
    }
    Ok(IdentityUniverse { identities })
}

// ---------------------------------------------------------------------------
// Allocation globale (pure sur le lock)
// ---------------------------------------------------------------------------

/// Table globale slug → FeastID du rite (référence de toutes les cibles).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeastIdTable {
    ids: BTreeMap<String, u16>,
}

impl FeastIdTable {
    pub fn get(&self, slug: &str) -> Option<u16> {
        self.ids.get(slug).copied()
    }

    pub fn as_map(&self) -> &BTreeMap<String, u16> {
        &self.ids
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// Projection en lecture seule pour le registre effectif d'une cible :
    /// n'alloue rien, ne tombstone rien. Un slug absent de la table produit
    /// [`ForgeError::MissingFeastId`].
    pub fn ids_for(&self, registry: &FeastRegistry) -> Result<BTreeMap<String, u16>, ForgeError> {
        registry
            .iter()
            .map(|f| {
                self.get(&f.slug)
                    .map(|id| (f.slug.clone(), id))
                    .ok_or_else(|| ForgeError::MissingFeastId {
                        slug: f.slug.clone(),
                    })
            })
            .collect()
    }
}

/// Synchronise le lock avec l'univers d'identité.
///
/// 1. tout slug actif du lock absent de l'univers (donc de tout le rite) est
///    tombstoné ;
/// 2. pour chaque slug de l'univers, en ordre lexicographique :
///    - actif dans le lock → l'ID épinglé fait autorité (compartiment
///      conservé) ;
///    - tombstoné → il récupère son ID ;
///    - inconnu → allocation dans le compartiment `rank_bits` de l'univers.
///
/// Transactionnel : en cas d'erreur, `lock` est inchangé.
pub fn assign_feast_ids(
    universe: &IdentityUniverse,
    lock: &mut FeastRegistryLock,
) -> Result<FeastIdTable, ForgeError> {
    let mut next = lock.clone();

    let retired: Vec<String> = next
        .entries
        .keys()
        .filter(|slug| !universe.identities.contains_key(slug.as_str()))
        .cloned()
        .collect();
    for slug in &retired {
        next.tombstone(slug);
    }

    let mut ids = BTreeMap::new();
    for (slug, identity) in &universe.identities {
        let id = match next.get(slug).or_else(|| next.revive(slug)) {
            Some(pinned) => pinned,
            None => next.allocate_new(slug, identity.rank_bits)?,
        };
        ids.insert(slug.clone(), id);
    }

    *lock = next;
    Ok(FeastIdTable { ids })
}

/// Point d'entrée I/O : inventaire du rite, chargement du lock, allocation
/// globale, persistance.
///
/// `lock_path` est explicite : aucun chemin n'est déduit de `rite_root` et
/// `variant_registry.lock` n'est jamais lu. Le lock n'est écrit qu'en cas de
/// succès.
pub fn sync_feast_registry_lock(
    rite_root: &Path,
    lock_path: &Path,
) -> Result<FeastIdTable, ForgeError> {
    let probes = scan_identity_sources(rite_root)?;
    let universe = resolve_identities(&probes)?;
    let mut lock = FeastRegistryLock::load(lock_path)?;
    let table = assign_feast_ids(&universe, &mut lock)?;
    lock.save(lock_path)?;
    Ok(table)
}

// ---------------------------------------------------------------------------
// Tests unitaires (fonctions pures)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn sid(s: &str) -> SourceId {
        SourceId::parse(s).unwrap()
    }

    fn probe(source: &str, slug: &str, introduces: bool) -> IdentityProbe {
        IdentityProbe {
            source: sid(source),
            slug: slug.to_string(),
            class: None,
            introduces,
        }
    }

    fn with_class(mut p: IdentityProbe, class: LiturgicalClass) -> IdentityProbe {
        p.class = Some(class);
        p
    }

    const INTRO: &str = "version: 1\nhistory:\n  - from: 1969\n";

    // ── probe ────────────────────────────────────────────────────────────────

    #[test]
    fn probe_reads_minimal_identity() {
        let p = parse_identity_probe(&sid("generale"), "s", INTRO).unwrap();
        assert!(p.introduces);
        assert_eq!(p.class, None);
    }

    #[test]
    fn probe_without_history_does_not_introduce() {
        let p = parse_identity_probe(&sid("generale"), "s", "version: 1\n").unwrap();
        assert!(!p.introduces);
    }

    #[test]
    fn probe_rejects_empty_history() {
        let r = parse_identity_probe(&sid("generale"), "s", "version: 1\nhistory: []\n");
        assert!(matches!(
            r,
            Err(ForgeError::Parse(ParseError::EmptyFeastHistory { .. }))
        ));
    }

    #[test]
    fn probe_rejects_malformed_history_shape() {
        for bad in [
            "version: 1\nhistory: 3\n",
            "version: 1\nhistory:\n  - 3\n",
            "version: 1\nhistory: { from: 1969 }\n",
        ] {
            assert!(
                matches!(
                    parse_identity_probe(&sid("generale"), "s", bad),
                    Err(ForgeError::Parse(ParseError::MalformedYaml(_)))
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn probe_ignores_liturgical_content_of_entries() {
        let y = "version: 1\nhistory:\n  - precedence: 99\n    nature: nonsense\n    mobile: { anchor: nowhere }\n";
        assert!(
            parse_identity_probe(&sid("alia/x"), "s", y)
                .unwrap()
                .introduces
        );
    }

    #[test]
    fn probe_rejects_forbidden_root_keys() {
        for key in [
            "category: 1",
            "id: 3",
            "scope: x",
            "date: { month: 1, day: 1 }",
            "mobile: { anchor: pascha, offset: 0 }",
            "unknown: 1",
        ] {
            let y = format!("version: 1\n{key}\n");
            assert!(
                matches!(
                    parse_identity_probe(&sid("generale"), "s", &y),
                    Err(ForgeError::Parse(ParseError::MalformedYaml(_)))
                ),
                "{key}"
            );
        }
    }

    #[test]
    fn probe_rejects_bad_version_and_bad_class() {
        assert!(parse_identity_probe(&sid("generale"), "s", "version: 2\n").is_err());
        assert!(parse_identity_probe(&sid("generale"), "s", "version: 1\nclass: hero\n").is_err());
        assert!(parse_identity_probe(&sid("generale"), "s", "version: 1\ncategory: [1\n").is_err());
    }

    // ── résolution ───────────────────────────────────────────────────────────

    #[test]
    fn compartment_is_min_rank_of_introducers() {
        let probes = [
            probe("generale", "stephani", true),
            probe("dioecesana/d", "stephani", true),
            probe("conferentiarum/c", "regis", true),
            probe("dioecesana/d", "regis", true),
            probe("alia/z", "local", true),
        ];
        let u = resolve_identities(&probes).unwrap();
        assert_eq!(u.get("stephani"), Some(&Identity { rank_bits: 0 }));
        assert_eq!(u.get("regis"), Some(&Identity { rank_bits: 1 }));
        assert_eq!(u.get("local"), Some(&Identity { rank_bits: 2 }));
    }

    #[test]
    fn delta_without_history_does_not_introduce() {
        let probes = [
            probe("conferentiarum/c", "s", false),
            probe("dioecesana/d", "s", true),
        ];
        let u = resolve_identities(&probes).unwrap();
        assert_eq!(u.get("s"), Some(&Identity { rank_bits: 2 }));
    }

    #[test]
    fn slug_without_introducer_is_a_global_error() {
        let probes = [
            probe("generale", "ok", true),
            probe("dioecesana/d", "orphan", false),
            probe("conferentiarum/c", "orphan", false),
        ];
        match resolve_identities(&probes) {
            Err(ForgeError::IdentityWithoutIntroducer { slug, sources }) => {
                assert_eq!(slug, "orphan");
                assert_eq!(sources, vec![sid("conferentiarum/c"), sid("dioecesana/d")]);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn coherent_multiple_introductions_give_one_identity() {
        let probes = [
            probe("dioecesana/a", "s", true),
            probe("alia/b", "s", true),
            probe("dioecesana/c", "s", true),
        ];
        let u = resolve_identities(&probes).unwrap();
        assert_eq!(u.len(), 1);
        assert_eq!(u.get("s"), Some(&Identity { rank_bits: 2 }));
    }

    /// Pendant global de `effective::tests::introducer_change_between_epochs_builds_one_entry`.
    #[test]
    fn introducers_of_several_ranks_give_one_identity() {
        let probes = [
            probe("generale", "s", true),
            probe("dioecesana/d", "s", true),
            probe("conferentiarum/c", "s", true),
        ];
        let u = resolve_identities(&probes).unwrap();
        assert_eq!(u.len(), 1);
        assert_eq!(u.get("s"), Some(&Identity { rank_bits: 0 }));
    }

    #[test]
    fn class_conflict_across_unrelated_sources() {
        let probes = [
            with_class(probe("generale", "s", true), LiturgicalClass::Sanctus),
            with_class(probe("alia/z", "s", false), LiturgicalClass::Sanctus),
            with_class(probe("dioecesana/d", "s", false), LiturgicalClass::Proprium),
        ];
        assert!(matches!(
            resolve_identities(&probes),
            Err(ForgeError::ClassConflict { .. })
        ));
        // Absence de class : pas une erreur d'identité.
        assert!(resolve_identities(&[probe("generale", "t", true)]).is_ok());
    }

    #[test]
    fn resolution_is_independent_of_probe_order() {
        let mut probes = vec![
            probe("generale", "a", true),
            probe("conferentiarum/c", "b", true),
            probe("dioecesana/d", "b", true),
            probe("alia/z", "c", true),
            probe("dioecesana/d", "c", true),
        ];
        let reference = resolve_identities(&probes).unwrap();
        probes.reverse();
        assert_eq!(resolve_identities(&probes).unwrap(), reference);
        probes.swap(0, 3);
        assert_eq!(resolve_identities(&probes).unwrap(), reference);
    }

    // ── allocation ───────────────────────────────────────────────────────────

    fn universe(items: &[(&str, u8)]) -> IdentityUniverse {
        IdentityUniverse {
            identities: items
                .iter()
                .map(|&(s, rank_bits)| (s.to_string(), Identity { rank_bits }))
                .collect(),
        }
    }

    #[test]
    fn bootstrap_allocates_lexicographically_per_compartment() {
        let mut lock = FeastRegistryLock::default();
        let t = assign_feast_ids(
            &universe(&[("b", 0), ("a", 0), ("x", 2), ("n", 1)]),
            &mut lock,
        )
        .unwrap();
        assert_eq!(t.get("a"), Some(0x0001));
        assert_eq!(t.get("b"), Some(0x0002));
        assert_eq!(t.get("n"), Some(0x4001));
        assert_eq!(t.get("x"), Some(0x8001));
    }

    #[test]
    fn pinned_id_keeps_its_compartment_when_sources_reorganise() {
        let mut lock = FeastRegistryLock::default();
        let first = assign_feast_ids(&universe(&[("s", 2)]), &mut lock).unwrap();
        // Le slug est désormais introduit par une source de rang inférieur.
        let second = assign_feast_ids(&universe(&[("s", 0)]), &mut lock).unwrap();
        assert_eq!(first.get("s"), second.get("s"));
        assert_eq!(crate::lock::rank_bits_of(second.get("s").unwrap()), 2);
    }

    #[test]
    fn slug_absent_from_rite_is_tombstoned_and_revived_with_same_id() {
        let mut lock = FeastRegistryLock::default();
        let t0 = assign_feast_ids(&universe(&[("a", 0), ("b", 0)]), &mut lock).unwrap();
        assign_feast_ids(&universe(&[("b", 0)]), &mut lock).unwrap();
        assert_eq!(
            lock.tombstones
                .get(&t0.get("a").unwrap())
                .map(String::as_str),
            Some("a")
        );
        let t2 = assign_feast_ids(&universe(&[("a", 0), ("b", 0), ("c", 0)]), &mut lock).unwrap();
        assert_eq!(t2.get("a"), t0.get("a"));
        assert_eq!(t2.get("c"), Some(0x0003));
    }

    #[test]
    fn ids_for_reports_missing_slug() {
        let mut lock = FeastRegistryLock::default();
        let t = assign_feast_ids(&universe(&[("a", 0)]), &mut lock).unwrap();
        let mut reg = FeastRegistry::new();
        reg.insert(crate::registry::FeastDef {
            slug: "zz".into(),
            class: None,
            history: vec![],
        });
        assert!(matches!(
            t.ids_for(&reg),
            Err(ForgeError::MissingFeastId { slug }) if slug == "zz"
        ));
    }

    // ── cycle de vie persisté (lock relu et réécrit à chaque build) ─────────

    /// Lock temporaire, jamais dans le corpus. Tous les slugs partagent le
    /// compartiment de rang 0.
    struct TempLock(std::path::PathBuf);
    impl TempLock {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("idlock_{}_{}", std::process::id(), tag));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempLock(dir)
        }
        fn path(&self) -> std::path::PathBuf {
            self.0.join("feast_registry.lock")
        }
        fn build(&self, slugs: &[&str]) -> BTreeMap<String, u16> {
            let items: Vec<(&str, u8)> = slugs.iter().map(|&s| (s, 0)).collect();
            let mut lock = self.lock();
            let table = assign_feast_ids(&universe(&items), &mut lock).unwrap();
            lock.save(&self.path()).unwrap();
            slugs
                .iter()
                .map(|&s| (s.to_string(), table.get(s).unwrap()))
                .collect()
        }
        fn lock(&self) -> FeastRegistryLock {
            FeastRegistryLock::load(&self.path()).unwrap()
        }
    }
    impl Drop for TempLock {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reintroduced_slug_recovers_its_id() {
        let t = TempLock::new("revive");
        let first = t.build(&["a", "b"]);
        t.build(&["b"]);
        assert_eq!(t.lock().tombstones[&first["a"]], "a");
        let again = t.build(&["a", "b"]);
        assert_eq!(again["a"], first["a"]);
        assert!(t.lock().tombstones.is_empty());
    }

    #[test]
    fn repeated_retirement_never_frees_a_reserved_id() {
        // Retrait → réintroduction → retrait : la réintroduction retrouve l'ID
        // tombstoné, le retrait suivant le tombstone de nouveau, et aucun
        // nouveau slug ne le reçoit.
        let t = TempLock::new("retire_cycle");
        let ids0 = t.build(&["s", "x"]);
        t.build(&["x"]);
        let ids1 = t.build(&["s", "x"]);
        assert_eq!(ids1["s"], ids0["s"]);
        t.build(&["x"]);
        t.build(&[]); // bucket entièrement retiré
        let ids2 = t.build(&["y", "z"]);
        for fresh in [ids2["y"], ids2["z"]] {
            assert_ne!(fresh, ids0["s"]);
            assert_ne!(fresh, ids0["x"]);
        }
        let lock = t.lock();
        assert_eq!(lock.tombstones[&ids0["s"]], "s");
        assert_eq!(lock.tombstones[&ids0["x"]], "x");
    }

    #[test]
    fn deterministic_build_sequence_never_reuses_an_id_for_another_slug() {
        // Séquence pseudo-aléatoire déterministe (LCG, graine fixe) sur un
        // univers de 12 slugs : l'association ID ↔ slug reste une bijection
        // stable sur toute la vie du lock.
        let t = TempLock::new("sequence");
        let all: Vec<String> = (0..12).map(|i| format!("s{i:02}")).collect();
        let mut seen: BTreeMap<u16, String> = BTreeMap::new();
        let mut first_id: BTreeMap<String, u16> = BTreeMap::new();
        let mut state: u64 = 0x5EED_1234;
        for _ in 0..60 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let mask = (state >> 33) as u32;
            let slugs: Vec<&str> = all
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, s)| s.as_str())
                .collect();
            let ids = t.build(&slugs);
            for (slug, &id) in &ids {
                if let Some(owner) = seen.get(&id) {
                    assert_eq!(owner, slug, "ID {id:#06x} réattribué");
                }
                seen.insert(id, slug.clone());
                assert_eq!(*first_id.entry(slug.clone()).or_insert(id), id);
            }
            t.lock().check_invariants().unwrap();
        }
    }

    #[test]
    fn identical_builds_produce_identical_lock_bytes() {
        let t = TempLock::new("bytes");
        t.build(&["a", "b", "c"]);
        t.build(&["a", "c"]);
        let before = std::fs::read(t.path()).unwrap();
        t.build(&["a", "c"]);
        assert_eq!(std::fs::read(t.path()).unwrap(), before);
    }
}
