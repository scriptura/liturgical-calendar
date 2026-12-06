//! Étape 1bis — i18n Resolution
//!
//! Responsabilités :
//!   - Ingestion des dictionnaires `i18n/{lang}/{slug}.yaml`.
//!   - Validation V-I1 (label latin obligatoire) et V-I2 (pas de clé orpheline).
//!   - Fusion AOT du fallback latin → `LabelTable` plate et autonome par langue.
//!
//! Invariants :
//!   - `DictStore` et `LabelTable` utilisent `BTreeMap` (INV-FORGE-2).
//!   - `resolve_label` retourne `&ResolvedLabel` — zéro allocation post-construction.
//!   - La `LabelTable` n'influence pas le `.kald`.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::{fs, io};

use serde::Deserialize;

use crate::composition::{SourceId, YEAR_MAX, YEAR_MIN};
use crate::effective::CompositionEpoch;
use crate::error::{ForgeError, ParseError};
use crate::registry::FeastRegistry;

pub type FeastID = u16;

// ResolvedLabel

/// Label et annotation résolus pour un couple `(slug, from)` dans une langue.
/// `annotation = None` → `annotation_offset = 0xFFFF_FFFF` dans le `.lits`.
#[derive(Debug, Clone)]
pub struct ResolvedLabel {
    pub label: String,
    pub annotation: Option<String>,
}

// DictStore
//
// Clé   : (lang, slug, from)
// Valeur : ResolvedLabel
//
// Le champ `to` des YAML i18n est parsé pour lisibilité du corpus mais non
// stocké : la `LabelTable` utilise le `to` du registre (source de vérité).

pub struct DictStore {
    entries: BTreeMap<(String, String, u16), ResolvedLabel>,
}

impl DictStore {
    pub fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    pub fn insert(
        &mut self,
        lang: &str,
        slug: &str,
        from: u16,
        label: String,
        annotation: Option<String>,
    ) {
        self.entries.insert(
            (lang.to_owned(), slug.to_owned(), from),
            ResolvedLabel { label, annotation },
        );
    }

    pub fn get(&self, lang: &str, slug: &str, from: u16) -> Option<&ResolvedLabel> {
        self.entries.get(&(lang.to_owned(), slug.to_owned(), from))
    }

    /// Itère sur toutes les clés `(lang, slug, from)` — ordre BTreeMap garanti.
    pub fn iter_keys(&self) -> impl Iterator<Item = (&str, &str, u16)> {
        self.entries
            .keys()
            .map(|(lang, slug, from)| (lang.as_str(), slug.as_str(), *from))
    }
}

impl Default for DictStore {
    fn default() -> Self {
        Self::new()
    }
}

// Structs de désérialisation YAML i18n
//
// Format attendu :
//   version: 1
//   history:
//     - from: 1969       # optionnel, défaut 1969
//       to:   2001       # optionnel, parsé pour lisibilité, non stocké
//       label: "..."     # obligatoire
//       annotation: "…"  # optionnel, Markdown admis

#[derive(Deserialize)]
struct YamlI18nFeast {
    version: u16,
    history: Vec<YamlI18nEntry>,
}

#[derive(Deserialize)]
struct YamlI18nEntry {
    #[serde(default)]
    from: Option<u16>,
    /// Parsé pour lisibilité corpus — non utilisé dans DictStore.
    #[serde(default)]
    #[allow(dead_code)]
    to: Option<u16>,
    label: String,
    annotation: Option<String>,
}

// parse_dict_file

pub fn parse_dict_file(
    path: &Path,
    lang: &str,
    slug: &str,
    store: &mut DictStore,
) -> Result<(), ForgeError> {
    let content = fs::read_to_string(path).map_err(|e: io::Error| ForgeError::Io(e))?;

    let feast: YamlI18nFeast = serde_yml::from_str(&content)
        .map_err(|e| ParseError::MalformedYaml(format!("{}: {}", path.display(), e)))?;

    if feast.version != 1 {
        return Err(ParseError::UnsupportedSchemaVersion(feast.version as u32).into());
    }

    for entry in feast.history {
        let from = entry.from.unwrap_or(1969);
        store.insert(lang, slug, from, entry.label, entry.annotation);
    }

    Ok(())
}

