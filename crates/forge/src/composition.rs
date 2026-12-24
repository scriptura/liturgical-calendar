//! Identité des sources et résolution de composition.
//!
//! Ce module décrit **uniquement l'ordre de composition** : pour une cible et
//! une année, la chaîne de sources contributrices, du plus général au plus
//! spécifique. Il ne fusionne aucun enregistrement, ne décide d'aucune
//! préséance liturgique et ne touche ni aux locks ni aux artefacts.
//!
//! # Modèle
//!
//! - Une source est identifiée par son chemin relatif sous `corpus/<rite>/` :
//!   `generale` ou exactement `<catégorie>/<slug>` avec catégorie ∈
//!   {`conferentiarum`, `dioecesana`, `alia`}.
//! - `generale` est toujours présente, implicitement, exactement une fois.
//! - `composition.yaml` (racine du propre) : exigé pour toute source
//!   `conferentiarum/`, `dioecesana/` et `alia/` ; `include` est interdit dans
//!   `conferentiarum/`.
//! - `history[].exclude` (ADR-016) : slugs hérités retirés de la composition
//!   pendant la période ; appliqués par `effective`, lus ici.
//! - Domaine temporel fermé : 1969–9999 ([`crate::years`]), granularité
//!   annuelle, indépendant de la plage compilée.
//!
//! # Séparation I/O / logique
//!
//! [`CompositionGraph::load`] lit le contenu des fichiers ;
//! [`require_composition_file`] ne consulte que leurs métadonnées.
//! [`parse_composition`], [`CompositionGraph::chain`] et
//! [`CompositionGraph::validate_all_years`] sont pures.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::years::{MAX_CORPUS_YEAR, MIN_SUPPORTED_YEAR};

/// Nom du fichier de composition, à la racine du propre.
pub const COMPOSITION_FILE: &str = "composition.yaml";

/// Nom exact du marqueur d'exclusion (ADR-017), fichier ou répertoire.
///
/// Reconnu à la racine d'une source et dans `i18n/<locale>/`, nulle part
/// ailleurs.
pub const DRAFT_MARKER: &str = "DRAFT";

// ---------------------------------------------------------------------------
// Erreurs
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompositionError {
    /// Identifiant de source non conforme à la taxonomie plate.
    InvalidSourceId {
        raw: String,
        reason: &'static str,
    },
    /// Valeur `exclude` invalide dans une période : forme, liste vide, slug
    /// non conforme ou dupliqué. `slug` est renseigné quand il est identifiable.
    InvalidExclude {
        source: SourceId,
        index: usize,
        slug: Option<String>,
        reason: &'static str,
    },
    /// Valeur `include` invalide dans une période.
    InvalidInclude {
        source: SourceId,
        index: usize,
        raw: String,
        reason: &'static str,
    },
    /// Erreur d'entrée/sortie (le message est celui de l'OS).
    Io {
        path: PathBuf,
        message: String,
    },
    /// YAML malformé, champ inconnu, type inattendu (dont `include` en liste).
    MalformedYaml {
        source: SourceId,
        message: String,
    },
    UnsupportedVersion {
        source: SourceId,
        found: u32,
    },
    /// `history` absent ou vide.
    EmptyHistory {
        source: SourceId,
    },
    /// `from` omis dans un historique multi-entrées.
    MissingFrom {
        source: SourceId,
        index: usize,
    },
    /// Borne hors de 1969–9999, ou `to` < `from`.
    InvalidRange {
        source: SourceId,
        index: usize,
        from: i64,
        to: Option<i64>,
    },
    /// `from` non strictement croissant par rapport à l'entrée précédente.
    UnorderedPeriods {
        source: SourceId,
        index: usize,
    },
    /// `to` explicite ≥ `from` de l'entrée suivante.
    OverlappingPeriods {
        source: SourceId,
        index: usize,
    },
    /// `include` interdit (source `conferentiarum/` ou `generale`).
    IncludeNotAllowed {
        source: SourceId,
        index: usize,
    },
    /// `include: generale` explicite (redondant, jamais normalisé en silence).
    RedundantGeneralInclude {
        source: SourceId,
        index: usize,
    },
    /// `composition.yaml` absent pour une source autre que `generale`.
    MissingComposition {
        source: SourceId,
        path: PathBuf,
    },
    /// Cible explicitement demandée portant le marqueur `DRAFT` (ADR-017).
    DraftSource {
        source: SourceId,
        path: PathBuf,
    },
    /// `include` (toutes périodes confondues) vers une source `DRAFT`.
    DraftInclude {
        declaring: SourceId,
        included: SourceId,
        path: PathBuf,
    },
    /// `generale` porte le marqueur `DRAFT`, ce qui est interdit.
    DraftGenerale {
        path: PathBuf,
    },
    /// Répertoire de source absent (cible ou référence d'`include`).
    UnknownSource {
        source: SourceId,
        referenced_by: Option<SourceId>,
    },
    /// Source applicable dont l'`include` actif vise une source non applicable
    /// à la même année.
    IncludedSourceNotApplicable {
        declaring: SourceId,
        included: SourceId,
        year: u16,
    },
    /// Cycle effectif pour `year` ; `path` liste les sources dans l'ordre de
    /// parcours (cible → … → source revisitée, répétée en dernier).
    Cycle {
        year: u16,
        path: Vec<SourceId>,
    },
    /// Année hors de 1969–9999.
    YearOutOfRange {
        year: u16,
    },
}

impl fmt::Display for CompositionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}
impl std::error::Error for CompositionError {}

// ---------------------------------------------------------------------------
// SourceId
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceCategory {
    Generale,
    Conferentiarum,
    Dioecesana,
    Alia,
}

