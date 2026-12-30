//! Étape 1bis — i18n Resolution
//!
//! Trois responsabilités séparées :
//!   1. `load_epoch_dicts`    — I/O et parsing de `{source}/i18n/{lang}/{slug}.yaml`,
//!      limités aux sources présentes dans les époques de composition ;
//!   2. `resolve_label_table` — fonction pure : fusion par champ, résolution
//!      année par année, fallback latin AOT → `LabelTable` plate ;
//!   3. l'empaquetage `.lits` — `lits_writer` (orchestré par `lib.rs`).
//!
//! Aucune découverte de sources propre à l'i18n et aucune relecture de
//! `composition.yaml` : les époques sont celles qui ont servi à construire le
//! registre effectif.
//!
//! Invariants :
//!   - tables et dictionnaires en `BTreeMap` (INV-FORGE-2) ;
//!   - la `LabelTable` n'influence pas le `.kald`.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::composition::{SourceId, has_draft_marker};
use crate::effective::CompositionEpoch;
use crate::error::{ForgeError, ParseError};
use crate::feriae::{
    FERIAE_DIR, FERIAE_FILE, FeriaCatalogue, FeriaLabel, expand_lexicon, load_catalogue,
    read_optional,
};
use crate::registry::FeastRegistry;
use crate::years::{MAX_CORPUS_YEAR, MIN_SUPPORTED_YEAR, YearRange};

pub type FeastID = u16;

// ResolvedLabel

/// Label et annotation résolus pour un couple `(slug, from)` dans une langue.
/// `annotation = None` → `annotation_offset = 0xFFFF_FFFF` dans le `.lits`.
#[derive(Debug, Clone)]
pub struct ResolvedLabel {
    pub label: String,
    pub annotation: Option<String>,
}

// validate_label — V-I3

/// Valide un label brut d'un dictionnaire.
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

// LabelTable
//
// Clé   : (FeastID, from, to, lang)
// Valeur : ResolvedLabel (fallback latin déjà appliqué)
//
// Ordre BTreeMap (feast_id ASC, from ASC, to ASC, lang ASC) :
// l'Entry Table .lits est produite en filtrant par lang, sans re-tri.

pub type LabelTable = BTreeMap<(FeastID, u16, u16, String), ResolvedLabel>;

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
/// - `label` présent : règles V-I3 ; `annotation` présente : non vide et sans
///   U+0000 (terminateur du String Pool `.lits`) ;
///   une chaîne vide n'efface jamais un champ hérité.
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
        if let Some(annotation) = &entry.annotation {
            if annotation.trim().is_empty() {
                return Err(invalid(index, "annotation vide"));
            }
            // Terminateur du String Pool : la chaîne serait tronquée à la lecture.
            if annotation.contains('\0') {
                return Err(invalid(index, "annotation contenant U+0000"));
            }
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

/// `Path::is_dir` sans conversion des erreurs en « non » : un lien symbolique
/// est suivi ; un lien pendant (l'entrée existe, sa cible non) n'est pas un
/// répertoire ; toute autre erreur de métadonnées est propagée.
fn is_dir_strict(path: &Path) -> std::io::Result<bool> {
    match fs::metadata(path) {
        Ok(meta) => Ok(meta.is_dir()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            fs::symlink_metadata(path).map(|_| false)
        }
        Err(e) => Err(e),
    }
}

/// Enfants de `dir` (répertoires ou non selon `want_dir`), triés. Toute erreur
/// d'énumération ou de lecture de métadonnées est une erreur : aucune entrée
/// (locale, dictionnaire) n'est écartée en silence.
fn sorted_children(dir: &Path, want_dir: bool) -> Result<Vec<PathBuf>, ForgeError> {
    let mut out: Vec<PathBuf> = Vec::new();
    for entry in fs::read_dir(dir).map_err(ForgeError::Io)? {
        let path = entry.map_err(ForgeError::Io)?.path();
        if is_dir_strict(&path).map_err(ForgeError::Io)? == want_dir {
            out.push(path);
        }
    }
    out.sort();
    Ok(out)
}

/// Charge les dictionnaires i18n des **seules** sources présentes dans au
/// moins une époque (D-6.4). Une source sans répertoire `i18n/` n'apparaît
/// pas. Parcours trié ; entrées hors `{lang}/{slug}.yaml` ignorées.
///
/// Une locale portant le marqueur `DRAFT` reste déclarée, mais aucun de ses
/// dictionnaires n'est lu (ADR-017).
pub(crate) fn load_epoch_dicts(
    rite_root: &Path,
    epochs: &[CompositionEpoch],
) -> Result<SourceDicts, ForgeError> {
    let sources: BTreeSet<&SourceId> = epochs.iter().flat_map(|e| e.chain.iter()).collect();
    let mut dicts = SourceDicts::new();
    let catalogue = load_catalogue(rite_root)?;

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
            // Avant toute écriture : le nom doit tenir dans l'en-tête `.lits`.
            crate::lits_writer::validate_locale(&lang)?;
            // Une locale déclarée sans fichier reste déclarée (D-10).
            let slugs = by_lang.entry(lang.clone()).or_default();
            if has_draft_marker(&lang_path).map_err(ForgeError::Io)? {
                continue;
            }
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
            add_ferial_labels(&lang_path, source, catalogue.as_ref(), slugs)?;
        }
        dicts.insert(source.clone(), by_lang);
    }
    Ok(dicts)
}