/// discover_and_load_i18n
///
/// Traverse la même chaîne de scopes qu'`ingest_corpus_scoped` :
///   - scope_path = None        → tout le rite (universale + tous les sous-scopes)
///   - scope_path = "universale" → universale uniquement
///   - scope_path = "nationalia/FR" → universale + nationalia/FR
///
/// Pour chaque scope_root, scanne `{scope}/i18n/{lang}/{slug}.yaml`.
/// Les scopes plus spécifiques écrasent les universels (last-write-wins).
///
/// `rite_root` : chemin vers `corpus/{rite}/`.
pub fn discover_and_load_i18n(
    rite_root: &Path,
    scope_path: Option<&str>,
    store: &mut DictStore,
) -> Result<Vec<String>, ForgeError> {
    let mut scope_roots: Vec<std::path::PathBuf> = Vec::new();

    // universale — toujours en premier (base)
    let universale = rite_root.join("universale");
    if universale.exists() {
        scope_roots.push(universale);
    }

    match scope_path {
        // scope cible = universale seul
        Some("universale") => {}

        // scope cible spécifique non-universel
        Some(scope) => {
            let scope_dir = rite_root.join(scope);
            if scope_dir.exists() {
                scope_roots.push(scope_dir);
            }
        }

        // mode batch : tout le rite
        None => {
            for level in &["continentalia", "nationalia", "dioecesana", "ordines"] {
                let dir = rite_root.join(level);
                if !dir.exists() {
                    continue;
                }
                let mut subs: Vec<_> = fs::read_dir(&dir)
                    .map_err(ForgeError::Io)?
                    .filter_map(|e| e.ok())
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .filter(|p| !p.join("DRAFT").exists())
                    .collect();
                subs.sort();
                scope_roots.extend(subs);
            }
        }
    }

    let mut all_langs: BTreeSet<String> = BTreeSet::new();

    for scope_root in &scope_roots {
        let i18n_root = scope_root.join("i18n");
        if !i18n_root.exists() {
            continue;
        }
        let langs = scan_i18n_root(&i18n_root, store)?;
        all_langs.extend(langs);
    }

    Ok(all_langs.into_iter().collect())
}

/// Scanne un répertoire `i18n/` unique : `{lang}/{slug}.yaml`.
/// Retourne la liste des langues découvertes dans ce répertoire.
fn scan_i18n_root(i18n_root: &Path, store: &mut DictStore) -> Result<Vec<String>, ForgeError> {
    let mut lang_dirs: Vec<_> = fs::read_dir(i18n_root)
        .map_err(ForgeError::Io)?
        .filter_map(|res| res.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.path())
        .collect();

    lang_dirs.sort();

    let mut langs: Vec<String> = Vec::with_capacity(lang_dirs.len());

    for lang_path in lang_dirs {
        let lang = lang_path
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| {
                ParseError::MalformedYaml(format!(
                    "répertoire lang invalide : {}",
                    lang_path.display()
                ))
            })?
            .to_owned();

        let mut yaml_files: Vec<_> = fs::read_dir(&lang_path)
            .map_err(ForgeError::Io)?
            .filter_map(|res| res.ok())
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .map(|ext| ext == "yaml")
                    .unwrap_or(false)
            })
            .map(|entry| entry.path())
            .collect();

        yaml_files.sort();

        for yaml_path in yaml_files {
            let slug = yaml_path
                .file_stem()
                .and_then(|s| s.to_str())
                .ok_or_else(|| {
                    ParseError::MalformedYaml(format!(
                        "stem de fichier invalide : {}",
                        yaml_path.display()
                    ))
                })?
                .to_owned();

            parse_dict_file(&yaml_path, &lang, &slug, store)?;
        }

        langs.push(lang);
    }

    Ok(langs)
}

// remap_default_from_keys

