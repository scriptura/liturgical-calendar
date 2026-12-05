use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;

use crate::error::{ForgeError, ParseError, RegistryError};
use crate::registry::{
    Color, FeastDef, FeastHistoryEntry, LiturgicalClass, LiturgicalPeriod, Nature, Scope,
    Temporality, TransferDef, TransferTarget, legacy_specificity,
};

// ---------------------------------------------------------------------------
// Boundary Normalization : Precedence 1-based (YAML) → 0-based (interne)
// ---------------------------------------------------------------------------
//
// Le contrat amont (YAML / rédacteur humain) expose une plage 1–13 conforme
// à la Tabella dierum liturgicorum 1969 (rangs I à XIII).
// L'Engine et le pipeline interne utilisent 0–12 pour les opérations bitwise.
// La conversion s'effectue ici, au point d'entrée exact de la Forge (Serde),
// afin que nulle autre couche n'ait à connaître la convention YAML.

fn deserialize_precedence_opt<'de, D>(deserializer: D) -> Result<Option<u8>, D::Error>
where
    D: Deserializer<'de>,
{
    let opt = Option::<u8>::deserialize(deserializer)?;
    match opt {
        None => Ok(None),
        Some(v) if matches!(v, 1..=13) => Ok(Some(v - 1)),
        Some(v) => Err(serde::de::Error::custom(format!(
            "precedence invalide : {} (attendu 1-13)",
            v
        ))),
    }
}

// ---------------------------------------------------------------------------
// Deserialize Collides
// ---------------------------------------------------------------------------

/// Accepte indifféremment `collides: slug` (String) ou `collides: [a, b]` (Vec).
fn deserialize_collides<'de, D>(d: D) -> Result<Vec<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    use serde::Deserialize;
    #[derive(serde::Deserialize)]
    #[serde(untagged)]
    enum OneOrMany {
        One(String),
        Many(Vec<String>),
    }
    match OneOrMany::deserialize(d)? {
        OneOrMany::One(s) => Ok(vec![s]),
        OneOrMany::Many(v) => Ok(v),
    }
}

