//! Identités fériales déclaratives (ADR-014).
//!
//! `generale/feriae/feriae.yaml` déclare, par famille, les dimensions qui
//! identifient chaque férie ; `generale/i18n/{lang}/feriae/feriae.yaml` déclare
//! les mots et les modèles de la langue. La Forge développe le produit des
//! dimensions : un slug par combinaison, un libellé complet par slug et par
//! langue. Aucune date civile annuelle, aucune borne de saison, aucune
//! projection dans le calendrier : la chronologie reste celle du moteur.
//!
//! Les fonctions de ce module sont pures, sauf [`load_catalogue`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::Deserialize;

use crate::composition::SourceId;
use crate::error::ForgeError;
use crate::parsing::validate_slug;

/// Répertoire des féries : sous `generale/` (déclaration) et sous
/// `generale/i18n/{lang}/` (lexique).
pub const FERIAE_DIR: &str = "feriae";
/// Nom commun de la déclaration et des lexiques.
pub const FERIAE_FILE: &str = "feriae.yaml";

/// Jour férial. Le dimanche n'est pas représentable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
}

/// Ensemble fermé des familles : la projection calendaire devra les désigner.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeriaFamily {
    PerAnnum,
    Adventus,
    /// Féries du 17 au 24 décembre.
    #[serde(rename = "adventus_17_24")]
    AdventusLate,
    NativitasOctava,
    AnteEpiphaniam,
    PostEpiphaniam,
    PostCineres,
    Quadragesima,
    Paschale,
}

/// Domaine des dimensions d'une famille ; `None` = dimension absente.
/// `days` : jour de l'octave de Noël.
struct Domain {
    weeks: Option<(u8, u8)>,
    weekdays: Option<(Weekday, Weekday)>,
    days: Option<(u8, u8)>,
}

impl FeriaFamily {
    fn domain(self) -> Domain {
        use Weekday::{Monday, Saturday, Thursday};
        let all = Some((Monday, Saturday));
        let (weeks, weekdays, days) = match self {
            Self::PerAnnum => (Some((1, 34)), all, None),
            Self::Adventus => (Some((1, 3)), all, None),
            Self::AdventusLate => (Some((3, 4)), all, None),
            Self::NativitasOctava => (None, None, Some((5, 7))),
            Self::AnteEpiphaniam | Self::PostEpiphaniam => (None, all, None),
            Self::PostCineres => (None, Some((Thursday, Saturday)), None),
            Self::Quadragesima => (Some((1, 5)), all, None),
            Self::Paschale => (Some((2, 7)), all, None),
        };
        Domain {
            weeks,
            weekdays,
            days,
        }
    }

    /// Combinaison qui n'existe aucune année : le samedi de la troisième
    /// semaine de l'Avent tombe toujours du 17 au 23 décembre.
    fn never_occurs(self, week: Option<u8>, weekday: Option<Weekday>) -> bool {
        self == Self::Adventus && week == Some(3) && weekday == Some(Weekday::Saturday)
    }
}

/// Une identité fériale : famille et dimensions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeriaDef {
    pub slug: String,
    pub family: FeriaFamily,
    pub week: Option<u8>,
    pub weekday: Option<Weekday>,
    pub day: Option<u8>,
}

/// Catalogue développé, trié par slug.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FeriaCatalogue {
    defs: BTreeMap<String, FeriaDef>,
}