/// Remappage post-ingestion : corrige les clés `from=1969` produites par défaut
/// quand le slug démarre après 1969 et n'a qu'une seule entrée history.
pub fn remap_default_from_keys(store: &mut DictStore, registry: &FeastRegistry) {
    let to_remap: Vec<(String, String)> = store
        .iter_keys()
        .filter(|(_, _slug, from)| *from == 1969)
        .filter_map(|(lang, slug, _)| {
            let feast = registry.get(slug)?;
            if feast.history.len() == 1 && !feast.history.iter().any(|e| e.from == 1969) {
                Some((lang.to_owned(), slug.to_owned()))
            } else {
                None
            }
        })
        .collect();

    for (lang, slug) in to_remap {
        let real_from = registry.get(&slug).unwrap().history[0].from;
        if let Some(entry) = store.entries.remove(&(lang.clone(), slug.clone(), 1969)) {
            store.entries.insert((lang, slug, real_from), entry);
        }
    }
}

// propagate_labels

/// Pour chaque (lang, slug), propage le label de la tranche précédente
/// vers les tranches suivantes qui n'ont pas de label dans le store.
///
/// Permet au rédacteur de n'écrire le label qu'une fois quand il ne change pas
/// entre deux tranches history (ex: seule la precedence évolue).
pub fn propagate_labels(store: &mut DictStore, registry: &FeastRegistry) {
    for feast in registry.iter() {
        // Trier les tranches par from ASC — ordre canonique.
        let mut froms: Vec<u16> = feast.history.iter().map(|e| e.from).collect();
        froms.sort();

        // Pour chaque langue connue dans le store pour ce slug.
        let langs: Vec<String> = store
            .iter_keys()
            .filter(|(_, s, _)| *s == feast.slug.as_str())
            .map(|(l, _, _)| l.to_owned())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();

        for lang in &langs {
            let mut last_label: Option<String> = None;
            let mut last_annotation: Option<String> = None;

            for &from in &froms {
                match store.get(lang, &feast.slug, from) {
                    Some(resolved) => {
                        last_label = Some(resolved.label.clone());
                        last_annotation = resolved.annotation.clone();
                    }
                    None => {
                        if let Some(label) = &last_label {
                            store.insert(
                                lang,
                                &feast.slug,
                                from,
                                label.clone(),
                                last_annotation.clone(),
                            );
                        }
                    }
                }
            }
        }
    }
}

// validate_label — V-I3

/// Valide un label brut extrait du DictStore.
/// Retourne `Some(reason)` si le label est invalide, `None` si OK.
///
/// Critères (par ordre de priorité) :
/// 1. Leading ou trailing whitespace — indique un copier-coller mal maîtrisé.
/// 2. Uniquement whitespace (couvre les chaînes vides après trim).
/// 3. Longueur < 3 caractères après trim — exclut les placeholders ("?", "—").
/// 4. Caractère de contrôle (U+0000–U+001F hors TAB) — corrompt le String Pool.
fn validate_label(label: &str) -> Option<&'static str> {
    if label != label.trim() {
        return Some("leading ou trailing whitespace");
    }
    if label.trim().is_empty() {
        return Some("label vide ou uniquement whitespace");
    }
    if label.trim().chars().count() < 3 {
        return Some("label trop court (< 3 caractères après trim)");
    }
    if label.chars().any(|c| c.is_control() && c != '\t') {
        return Some("caractère de contrôle interdit");
    }
    None
}

// validate_i18n — V-I1, V-I2, V-I3