// ---------------------------------------------------------------------------
// Structs de désérialisation YAML — deny_unknown_fields partout
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlFeast {
    version: u32,
    category: u8,
    date: Option<YamlDate>,
    mobile: Option<YamlMobile>,
    #[serde(default)]
    history: Vec<YamlHistoryEntry>,
    /// Classe liturgique du sujet — ADR-012.
    /// Optionnel au parsing (deltas peuvent l'omettre).
    /// Validé présent après merge dans resolve_year (MissingResolvedField).
    #[serde(default)]
    class: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlDate {
    month: u8,
    day: u8,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlMobile {
    anchor: String,
    offset: Option<i32>,
    ordinal: Option<u8>,
}

#[derive(Debug, Clone, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlTransfer {
    #[serde(deserialize_with = "deserialize_collides")]
    collides: Vec<String>,
    offset: Option<i32>,
    date: Option<YamlDate>,
    mobile: Option<YamlMobileDst>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlMobileDst {
    anchor: String,
    offset: i32,
}

#[derive(Debug, Clone, serde::Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
struct YamlHistoryEntry {
    from: Option<u16>,
    to: Option<u16>,
    #[serde(default, deserialize_with = "deserialize_precedence_opt")]
    precedence: Option<u8>,
    nature: Option<String>,
    color: Option<String>,
    period: Option<String>,
    has_vigil_mass: Option<bool>,
    transfers: Option<Vec<YamlTransfer>>, // scoped à cette tranche temporelle
}

// ---------------------------------------------------------------------------
// V6 — validation slug : [a-z][a-z0-9_]*
// ---------------------------------------------------------------------------

pub(crate) fn validate_slug(stem: &str) -> Result<(), ParseError> {
    let mut chars = stem.chars();
    match chars.next() {
        None | Some('0'..='9') | Some('_') => {
            return Err(ParseError::InvalidSlugSyntax(stem.to_string()));
        }
        Some(c) if !c.is_ascii_lowercase() => {
            return Err(ParseError::InvalidSlugSyntax(stem.to_string()));
        }
        _ => {}
    }
    for c in chars {
        if !c.is_ascii_lowercase() && !c.is_ascii_digit() && c != '_' {
            return Err(ParseError::InvalidSlugSyntax(stem.to_string()));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// V5 — parse Nature (avec hint sur valeurs informelles)
// ---------------------------------------------------------------------------

fn parse_nature(s: &str) -> Result<Nature, RegistryError> {
    match s {
        "sollemnitas" => Ok(Nature::Sollemnitas),
        "festum" => Ok(Nature::Festum),
        "dominica" => Ok(Nature::Dominica),
        "memoria" => Ok(Nature::Memoria),
        "commemoratio" => Ok(Nature::Commemoratio),
        "feria" => Ok(Nature::Feria),
        other => {
            let hint = match other {
                "solemnity" | "solemnnitas" | "solemnitas" => " (hint: 'sollemnitas')",
                "feast" => " (hint: 'festum')",
                "memorial" | "memory" => " (hint: 'memoria')",
                "commemoration" => " (hint: 'commemoratio')",
                _ => "",
            };
            Err(RegistryError::UnknownNatureString(format!(
                "{}{}",
                other, hint
            )))
        }
    }
}

// ---------------------------------------------------------------------------
// Parse Color
// ---------------------------------------------------------------------------

fn parse_color(s: &str) -> Result<Color, RegistryError> {
    match s {
        "white" | "albus" => Ok(Color::Albus),
        "red" | "rubeus" => Ok(Color::Rubeus),
        "green" | "viridis" => Ok(Color::Viridis),
        "purple" | "violet" | "violaceus" => Ok(Color::Violaceus),
        "rose" | "rosaceus" => Ok(Color::Rosaceus),
        "black" | "niger" => Ok(Color::Niger),
        "gold" | "aureus" => Ok(Color::Aureus),
        other => Err(RegistryError::UnknownColorString(other.to_string())),
    }
}

// ---------------------------------------------------------------------------
// Parse Liturgical Period
// ---------------------------------------------------------------------------

fn parse_period(s: &str) -> Result<LiturgicalPeriod, RegistryError> {
    match s {
        "tempus_ordinarium" => Ok(LiturgicalPeriod::TempusOrdinarium),
        "tempus_adventus" => Ok(LiturgicalPeriod::TempusAdventus),
        "tempus_nativitatis" => Ok(LiturgicalPeriod::TempusNativitatis),
        "tempus_quadragesimae" => Ok(LiturgicalPeriod::TempusQuadragesimae),
        "triduum_paschale" => Ok(LiturgicalPeriod::TriduumPaschale),
        "tempus_paschale" => Ok(LiturgicalPeriod::TempusPaschale),
        "dies_sancti" => Ok(LiturgicalPeriod::DiesSancti),
        other => Err(RegistryError::UnknownPeriodString(other.to_string())),
    }
}

// ---------------------------------------------------------------------------
// Parse LiturgicalClass — ADR-012
// ---------------------------------------------------------------------------

pub(crate) fn parse_class(s: &str) -> Result<LiturgicalClass, RegistryError> {
    match s {
        "lord" => Ok(LiturgicalClass::Lord),
        "virgin" => Ok(LiturgicalClass::Virgin),
        "saint" => Ok(LiturgicalClass::Saint),
        "proper" => Ok(LiturgicalClass::Proper),
        other => Err(RegistryError::UnknownClassString(other.to_string())),
    }
}

// ---------------------------------------------------------------------------
// V3a — validation date (mois/jour cohérents ; Feb 29 admis statiquement)
// ---------------------------------------------------------------------------

fn validate_date(slug: &str, month: u8, day: u8) -> Result<(), ParseError> {
    if !(1..=12).contains(&month) {
        return Err(ParseError::InvalidDate {
            slug: slug.to_string(),
            month,
            day,
        });
    }
    let max_day: u8 = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => 29, // Feb 29 admis (l'année n'est pas connue à ce stade)
        _ => unreachable!(),
    };
    if !(1..=max_day).contains(&day) {
        return Err(ParseError::InvalidDate {
            slug: slug.to_string(),
            month,
            day,
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// V-T5 — ancres primitives valides pour transfers.mobile
// ---------------------------------------------------------------------------

const PRIMITIVE_ANCHORS: &[&str] = &[
    "pascha",
    "adventus",
    "pentecostes",
    "nativitas",
    "epiphania",
];

// ---------------------------------------------------------------------------
// Parsing de la temporalité mobile (V4a + desucrage pentecostes)
// ---------------------------------------------------------------------------

fn parse_mobile_temporality(slug: &str, m: &YamlMobile) -> Result<Temporality, ForgeError> {
    if m.anchor == "tempus_ordinarium" {
        // V4a — tempus_ordinarium : offset interdit, ordinal obligatoire [1,34]
        if m.offset.is_some() {
            return Err(ParseError::OffsetOnOrdinalAnchor {
                slug: slug.to_string(),
            }
            .into());
        }
        let ordinal = m.ordinal.ok_or_else(|| ParseError::MissingOrdinal {
            slug: slug.to_string(),
        })?;
        if !(1..=34).contains(&ordinal) {
            return Err(ParseError::OrdinalOutOfRange {
                slug: slug.to_string(),
                ordinal,
            }
            .into());
        }
        Ok(Temporality::Ordinal { ordinal })
    } else {
        // V4a — ancre ordinaire : ordinal interdit
        if m.ordinal.is_some() {
            return Err(ParseError::OrdinalOnNonOrdinalAnchor {
                slug: slug.to_string(),
                anchor: m.anchor.clone(),
            }
            .into());
        }
        let offset = m.offset.unwrap_or(0);
        // Desugaring pentecostes → pascha + 49
        let (anchor, offset) = if m.anchor == "pentecostes" {
            ("pascha".to_string(), offset + 49)
        } else {
            (m.anchor.clone(), offset)
        };
        Ok(Temporality::Mobile { anchor, offset })
    }
}

// ---------------------------------------------------------------------------
// Bornes d'historique — modèle temporel uniforme (célébrations et
// `composition.yaml`, voir `composition::parse_composition`)
// ---------------------------------------------------------------------------

/// Résout les bornes inclusives `(from, to)` d'un historique, dans l'ordre du
/// document. Fonction pure partagée par `parse_source_feast` et
/// `parse_history`.
///
/// - `from` : absent ⇒ 1969 si l'historique a une seule entrée ; obligatoire
///   sinon (`HistoryMissingFrom`) ; strictement croissant
///   (`HistoryPeriodsUnordered`).
/// - `to` : absent ⇒ `from` suivant − 1, ou 2399 sur la dernière entrée ;
///   explicite ⇒ respecté, mais `to ≥ from` suivant est un chevauchement
///   (`TemporalOverlap`). Les lacunes sont autorisées.
/// - Domaine [1969, 2399] et `from ≤ to` (`InvalidTemporalRange`).
pub(crate) fn resolve_history_bounds(
    slug: &str,
    raw: &[(Option<u16>, Option<u16>)],
) -> Result<Vec<(u16, u16)>, ForgeError> {
    const MIN: u16 = 1969;
    const MAX: u16 = 2399;
    let single = raw.len() == 1;

    // Passe 1 : `from`, domaine, ordre strict.
    let mut froms: Vec<u16> = Vec::with_capacity(raw.len());
    for (index, &(from, to)) in raw.iter().enumerate() {
        let from = match (from, single) {
            (Some(f), _) => f,
            (None, true) => MIN,
            (None, false) => {
                return Err(RegistryError::HistoryMissingFrom {
                    slug: slug.to_string(),
                    index,
                }
                .into());
            }
        };
        let to_check = to.unwrap_or(MAX);
        if !(MIN..=MAX).contains(&from) || to_check > MAX || from > to_check {
            return Err(RegistryError::InvalidTemporalRange { from, to: to_check }.into());
        }
        if froms.last().is_some_and(|&prev| from <= prev) {
            return Err(RegistryError::HistoryPeriodsUnordered {
                slug: slug.to_string(),
                index,
            }
            .into());
        }
        froms.push(from);
    }

    // Passe 2 : `to` inféré, ouvert ou explicite ; chevauchement.
    let mut bounds: Vec<(u16, u16)> = Vec::with_capacity(raw.len());
    for (index, &(_, to)) in raw.iter().enumerate() {
        let next = froms.get(index + 1).copied();
        let to = match (to, next) {
            (Some(to), Some(next)) if to >= next => {
                return Err(RegistryError::TemporalOverlap.into());
            }
            (Some(to), _) => to,
            (None, Some(next)) => next - 1,
            (None, None) => MAX,
        };
        bounds.push((froms[index], to));
    }
    Ok(bounds)
}

// ---------------------------------------------------------------------------
// Parsing history (V2-Bis, V3b, V2d, V5, V-Natura-Memoria, V-Vigilia)
// ---------------------------------------------------------------------------

fn parse_history(
    slug: &str,
    entries: &[YamlHistoryEntry],
    temporality: Option<Temporality>,
    specificity: usize,
) -> Result<Vec<FeastHistoryEntry>, ForgeError> {
    let mut result: Vec<FeastHistoryEntry> = Vec::with_capacity(entries.len());

    // V3b / V2d — bornes (modèle temporel uniforme).
    let raw: Vec<(Option<u16>, Option<u16>)> = entries.iter().map(|e| (e.from, e.to)).collect();
    let bounds = resolve_history_bounds(slug, &raw)?;

    for (entry, &(from, to)) in entries.iter().zip(&bounds) {
        let precedence = entry.precedence; // Option<u8> — transmis tel quel

        // V2-Bis — garanti par deserialize_precedence_opt (domaine 0–12 interne).
        // La debug_assert ne s'applique que si la valeur est présente.
        debug_assert!(
            precedence.is_none_or(|p| p <= 12),
            "Invariant V2-Bis violé après Serde"
        );

        let nature = entry.nature.as_deref().map(parse_nature).transpose()?;
        let color = entry.color.as_deref().map(parse_color).transpose()?;
        let period = entry.period.as_deref().map(parse_period).transpose()?;
        let has_vigil_mass = entry.has_vigil_mass.unwrap_or(false);

        // V-Natura-Memoria / V-Vigilia — applicables uniquement si les champs
        // concernés sont présents.
        validate_field_combination(slug, from, precedence, nature.as_ref(), has_vigil_mass)?;

        // V-T* — transfers scoped à cette entrée history
        let transfers = entry
            .transfers
            .as_deref()
            .map(|ts| parse_transfers(slug, from, ts))
            .transpose()?
            .unwrap_or_default();

        result.push(FeastHistoryEntry {
            from,
            to,
            temporality: temporality.clone(),
            precedence,
            nature,
            color,
            period,
            has_vigil_mass,
            transfers,
            specificity,
        });
    }

    Ok(result)
}

// ---------------------------------------------------------------------------
// V-Natura-Memoria / V-Vigilia — partagées par le parsing (champs présents
// dans une même entrée) et par le registre effectif (champs après fusion).
// ---------------------------------------------------------------------------

fn nature_name(n: &Nature) -> &'static str {
    match n {
        Nature::Sollemnitas => "sollemnitas",
        Nature::Festum => "festum",
        Nature::Dominica => "dominica",
        Nature::Memoria => "memoria",
        Nature::Commemoratio => "commemoratio",
        Nature::Feria => "feria",
    }
}

/// `precedence` en domaine interne 0–12. Chaque règle ne s'applique que si
/// les champs qu'elle compare sont présents.
pub(crate) fn validate_field_combination(
    slug: &str,
    from: u16,
    precedence: Option<u8>,
    nature: Option<&Nature>,
    has_vigil_mass: bool,
) -> Result<(), ParseError> {
    // V-Natura-Memoria
    if let (Some(nat), Some(prec)) = (nature, precedence)
        && *nat == Nature::Memoria
        && !matches!(prec, 9..=11)
    {
        return Err(ParseError::InvalidMemoriaPrecedence {
            slug: slug.to_string(),
            from,
            found_precedence: prec,
        });
    }
    // V-Vigilia
    if has_vigil_mass && nature.is_some_and(|n| *n != Nature::Sollemnitas) {
        return Err(ParseError::VigiliaNonSollemnitas {
            slug: slug.to_string(),
            from,
            nature: nature.map(nature_name).unwrap_or_default().to_string(),
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Parsing transfers (V-T1..V-T5, desucrage pentecostes dans mobile)
// ---------------------------------------------------------------------------

fn parse_transfers(
    slug: &str,
    from: u16,
    transfers: &[YamlTransfer],
) -> Result<Vec<TransferDef>, ForgeError> {
    let mut result: Vec<TransferDef> = Vec::with_capacity(transfers.len());
    let mut seen: BTreeSet<&str> = BTreeSet::new();

    for t in transfers {
        // V-T3 — unicité de collides dans cette tranche temporelle
        for c in &t.collides {
            if !seen.insert(c.as_str()) {
                return Err(ParseError::TransferDuplicateCollides {
                    slug: slug.to_string(),
                    from,
                    collides: c.clone(),
                }
                .into());
            }
        }

        // V-T1 — exactement une option
        let count = t.offset.is_some() as u8 + t.date.is_some() as u8 + t.mobile.is_some() as u8;
        match count {
            0 => {
                return Err(ParseError::TransferEmpty {
                    slug: slug.to_string(),
                    collides: t.collides.join(", "),
                }
                .into());
            }
            2.. => {
                return Err(ParseError::TransferAmbiguous {
                    slug: slug.to_string(),
                    collides: t.collides.join(", "),
                }
                .into());
            }
            _ => {}
        }

        let target = if let Some(offset) = t.offset {
            // V-T4 — offset non nul (seule valeur strictement invalide = 0)
            if offset == 0 {
                return Err(ParseError::TransferOffsetZero {
                    slug: slug.to_string(),
                    collides: t.collides.join(", "),
                    offset,
                }
                .into());
            }
            TransferTarget::Offset(offset)
        } else if let Some(ref d) = t.date {
            validate_date(slug, d.month, d.day)?;
            TransferTarget::Date {
                month: d.month,
                day: d.day,
            }
        } else if let Some(ref m) = t.mobile {
            // V-T5 — ancre primitive uniquement
            if !PRIMITIVE_ANCHORS.contains(&m.anchor.as_str()) {
                return Err(ParseError::TransferMobileInvalidAnchor {
                    slug: slug.to_string(),
                    collides: t.collides.join(", "),
                    anchor: m.anchor.clone(),
                }
                .into());
            }
            // Desugaring pentecostes → pascha + 49
            let (anchor, offset) = if m.anchor == "pentecostes" {
                ("pascha".to_string(), m.offset + 49)
            } else {
                (m.anchor.clone(), m.offset)
            };
            TransferTarget::Mobile { anchor, offset }
        } else {
            unreachable!()
        };

        result.push(TransferDef {
            collides: t.collides.clone(),
            target,
        });
    }

    Ok(result)
}

// ---------------------------------------------------------------------------
// parse_feast_from_yaml — parseur LEGACY (chemin ingest_corpus*)
// ---------------------------------------------------------------------------
//
// Ancienne disposition : `date`/`mobile` à la racine. Le champ numérique `id`
// n'est plus accepté (Lot 3c, `deny_unknown_fields`). Ce parseur
// n'est PAS le parseur du contrat v1 courant (voir `parse_source_feast`) ; il
// subsiste transitoirement pour le chemin legacy et n'est pas utilisé par
// `effective::build_effective_registry`.

pub fn parse_feast_from_yaml(
    slug: &str,
    scope: Scope,
    content: &str,
) -> Result<FeastDef, ForgeError> {
    // V1 — parsing YAML
    let yaml: YamlFeast =
        serde_yml::from_str(content).map_err(|e| ParseError::MalformedYaml(e.to_string()))?;

    if yaml.version != 1 {
        return Err(ParseError::UnsupportedSchemaVersion(yaml.version).into());
    }

    // Temporalité — exactement un bloc ou aucun (delta pur)
    let temporality = match (yaml.date.as_ref(), yaml.mobile.as_ref()) {
        (Some(_), Some(_)) => {
            return Err(ParseError::AmbiguousTemporalityField {
                slug: slug.to_string(),
            }
            .into());
        }
        (None, None) => None, // delta pur — temporalité héritée de l'universale au merge
        (Some(d), None) => {
            validate_date(slug, d.month, d.day)?;
            Some(Temporality::Fixed {
                month: d.month,
                day: d.day,
            })
        }
        (None, Some(m)) => Some(parse_mobile_temporality(slug, m)?),
    };

    // Classe liturgique — ADR-012
    let class = yaml.class.as_deref().map(parse_class).transpose()?;

    // Lot 2 : la temporalité est portée par chaque tranche. Un bloc racine
    // legacy sans tranche ne peut plus être représenté : rejet explicite
    // plutôt que perte silencieuse.
    if temporality.is_some() && yaml.history.is_empty() {
        return Err(ParseError::LegacyTemporalityWithoutHistory {
            slug: slug.to_string(),
        }
        .into());
    }

    // Lot 3d (D3d-4) : spécificité legacy = rang historique du scope.
    let history = parse_history(slug, &yaml.history, temporality, legacy_specificity(&scope))?;

    Ok(FeastDef {
        slug: slug.to_string(),
        scope: Some(scope),
        category: Some(yaml.category),
        class,
        history,
    })
}

// ---------------------------------------------------------------------------
// Contrat YAML v1 courant (Lot 2) — modèle source avec présence préservée
// ---------------------------------------------------------------------------
//
// Disposition :
// - racine : `version` (= 1), `category`, `class` (facultative), `history`
//   (facultatif ; jamais vide s'il est présent) ;
// - chaque entrée de `history` : `from`, `to`, temporalité (`date` XOR
//   `mobile`, `ordinal` au sein de `mobile`), `precedence`, `nature`, `color`,
//   `period`, `has_vigil_mass`, `transfers`.
// - le slug est déduit du nom de fichier ; aucune clé `id`, `scope`, ni
//   `date`/`mobile` racine n'est admise (`deny_unknown_fields`).
//
// Sémantique de présence : `None` = champ absent (ou `null`) = héritage.
// Aucun défaut n'est appliqué ici : `has_vigil_mass` et `transfers` reçoivent
// leur défaut après fusion seulement (`effective`).

/// Une tranche d'historique telle que déclarée par une source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceHistoryEntry {
    /// Borne incluse ; 1969 si omise.
    pub from: u16,
    /// Borne incluse ; 2399 si omise.
    pub to: u16,
    /// Bloc atomique (`date` | `mobile`) ; `None` = hérité.
    pub temporality: Option<Temporality>,
    /// Domaine interne 0–12.
    pub precedence: Option<u8>,
    pub nature: Option<Nature>,
    pub color: Option<Color>,
    pub period: Option<LiturgicalPeriod>,
    /// `Some(false)` explicite ≠ `None` (héritage).
    pub has_vigil_mass: Option<bool>,
    /// Liste atomique ; `Some(vec![])` explicite ≠ `None` (héritage).
    pub transfers: Option<Vec<TransferDef>>,
}

/// Une célébration telle que déclarée par une source (fichier YAML v1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFeast {
    /// Identité déclarative unique : nom du fichier.
    pub slug: String,
    pub category: u8,
    /// `None` = héritée ; une valeur explicite doit être identique partout.
    pub class: Option<LiturgicalClass>,
    /// `None` = clé absente (delta de métadonnées racine) ; jamais `Some(vec![])`.
    pub history: Option<Vec<SourceHistoryEntry>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlSourceFeast {
    version: u32,
    category: u8,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    history: Option<Vec<YamlSourceHistoryEntry>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlSourceHistoryEntry {
    #[serde(default)]
    from: Option<u16>,
    #[serde(default)]
    to: Option<u16>,
    #[serde(default)]
    date: Option<YamlDate>,
    #[serde(default)]
    mobile: Option<YamlMobile>,
    #[serde(default, deserialize_with = "deserialize_precedence_opt")]
    precedence: Option<u8>,
    #[serde(default)]
    nature: Option<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    period: Option<String>,
    #[serde(default)]
    has_vigil_mass: Option<bool>,
    #[serde(default)]
    transfers: Option<Vec<YamlTransfer>>,
}

fn parse_entry_temporality(
    slug: &str,
    date: Option<&YamlDate>,
    mobile: Option<&YamlMobile>,
) -> Result<Option<Temporality>, ForgeError> {
    match (date, mobile) {
        (Some(_), Some(_)) => Err(ParseError::AmbiguousTemporalityField {
            slug: slug.to_string(),
        }
        .into()),
        (None, None) => Ok(None),
        (Some(d), None) => {
            validate_date(slug, d.month, d.day)?;
            Ok(Some(Temporality::Fixed {
                month: d.month,
                day: d.day,
            }))
        }
        (None, Some(m)) => Ok(Some(parse_mobile_temporality(slug, m)?)),
    }
}

/// Parseur du contrat YAML v1 courant (Lot 2).
///
/// Validations locales au fichier : version, schéma fermé, slug,
/// temporalité (V3a, V4a, exclusivité), plages (V3b) et chevauchements (V2d),
/// V-Natura-Memoria / V-Vigilia sur les champs présents dans une même entrée,
/// transferts (V-T1, V-T3, V-T4, V-T5). Les validations dépendant de champs
/// hérités sont rejouées après fusion (`effective`).
pub fn parse_source_feast(slug: &str, content: &str) -> Result<SourceFeast, ForgeError> {
    validate_slug(slug)?;

    let yaml: YamlSourceFeast =
        serde_yml::from_str(content).map_err(|e| ParseError::MalformedYaml(e.to_string()))?;

    if yaml.version != 1 {
        return Err(ParseError::UnsupportedSchemaVersion(yaml.version).into());
    }

    let class = yaml.class.as_deref().map(parse_class).transpose()?;

    let history = match yaml.history {
        None => None,
        Some(entries) if entries.is_empty() => {
            return Err(ParseError::EmptyFeastHistory {
                slug: slug.to_string(),
            }
            .into());
        }
        Some(entries) => {
            let mut out: Vec<SourceHistoryEntry> = Vec::with_capacity(entries.len());
            // V3b / V2d — bornes (modèle temporel uniforme).
            let raw: Vec<(Option<u16>, Option<u16>)> =
                entries.iter().map(|e| (e.from, e.to)).collect();
            let bounds = resolve_history_bounds(slug, &raw)?;
            for (e, &(from, to)) in entries.iter().zip(&bounds) {
                let temporality =
                    parse_entry_temporality(slug, e.date.as_ref(), e.mobile.as_ref())?;
                let nature = e.nature.as_deref().map(parse_nature).transpose()?;
                let color = e.color.as_deref().map(parse_color).transpose()?;
                let period = e.period.as_deref().map(parse_period).transpose()?;
                validate_field_combination(
                    slug,
                    from,
                    e.precedence,
                    nature.as_ref(),
                    e.has_vigil_mass.unwrap_or(false),
                )?;
                let transfers = e
                    .transfers
                    .as_deref()
                    .map(|ts| parse_transfers(slug, from, ts))
                    .transpose()?;
                out.push(SourceHistoryEntry {
                    from,
                    to,
                    temporality,
                    precedence: e.precedence,
                    nature,
                    color,
                    period,
                    has_vigil_mass: e.has_vigil_mass,
                    transfers,
                });
            }
            Some(out)
        }
    };

    Ok(SourceFeast {
        slug: slug.to_string(),
        category: yaml.category,
        class,
        history,
    })
}

// ---------------------------------------------------------------------------
// Tests unitaires
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // --- V6 ---

    #[test]
    fn slug_valid() {
        assert!(validate_slug("iosephi").is_ok());
        assert!(validate_slug("a1_b").is_ok());
    }

    #[test]
    fn slug_invalid_starts_digit() {
        assert!(matches!(
            validate_slug("1abc"),
            Err(ParseError::InvalidSlugSyntax(_))
        ));
    }

    #[test]
    fn slug_invalid_uppercase() {
        assert!(matches!(
            validate_slug("Abc"),
            Err(ParseError::InvalidSlugSyntax(_))
        ));
    }

    // --- Boundary Normalization : Precedence ---

    /// Une valeur YAML 0 (hors plage 1–13) doit être rejetée par Serde.
    #[test]
    fn precedence_yaml_zero_rejected() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: pascha
  offset: 0
history:
  - precedence: 0
    nature: sollemnitas
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        // MalformedYaml car le message vient de serde::de::Error::custom
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::MalformedYaml(_))
        ));
    }

    /// Une valeur YAML 14 (hors plage 1–13) doit être rejetée par Serde.
    #[test]
    fn precedence_yaml_fourteen_rejected() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: pascha
  offset: 0
history:
  - precedence: 14
    nature: sollemnitas
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::MalformedYaml(_))
        ));
    }

    /// La valeur limite haute YAML 13 (→ 12 interne) doit être acceptée.
    #[test]
    fn precedence_yaml_thirteen_accepted() {
        let yaml = r#"
version: 1
category: 1
class: saint
date:
  month: 5
  day: 1
history:
  - precedence: 13
    nature: feria
    color: viridis
"#;
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap();
        assert_eq!(def.history[0].precedence, Some(12)); // 13 − 1 = 12 interne
    }

    /// Lot 3c (C1-bis) : le champ numérique `id` n'est plus accepté par le
    /// parseur legacy (`deny_unknown_fields`) et la catégorie legacy est
    /// portée en `Some`.
    #[test]
    fn legacy_id_rejected_and_category_is_some() {
        let base = "version: 1\ncategory: 1\ndate:\n  month: 5\n  day: 1\nhistory:\n  - precedence: 13\n    nature: feria\n    color: viridis\n";
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, base).unwrap();
        assert_eq!(def.category, Some(1));

        let with_id = format!("id: 12\n{base}");
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, &with_id).unwrap_err();
        assert!(
            matches!(&err, ForgeError::Parse(ParseError::MalformedYaml(m)) if m.contains("id")),
            "{err:?}"
        );
    }

    /// Lot 3d (D3d-4) : spécificité legacy = rang historique de `Scope`
    /// (0, 1, 2), propagée à toutes les tranches au merge legacy comme l'est
    /// le scope du delta.
    #[test]
    fn legacy_specificity_is_scope_rank() {
        let two = "version: 1\ncategory: 1\ndate:\n  month: 5\n  day: 1\nhistory:\n  - from: 1969\n    to: 1999\n    precedence: 10\n    nature: memoria\n    color: albus\n  - from: 2000\n    precedence: 10\n    nature: memoria\n    color: albus\n";
        let spec = |d: &FeastDef| d.history.iter().map(|e| e.specificity).collect::<Vec<_>>();
        let u = parse_feast_from_yaml("s", Scope::Universal, two).unwrap();
        let n = parse_feast_from_yaml("s", Scope::National("fr".into()), two).unwrap();
        let d = parse_feast_from_yaml("s", Scope::Diocesan("x".into()), two).unwrap();
        assert_eq!(
            (spec(&u), spec(&n), spec(&d)),
            (vec![0, 0], vec![1, 1], vec![2, 2])
        );
        assert_eq!(u.scope, Some(Scope::Universal));

        // Delta avec historique : remplace l'historique, spécificité du delta.
        let mut reg = crate::registry::FeastRegistry::new();
        reg.insert(u.clone());
        reg.merge(d);
        let m = reg.get("s").unwrap();
        assert_eq!(spec(m), vec![2, 2]);
        assert_eq!(m.scope, Some(Scope::Diocesan("x".into())));

        // Delta sans historique : historique hérité, spécificité recalculée
        // depuis le scope du delta (comportement historique de `scope_bits`).
        let mut reg = crate::registry::FeastRegistry::new();
        reg.insert(u);
        let mut delta = n;
        delta.history.clear();
        reg.merge(delta);
        let m = reg.get("s").unwrap();
        assert_eq!(spec(m), vec![1, 1]);
        assert_eq!(m.scope, Some(Scope::National("fr".into())));
    }

    /// La valeur limite basse YAML 1 (→ 0 interne) doit être acceptée.
    #[test]
    fn precedence_yaml_one_maps_to_zero_internal() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: pascha
  offset: 0
history:
  - precedence: 1
    nature: sollemnitas
    color: albus
"#;
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap();
        assert_eq!(def.history[0].precedence, Some(0)); // 1 − 1 = 0 interne = TriduumSacrum
    }

    #[test]
    fn precedence_yaml_thirteen_maps_to_twelve_internal() {
        let yaml = r#"
version: 1
category: 1
class: saint
date:
  month: 5
  day: 1
history:
  - precedence: 13
    nature: feria
    color: viridis
"#;
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap();
        assert_eq!(def.history[0].precedence, Some(12));
    }

    #[test]
    fn v4a_offset_on_ordinal_anchor() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: tempus_ordinarium
  offset: 7
  ordinal: 3
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::OffsetOnOrdinalAnchor { .. })
        ));
    }

    #[test]
    fn v4a_ordinal_on_non_ordinal_anchor() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: pascha
  ordinal: 1
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::OrdinalOnNonOrdinalAnchor { .. })
        ));
    }

    // --- V-Natura-Memoria ---

    /// YAML precedence: 10 → interne 9 (FestaPropria) : invalide pour memoria.
    #[test]
    fn v_natura_memoria_invalid_precedence() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 5
  day: 1