impl FeriaCatalogue {
    pub fn iter(&self) -> impl Iterator<Item = &FeriaDef> {
        self.defs.values()
    }
    pub fn get(&self, slug: &str) -> Option<&FeriaDef> {
        self.defs.get(slug)
    }
    pub fn len(&self) -> usize {
        self.defs.len()
    }
    pub fn is_empty(&self) -> bool {
        self.defs.is_empty()
    }
    pub fn slugs(&self) -> impl Iterator<Item = &str> {
        self.defs.keys().map(String::as_str)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlCatalogue {
    version: u32,
    #[serde(default)]
    weekday_slugs: BTreeMap<Weekday, String>,
    families: BTreeMap<FeriaFamily, YamlFamily>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlFamily {
    slug: String,
    #[serde(default)]
    weeks: Option<Vec<u8>>,
    #[serde(default)]
    weekdays: Option<Vec<Weekday>>,
    #[serde(default)]
    days: Option<Vec<u8>>,
    #[serde(default)]
    except: Vec<YamlException>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlException {
    week: u8,
    weekday: Weekday,
}

fn invalid(context: impl Into<String>, reason: impl Into<String>) -> ForgeError {
    ForgeError::InvalidFeriae {
        context: context.into(),
        reason: reason.into(),
    }
}

/// Valeurs d'une dimension, contrôlées contre le domaine de la famille.
/// Une dimension absente de la famille vaut `[None]` (élément neutre du produit).
fn dimension<T: Copy + Ord>(
    context: &str,
    name: &str,
    declared: Option<&[T]>,
    domain: Option<(T, T)>,
) -> Result<Vec<Option<T>>, ForgeError> {
    match (declared, domain) {
        (None, None) => Ok(vec![None]),
        (Some(_), None) => Err(invalid(context, format!("dimension `{name}` non admise"))),
        (None, Some(_)) => Err(invalid(context, format!("dimension `{name}` manquante"))),
        (Some(values), Some((min, max))) => {
            let unique: BTreeSet<T> = values.iter().copied().collect();
            if values.is_empty() || unique.len() != values.len() {
                return Err(invalid(context, format!("`{name}` vide ou répétée")));
            }
            if unique.iter().any(|v| *v < min || *v > max) {
                return Err(invalid(context, format!("`{name}` hors domaine")));
            }
            Ok(unique.into_iter().map(Some).collect())
        }
    }
}

/// Chiffres romains minuscules (1–39), convention des slugs du corpus.
fn roman_token(value: u8) -> String {
    const UNITS: [&str; 10] = ["", "i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix"];
    let mut out = "x".repeat(usize::from(value / 10));
    out.push_str(UNITS[usize::from(value % 10)]);
    out
}

/// Remplace les `{nom}` d'un modèle par les valeurs fournies. Tout nom
/// inconnu, non fourni, inutilisé ou répété, et toute accolade isolée, est une
/// erreur.
fn substitute(
    context: &str,
    template: &str,
    values: &[(&str, &str)],
) -> Result<String, ForgeError> {
    let mut out = String::new();
    let mut used = BTreeSet::new();
    let mut rest = template;
    while let Some(open) = rest.find(['{', '}']) {
        out.push_str(&rest[..open]);
        let tail = &rest[open..];
        let close = tail
            .find('}')
            .filter(|_| tail.starts_with('{'))
            .ok_or_else(|| invalid(context, "accolade isolée"))?;
        let name = &tail[1..close];
        let (_, value) = values
            .iter()
            .find(|(n, _)| *n == name)
            .ok_or_else(|| invalid(context, format!("paramètre `{{{name}}}` non admis")))?;
        if !used.insert(name) {
            return Err(invalid(context, format!("paramètre `{{{name}}}` répété")));
        }
        out.push_str(value);
        rest = &tail[close + 1..];
    }
    out.push_str(rest);
    if let Some((name, _)) = values.iter().find(|(n, _)| !used.contains(n)) {
        return Err(invalid(context, format!("paramètre `{{{name}}}` absent")));
    }
    Ok(out)
}

/// Développe `feriae.yaml` (fonction pure).
pub fn parse_catalogue(content: &str) -> Result<FeriaCatalogue, ForgeError> {
    let yaml: YamlCatalogue =
        serde_yml::from_str(content).map_err(|e| invalid(FERIAE_FILE, e.to_string()))?;
    if yaml.version != 1 {
        return Err(invalid(FERIAE_FILE, "version != 1"));
    }
    if yaml.families.is_empty() {
        return Err(invalid(FERIAE_FILE, "aucune famille"));
    }

    let mut defs = BTreeMap::new();
    for (family, decl) in &yaml.families {
        let context = format!("{FERIAE_FILE} {family:?}");
        let domain = family.domain();
        let weeks = dimension(&context, "weeks", decl.weeks.as_deref(), domain.weeks)?;
        let weekdays = dimension(
            &context,
            "weekdays",
            decl.weekdays.as_deref(),
            domain.weekdays,
        )?;
        let days = dimension(&context, "days", decl.days.as_deref(), domain.days)?;

        let mut except: BTreeSet<(Option<u8>, Option<Weekday>)> = BTreeSet::new();
        for e in &decl.except {
            let key = (Some(e.week), Some(e.weekday));
            if !weeks.contains(&key.0) || !weekdays.contains(&key.1) || !except.insert(key) {
                return Err(invalid(&context, "`except` sans objet ou répétée"));
            }
        }

        for &week in &weeks {
            for &weekday in &weekdays {
                if except.contains(&(week, weekday)) {
                    continue;
                }
                if family.never_occurs(week, weekday) {
                    return Err(invalid(
                        &context,
                        "combinaison sans occurrence possible : à déclarer dans `except`",
                    ));
                }
                for &day in &days {
                    let week_token = week.map(roman_token);
                    let day_token = day.map(roman_token);
                    let weekday_token = weekday
                        .map(|d| {
                            yaml.weekday_slugs.get(&d).ok_or_else(|| {
                                invalid(&context, format!("`weekday_slugs` sans {d:?}"))
                            })
                        })
                        .transpose()?;
                    let mut values: Vec<(&str, &str)> = Vec::new();
                    if let Some(v) = &week_token {
                        values.push(("week", v));
                    }
                    if let Some(v) = weekday_token {
                        values.push(("weekday", v));
                    }
                    if let Some(v) = &day_token {
                        values.push(("day", v));
                    }
                    let slug = substitute(&context, &decl.slug, &values)?;
                    validate_slug(&slug)?;
                    let def = FeriaDef {
                        slug: slug.clone(),
                        family: *family,
                        week,
                        weekday,
                        day,
                    };
                    if defs.insert(slug.clone(), def).is_some() {
                        return Err(invalid(
                            &context,
                            format!("slug produit deux fois : {slug}"),
                        ));
                    }
                }
            }
        }
    }
    Ok(FeriaCatalogue { defs })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlLexicon {
    version: u32,
    #[serde(default)]
    weekdays: BTreeMap<Weekday, String>,
    #[serde(default)]
    ordinals: BTreeMap<u8, String>,
    templates: BTreeMap<FeriaFamily, String>,
    #[serde(default)]
    annotations: BTreeMap<FeriaFamily, String>,
}

/// Textes complets d'une férie dans une langue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeriaLabel {
    pub label: String,
    pub annotation: Option<String>,
}

/// Libellés et annotations d'une langue, par slug (fonction pure).
///
/// Paramètres d'un modèle : `{weekday}` ; `{ordinal}` (semaine, ou jour de
/// l'octave). Une annotation, facultative, est un texte fixe par famille. Une
/// famille sans modèle ne produit aucun texte : le repli latin ordinaire
/// s'applique. Un modèle présent dont un mot manque, ou une annotation sans
/// modèle, est une erreur.
pub fn expand_lexicon(
    content: &str,
    origin: &str,
    catalogue: &FeriaCatalogue,
) -> Result<BTreeMap<String, FeriaLabel>, ForgeError> {
    let lexicon: YamlLexicon =
        serde_yml::from_str(content).map_err(|e| invalid(origin, e.to_string()))?;
    if lexicon.version != 1 {
        return Err(invalid(origin, "version != 1"));
    }
    for (family, annotation) in &lexicon.annotations {
        if !lexicon.templates.contains_key(family) {
            return Err(invalid(
                origin,
                format!("annotation sans modèle : {family:?}"),
            ));
        }
        if annotation.trim().is_empty() || annotation.contains(['\0', '{', '}']) {
            return Err(invalid(origin, format!("annotation invalide : {family:?}")));
        }
    }

    let mut labels = BTreeMap::new();
    for def in catalogue.iter() {
        let Some(template) = lexicon.templates.get(&def.family) else {
            continue;
        };
        let context = format!("{origin} {:?}", def.family);
        let weekday = def
            .weekday
            .map(|d| {
                lexicon
                    .weekdays
                    .get(&d)
                    .ok_or_else(|| invalid(&context, format!("`weekdays` sans {d:?}")))
            })
            .transpose()?;
        // Aucune famille ne porte à la fois une semaine et un jour.
        let ordinal = def
            .week
            .or(def.day)
            .map(|n| {
                lexicon
                    .ordinals
                    .get(&n)
                    .ok_or_else(|| invalid(&context, format!("`ordinals` sans {n}")))
            })
            .transpose()?;
        let mut values: Vec<(&str, &str)> = Vec::new();
        if let Some(v) = weekday {
            values.push(("weekday", v));
        }
        if let Some(v) = ordinal {
            values.push(("ordinal", v));
        }
        let text = FeriaLabel {
            label: substitute(&context, template, &values)?,
            annotation: lexicon.annotations.get(&def.family).cloned(),
        };
        labels.insert(def.slug.clone(), text);
    }
    Ok(labels)
}

/// Contenu d'un fichier facultatif : seule l'absence vaut `None`.
pub(crate) fn read_optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(Some(content)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Catalogue du rite, `None` si `generale/` n'en déclare pas.
pub fn load_catalogue(rite_root: &Path) -> Result<Option<FeriaCatalogue>, ForgeError> {
    let path = rite_root
        .join(SourceId::GENERALE)
        .join(FERIAE_DIR)
        .join(FERIAE_FILE);
    read_optional(&path)?
        .map(|content| parse_catalogue(&content))
        .transpose()
}