pub fn validate_i18n(registry: &FeastRegistry, store: &DictStore) -> Result<(), ForgeError> {
    // V-I1 — chaque (slug, from) du registry doit avoir un label latin.
    for feast in registry.iter() {
        for entry in &feast.history {
            if store.get("la", &feast.slug, entry.from).is_none() {
                return Err(ParseError::I18nMissingLatinKey {
                    slug: feast.slug.clone(),
                    from: entry.from,
                    field: "label".to_owned(),
                }
                .into());
            }
        }
    }

    // V-I2 — chaque (lang, slug, from) du store doit correspondre à un (slug, from) du registry.
    for (lang, slug, from) in store.iter_keys() {
        let feast = registry
            .get(slug)
            .ok_or_else(|| ParseError::I18nOrphanKey {
                slug: slug.to_owned(),
                lang: lang.to_owned(),
                from,
                field: "label".to_owned(),
            })?;

        if !feast.history.iter().any(|e| e.from == from) {
            return Err(ParseError::I18nOrphanKey {
                slug: slug.to_owned(),
                lang: lang.to_owned(),
                from,
                field: "label".to_owned(),
            }
            .into());
        }
    }

    // V-I3 — chaque label présent dans le store doit être non-vide, ≥ 3 caractères,
    // sans whitespace superflu ni caractère de contrôle.
    for (lang, slug, from) in store.iter_keys() {
        let resolved = store
            .get(lang, slug, from)
            .expect("iter_keys() et get() cohérents");
        if let Some(reason) = validate_label(&resolved.label) {
            return Err(ParseError::I18nInvalidLabel {
                slug: slug.to_owned(),
                lang: lang.to_owned(),
                from,
                reason,
            }
            .into());
        }
    }

    Ok(())
}

// resolve_label — fallback latin AOT

/// Retourne le `ResolvedLabel` pour `(slug, from, lang)`.
/// Si `lang` n'a pas d'entrée, retourne le label latin.
/// V-I1 garantit que le `expect` est irréachable post-validation.
pub fn resolve_label<'a>(
    slug: &str,
    from: u16,
    lang: &str,
    dicts: &'a DictStore,
) -> &'a ResolvedLabel {
    dicts
        .get(lang, slug, from)
        .or_else(|| dicts.get("la", slug, from))
        .expect("V-I1 garantit l'existence du label latin pour tout (slug, from)")
}

// LabelTable
//
// Clé   : (FeastID, from, to, lang)
// Valeur : ResolvedLabel (fallback latin déjà appliqué)
//
// Ordre BTreeMap (feast_id ASC, from ASC, to ASC, lang ASC) :
// l'Entry Table .lits est produite en filtrant par lang, sans re-tri.

pub type LabelTable = BTreeMap<(FeastID, u16, u16, String), ResolvedLabel>;

pub fn build_label_table(
    registry: &FeastRegistry,
    store: &DictStore,
    feast_ids: &BTreeMap<String, FeastID>,
    langs: &[&str],
) -> LabelTable {
    let mut table = LabelTable::new();

    for feast in registry.iter() {
        let Some(&feast_id) = feast_ids.get(&feast.slug) else {
            continue;
        };

        for entry in &feast.history {
            for &lang in langs {
                let resolved = resolve_label(&feast.slug, entry.from, lang, store);
                table.insert(
                    (feast_id, entry.from, entry.to, lang.to_owned()),
                    resolved.clone(),
                );
            }
        }
    }

    table
}

// ═════════════════════════════════════════════════════════════════════════════
// Lot 4 — chemin effectif : i18n branchée sur la composition commune
//
// Trois responsabilités séparées :
//   1. `load_epoch_dicts`     — I/O et parsing, limités aux sources des époques ;
//   2. `resolve_label_table`  — fonction pure : fusion par champ, résolution
//                               année par année, fallback latin AOT ;
//   3. l'empaquetage `.lits`  — `lits_writer`, inchangé (orchestré par `lib.rs`).
//
// Aucun élément de ce chemin n'appelle `discover_and_load_i18n`, ne connaît
// `universale`/`scope_path` ni ne relit `composition.yaml` : les époques sont
// celles qui ont servi à construire le registre effectif.
// ═════════════════════════════════════════════════════════════════════════════

/// Entrée d'historique i18n d'une source, bornes résolues (D-1).
/// Sa provenance est le couple `(source, indice dans le `Vec`)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct I18nPeriod {
    pub from: u16,
    pub to: u16,
    pub label: Option<String>,
    pub annotation: Option<String>,
}

/// `source → locale → slug → périodes` (ordre `BTreeMap` : déterministe,
/// indépendant de l'ordre de découverte des fichiers).
pub(crate) type SourceDicts =
    BTreeMap<SourceId, BTreeMap<String, BTreeMap<String, Vec<I18nPeriod>>>>;