history:
  - precedence: 8
    nature: memoria
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidMemoriaPrecedence {
                found_precedence: 7, // valeur interne après shift
                ..
            })
        ));
    }

    /// YAML 10 -> interne 9 (MemoriaeObligatoriaGenerales) : valide.
    #[test]
    fn v_natura_memoria_valid_obligatoria_generales() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 5
  day: 1
history:
  - precedence: 10
    nature: memoria
    color: albus
"#;
        assert!(parse_feast_from_yaml("test_slug", Scope::Universal, yaml).is_ok());
    }

    /// YAML 11 -> interne 10 (MemoriaeObligatoriaePropria) : valide.
    #[test]
    fn v_natura_memoria_valid_obligatoria_propria() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 5
  day: 1
history:
  - precedence: 11
    nature: memoria
    color: albus
"#;
        assert!(parse_feast_from_yaml("test_slug", Scope::Universal, yaml).is_ok());
    }

    /// YAML 12 -> interne 11 (MemoriaeAdLibitum) : valide.
    #[test]
    fn v_natura_memoria_valid_ad_libitum() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 5
  day: 1
history:
  - precedence: 12
    nature: memoria
    color: albus
"#;
        assert!(parse_feast_from_yaml("test_slug", Scope::Universal, yaml).is_ok());
    }

    // --- V-Vigilia ---

    /// YAML precedence: 12 → interne 11. Memoria + has_vigil_mass → VigiliaNonSollemnitas.
    #[test]
    fn v_vigilia_non_sollemnitas() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 5
  day: 1