/// Développe `{lang}/feriae/feriae.yaml` en entrées de dictionnaire : les
/// féries suivent ensuite la résolution, le repli et l'empaquetage ordinaires.
fn add_ferial_labels(
    lang_path: &Path,
    source: &SourceId,
    catalogue: Option<&FeriaCatalogue>,
    slugs: &mut BTreeMap<String, Vec<I18nPeriod>>,
) -> Result<(), ForgeError> {
    let path = lang_path.join(FERIAE_DIR).join(FERIAE_FILE);
    let Some(content) = read_optional(&path)? else {
        return Ok(());
    };
    let origin = path.display().to_string();
    let invalid = |reason: String| ForgeError::InvalidFeriae {
        context: origin.clone(),
        reason,
    };
    let catalogue = match catalogue {
        Some(c) if source.is_generale() => c,
        _ => return Err(invalid("lexique sans déclaration fériale".to_owned())),
    };
    for (slug, FeriaLabel { label, annotation }) in expand_lexicon(&content, &origin, catalogue)? {
        if let Some(reason) = validate_label(&label) {
            return Err(invalid(format!("{slug} : {reason}")));
        }
        let period = I18nPeriod {
            from: MIN_SUPPORTED_YEAR,
            to: MAX_CORPUS_YEAR,
            label: Some(label),
            annotation,
        };
        if slugs.insert(slug.clone(), vec![period]).is_some() {
            return Err(invalid(format!("{slug} : déjà défini par un dictionnaire")));
        }
    }
    Ok(())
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

/// `true` si l'entrée aurait été active sans `exclude` : sa période recoupe un
/// intervalle d'absence dû à une exclusion, dans une époque où `source`
/// appartient à la composition. Son inactivité est alors voulue (ADR-016).
fn inactive_by_exclusion(
    epochs: &[CompositionEpoch],
    registry: &FeastRegistry,
    source: &SourceId,
    slug: &str,
    period: &I18nPeriod,
) -> bool {
    registry.excluded.get(slug).is_some_and(|removed| {
        removed.iter().any(|&(from, to)| {
            epochs.iter().any(|e| {
                e.chain.contains(source)
                    && from.max(e.from).max(period.from) <= to.min(e.to).min(period.to)
            })
        })
    })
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
/// - `years` : la résolution et ses contrôles portent sur tout le domaine du
///   corpus ; seules les tranches, et les diagnostics de repli, sont
///   restreints à la plage compilée (ADR-018).
/// - Déterminisme : ne dépend que du contenu (`BTreeMap`/`BTreeSet`).
///
/// Retourne `(table, locales triées, diagnostics)`.
pub(crate) fn resolve_label_table<'a>(
    epochs: &'a [CompositionEpoch],
    dicts: &'a SourceDicts,
    registry: &FeastRegistry,
    feast_ids: &BTreeMap<String, FeastID>,
    years: YearRange,
) -> Result<(LabelTable, Vec<String>, Vec<I18nDiagnostic>), ForgeError> {
    let in_chain: BTreeSet<&'a SourceId> = epochs.iter().flat_map(|e| e.chain.iter()).collect();

    // D-6.1 — slug d'une source de la composition absent du registre effectif,
    // hors slugs retirés par `exclude` (ADR-016) : leurs dictionnaires restent
    // valides et ne produisent aucun enregistrement.
    for &source in &in_chain {
        let Some(by_lang) = dicts.get(source) else {
            continue;
        };
        for (lang, slugs) in by_lang {
            for slug in slugs.keys() {
                if registry.get(slug).is_none()
                    && !registry.excluded.contains_key(slug)
                    && registry.ferial.get(slug).is_none()
                {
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

    let breaks: BTreeSet<u16> = epochs.iter().map(|e| e.from).collect();

    // Célébrations (segments structurels) puis féries (identités permanentes).
    let celebrations = registry.iter().map(|f| {
        let mut segments: Vec<(u16, u16)> = f.history.iter().map(|h| (h.from, h.to)).collect();
        segments.sort_unstable();
        (f.slug.as_str(), segments)
    });
    let ferial = registry
        .ferial
        .slugs()
        .map(|slug| (slug, vec![(MIN_SUPPORTED_YEAR, MAX_CORPUS_YEAR)]));

    for (slug, segments) in celebrations.chain(ferial) {
        // D-8 — pas de `continue` silencieux.
        let feast_id = *feast_ids
            .get(slug)
            .ok_or_else(|| ParseError::I18nMissingFeastId {
                slug: slug.to_owned(),
            })?;

        let map_la = periods_for(dicts, &in_chain, "la", slug);

        for &lang in &langs {
            let map_l = periods_for(dicts, &in_chain, lang, slug);
            let mut fallback_runs: Vec<(u16, u16)> = Vec::new();
            let mut ignored_runs: Vec<(u16, u16)> = Vec::new();

            let mut close = |run: Run<'_>| -> Result<(), ForgeError> {
                let Some((label, annotation)) = run.record else {
                    return Err(ParseError::I18nNoLatinLabel {
                        slug: slug.to_owned(),
                        from: run.from,
                        to: run.to,
                    }
                    .into());
                };
                let Some((from, to)) = years.intersect(run.from, run.to) else {
                    return Ok(());
                };
                table.insert(
                    (feast_id, from, to, lang.to_owned()),
                    ResolvedLabel {
                        label: label.to_owned(),
                        annotation: annotation.map(str::to_owned),
                    },
                );
                if run.fallback {
                    push_run(&mut fallback_runs, from, to);
                }
                if run.annotation_ignored {
                    push_run(&mut ignored_runs, from, to);
                }
                Ok(())
            };

            for &(seg_from, seg_to) in &segments {
                let mut current: Option<Run<'_>> = None;
                // Intervalles à chaîne et entrées i18n constantes.
                let mut starts: BTreeSet<u16> = std::iter::once(seg_from)
                    .chain(breaks.range(seg_from..=seg_to).copied())
                    .collect::<BTreeSet<_>>();
                for periods in map_l.values().chain(map_la.values()) {
                    starts.extend(
                        periods
                            .iter()
                            .flat_map(|p| [p.from, p.to.saturating_add(1)])
                            .filter(|y| (seg_from..=seg_to).contains(y)),
                    );
                }
                let mut starts = starts.into_iter().peekable();
                while let Some(year) = starts.next() {
                    let end = starts.peek().map_or(seg_to, |&next| next - 1);
                    let chain = epochs
                        .iter()
                        .find(|e| e.from <= year && year <= e.to)
                        .map_or(&[][..], |e| e.chain.as_slice());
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
                        Some(run) if run.key == key => run.to = end,
                        _ => {
                            if let Some(done) = current.take() {
                                close(done)?;
                            }
                            for &(source, index) in &key.0 {
                                seen.insert((source, lang, slug, index));
                            }
                            current = Some(Run {
                                from: year,
                                to: end,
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
                    slug: slug.to_owned(),
                    lang: lang.to_owned(),
                    from,
                    to,
                });
            }
            for (from, to) in ignored_runs {
                diagnostics.push(I18nDiagnostic::AnnotationIgnored {
                    slug: slug.to_owned(),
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
                    if !seen.contains(&(source, lang.as_str(), slug.as_str(), index))
                        && !inactive_by_exclusion(epochs, registry, source, slug, p)
                    {
                        diagnostics.push(I18nDiagnostic::InactiveEntry {
                            source: source.clone(),
                            lang: lang.clone(),
                            slug: slug.clone(),
                            from: p.from,
                            // Borne ouverte : présentée à la fin de la plage.
                            to: if p.to == MAX_CORPUS_YEAR {
                                years.to_year().max(p.from)
                            } else {
                                p.to
                            },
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

#[cfg(test)]
mod annotation_tests {
    use super::*;

    /// U+0000 est le terminateur du String Pool `.lits` : il est refusé, et lui
    /// seul (les autres caractères de contrôle restent acceptés).
    #[test]
    fn annotation_rejects_nul_and_only_nul() {
        let parse = |annotation: &str| {
            parse_source_dict(
                &format!("version: 1\nhistory:\n  - annotation: \"{annotation}\"\n"),
                "test.yaml",
                &SourceId::parse(SourceId::GENERALE).unwrap(),
                "la",
                "slug",
            )
        };

        for annotation in [r"\0", r"\0fin", r"début\0fin", r"début\0"] {
            let err = parse(annotation).unwrap_err();
            assert!(
                matches!(
                    &err,
                    ForgeError::Parse(ParseError::I18nInvalidEntry {
                        index: 0,
                        reason: "annotation contenant U+0000",
                        ..
                    })
                ),
                "{annotation} : {err:?}"
            );
        }

        let periods = parse(r"a\x01b\tc\nd").unwrap();
        assert_eq!(periods[0].annotation.as_deref(), Some("a\u{1}b\tc\nd"));
    }
}

#[cfg(test)]
mod sorted_children_tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sorted_children_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn names(paths: &[PathBuf]) -> Vec<String> {
        paths
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn filters_dirs_and_files_sorted() {
        let root = tmp("filter");
        for d in ["zz", "aa"] {
            fs::create_dir(root.join(d)).unwrap();
        }
        for f in ["m.yaml", "b.txt"] {
            fs::write(root.join(f), "x").unwrap();
        }
        assert_eq!(names(&sorted_children(&root, true).unwrap()), ["aa", "zz"]);
        assert_eq!(
            names(&sorted_children(&root, false).unwrap()),
            ["b.txt", "m.yaml"]
        );
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn unreadable_directory_is_an_error() {
        let root = tmp("missing");
        let err = sorted_children(&root.join("absent"), true).unwrap_err();
        assert!(matches!(err, ForgeError::Io(_)), "{err:?}");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn metadata_error_is_propagated_not_read_as_not_a_dir() {
        // Un chemin contenant NUL fait échouer `metadata` (InvalidInput) :
        // l'erreur ne doit pas devenir `false`.
        assert!(is_dir_strict(Path::new("a\0b")).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn symlinks_keep_their_semantics() {
        use std::os::unix::fs::symlink;
        let root = tmp("symlink");
        fs::create_dir(root.join("real")).unwrap();
        symlink(root.join("real"), root.join("link_dir")).unwrap();
        symlink(root.join("nowhere"), root.join("dangling")).unwrap();
        // Lien vers un répertoire : suivi, compté comme répertoire.
        assert_eq!(
            names(&sorted_children(&root, true).unwrap()),
            ["link_dir", "real"]
        );
        // Lien pendant : n'est pas un répertoire, reste listé comme non-répertoire.
        assert_eq!(names(&sorted_children(&root, false).unwrap()), ["dangling"]);
        fs::remove_dir_all(&root).unwrap();
    }
}