/// Diagnostic non fatal de la résolution (D-7). Les intervalles adjacents au
/// diagnostic identique sont regroupés.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum I18nDiagnostic {
    /// Aucun label dans `lang` sur `[from, to]` : enregistrement latin complet.
    LatinFallback {
        slug: String,
        lang: String,
        from: u16,
        to: u16,
    },
    /// Annotation en `lang` sans label en `lang` sur `[from, to]` : ignorée
    /// (D-5 : jamais mélangée à l'enregistrement latin).
    AnnotationIgnored {
        slug: String,
        lang: String,
        from: u16,
        to: u16,
    },
    /// Entrée i18n jamais active : aucune année de sa période n'est à la fois
    /// dans l'existence structurelle de la célébration et dans une époque où
    /// sa source appartient à la composition (D-6.3, D-6.5).
    InactiveEntry {
        source: SourceId,
        lang: String,
        slug: String,
        from: u16,
        to: u16,
    },
}

impl I18nDiagnostic {
    /// Message déterministe, contextualisé par la cible.
    pub(crate) fn message(&self, target: &SourceId) -> String {
        let t = target.as_str();
        match self {
            Self::LatinFallback {
                slug,
                lang,
                from,
                to,
            } => format!(
                "[kal-forge] warning: {t}: {lang}/{slug} {from}–{to} : aucun label {lang} dans la composition, repli sur le latin"
            ),
            Self::AnnotationIgnored {
                slug,
                lang,
                from,
                to,
            } => format!(
                "[kal-forge] warning: {t}: {lang}/{slug} {from}–{to} : annotation {lang} sans label {lang}, ignorée (repli sur le latin)"
            ),
            Self::InactiveEntry {
                source,
                lang,
                slug,
                from,
                to,
            } => format!(
                "[kal-forge] warning: {t}: {}/i18n/{lang}/{slug} {from}–{to} : entrée jamais active pour cette cible",
                source.as_str()
            ),
        }
    }
}

// ── Parsing d'un dictionnaire de source ──────────────────────────────────────

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlSourceDict {
    version: u16,
    history: Vec<YamlSourceEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlSourceEntry {
    #[serde(default)]
    from: Option<u16>,
    #[serde(default)]
    to: Option<u16>,
    /// D-3 : facultatif ; absent ou `null` = pas de surcharge (héritage).
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    annotation: Option<String>,
}

/// Parse un `i18n/{lang}/{slug}.yaml` de `source` (D-1, D-3).
///
/// - bornes : [`crate::parsing::resolve_history_bounds`] (modèle uniforme) ;
/// - au moins un de `label` / `annotation` par entrée ;
/// - `label` présent : règles V-I3 ; `annotation` présente : non vide.
///   Une chaîne vide n'efface jamais un champ hérité.
///
/// `origin` ne sert qu'aux messages d'erreur YAML.
pub(crate) fn parse_source_dict(
    content: &str,
    origin: &str,
    source: &SourceId,
    lang: &str,
    slug: &str,
) -> Result<Vec<I18nPeriod>, ForgeError> {
    let invalid = |index: usize, reason: &'static str| -> ForgeError {
        ParseError::I18nInvalidEntry {
            source: source.as_str().to_owned(),
            lang: lang.to_owned(),
            slug: slug.to_owned(),
            index,
            reason,
        }
        .into()
    };

    let dict: YamlSourceDict = serde_yml::from_str(content)
        .map_err(|e| ParseError::MalformedYaml(format!("{origin}: {e}")))?;

    if dict.version != 1 {
        return Err(invalid(0, "version != 1"));
    }
    if dict.history.is_empty() {
        return Err(invalid(0, "history vide"));
    }

    for (index, entry) in dict.history.iter().enumerate() {
        if entry.label.is_none() && entry.annotation.is_none() {
            return Err(invalid(index, "entrée sans label ni annotation"));
        }
        if let Some(label) = &entry.label
            && let Some(reason) = validate_label(label)
        {
            return Err(invalid(index, reason));
        }
        if let Some(annotation) = &entry.annotation
            && annotation.trim().is_empty()
        {
            return Err(invalid(index, "annotation vide"));
        }
    }

    let raw: Vec<(Option<u16>, Option<u16>)> =
        dict.history.iter().map(|e| (e.from, e.to)).collect();
    let bounds = crate::parsing::resolve_history_bounds(slug, &raw).map_err(|e| {
        ParseError::I18nInvalidBounds {
            source: source.as_str().to_owned(),
            lang: lang.to_owned(),
            slug: slug.to_owned(),
            cause: e.to_string(),
        }
    })?;

    Ok(dict
        .history
        .into_iter()
        .zip(bounds)
        .map(|(entry, (from, to))| I18nPeriod {
            from,
            to,
            label: entry.label,
            annotation: entry.annotation,
        })
        .collect())
}