history:
  - precedence: 12
    nature: memoria
    color: albus
    has_vigil_mass: true
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::VigiliaNonSollemnitas { .. })
        ));
    }

    // --- Desugaring pentecostes (temporalité) ---

    #[test]
    fn desugaring_pentecostes_temporality() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: pentecostes
  offset: 0
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap();
        match def.history[0]
            .temporality
            .clone()
            .expect("temporality attendue dans ce test")
        {
            Temporality::Mobile { anchor, offset } => {
                assert_eq!(anchor, "pascha");
                assert_eq!(offset, 49);
            }
            _ => panic!("expected Mobile"),
        }
    }

    // --- V-T1 ---

    #[test]
    fn transfer_ambiguous() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 3
  day: 19
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        offset: 2
        mobile:
          anchor: pascha
          offset: 3
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::TransferAmbiguous { .. })
        ));
    }

    // --- V-T5 ---

    #[test]
    fn transfer_mobile_invalid_anchor_tempus_ordinarium() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 3
  day: 19
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        mobile:
          anchor: tempus_ordinarium
          offset: 0
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::TransferMobileInvalidAnchor { .. })
        ));
    }

    // --- V-T4 ---

    #[test]
    fn transfer_offset_zero_rejected() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 3
  day: 19
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        offset: 0
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::TransferOffsetZero { offset: 0, .. })
        ));
    }

    // --- Desugaring pentecostes dans transfer.mobile ---

    #[test]
    fn desugaring_pentecostes_in_transfer_mobile() {
        let yaml = r#"
version: 1
category: 1
class: lord
date:
  month: 3
  day: 19
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        mobile:
          anchor: pentecostes
          offset: 3
"#;
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap();
        let t = &def.history[0].transfers[0];
        match &t.target {
            TransferTarget::Mobile { anchor, offset } => {
                assert_eq!(anchor, "pascha");
                assert_eq!(*offset, 52); // 49 + 3
            }
            _ => panic!("expected Mobile"),
        }
    }

    // --- UnsupportedSchemaVersion ---

    #[test]
    fn unsupported_schema_version() {
        let yaml = r#"
version: 2
category: 1
class: lord
date:
  month: 1
  day: 1
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::UnsupportedSchemaVersion(2))
        ));
    }

    // --- parse_class — ADR-012 ---

    #[test]
    fn class_lord_parsed() {
        let yaml = r#"
version: 1
category: 0
class: lord
mobile:
  anchor: pascha
  offset: 68
history:
  - precedence: 3
    nature: sollemnitas
    color: albus
"#;
        let def = parse_feast_from_yaml("sacratissimi_cordis", Scope::Universal, yaml).unwrap();
        assert_eq!(def.class, Some(LiturgicalClass::Lord));
    }

    #[test]
    fn class_saint_parsed() {
        let yaml = r#"
version: 1
category: 1
class: saint
date:
  month: 6
  day: 29
history:
  - precedence: 3
    nature: sollemnitas
    color: rubeus
"#;
        let def = parse_feast_from_yaml("petri_et_pauli", Scope::Universal, yaml).unwrap();
        assert_eq!(def.class, Some(LiturgicalClass::Saint));
    }

    #[test]
    fn class_absent_yields_none() {
        let yaml = r#"
version: 1
category: 1
date:
  month: 5
  day: 1
history:
  - precedence: 10
    nature: memoria
    color: albus
"#;
        let def = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap();
        assert_eq!(def.class, None);
    }

    #[test]
    fn class_unknown_rejected() {
        let yaml = r#"
version: 1
category: 1
class: angel
date:
  month: 5
  day: 1
history:
  - precedence: 3
    nature: sollemnitas
    color: albus
"#;
        let err = parse_feast_from_yaml("test_slug", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Registry(RegistryError::UnknownClassString(_))
        ));
    }

    // --- Iosephi — transfers scoped (schème v1.7.0) ---
    //
    // YAML precedence: 5 → interne 4 (SollemnitatesGenerales).

    const YAML_IOSEPHI: &str = r#"