/// Identifiant canonique d'une source : chemin relatif sous `corpus/<rite>/`.
///
/// Seule construction possible : [`SourceId::parse`], qui valide avant toute
/// utilisation comme chemin (pas de `..`, pas de chemin absolu, pas de `\`,
/// pas de sous-répertoire arbitraire, slug `[a-z][a-z0-9_]*`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourceId(String);

impl SourceId {
    pub const GENERALE: &'static str = "generale";

    pub fn generale() -> Self {
        SourceId(Self::GENERALE.to_string())
    }

    pub fn parse(raw: &str) -> Result<Self, CompositionError> {
        let bad = |reason: &'static str| CompositionError::InvalidSourceId {
            raw: raw.to_string(),
            reason,
        };
        if raw == Self::GENERALE {
            return Ok(Self::generale());
        }
        if raw.is_empty() {
            return Err(bad("identifiant vide"));
        }
        if raw.starts_with('/') || raw.contains('\\') || raw.contains(':') {
            return Err(bad("chemin absolu ou séparateur non portable"));
        }
        let mut parts = raw.split('/');
        let (Some(category), Some(slug), None) = (parts.next(), parts.next(), parts.next()) else {
            return Err(bad("forme attendue : generale ou <catégorie>/<slug>"));
        };
        if !matches!(category, "conferentiarum" | "dioecesana" | "alia") {
            return Err(bad("catégorie inconnue"));
        }
        // Slug : mêmes règles que les slugs de célébration (`parsing::validate_slug`).
        // Rejette aussi `.`, `..`, segments vides et tout caractère hors [a-z0-9_].
        crate::parsing::validate_slug(slug).map_err(|_| bad("slug invalide"))?;
        Ok(SourceId(raw.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn category(&self) -> SourceCategory {
        match self.0.split('/').next() {
            Some("conferentiarum") => SourceCategory::Conferentiarum,
            Some("dioecesana") => SourceCategory::Dioecesana,
            Some("alia") => SourceCategory::Alia,
            _ => SourceCategory::Generale,
        }
    }

    pub fn is_generale(&self) -> bool {
        self.0 == Self::GENERALE
    }
}

impl fmt::Display for SourceId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

// ---------------------------------------------------------------------------
// Parsing de composition.yaml
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawComposition {
    version: u32,
    history: Option<Vec<RawEntry>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEntry {
    from: Option<i64>,
    to: Option<i64>,
    /// Scalaire : une liste est rejetée à la désérialisation.
    include: Option<String>,
    /// Valeur brute : `Some(Null)` distingue `exclude: null` de la clé absente.
    #[serde(default, deserialize_with = "present_value")]
    exclude: Option<serde_yml::Value>,
}

fn present_value<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Option<serde_yml::Value>, D::Error> {
    serde_yml::Value::deserialize(d).map(Some)
}

/// Période normalisée : bornes concrètes incluses, `include` éventuel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Period {
    pub from: u16,
    pub to: u16,
    pub include: Option<SourceId>,
}

/// Exclusions actives sur `[from, to]` (bornes incluses) pour une source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExclusionSpan {
    pub(crate) from: u16,
    pub(crate) to: u16,
    pub(crate) slugs: BTreeSet<String>,
}

/// `source → périodes portant un `exclude`` ; une source sans exclusion est
/// absente.
pub(crate) type Exclusions = BTreeMap<SourceId, Vec<ExclusionSpan>>;

/// Valide la valeur d'un `exclude` : liste non vide de slugs distincts.
fn parse_exclude(
    owner: &SourceId,
    index: usize,
    value: &serde_yml::Value,
) -> Result<BTreeSet<String>, CompositionError> {
    let invalid = |slug: Option<&str>, reason: &'static str| CompositionError::InvalidExclude {
        source: owner.clone(),
        index,
        slug: slug.map(str::to_owned),
        reason,
    };
    let serde_yml::Value::Sequence(items) = value else {
        return Err(invalid(None, "liste attendue"));
    };
    if items.is_empty() {
        return Err(invalid(None, "liste vide"));
    }
    let mut slugs = BTreeSet::new();
    for item in items {
        let serde_yml::Value::String(slug) = item else {
            return Err(invalid(None, "élément non textuel"));
        };
        crate::parsing::validate_slug(slug).map_err(|_| invalid(Some(slug), "slug invalide"))?;
        if !slugs.insert(slug.clone()) {
            return Err(invalid(Some(slug), "slug dupliqué"));
        }
    }
    Ok(slugs)
}

fn in_domain(y: i64) -> bool {
    (i64::from(MIN_SUPPORTED_YEAR)..=i64::from(MAX_CORPUS_YEAR)).contains(&y)
}

/// Parse et normalise un `composition.yaml` appartenant à `owner`.
///
/// Les périodes sont retournées dans l'ordre déclaré, avec `from`/`to`
/// concrets. Les intervalles sans période sont autorisés (source non
/// applicable pendant l'intervalle).
///
/// Les `exclude` sont validés ici aussi ; leur contenu n'est consommé que par
/// [`CompositionGraph::load`].
pub fn parse_composition(owner: &SourceId, content: &str) -> Result<Vec<Period>, CompositionError> {
    parse_composition_full(owner, content).map(|(periods, _)| periods)
}