// ── Chargement (I/O) ─────────────────────────────────────────────────────────

fn sorted_children(dir: &Path, want_dir: bool) -> Result<Vec<PathBuf>, ForgeError> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(ForgeError::Io)?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.is_dir() == want_dir)
        .collect();
    out.sort();
    Ok(out)
}

/// Charge les dictionnaires i18n des **seules** sources présentes dans au
/// moins une époque (D-6.4). Une source sans répertoire `i18n/` n'apparaît
/// pas. Parcours trié ; entrées hors `{lang}/{slug}.yaml` ignorées.
pub(crate) fn load_epoch_dicts(
    rite_root: &Path,
    epochs: &[CompositionEpoch],
) -> Result<SourceDicts, ForgeError> {
    let sources: BTreeSet<&SourceId> = epochs.iter().flat_map(|e| e.chain.iter()).collect();
    let mut dicts = SourceDicts::new();

    for source in sources {
        let i18n_root = rite_root.join(source.as_str()).join("i18n");
        if !i18n_root.is_dir() {
            continue;
        }
        let mut by_lang: BTreeMap<String, BTreeMap<String, Vec<I18nPeriod>>> = BTreeMap::new();
        for lang_path in sorted_children(&i18n_root, true)? {
            let lang = lang_path
                .file_name()
                .and_then(|n| n.to_str())
                .ok_or_else(|| {
                    ParseError::MalformedYaml(format!(
                        "répertoire lang invalide : {}",
                        lang_path.display()
                    ))
                })?
                .to_owned();
            // Une locale déclarée sans fichier reste déclarée (D-10).
            let slugs = by_lang.entry(lang.clone()).or_default();
            for yaml in sorted_children(&lang_path, false)? {
                if yaml.extension().is_none_or(|x| x != "yaml") {
                    continue;
                }
                let slug = yaml
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .ok_or_else(|| {
                        ParseError::MalformedYaml(format!(
                            "stem de fichier invalide : {}",
                            yaml.display()
                        ))
                    })?
                    .to_owned();
                let content = fs::read_to_string(&yaml).map_err(ForgeError::Io)?;
                let periods =
                    parse_source_dict(&content, &yaml.display().to_string(), source, &lang, &slug)?;
                slugs.insert(slug, periods);
            }
        }
        dicts.insert(source.clone(), by_lang);
    }
    Ok(dicts)
}

// ── Résolution (fonction pure) ───────────────────────────────────────────────

/// Entrées i18n actives d'une année : `(source, indice)`, dans l'ordre de la
/// chaîne (général → spécifique).
type Active<'a> = Vec<(&'a SourceId, usize)>;
type SourcePeriods<'a> = BTreeMap<&'a SourceId, &'a [I18nPeriod]>;

fn periods_for<'a>(
    dicts: &'a SourceDicts,
    in_chain: &BTreeSet<&'a SourceId>,
    lang: &str,
    slug: &str,
) -> SourcePeriods<'a> {
    in_chain
        .iter()
        .filter_map(|&source| {
            let periods = dicts.get(source)?.get(lang)?.get(slug)?;
            Some((source, periods.as_slice()))
        })
        .collect()
}

fn active_at<'a>(year: u16, chain: &'a [SourceId], map: &SourcePeriods<'a>) -> Active<'a> {
    chain
        .iter()
        .filter_map(|source| {
            let periods = map.get(source)?;
            let index = periods
                .iter()
                .position(|p| p.from <= year && year <= p.to)?;
            Some((source, index))
        })
        .collect()
}