version: 1
category: 1
class: saint
date:
  month: 3
  day: 19
history:
  - from: 1969
    to: 2007
    precedence: 3
    nature: sollemnitas
    color: albus
    # Comportement standard par défaut : Incrémentation déterministe (J+1) gérée par le moteur
    transfers:
      # Semaine Sainte : déplacement post-Octave
      - collides:
          - dominica_in_palmis_de_passione_domini # Rameaux
          - feria_ii_hebdomadae_sanctae # Lundi Saint
          - feria_iii_hebdomadae_sanctae # Mardi Saint
          - feria_iv_hebdomadae_sanctae # Mercredi Saint
          - feria_v_hebdomadae_sanctae # Jeudi Saint
          - feria_vi_hebdomadae_sanctae # Vendredi Saint
          - sabbato_sancto # Samedi Saint
          - dominica_resurrectionis # Dimanche de Pâques
        mobile:
          anchor: pascha
          offset: 8
  - from: 2008
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      # Semaine Sainte : déplacement rétrograde
      # Cible unique : Samedi avant les Rameaux (Easter - 8)
      - collides:
          - dominica_in_palmis_de_passione_domini # Rameaux
          - feria_ii_hebdomadae_sanctae # Lundi Saint
          - feria_iii_hebdomadae_sanctae # Mardi Saint
          - feria_iv_hebdomadae_sanctae # Mercredi Saint
          - feria_v_hebdomadae_sanctae # Jeudi Saint
          - feria_vi_hebdomadae_sanctae # Vendredi Saint
          - sabbato_sancto # Samedi Saint
          - dominica_resurrectionis # Dimanche de Pâques
        mobile:
          anchor: pascha
          offset: -8