/// [`parse_composition`] avec les exclusions des périodes qui en portent.
fn parse_composition_full(
    owner: &SourceId,
    content: &str,
) -> Result<(Vec<Period>, Vec<ExclusionSpan>), CompositionError> {
    let raw: RawComposition =
        serde_yml::from_str(content).map_err(|e| CompositionError::MalformedYaml {
            source: owner.clone(),
            message: e.to_string(),
        })?;
    if raw.version != 1 {
        return Err(CompositionError::UnsupportedVersion {
            source: owner.clone(),
            found: raw.version,
        });
    }
    let entries = match raw.history {
        Some(h) if !h.is_empty() => h,
        _ => {
            return Err(CompositionError::EmptyHistory {
                source: owner.clone(),
            });
        }
    };

    let single = entries.len() == 1;
    let mut periods: Vec<Period> = Vec::with_capacity(entries.len());
    let mut froms: Vec<i64> = Vec::with_capacity(entries.len());

    // Passe 1 : `from` explicite/défaut, domaine, ordre strict.
    for (index, e) in entries.iter().enumerate() {
        let from = match (e.from, single) {
            (Some(f), _) => f,
            (None, true) => i64::from(MIN_SUPPORTED_YEAR),
            (None, false) => {
                return Err(CompositionError::MissingFrom {
                    source: owner.clone(),
                    index,
                });
            }
        };
        let range_err = || CompositionError::InvalidRange {
            source: owner.clone(),
            index,
            from,
            to: e.to,
        };
        if !in_domain(from) {
            return Err(range_err());
        }
        if let Some(to) = e.to
            && (!in_domain(to) || to < from)
        {
            return Err(range_err());
        }
        if let Some(prev) = froms.last()
            && from <= *prev
        {
            return Err(CompositionError::UnorderedPeriods {
                source: owner.clone(),
                index,
            });
        }
        froms.push(from);
    }

    // Passe 2 : `to` (inféré / ouvert / explicite), chevauchements, `include`,
    // `exclude`.
    let mut exclusions: Vec<ExclusionSpan> = Vec::new();
    for (index, e) in entries.iter().enumerate() {
        let from = froms[index];
        let to = match (e.to, froms.get(index + 1)) {
            (Some(to), Some(&next)) => {
                if to >= next {
                    return Err(CompositionError::OverlappingPeriods {
                        source: owner.clone(),
                        index,
                    });
                }
                to
            }
            (Some(to), None) => to,
            (None, Some(&next)) => next - 1,
            (None, None) => i64::from(MAX_CORPUS_YEAR),
        };

        let include = match &e.include {
            None => None,
            Some(raw_inc) => {
                if matches!(
                    owner.category(),
                    SourceCategory::Conferentiarum | SourceCategory::Generale
                ) {
                    return Err(CompositionError::IncludeNotAllowed {
                        source: owner.clone(),
                        index,
                    });
                }
                let id = SourceId::parse(raw_inc).map_err(|err| match err {
                    CompositionError::InvalidSourceId { raw, reason } => {
                        CompositionError::InvalidInclude {
                            source: owner.clone(),
                            index,
                            raw,
                            reason,
                        }
                    }
                    other => other,
                })?;
                if id.is_generale() {
                    return Err(CompositionError::RedundantGeneralInclude {
                        source: owner.clone(),
                        index,
                    });
                }
                Some(id)
            }
        };

        // Les bornes sont dans [1969, 9999] (passe 1) : la conversion est sûre.
        if let Some(value) = &e.exclude {
            exclusions.push(ExclusionSpan {
                from: from as u16,
                to: to as u16,
                slugs: parse_exclude(owner, index, value)?,
            });
        }
        periods.push(Period {
            from: from as u16,
            to: to as u16,
            include,
        });
    }
    Ok((periods, exclusions))
}

// ---------------------------------------------------------------------------
// Graphe de composition
// ---------------------------------------------------------------------------

/// Périodes triées, disjointes, éventuellement séparées par des trous.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Node(Vec<Period>);

impl Node {
    fn period_at(&self, year: u16) -> Option<&Period> {
        self.0.iter().find(|p| p.from <= year && year <= p.to)
    }

    fn applicable(&self, year: u16) -> bool {
        self.period_at(year).is_some()
    }
}

/// `true` si `dir` contient une entrée nommée exactement [`DRAFT_MARKER`].
///
/// Comparaison sur le nom d'entrée : la casse reste significative sur un système
/// de fichiers insensible à la casse. Le contenu du marqueur n'est jamais lu.
/// Un `dir` absent ne porte pas de marqueur.
pub fn has_draft_marker(dir: &Path) -> std::io::Result<bool> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(false);
        }
        Err(e) => return Err(e),
    };
    for entry in entries {
        if entry?.file_name() == DRAFT_MARKER {
            return Ok(true);
        }
    }
    Ok(false)
}

/// [`has_draft_marker`] à la racine d'une source du rite.
pub(crate) fn is_draft_source(
    rite_root: &Path,
    source: &SourceId,
) -> Result<bool, CompositionError> {
    let dir = rite_root.join(source.as_str());
    has_draft_marker(&dir).map_err(|e| CompositionError::Io {
        path: dir,
        message: e.to_string(),
    })
}

/// Invariant du rite : `generale` n'est jamais `DRAFT`.
pub(crate) fn require_published_generale(rite_root: &Path) -> Result<(), CompositionError> {
    let generale = SourceId::generale();
    if is_draft_source(rite_root, &generale)? {
        return Err(CompositionError::DraftGenerale {
            path: rite_root.join(generale.as_str()).join(DRAFT_MARKER),
        });
    }
    Ok(())
}

/// Vérifie la présence de `composition.yaml` pour une source découverte, sans
/// le lire. `generale` en est dispensée.
///
/// Le schéma n'est validé que par [`CompositionGraph::load`], pour les sources
/// atteignables depuis la cible.
pub(crate) fn require_composition_file(
    rite_root: &Path,
    source: &SourceId,
) -> Result<(), CompositionError> {
    if source.is_generale() {
        return Ok(());
    }
    let path = rite_root.join(source.as_str()).join(COMPOSITION_FILE);
    let missing = || CompositionError::MissingComposition {
        source: source.clone(),
        path: path.clone(),
    };
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => Ok(()),
        Ok(_) => Err(missing()),
        Err(e) if e.kind() == ErrorKind::NotFound => Err(missing()),
        Err(e) => Err(CompositionError::Io {
            path: path.clone(),
            message: e.to_string(),
        }),
    }
}