/// Valeur du champ de la source **la plus spécifique** qui le fournit.
fn pick<'a>(active: &Active<'a>, map: &SourcePeriods<'a>, label: bool) -> Option<&'a str> {
    active.iter().rev().find_map(|&(source, index)| {
        let periods: &'a [I18nPeriod] = map[source];
        let p = &periods[index];
        if label {
            p.label.as_deref()
        } else {
            p.annotation.as_deref()
        }
    })
}

/// Tranche maximale d'un segment structurel à ensemble actif constant (D-2).
struct Run<'a> {
    from: u16,
    to: u16,
    key: (Active<'a>, Option<Active<'a>>),
    record: Option<(&'a str, Option<&'a str>)>,
    fallback: bool,
    annotation_ignored: bool,
}

fn push_run(runs: &mut Vec<(u16, u16)>, from: u16, to: u16) {
    match runs.last_mut() {
        Some(last) if last.1 + 1 == from => last.1 = to,
        _ => runs.push((from, to)),
    }
}

/// Résout la projection `.lits` d'une cible. **Aucune I/O.**
///
/// - `epochs` : celles qui ont servi à construire `registry`.
/// - Pour chaque `(célébration, segment structurel, locale)` et chaque année,
///   `label` et `annotation` sont résolus **indépendamment** : valeur de la
///   source la plus spécifique de la chaîne de l'année qui fournit le champ
///   (D-6.5 : une source hors chaîne ou hors période ne contribue pas).
/// - Fallback (D-5) : sans label effectif dans la locale, enregistrement latin
///   complet ; sans label latin non plus : `I18nNoLatinLabel` (D-4).
/// - Tranches : contenues dans un segment ; réunies seulement si l'ensemble
///   des entrées actives `(source, indice)` est identique (D-2).
/// - Locales : union des locales des sources des époques, plus `la` (D-10).
/// - Déterminisme : ne dépend que du contenu (`BTreeMap`/`BTreeSet`).
///
/// Retourne `(table, locales triées, diagnostics)`.
pub(crate) fn resolve_label_table<'a>(
    epochs: &'a [CompositionEpoch],
    dicts: &'a SourceDicts,
    registry: &FeastRegistry,
    feast_ids: &BTreeMap<String, FeastID>,
) -> Result<(LabelTable, Vec<String>, Vec<I18nDiagnostic>), ForgeError> {
    let in_chain: BTreeSet<&'a SourceId> = epochs.iter().flat_map(|e| e.chain.iter()).collect();

    // Chaîne de chaque année (les époques couvrent 1969–2399).
    let chain_of: Vec<&'a [SourceId]> = (YEAR_MIN..=YEAR_MAX)
        .map(|y| {
            epochs
                .iter()
                .find(|e| e.from <= y && y <= e.to)
                .map_or(&[][..], |e| e.chain.as_slice())
        })
        .collect();

    // D-6.1 — slug d'une source de la composition absent du registre effectif.
    for &source in &in_chain {
        let Some(by_lang) = dicts.get(source) else {
            continue;
        };
        for (lang, slugs) in by_lang {
            for slug in slugs.keys() {
                if registry.get(slug).is_none() {
                    return Err(ParseError::I18nOrphanSlug {
                        source: source.as_str().to_owned(),
                        lang: lang.clone(),
                        slug: slug.clone(),
                    }
                    .into());
                }
            }
        }
    }

    // D-10 — locales.
    let mut langs: BTreeSet<&str> = BTreeSet::from(["la"]);
    for &source in &in_chain {
        if let Some(by_lang) = dicts.get(source) {
            langs.extend(by_lang.keys().map(String::as_str));
        }
    }

    let mut table = LabelTable::new();
    let mut diagnostics: Vec<I18nDiagnostic> = Vec::new();
    let mut seen: BTreeSet<(&SourceId, &str, &str, usize)> = BTreeSet::new();

    for feast in registry.iter() {
        // D-8 — pas de `continue` silencieux.
        let feast_id =
            *feast_ids
                .get(&feast.slug)
                .ok_or_else(|| ParseError::I18nMissingFeastId {
                    slug: feast.slug.clone(),
                })?;
        let mut segments: Vec<(u16, u16)> = feast.history.iter().map(|h| (h.from, h.to)).collect();
        segments.sort_unstable();

        let map_la = periods_for(dicts, &in_chain, "la", &feast.slug);

        for &lang in &langs {
            let map_l = periods_for(dicts, &in_chain, lang, &feast.slug);
            let mut fallback_runs: Vec<(u16, u16)> = Vec::new();
            let mut ignored_runs: Vec<(u16, u16)> = Vec::new();

            let mut close = |run: Run<'_>| -> Result<(), ForgeError> {
                let Some((label, annotation)) = run.record else {
                    return Err(ParseError::I18nNoLatinLabel {
                        slug: feast.slug.clone(),
                        from: run.from,
                        to: run.to,
                    }
                    .into());
                };
                table.insert(
                    (feast_id, run.from, run.to, lang.to_owned()),
                    ResolvedLabel {
                        label: label.to_owned(),
                        annotation: annotation.map(str::to_owned),
                    },
                );
                if run.fallback {
                    push_run(&mut fallback_runs, run.from, run.to);
                }
                if run.annotation_ignored {
                    push_run(&mut ignored_runs, run.from, run.to);
                }
                Ok(())
            };

            for &(seg_from, seg_to) in &segments {
                let mut current: Option<Run<'_>> = None;
                for year in seg_from..=seg_to {
                    let chain = chain_of[(year - YEAR_MIN) as usize];
                    let active_l = active_at(year, chain, &map_l);
                    let label_l = pick(&active_l, &map_l, true);
                    let annotation_l = pick(&active_l, &map_l, false);

                    let (key, record, fallback, annotation_ignored) = if let Some(label) = label_l {
                        ((active_l, None), Some((label, annotation_l)), false, false)
                    } else if lang == "la" {
                        ((active_l, None), None, false, false)
                    } else {
                        let active_la = active_at(year, chain, &map_la);
                        let label_la = pick(&active_la, &map_la, true);
                        let annotation_la = pick(&active_la, &map_la, false);
                        (
                            (active_l, Some(active_la)),
                            label_la.map(|l| (l, annotation_la)),
                            true,
                            annotation_l.is_some(),
                        )
                    };

                    match &mut current {
                        Some(run) if run.key == key => run.to = year,
                        _ => {
                            if let Some(done) = current.take() {
                                close(done)?;
                            }
                            for &(source, index) in &key.0 {
                                seen.insert((source, lang, feast.slug.as_str(), index));
                            }
                            current = Some(Run {
                                from: year,
                                to: year,
                                key,
                                record,
                                fallback,
                                annotation_ignored,
                            });
                        }
                    }
                }
                if let Some(done) = current.take() {
                    close(done)?;
                }
            }

            for (from, to) in fallback_runs {
                diagnostics.push(I18nDiagnostic::LatinFallback {
                    slug: feast.slug.clone(),
                    lang: lang.to_owned(),
                    from,
                    to,
                });
            }
            for (from, to) in ignored_runs {
                diagnostics.push(I18nDiagnostic::AnnotationIgnored {
                    slug: feast.slug.clone(),
                    lang: lang.to_owned(),
                    from,
                    to,
                });
            }
        }
    }

    // D-6.3 — entrées jamais actives.
    for &source in &in_chain {
        let Some(by_lang) = dicts.get(source) else {
            continue;
        };
        for (lang, slugs) in by_lang {
            for (slug, periods) in slugs {
                for (index, p) in periods.iter().enumerate() {
                    if !seen.contains(&(source, lang.as_str(), slug.as_str(), index)) {
                        diagnostics.push(I18nDiagnostic::InactiveEntry {
                            source: source.clone(),
                            lang: lang.clone(),
                            slug: slug.clone(),
                            from: p.from,
                            to: p.to,
                        });
                    }
                }
            }
        }
    }

    Ok((
        table,
        langs.into_iter().map(str::to_owned).collect(),
        diagnostics,
    ))
}