"#;

    #[test]
    fn parse_iosephi_scoped_transfers() {
        let feast = parse_feast_from_yaml(
            "iosephi_sponsi_beatae_mariae_virginis",
            Scope::Universal,
            YAML_IOSEPHI,
        )
        .expect("parse doit réussir");

        assert_eq!(feast.history.len(), 2);

        let v1969 = &feast.history[0];
        assert_eq!(v1969.transfers.len(), 1, "1 TransferDef multi-collides");
        assert_eq!(
            v1969.transfers[0].collides.len(),
            8,
            "8 slugs Semaine Sainte (post-Octave)"
        );

        let v2008 = &feast.history[1];
        assert_eq!(v2008.transfers.len(), 1, "1 TransferDef multi-collides");
        assert_eq!(
            v2008.transfers[0].collides.len(),
            8,
            "8 slugs Semaine Sainte (pré-Octave)"
        );

        for t in &v2008.transfers {
            match &t.target {
                TransferTarget::Mobile { anchor, offset } => {
                    assert_eq!(anchor, "pascha");
                    assert_eq!(*offset, -8i32);
                }
                _ => panic!("attendu TransferTarget::Mobile"),
            }
        }
    }

    // =======================================================================
    // Lot 2 — parseur legacy : temporalité recopiée dans chaque tranche
    // =======================================================================

    #[test]
    fn legacy_root_temporality_copied_to_each_entry() {
        let def = parse_feast_from_yaml("iosephi", Scope::Universal, YAML_IOSEPHI).unwrap();
        assert_eq!(def.history.len(), 2);
        for e in &def.history {
            assert_eq!(
                e.temporality,
                Some(Temporality::Fixed { month: 3, day: 19 })
            );
        }
    }

    #[test]
    fn legacy_root_temporality_without_history_rejected() {
        let yaml = "version: 1\ncategory: 0\nmobile:\n  anchor: pascha\n  offset: 63\n";
        let err = parse_feast_from_yaml("x", Scope::Universal, yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::LegacyTemporalityWithoutHistory { .. })
        ));
    }

    // =======================================================================
    // Lot 2 — contrat YAML v1 courant : parse_source_feast
    // =======================================================================

    fn malformed_mentions(err: ForgeError, needle: &str) -> bool {
        matches!(&err, ForgeError::Parse(ParseError::MalformedYaml(m)) if m.contains(needle))
    }

    #[test]
    fn v1_full_feast_parsed() {
        let yaml = r#"
version: 1
category: 0
class: lord
history:
  - from: 1969
    to: 1999
    date: { month: 1, day: 6 }
    precedence: 2
    nature: sollemnitas
    color: albus
  - from: 2000
    mobile: { anchor: epiphania, offset: 0 }
    precedence: 2
    nature: sollemnitas
    color: albus
    period: tempus_nativitatis
    has_vigil_mass: true
"#;
        let f = parse_source_feast("in_epiphania_domini", yaml).unwrap();
        assert_eq!(f.slug, "in_epiphania_domini");
        assert_eq!(f.category, 0);
        assert_eq!(f.class, Some(LiturgicalClass::Lord));
        let h = f.history.unwrap();
        assert_eq!((h[0].from, h[0].to), (1969, 1999));
        assert_eq!(
            h[0].temporality,
            Some(Temporality::Fixed { month: 1, day: 6 })
        );
        assert_eq!(h[0].precedence, Some(1)); // 2 − 1 interne
        assert_eq!(h[0].has_vigil_mass, None);
        assert_eq!(h[0].transfers, None);
        assert_eq!((h[1].from, h[1].to), (2000, 2399));
        assert_eq!(
            h[1].temporality,
            Some(Temporality::Mobile {
                anchor: "epiphania".into(),
                offset: 0
            })
        );
        assert_eq!(h[1].period, Some(LiturgicalPeriod::TempusNativitatis));
        assert_eq!(h[1].has_vigil_mass, Some(true));
    }

    #[test]
    fn v1_presence_explicit_false_and_empty_list_preserved() {
        let yaml = r#"
version: 1
category: 1
history:
  - has_vigil_mass: false
    transfers: []
"#;
        let h = parse_source_feast("x", yaml).unwrap().history.unwrap();
        assert_eq!(h[0].has_vigil_mass, Some(false));
        assert_eq!(h[0].transfers, Some(vec![]));
        assert_eq!(h[0].temporality, None);
        assert_eq!(h[0].precedence, None);
        assert_eq!(h[0].nature, None);
        assert_eq!(h[0].color, None);
        assert_eq!((h[0].from, h[0].to), (1969, 2399));
    }

    #[test]
    fn v1_null_equals_absence() {
        let yaml = r#"
version: 1
category: 1
class: ~
history:
  - precedence: ~
    nature: ~
    has_vigil_mass: ~
    transfers: ~
    date: ~
"#;
        let f = parse_source_feast("x", yaml).unwrap();
        assert_eq!(f.class, None);
        let e = &f.history.unwrap()[0];
        assert_eq!(e.precedence, None);
        assert_eq!(e.nature, None);
        assert_eq!(e.has_vigil_mass, None);
        assert_eq!(e.transfers, None);
        assert_eq!(e.temporality, None);

        let f = parse_source_feast("x", "version: 1\ncategory: 1\nhistory: ~\n").unwrap();
        assert_eq!(f.history, None);
    }

    #[test]
    fn v1_history_absent_is_none() {
        let f = parse_source_feast("x", "version: 1\ncategory: 3\nclass: saint\n").unwrap();
        assert_eq!(f.history, None);
        assert_eq!(f.class, Some(LiturgicalClass::Saint));
    }

    #[test]
    fn v1_empty_history_rejected() {
        let err = parse_source_feast("x", "version: 1\ncategory: 1\nhistory: []\n").unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::EmptyFeastHistory { .. })
        ));
    }

    #[test]
    fn v1_root_date_rejected() {
        let yaml =
            "version: 1\ncategory: 1\ndate: { month: 1, day: 1 }\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "date"
        ));
    }

    #[test]
    fn v1_root_mobile_rejected() {
        let yaml = "version: 1\ncategory: 0\nmobile: { anchor: pascha, offset: 0 }\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "mobile"
        ));
    }

    #[test]
    fn v1_id_rejected() {
        let yaml = "version: 1\ncategory: 1\nid: 12\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "id"
        ));
    }

    #[test]
    fn v1_scope_rejected() {
        let yaml = "version: 1\ncategory: 1\nscope: universal\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "scope"
        ));
    }

    #[test]
    fn v1_unknown_entry_field_rejected() {
        let yaml = "version: 1\ncategory: 1\nhistory:\n  - precedence: 3\n    season: x\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "season"
        ));
    }

    #[test]
    fn v1_unsupported_version_rejected() {
        let err = parse_source_feast("x", "version: 2\ncategory: 1\n").unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::UnsupportedSchemaVersion(2))
        ));
    }

    #[test]
    fn v1_entry_date_and_mobile_ambiguous() {
        let yaml = "version: 1\ncategory: 1\nhistory:\n  - date: { month: 1, day: 1 }\n    mobile: { anchor: pascha, offset: 1 }\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::AmbiguousTemporalityField { .. })
        ));
    }

    #[test]
    fn v1_entry_ordinal_and_pentecostes_desugaring() {
        let yaml = r#"
version: 1
category: 0
history:
  - from: 1969
    to: 1999
    mobile: { anchor: tempus_ordinarium, ordinal: 2 }
  - from: 2000
    mobile: { anchor: pentecostes, offset: 1 }
"#;
        let h = parse_source_feast("x", yaml).unwrap().history.unwrap();
        assert_eq!(h[0].temporality, Some(Temporality::Ordinal { ordinal: 2 }));
        assert_eq!(
            h[1].temporality,
            Some(Temporality::Mobile {
                anchor: "pascha".into(),
                offset: 50
            })
        );
    }

    #[test]
    fn v1_entry_invalid_date_rejected() {
        let yaml = "version: 1\ncategory: 1\nhistory:\n  - date: { month: 2, day: 30 }\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidDate { .. })
        ));
    }

    #[test]
    fn v1_overlap_rejected() {
        let yaml =
            "version: 1\ncategory: 1\nhistory:\n  - from: 1969\n    to: 2000\n  - from: 2000\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Registry(RegistryError::TemporalOverlap)
        ));
    }

    #[test]
    fn v1_range_out_of_domain_rejected() {
        let yaml = "version: 1\ncategory: 1\nhistory:\n  - from: 1968\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Registry(RegistryError::InvalidTemporalRange { .. })
        ));
    }

    #[test]
    fn v1_memoria_with_local_precedence_checked_at_parse() {
        let yaml = "version: 1\ncategory: 1\nhistory:\n  - precedence: 8\n    nature: memoria\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidMemoriaPrecedence { .. })
        ));
    }

    #[test]
    fn v1_invalid_slug_rejected() {
        let err = parse_source_feast("Bad", "version: 1\ncategory: 1\n").unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidSlugSyntax(_))
        ));
    }

    // ── Lot 3d — modèle temporel uniforme `from`/`to` (célébrations) ──────────

    /// Issue normalisée d'un parseur : bornes ou nature de l'erreur.
    #[derive(Debug, PartialEq)]
    enum Bounds {
        Ok(Vec<(u16, u16)>),
        Missing(usize),
        Unordered(usize),
        Overlap,
        Range,
    }

    fn classify(r: Result<Vec<(u16, u16)>, ForgeError>) -> Bounds {
        match r {
            Ok(b) => Bounds::Ok(b),
            Err(ForgeError::Registry(RegistryError::HistoryMissingFrom { index, .. })) => {
                Bounds::Missing(index)
            }
            Err(ForgeError::Registry(RegistryError::HistoryPeriodsUnordered { index, .. })) => {
                Bounds::Unordered(index)
            }
            Err(ForgeError::Registry(RegistryError::TemporalOverlap)) => Bounds::Overlap,
            Err(ForgeError::Registry(RegistryError::InvalidTemporalRange { .. })) => Bounds::Range,
            Err(e) => panic!("erreur inattendue : {e:?}"),
        }
    }

    fn entries_yaml(raw: &[(Option<u16>, Option<u16>)]) -> String {
        let mut y = String::new();
        for (from, to) in raw {
            y.push_str("  - precedence: 10\n    nature: memoria\n    color: albus\n");
            if let Some(f) = from {
                y.push_str(&format!("    from: {f}\n"));
            }
            if let Some(t) = to {
                y.push_str(&format!("    to: {t}\n"));
            }
        }
        y
    }

    /// Même cas, trois chemins : la fonction pure, `parse_source_feast`
    /// (contrat effectif) et `parse_history` (legacy, via
    /// `parse_feast_from_yaml`). Les trois issues doivent être identiques.
    fn bounds_on_all_parsers(raw: &[(Option<u16>, Option<u16>)]) -> Bounds {
        let pure = classify(resolve_history_bounds("s", raw));
        let body = entries_yaml(raw);
        let source = classify(
            parse_source_feast("s", &format!("version: 1\ncategory: 1\nhistory:\n{body}"))
                .map(|f| f.history.unwrap().iter().map(|e| (e.from, e.to)).collect()),
        );
        let legacy = classify(
            parse_feast_from_yaml(
                "s",
                Scope::Universal,
                &format!("version: 1\ncategory: 1\ndate:\n  month: 5\n  day: 1\nhistory:\n{body}"),
            )
            .map(|f| f.history.iter().map(|e| (e.from, e.to)).collect()),
        );
        assert_eq!(pure, source, "parse_source_feast diverge : {raw:?}");
        assert_eq!(pure, legacy, "parse_history diverge : {raw:?}");
        pure
    }

    #[test]
    fn history_bounds_uniform_model_on_both_parsers() {
        use Bounds::*;
        let n = None;
        type RawEntries = Vec<(Option<u16>, Option<u16>)>;
        let cases: Vec<(RawEntries, Bounds)> = vec![
            // Entrée unique : `from` absent = 1969, `to` absent = 2399.
            (vec![(n, n)], Ok(vec![(1969, 2399)])),
            (vec![(Some(1980), n)], Ok(vec![(1980, 2399)])),
            (vec![(n, Some(2000))], Ok(vec![(1969, 2000)])),
            // Inférence : `to` = `from` suivant − 1 ; dernière ouverte.
            (
                vec![(Some(1969), n), (Some(2008), n)],
                Ok(vec![(1969, 2007), (2008, 2399)]),
            ),
            (
                vec![(Some(1969), n), (Some(1990), n), (Some(2020), Some(2030))],
                Ok(vec![(1969, 1989), (1990, 2019), (2020, 2030)]),
            ),
            // `to` explicite respecté ; lacune autorisée ; borne contiguë.
            (
                vec![(Some(1969), Some(1975)), (Some(1990), n)],
                Ok(vec![(1969, 1975), (1990, 2399)]),
            ),
            (
                vec![(Some(1969), Some(1989)), (Some(1990), n)],
                Ok(vec![(1969, 1989), (1990, 2399)]),
            ),
            // Chevauchement : `to` explicite ≥ `from` suivant.
            (vec![(Some(1969), Some(1990)), (Some(1990), n)], Overlap),
            (vec![(Some(1969), Some(2000)), (Some(1990), n)], Overlap),
            // Multi-entrées : `from` obligatoire partout.
            (vec![(n, n), (Some(2008), n)], Missing(0)),
            (vec![(Some(1969), n), (n, n)], Missing(1)),
            // Ordre du document, strictement croissant.
            (vec![(Some(2000), n), (Some(1990), n)], Unordered(1)),
            (vec![(Some(1990), n), (Some(1990), n)], Unordered(1)),
            (
                vec![(Some(1969), n), (Some(2000), n), (Some(1990), n)],
                Unordered(2),
            ),
            // Domaine et `from ≤ to`.
            (vec![(Some(1968), n)], Range),
            (vec![(n, Some(2400))], Range),
            (vec![(Some(2000), Some(1999))], Range),
        ];
        for (raw, expected) in cases {
            assert_eq!(bounds_on_all_parsers(&raw), expected, "{raw:?}");
        }
    }

    /// Cohérence avec `composition.yaml` : mêmes bornes, mêmes classes
    /// d'erreur, pour chaque cas de la matrice ci-dessus.
    #[test]
    fn history_bounds_match_composition_semantics() {
        use crate::composition::{CompositionError, SourceId, parse_composition};
        let owner = SourceId::parse("dioecesana/x").unwrap();
        let n = None;
        let cases: Vec<Vec<(Option<u16>, Option<u16>)>> = vec![
            vec![(n, n)],
            vec![(Some(1980), n)],
            vec![(n, Some(2000))],
            vec![(Some(1969), n), (Some(2008), n)],
            vec![(Some(1969), n), (Some(1990), n), (Some(2020), Some(2030))],
            vec![(Some(1969), Some(1975)), (Some(1990), n)],
            vec![(Some(1969), Some(1990)), (Some(1990), n)],
            vec![(n, n), (Some(2008), n)],
            vec![(Some(1969), n), (n, n)],
            vec![(Some(2000), n), (Some(1990), n)],
            vec![(Some(1990), n), (Some(1990), n)],
            vec![(Some(1968), n)],
            vec![(n, Some(2400))],
            vec![(Some(2000), Some(1999))],
        ];
        for raw in cases {
            let mut y = String::from("version: 1\nhistory:\n");
            for (f, t) in &raw {
                y.push_str("  - {");
                let mut parts = Vec::new();
                if let Some(f) = f {
                    parts.push(format!("from: {f}"));
                }
                if let Some(t) = t {
                    parts.push(format!("to: {t}"));
                }
                y.push_str(&parts.join(", "));
                y.push_str("}\n");
            }
            let comp = match parse_composition(&owner, &y) {
                Ok(p) => Bounds::Ok(p.iter().map(|p| (p.from, p.to)).collect()),
                Err(CompositionError::MissingFrom { index, .. }) => Bounds::Missing(index),
                Err(CompositionError::UnorderedPeriods { index, .. }) => Bounds::Unordered(index),
                Err(CompositionError::OverlappingPeriods { .. }) => Bounds::Overlap,
                Err(CompositionError::InvalidRange { .. }) => Bounds::Range,
                Err(e) => panic!("{e:?}"),
            };
            assert_eq!(classify(resolve_history_bounds("s", &raw)), comp, "{raw:?}");
        }
    }

    /// Forme réelle des historiques migrés (ex. `ioseph_sponsi_beatae_mariae_virginis`,
    /// première entrée `from: 1969`, sans `to`) : plus de `TemporalOverlap`.
    #[test]
    fn migrated_two_entry_history_infers_to() {
        let yaml = "version: 1\ncategory: 1\nclass: saint\nhistory:\n  - from: 1969\n    date:\n      month: 3\n      day: 19\n    precedence: 3\n    nature: sollemnitas\n    color: albus\n  - from: 2008\n    date:\n      month: 3\n      day: 19\n    precedence: 3\n    nature: sollemnitas\n    color: albus\n";
        let f = parse_source_feast("ioseph", yaml).unwrap();
        let b: Vec<(u16, u16)> = f.history.unwrap().iter().map(|e| (e.from, e.to)).collect();
        assert_eq!(b, vec![(1969, 2007), (2008, 2399)]);

        // Forme antérieure à la migration (premier `from` absent) : rejetée
        // explicitement, et non plus par un chevauchement implicite.
        let unmigrated = yaml.replacen("  - from: 1969\n    date", "  - date", 1);
        assert!(matches!(
            parse_source_feast("ioseph", &unmigrated),
            Err(ForgeError::Registry(RegistryError::HistoryMissingFrom {
                index: 0,
                ..
            }))
        ));
    }
}