/// Sous-graphe de composition atteignable depuis une cible.
///
/// Contient toutes les sources atteignables par les `include` déclarés dans
/// *toutes* les périodes (actives ou non), pas seulement celles d'une année.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompositionGraph {
    nodes: BTreeMap<SourceId, Node>,
    exclusions: Exclusions,
}

impl CompositionGraph {
    /// Charge le sous-graphe atteignable depuis `target` sous `rite_root`
    /// (`corpus/<rite>/`). Seule fonction du module qui lit des fichiers.
    ///
    /// Vérifie, pour chaque source atteignable : existence du répertoire,
    /// absence du marqueur `DRAFT` (avant toute lecture de son contenu),
    /// présence de `composition.yaml`, validité du schéma,
    /// existence des sources référencées (toutes périodes confondues).
    /// Les identifiants sont validés par [`SourceId::parse`] avant toute
    /// construction de chemin. Le répertoire `generale/` n'est pas exigé ici.
    pub fn load(rite_root: &Path, target: &SourceId) -> Result<Self, CompositionError> {
        let mut nodes: BTreeMap<SourceId, Node> = BTreeMap::new();
        let mut exclusions = Exclusions::new();
        let mut queue: VecDeque<(SourceId, Option<SourceId>)> = VecDeque::new();
        queue.push_back((target.clone(), None));
        require_published_generale(rite_root)?;

        while let Some((id, referenced_by)) = queue.pop_front() {
            if id.is_generale() || nodes.contains_key(&id) {
                continue;
            }
            let dir = rite_root.join(id.as_str());
            if !dir.is_dir() {
                return Err(CompositionError::UnknownSource {
                    source: id,
                    referenced_by,
                });
            }
            if is_draft_source(rite_root, &id)? {
                let path = dir.join(DRAFT_MARKER);
                return Err(match referenced_by {
                    Some(declaring) => CompositionError::DraftInclude {
                        declaring,
                        included: id,
                        path,
                    },
                    None => CompositionError::DraftSource { source: id, path },
                });
            }
            let file = dir.join(COMPOSITION_FILE);
            let content = match std::fs::read_to_string(&file) {
                Ok(c) => c,
                Err(e) if e.kind() == ErrorKind::NotFound => {
                    return Err(CompositionError::MissingComposition {
                        source: id,
                        path: file,
                    });
                }
                Err(e) => {
                    return Err(CompositionError::Io {
                        path: file,
                        message: e.to_string(),
                    });
                }
            };
            let (periods, spans) = parse_composition_full(&id, &content)?;
            if !spans.is_empty() {
                exclusions.insert(id.clone(), spans);
            }
            let node = Node(periods);
            for inc in node.0.iter().filter_map(|p| p.include.as_ref()) {
                queue.push_back((inc.clone(), Some(id.clone())));
            }
            nodes.insert(id, node);
        }
        Ok(CompositionGraph { nodes, exclusions })
    }

    /// Exclusions déclarées par les sources atteignables.
    pub(crate) fn exclusions(&self) -> &Exclusions {
        &self.exclusions
    }

    /// Chaîne de composition de `target` pour `year`, du général au spécifique.
    ///
    /// - cible non applicable à `year` → `[generale]` (pas d'erreur) ;
    /// - `include` actif vers une source non applicable à `year` →
    ///   [`CompositionError::IncludedSourceNotApplicable`] ;
    /// - source revisitée (dont auto-inclusion) → [`CompositionError::Cycle`].
    ///
    /// Fonction pure ; la même année est utilisée à chaque niveau.
    pub fn chain(&self, target: &SourceId, year: u16) -> Result<Vec<SourceId>, CompositionError> {
        if !(MIN_SUPPORTED_YEAR..=MAX_CORPUS_YEAR).contains(&year) {
            return Err(CompositionError::YearOutOfRange { year });
        }
        if target.is_generale() {
            return Ok(vec![SourceId::generale()]);
        }
        let unknown = |source: &SourceId, by: Option<&SourceId>| CompositionError::UnknownSource {
            source: source.clone(),
            referenced_by: by.cloned(),
        };
        let first = self
            .nodes
            .get(target)
            .ok_or_else(|| unknown(target, None))?;
        if !first.applicable(year) {
            return Ok(vec![SourceId::generale()]);
        }

        let mut specific_to_general: Vec<SourceId> = vec![target.clone()];
        let mut seen: BTreeSet<&SourceId> = BTreeSet::new();
        seen.insert(target);
        let mut current = (target, first);

        while let Some(inc) = current.1.period_at(year).and_then(|p| p.include.as_ref()) {
            if seen.contains(inc) {
                let mut path = specific_to_general.clone();
                path.push(inc.clone());
                return Err(CompositionError::Cycle { year, path });
            }
            let node = self
                .nodes
                .get(inc)
                .ok_or_else(|| unknown(inc, Some(current.0)))?;
            if !node.applicable(year) {
                return Err(CompositionError::IncludedSourceNotApplicable {
                    declaring: current.0.clone(),
                    included: inc.clone(),
                    year,
                });
            }
            seen.insert(inc);
            specific_to_general.push(inc.clone());
            current = (inc, node);
        }

        let mut chain = Vec::with_capacity(specific_to_general.len() + 1);
        chain.push(SourceId::generale());
        chain.extend(specific_to_general.into_iter().rev());
        Ok(chain)
    }

    /// Premières années des intervalles sur lesquels aucune période du graphe
    /// ne commence ni ne finit : toute chaîne y est constante. Croissantes,
    /// première valeur 1969.
    pub(crate) fn breakpoints(&self) -> BTreeSet<u16> {
        let periods = self.nodes.values().flat_map(|node| node.0.iter());
        std::iter::once(MIN_SUPPORTED_YEAR)
            .chain(periods.flat_map(|p| [p.from, p.to.saturating_add(1)]))
            .filter(|&year| year <= MAX_CORPUS_YEAR)
            .collect()
    }

    /// Valide `target` pour chaque année effective 1969–9999 : aucun cycle
    /// effectif, aucun `include` actif vers une source non applicable.
    /// Retourne la première erreur par année croissante.
    pub fn validate_all_years(&self, target: &SourceId) -> Result<(), CompositionError> {
        for year in self.breakpoints() {
            self.chain(target, year)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests unitaires : parsing et résolution pure
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> SourceId {
        SourceId::parse(s).unwrap()
    }

    fn graph(entries: &[(&str, Node)]) -> CompositionGraph {
        CompositionGraph {
            nodes: entries.iter().map(|(k, n)| (id(k), n.clone())).collect(),
            exclusions: Exclusions::new(),
        }
    }

    fn per(from: u16, to: u16, inc: Option<&str>) -> Period {
        Period {
            from,
            to,
            include: inc.map(id),
        }
    }

    fn chain_strs(g: &CompositionGraph, t: &str, y: u16) -> Vec<String> {
        g.chain(&id(t), y)
            .unwrap()
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    // ── SourceId ────────────────────────────────────────────────────────────

    #[test]
    fn source_id_valid() {
        assert_eq!(id("generale").category(), SourceCategory::Generale);
        assert_eq!(
            id("conferentiarum/galliae").category(),
            SourceCategory::Conferentiarum
        );
        assert_eq!(
            id("dioecesana/sancti_stephani").category(),
            SourceCategory::Dioecesana
        );
        assert_eq!(id("alia/x1").category(), SourceCategory::Alia);
        assert_eq!(id("dioecesana/a").to_string(), "dioecesana/a");
    }

    #[test]
    fn source_id_invalid() {
        for raw in [
            "",
            "/dioecesana/a",
            "dioecesana",
            "dioecesana/",
            "dioecesana/a/b",
            "dioecesana/../a",
            "dioecesana/..",
            "dioecesana/.",
            "../generale",
            "generale/",
            "generale/x",
            "universale/a",
            "nationalia/a",
            "Dioecesana/a",
            "dioecesana/A",
            "dioecesana/1a",
            "dioecesana/_a",
            "dioecesana/a-b",
            "dioecesana\\a",
            "dioecesana/a b",
            "C:/x",
            "dioecesana//a",
        ] {
            assert!(
                matches!(
                    SourceId::parse(raw),
                    Err(CompositionError::InvalidSourceId { .. })
                ),
                "devrait être rejeté : {raw:?}"
            );
        }
    }

    // ── exclude (ADR-016) ──────────────────────────────────────────────────

    fn parse_excl(body: &str) -> Result<Vec<ExclusionSpan>, CompositionError> {
        parse_composition_full(
            &id("conferentiarum/x"),
            &format!("version: 1\nhistory:\n{body}"),
        )
        .map(|(_, spans)| spans)
    }

    fn span(from: u16, to: u16, slugs: &[&str]) -> ExclusionSpan {
        ExclusionSpan {
            from,
            to,
            slugs: slugs.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn exclude_follows_period_bounds() {
        assert_eq!(parse_excl("  - from: 1969\n").unwrap(), vec![]);
        assert_eq!(
            parse_excl("  - exclude: [a, b_2]\n").unwrap(),
            vec![span(1969, 9999, &["a", "b_2"])]
        );
        assert_eq!(
            parse_excl("  - from: 1969\n  - from: 2025\n    exclude:\n      - a\n  - from: 2031\n")
                .unwrap(),
            vec![span(2025, 2030, &["a"])]
        );
    }

    #[test]
    fn exclude_invalid_values_are_rejected() {
        for (value, slug, reason) in [
            ("[]", None, "liste vide"),
            ("a", None, "liste attendue"),
            ("12", None, "liste attendue"),
            ("{ a: 1 }", None, "liste attendue"),
            ("null", None, "liste attendue"),
            ("~", None, "liste attendue"),
            ("", None, "liste attendue"),
            ("[1]", None, "élément non textuel"),
            ("[true]", None, "élément non textuel"),
            ("[null]", None, "élément non textuel"),
            ("[[a]]", None, "élément non textuel"),
            ("[a, a]", Some("a"), "slug dupliqué"),
            ("[Abc]", Some("Abc"), "slug invalide"),
            ("[_a]", Some("_a"), "slug invalide"),
            ("[a-b]", Some("a-b"), "slug invalide"),
            ("['']", Some(""), "slug invalide"),
        ] {
            let err = parse_excl(&format!("  - from: 1969\n    exclude: {value}\n")).unwrap_err();
            assert_eq!(
                err,
                CompositionError::InvalidExclude {
                    source: id("conferentiarum/x"),
                    index: 0,
                    slug: slug.map(str::to_owned),
                    reason,
                },
                "exclude: {value}"
            );
        }
    }

    #[test]
    fn exclude_keeps_closed_schema_and_general_bounds_rules() {
        for body in [
            "  - from: 1969\n    excludes: [a]\n",
            "  - from: 1969\n    exclude: [a]\n    exclude: [b]\n",
        ] {
            assert!(
                matches!(
                    parse_excl(body),
                    Err(CompositionError::MalformedYaml { .. })
                ),
                "{body}"
            );
        }
        assert!(matches!(
            parse_excl("  - from: 1968\n    exclude: [a]\n"),
            Err(CompositionError::InvalidRange { .. })
        ));
        assert!(matches!(
            parse_excl("  - from: 2000\n    to: 1999\n    exclude: [a]\n"),
            Err(CompositionError::InvalidRange { .. })
        ));
        assert!(matches!(
            parse_excl("  - from: 1969\n    to: 2000\n    exclude: [a]\n  - from: 2000\n"),
            Err(CompositionError::OverlappingPeriods { .. })
        ));
    }

    // ── parse_composition ──────────────────────────────────────────────────

    fn parse(owner: &str, yaml: &str) -> Result<Vec<Period>, CompositionError> {
        parse_composition(&id(owner), yaml)
    }

    #[test]
    fn parse_single_entry_defaults() {
        let ps = parse("dioecesana/a", "version: 1\nhistory:\n  - {}\n").unwrap();
        assert_eq!(ps, vec![per(1969, 9999, None)]);
    }

    #[test]
    fn parse_single_entry_with_include() {
        let ps = parse(
            "dioecesana/a",
            "version: 1\nhistory:\n  - from: 1970\n    include: conferentiarum/galliae\n",
        )
        .unwrap();
        assert_eq!(ps, vec![per(1970, 9999, Some("conferentiarum/galliae"))]);
    }

    #[test]
    fn parse_multi_infers_to_and_open_last() {
        let y = "version: 1
history:
  - from: 1969
    include: alia/x
  - from: 1980
  - from: 2000
    include: alia/y
";
        let ps = parse("dioecesana/a", y).unwrap();
        assert_eq!(
            ps,
            vec![
                per(1969, 1979, Some("alia/x")),
                per(1980, 1999, None),
                per(2000, 9999, Some("alia/y")),
            ]
        );
    }

    #[test]
    fn parse_explicit_to_leaves_gap_and_null_to_is_absent() {
        let y = "version: 1
history:
  - from: 1969
    to: 1975
  - from: 1990
    to: null
";
        let ps = parse("dioecesana/a", y).unwrap();
        assert_eq!(ps, vec![per(1969, 1975, None), per(1990, 9999, None)]);
    }

    #[test]
    fn parse_explicit_to_adjacent_and_equal_from() {
        let y = "version: 1
history:
  - from: 1970
    to: 1970
  - from: 1971
";
        let ps = parse("dioecesana/a", y).unwrap();
        assert_eq!(ps, vec![per(1970, 1970, None), per(1971, 9999, None)]);
    }

    #[test]
    fn parse_rejects_schema_violations() {
        let o = "dioecesana/a";
        assert!(matches!(
            parse(o, "version: 2\nhistory:\n  - {}\n"),
            Err(CompositionError::UnsupportedVersion { found: 2, .. })
        ));
        assert!(matches!(
            parse(o, "history:\n  - {}\n"),
            Err(CompositionError::MalformedYaml { .. })
        ));
        assert!(matches!(
            parse(o, "version: 1\n"),
            Err(CompositionError::EmptyHistory { .. })
        ));
        assert!(matches!(
            parse(o, "version: 1\nhistory: []\n"),
            Err(CompositionError::EmptyHistory { .. })
        ));
        assert!(matches!(
            parse(o, "version: 1\nhistory:\n  - {}\nextra: 1\n"),
            Err(CompositionError::MalformedYaml { .. })
        ));
        assert!(matches!(
            parse(o, "version: 1\nhistory:\n  - {foo: 1}\n"),
            Err(CompositionError::MalformedYaml { .. })
        ));
        assert!(matches!(
            parse(o, "not: [valid"),
            Err(CompositionError::MalformedYaml { .. })
        ));
    }

    #[test]
    fn parse_rejects_include_list() {
        let y = "version: 1\nhistory:\n  - include: [alia/x, alia/y]\n";
        assert!(matches!(
            parse("dioecesana/a", y),
            Err(CompositionError::MalformedYaml { .. })
        ));
    }

    #[test]
    fn parse_multi_entry_requires_from() {
        let y = "version: 1\nhistory:\n  - from: 1969\n  - include: alia/x\n";
        assert!(matches!(
            parse("dioecesana/a", y),
            Err(CompositionError::MissingFrom { index: 1, .. })
        ));
        let y = "version: 1\nhistory:\n  - to: 1980\n  - from: 1990\n";
        assert!(matches!(
            parse("dioecesana/a", y),
            Err(CompositionError::MissingFrom { index: 0, .. })
        ));
    }

    #[test]
    fn parse_rejects_bad_ranges() {
        let o = "dioecesana/a";
        for y in [
            "version: 1\nhistory:\n  - from: 1968\n",
            "version: 1\nhistory:\n  - from: 10000\n",
            "version: 1\nhistory:\n  - from: 1970\n    to: 10000\n",
            "version: 1\nhistory:\n  - from: 1970\n    to: 1968\n",
            "version: 1\nhistory:\n  - from: 1980\n    to: 1979\n",
            "version: 1\nhistory:\n  - from: -5\n",
            "version: 1\nhistory:\n  - from: 99999999999\n",
        ] {
            assert!(
                matches!(parse(o, y), Err(CompositionError::InvalidRange { .. })),
                "{y}"
            );
        }
    }

    #[test]
    fn parse_rejects_unordered_and_overlapping() {
        let o = "dioecesana/a";
        let unordered = "version: 1\nhistory:\n  - from: 1990\n  - from: 1980\n";
        assert!(matches!(
            parse(o, unordered),
            Err(CompositionError::UnorderedPeriods { index: 1, .. })
        ));
        let same_from = "version: 1\nhistory:\n  - from: 1980\n  - from: 1980\n";
        assert!(matches!(
            parse(o, same_from),
            Err(CompositionError::UnorderedPeriods { index: 1, .. })
        ));
        let overlap = "version: 1\nhistory:\n  - from: 1970\n    to: 1980\n  - from: 1980\n";
        assert!(matches!(
            parse(o, overlap),
            Err(CompositionError::OverlappingPeriods { index: 0, .. })
        ));
        let overlap2 = "version: 1\nhistory:\n  - from: 1970\n    to: 1999\n  - from: 1980\n";
        assert!(matches!(
            parse(o, overlap2),
            Err(CompositionError::OverlappingPeriods { index: 0, .. })
        ));
    }

    #[test]
    fn parse_include_rules() {
        assert!(matches!(
            parse(
                "dioecesana/a",
                "version: 1\nhistory:\n  - include: generale\n"
            ),
            Err(CompositionError::RedundantGeneralInclude { index: 0, .. })
        ));
        assert!(matches!(
            parse(
                "conferentiarum/c",
                "version: 1\nhistory:\n  - include: alia/x\n"
            ),
            Err(CompositionError::IncludeNotAllowed { index: 0, .. })
        ));
        assert!(matches!(
            parse(
                "conferentiarum/c",
                "version: 1\nhistory:\n  - include: generale\n"
            ),
            Err(CompositionError::IncludeNotAllowed { .. })
        ));
        for bad in [
            "/abs",
            "dioecesana/../x",
            "universale/x",
            "alia/a/b",
            "alia",
        ] {
            let y = format!("version: 1\nhistory:\n  - include: {bad}\n");
            assert!(
                matches!(
                    parse("dioecesana/a", &y),
                    Err(CompositionError::InvalidInclude { index: 0, .. })
                ),
                "{bad}"
            );
        }
    }

    #[test]
    fn parse_conferentiarum_periods_without_include() {
        let ps = parse(
            "conferentiarum/c",
            "version: 1\nhistory:\n  - from: 1975\n    to: 1990\n",
        )
        .unwrap();
        assert_eq!(ps, vec![per(1975, 1990, None)]);
    }

    #[test]
    fn parse_self_include_is_syntactically_valid() {
        // Auto-inclusion : cycle détecté par `chain`, pas par le parsing.
        let ps = parse(
            "dioecesana/a",
            "version: 1\nhistory:\n  - include: dioecesana/a\n",
        )
        .unwrap();
        assert_eq!(ps[0].include, Some(id("dioecesana/a")));
    }

    // ── chain (pure) ───────────────────────────────────────────────────────

    #[test]
    fn chain_generale_alone() {
        let g = graph(&[]);
        assert_eq!(chain_strs(&g, "generale", 2025), ["generale"]);
    }

    #[test]
    fn chain_conference_full_range_and_with_periods() {
        let g = graph(&[
            ("conferentiarum/a", Node(vec![per(1969, 2399, None)])),
            ("conferentiarum/b", Node(vec![per(1980, 1990, None)])),
        ]);
        assert_eq!(
            chain_strs(&g, "conferentiarum/a", 1969),
            ["generale", "conferentiarum/a"]
        );
        assert_eq!(
            chain_strs(&g, "conferentiarum/a", 2399),
            ["generale", "conferentiarum/a"]
        );
        assert_eq!(
            chain_strs(&g, "conferentiarum/b", 1985),
            ["generale", "conferentiarum/b"]
        );
        assert_eq!(chain_strs(&g, "conferentiarum/b", 1979), ["generale"]);
        assert_eq!(chain_strs(&g, "conferentiarum/b", 1991), ["generale"]);
    }

    fn stephanois() -> CompositionGraph {
        graph(&[
            ("conferentiarum/galliae", Node(vec![per(1969, 2399, None)])),
            (
                "dioecesana/s",
                Node(vec![per(1970, 2399, Some("conferentiarum/galliae"))]),
            ),
        ])
    }

    #[test]
    fn chain_diocese_over_conference_and_fallback_before_first_period() {
        let g = stephanois();
        assert_eq!(
            chain_strs(&g, "dioecesana/s", 1970),
            ["generale", "conferentiarum/galliae", "dioecesana/s"]
        );
        // Avant 1970 : cible non applicable → [generale], aucun parent reconstruit.
        assert_eq!(chain_strs(&g, "dioecesana/s", 1969), ["generale"]);
    }

    #[test]
    fn chain_transitive_uses_same_year_and_parent_changes_by_year() {
        let g = graph(&[
            ("alia/x", Node(vec![per(1969, 2399, None)])),
            ("alia/y", Node(vec![per(1969, 2399, Some("alia/x"))])),
            ("conferentiarum/c", Node(vec![per(1969, 2399, None)])),
            (
                "dioecesana/d",
                Node(vec![
                    per(1969, 1999, Some("alia/y")),
                    per(2000, 2399, Some("conferentiarum/c")),
                ]),
            ),
        ]);
        assert_eq!(
            chain_strs(&g, "dioecesana/d", 1999),
            ["generale", "alia/x", "alia/y", "dioecesana/d"]
        );
        assert_eq!(
            chain_strs(&g, "dioecesana/d", 2000),
            ["generale", "conferentiarum/c", "dioecesana/d"]
        );
    }

    #[test]
    fn chain_period_without_include_keeps_only_generale() {
        let g = graph(&[
            ("conferentiarum/c", Node(vec![per(1969, 2399, None)])),
            (
                "dioecesana/d",
                Node(vec![
                    per(1969, 1979, None),
                    per(1980, 2399, Some("conferentiarum/c")),
                ]),
            ),
        ]);
        assert_eq!(
            chain_strs(&g, "dioecesana/d", 1979),
            ["generale", "dioecesana/d"]
        );
    }

    #[test]
    fn chain_gap_means_not_applicable() {
        let g = graph(&[(
            "dioecesana/d",
            Node(vec![per(1969, 1975, None), per(1990, 2399, None)]),
        )]);
        assert_eq!(chain_strs(&g, "dioecesana/d", 1975).len(), 2);
        assert_eq!(chain_strs(&g, "dioecesana/d", 1976), ["generale"]);
        assert_eq!(chain_strs(&g, "dioecesana/d", 1989), ["generale"]);
        assert_eq!(chain_strs(&g, "dioecesana/d", 1990).len(), 2);
    }

    #[test]
    fn chain_active_include_to_inactive_source_is_error() {
        let g = graph(&[
            ("alia/x", Node(vec![per(1990, 2399, None)])),
            ("dioecesana/d", Node(vec![per(1969, 2399, Some("alia/x"))])),
        ]);
        assert_eq!(
            g.chain(&id("dioecesana/d"), 1989),
            Err(CompositionError::IncludedSourceNotApplicable {
                declaring: id("dioecesana/d"),
                included: id("alia/x"),
                year: 1989,
            })
        );
        assert!(g.chain(&id("dioecesana/d"), 1990).is_ok());
        assert!(g.validate_all_years(&id("dioecesana/d")).is_err());
    }

    #[test]
    fn chain_does_not_follow_includes_of_inactive_source() {
        // La source incluse inactive n'est jamais suivie : erreur, pas de chaîne partielle.
        let g = graph(&[
            ("alia/z", Node(vec![per(1969, 2399, None)])),
            ("alia/x", Node(vec![per(2000, 2399, Some("alia/z"))])),
            ("dioecesana/d", Node(vec![per(1969, 2399, Some("alia/x"))])),
        ]);
        assert!(matches!(
            g.chain(&id("dioecesana/d"), 1999),
            Err(CompositionError::IncludedSourceNotApplicable { .. })
        ));
    }

    #[test]
    fn chain_self_include_is_cycle() {
        let g = graph(&[(
            "dioecesana/d",
            Node(vec![per(1969, 2399, Some("dioecesana/d"))]),
        )]);
        assert_eq!(
            g.chain(&id("dioecesana/d"), 2000),
            Err(CompositionError::Cycle {
                year: 2000,
                path: vec![id("dioecesana/d"), id("dioecesana/d")],
            })
        );
    }

    #[test]
    fn chain_simple_cycle_and_cycle_not_through_target() {
        let g = graph(&[
            ("alia/a", Node(vec![per(1969, 2399, Some("alia/b"))])),
            ("alia/b", Node(vec![per(1969, 2399, Some("alia/a"))])),
            ("dioecesana/t", Node(vec![per(1969, 2399, Some("alia/a"))])),
        ]);
        assert_eq!(
            g.chain(&id("alia/a"), 1990),
            Err(CompositionError::Cycle {
                year: 1990,
                path: vec![id("alia/a"), id("alia/b"), id("alia/a")],
            })
        );
        assert_eq!(
            g.chain(&id("dioecesana/t"), 1990),
            Err(CompositionError::Cycle {
                year: 1990,
                path: vec![id("dioecesana/t"), id("alia/a"), id("alia/b"), id("alia/a")],
            })
        );
    }

    #[test]
    fn opposite_edges_on_disjoint_periods_are_not_a_cycle() {
        let g = graph(&[
            (
                "alia/a",
                Node(vec![per(1969, 1999, Some("alia/b")), per(2000, 2399, None)]),
            ),
            (
                "alia/b",
                Node(vec![per(1969, 1999, None), per(2000, 2399, Some("alia/a"))]),
            ),
        ]);
        assert!(g.validate_all_years(&id("alia/a")).is_ok());
        assert!(g.validate_all_years(&id("alia/b")).is_ok());
        assert_eq!(
            chain_strs(&g, "alia/a", 1990),
            ["generale", "alia/b", "alia/a"]
        );
        assert_eq!(
            chain_strs(&g, "alia/b", 2010),
            ["generale", "alia/a", "alia/b"]
        );
    }

    #[test]
    fn cycle_in_other_year_only_is_caught_by_validate_all_years() {
        let g = graph(&[
            ("alia/a", Node(vec![per(1969, 2399, Some("alia/b"))])),
            (
                "alia/b",
                Node(vec![per(1969, 1999, None), per(2000, 2399, Some("alia/a"))]),
            ),
        ]);
        // Année sans cycle : chain() réussit…
        assert!(g.chain(&id("alia/a"), 1999).is_ok());
        // …mais le cycle existe pour 2000 : validate_all_years le détecte.
        assert_eq!(
            g.validate_all_years(&id("alia/a")),
            Err(CompositionError::Cycle {
                year: 2000,
                path: vec![id("alia/a"), id("alia/b"), id("alia/a")],
            })
        );
    }

    #[test]
    fn chain_year_bounds_and_unknown_target() {
        let g = stephanois();
        assert_eq!(
            g.chain(&id("dioecesana/s"), 1968),
            Err(CompositionError::YearOutOfRange { year: 1968 })
        );
        assert_eq!(
            g.chain(&id("dioecesana/s"), 10000),
            Err(CompositionError::YearOutOfRange { year: 10000 })
        );
        assert!(g.chain(&id("dioecesana/s"), 9999).is_ok());
        assert!(g.chain(&id("dioecesana/s"), 1969).is_ok());
        assert!(matches!(
            g.chain(&id("alia/nope"), 2000),
            Err(CompositionError::UnknownSource {
                referenced_by: None,
                ..
            })
        ));
    }

    #[test]
    fn chain_is_deterministic_and_duplicate_free() {
        let g = stephanois();
        let a = g.chain(&id("dioecesana/s"), 2025).unwrap();
        let b = g.chain(&id("dioecesana/s"), 2025).unwrap();
        assert_eq!(a, b);
        let set: BTreeSet<_> = a.iter().collect();
        assert_eq!(set.len(), a.len());
        assert_eq!(a.iter().filter(|s| s.is_generale()).count(), 1);
        assert!(a[0].is_generale());
    }
}
