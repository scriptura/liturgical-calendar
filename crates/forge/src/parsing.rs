use serde::{Deserialize, Deserializer};
use std::collections::BTreeSet;

use crate::error::{ForgeError, ParseError, RegistryError};
use crate::registry::{
    Color, LiturgicalClass, MemorialCoincidencePolicy, MobileAnchor, Nature, SundayOrdinal,
    Temporality, TransferAnchor, TransferDef, TransferTarget,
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

/// Domaine fermé : les six noms latins, en minuscules, comparés exactement
/// (ni alias, ni normalisation de casse). Toute autre chaîne est une erreur.
fn parse_color(s: &str) -> Result<Color, RegistryError> {
    match s {
        "albus" => Ok(Color::Albus),
        "rubeus" => Ok(Color::Rubeus),
        "viridis" => Ok(Color::Viridis),
        "violaceus" => Ok(Color::Violaceus),
        "rosaceus" => Ok(Color::Rosaceus),
        "niger" => Ok(Color::Niger),
        other => Err(RegistryError::UnknownColorString(other.to_string())),
    }
}

// ---------------------------------------------------------------------------
// Parse LiturgicalClass — ADR-012
// ---------------------------------------------------------------------------

pub(crate) fn parse_class(s: &str) -> Result<LiturgicalClass, RegistryError> {
    match s {
        "dominus" => Ok(LiturgicalClass::Dominus),
        "virgo" => Ok(LiturgicalClass::Virgo),
        "sanctus" => Ok(LiturgicalClass::Sanctus),
        "proprium" => Ok(LiturgicalClass::Proprium),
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
// Ancres YAML → (ancre interne, décalage de desucrage)
// ---------------------------------------------------------------------------

/// Domaine des ancres d'une temporalité mobile (V4a), hors voie ordinale.
fn mobile_anchor(value: &str) -> Option<(MobileAnchor, i32)> {
    Some(match value {
        "pascha" => (MobileAnchor::Pascha, 0),
        "pentecostes" => (MobileAnchor::Pascha, 49),
        "adventus" => (MobileAnchor::Adventus, 0),
        "nativitas" => (MobileAnchor::Nativitas, 0),
        "epiphania" => (MobileAnchor::Epiphania, 0),
        "epiphania_dominica" => (MobileAnchor::EpiphaniaDominica, 0),
        _ => return None,
    })
}

/// Domaine des ancres primitives d'une cible de transfert (V-T5).
fn transfer_anchor(value: &str) -> Option<(TransferAnchor, i32)> {
    Some(match value {
        "pascha" => (TransferAnchor::Pascha, 0),
        "pentecostes" => (TransferAnchor::Pascha, 49),
        "adventus" => (TransferAnchor::Adventus, 0),
        "nativitas" => (TransferAnchor::Nativitas, 0),
        "epiphania" => (TransferAnchor::Epiphania, 0),
        _ => return None,
    })
}

/// V4b / V-T6 — amplitude maximale d'un offset en jours : un an (pseudo-DOY 0..=365).
const MAX_DAY_OFFSET: u32 = 365;

// ---------------------------------------------------------------------------
// Parsing de la temporalité mobile (V4a, V4b + desucrage pentecostes)
// ---------------------------------------------------------------------------

fn parse_mobile_temporality(slug: &str, m: &YamlMobile) -> Result<Temporality, ForgeError> {
    if m.anchor == "tempus_ordinarium" {
        // V4a — tempus_ordinarium : offset interdit, ordinal obligatoire 2..=34
        if m.offset.is_some() {
            return Err(ParseError::OffsetOnOrdinalAnchor {
                slug: slug.to_string(),
            }
            .into());
        }
        let ordinal = m.ordinal.ok_or_else(|| ParseError::MissingOrdinal {
            slug: slug.to_string(),
        })?;
        let ordinal = SundayOrdinal::new(ordinal).ok_or_else(|| ParseError::OrdinalOutOfRange {
            slug: slug.to_string(),
            ordinal,
        })?;
        Ok(Temporality::Ordinal { ordinal })
    } else {
        let (anchor, shift) =
            mobile_anchor(&m.anchor).ok_or_else(|| ParseError::UnknownMobileAnchor {
                slug: slug.to_string(),
                anchor: m.anchor.clone(),
            })?;
        // V4a — ancre ordinaire : ordinal interdit
        if m.ordinal.is_some() {
            return Err(ParseError::OrdinalOnNonOrdinalAnchor {
                slug: slug.to_string(),
                anchor: m.anchor.clone(),
            }
            .into());
        }
        let offset = m.offset.unwrap_or(0);
        // V4b — borne sur la valeur déclarée, avant desugaring.
        if offset.unsigned_abs() > MAX_DAY_OFFSET {
            return Err(ParseError::MobileOffsetOutOfRange {
                slug: slug.to_string(),
                offset,
            }
            .into());
        }
        // `shift` : desugaring pentecostes → pascha + 49
        Ok(Temporality::Mobile {
            anchor,
            offset: offset + shift,
        })
    }
}

// ---------------------------------------------------------------------------
// Bornes d'historique — modèle temporel uniforme (célébrations et
// `composition.yaml`, voir `composition::parse_composition`)
// ---------------------------------------------------------------------------

/// Résout les bornes inclusives `(from, to)` d'un historique, dans l'ordre du
/// document. Fonction pure partagée par `parse_source_feast` et le parseur
/// des dictionnaires i18n (`i18n::parse_source_dict`).
///
/// - `from` : absent ⇒ 1969 si l'historique a une seule entrée ; obligatoire
///   sinon (`HistoryMissingFrom`) ; strictement croissant
///   (`HistoryPeriodsUnordered`).
/// - `to` : absent ⇒ `from` suivant − 1, ou ouvert (9999) sur la dernière
///   entrée, quelle que soit la plage compilée ;
///   explicite ⇒ respecté, mais `to ≥ from` suivant est un chevauchement
///   (`TemporalOverlap`). Les lacunes sont autorisées.
/// - Domaine [1969, 9999] et `from ≤ to` (`InvalidTemporalRange`).
pub(crate) fn resolve_history_bounds(
    slug: &str,
    raw: &[(Option<u16>, Option<u16>)],
) -> Result<Vec<(u16, u16)>, ForgeError> {
    use crate::years::{MAX_CORPUS_YEAR as MAX, MIN_SUPPORTED_YEAR as MIN};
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
// Parsing transfers (V-T1..V-T6, desucrage pentecostes dans mobile)
// ---------------------------------------------------------------------------

fn parse_transfers(
    slug: &str,
    from: u16,
    transfers: &[YamlTransfer],
) -> Result<Vec<TransferDef>, ForgeError> {
    let mut result: Vec<TransferDef> = Vec::with_capacity(transfers.len());
    let mut seen: BTreeSet<&str> = BTreeSet::new();

    for t in transfers {
        // V-T8 — `collides` contient au moins un slug. (Une clé absente est
        // refusée en amont par la désérialisation : le champ est obligatoire.)
        if t.collides.is_empty() {
            return Err(ParseError::TransferCollidesEmpty {
                slug: slug.to_string(),
                from,
            }
            .into());
        }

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

        // V-T6 — borne sur la valeur déclarée, avant desugaring et avant toute
        // conversion en DOY (`as u16` en aval).
        if let Some(offset) = t.offset.or_else(|| t.mobile.as_ref().map(|m| m.offset))
            && offset.unsigned_abs() > MAX_DAY_OFFSET
        {
            return Err(ParseError::TransferOffsetOutOfRange {
                slug: slug.to_string(),
                collides: t.collides.join(", "),
                offset,
            }
            .into());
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
            let (anchor, shift) = transfer_anchor(&m.anchor).ok_or_else(|| {
                ParseError::TransferMobileInvalidAnchor {
                    slug: slug.to_string(),
                    collides: t.collides.join(", "),
                    anchor: m.anchor.clone(),
                }
            })?;
            // `shift` : desugaring pentecostes → pascha + 49
            TransferTarget::Mobile {
                anchor,
                offset: m.offset + shift,
            }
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
// Contrat YAML v1 — modèle source avec présence préservée
// ---------------------------------------------------------------------------
//
// Disposition :
// - racine : `version` (= 1), `class` (facultative), `history`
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
    /// Borne incluse ; 9999 (ouverte) si omise.
    pub to: u16,
    /// Bloc atomique (`date` | `mobile`) ; `None` = hérité.
    pub temporality: Option<Temporality>,
    /// Domaine interne 0–12.
    pub precedence: Option<u8>,
    pub nature: Option<Nature>,
    pub color: Option<Color>,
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
    /// `None` = héritée ; une valeur explicite doit être identique partout.
    pub class: Option<LiturgicalClass>,
    /// `None` = clé absente (delta de métadonnées racine) ; jamais `Some(vec![])`.
    pub history: Option<Vec<SourceHistoryEntry>>,
    /// Métadonnée racine ; `None` = héritée.
    pub memorial_coincidence_policy: Option<MemorialCoincidencePolicy>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct YamlSourceFeast {
    version: u32,
    #[serde(default)]
    class: Option<String>,
    #[serde(default)]
    history: Option<Vec<YamlSourceHistoryEntry>>,
    #[serde(default)]
    memorial_coincidence_policy: Option<YamlMemorialCoincidencePolicy>,
}

/// Domaine YAML fermé : toute autre valeur est rejetée à la désérialisation.
#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum YamlMemorialCoincidencePolicy {
    AmbaeAdLibitum,
    PraecedentiaOrdinaria,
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

/// Parseur du contrat YAML v1.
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
                    has_vigil_mass: e.has_vigil_mass,
                    transfers,
                });
            }
            Some(out)
        }
    };

    Ok(SourceFeast {
        slug: slug.to_string(),
        class,
        history,
        memorial_coincidence_policy: yaml.memorial_coincidence_policy.map(|p| match p {
            YamlMemorialCoincidencePolicy::AmbaeAdLibitum => {
                MemorialCoincidencePolicy::BothOptional
            }
            YamlMemorialCoincidencePolicy::PraecedentiaOrdinaria => {
                MemorialCoincidencePolicy::DefaultPrecedence
            }
        }),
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

    // --- Champ `period` supprimé : clé inconnue (schéma fermé) ---

    const FEAST_HEAD: &str = "version: 1\nclass: dominus\nhistory:\n";

    #[test]
    fn period_key_is_rejected_as_unknown_field() {
        // Même valeur qu'avant la suppression : valide hier, inconnue aujourd'hui.
        for value in [
            "tempus_quadragesimae",
            "tempus_paschale",
            "dies_sancti",
            "x",
        ] {
            let yaml = format!(
                "{FEAST_HEAD}  - date: {{ month: 3, day: 1 }}\n    precedence: 1\n    nature: sollemnitas\n    color: albus\n    period: {value}\n"
            );
            let err = parse_source_feast("test_slug", &yaml).unwrap_err();
            assert!(
                matches!(&err, ForgeError::Parse(ParseError::MalformedYaml(m))
                    if m.contains("unknown field") && m.contains("period")),
                "{value}: {err:?}"
            );
        }
    }

    #[test]
    fn period_key_is_rejected_in_any_history_entry() {
        let yaml = format!(
            "{FEAST_HEAD}  - from: 1969\n    to: 1999\n    date: {{ month: 3, day: 1 }}\n    precedence: 1\n    nature: sollemnitas\n    color: albus\n  - from: 2000\n    period: tempus_paschale\n"
        );
        let err = parse_source_feast("test_slug", &yaml).unwrap_err();
        assert!(
            matches!(&err, ForgeError::Parse(ParseError::MalformedYaml(m)) if m.contains("period")),
            "{err:?}"
        );
    }

    #[test]
    fn feast_without_period_still_parses_all_other_fields() {
        let yaml = format!(
            "{FEAST_HEAD}  - from: 1969\n    to: 1999\n    date: {{ month: 3, day: 1 }}\n    precedence: 2\n    nature: sollemnitas\n    color: viridis\n    has_vigil_mass: true\n  - from: 2000\n    mobile: {{ anchor: pascha, offset: 7 }}\n    precedence: 2\n    nature: dominica\n    color: albus\n"
        );
        let f = parse_source_feast("test_slug", &yaml).unwrap();
        let h = f.history.unwrap();
        assert_eq!(h.len(), 2);
        assert_eq!(
            h[0].temporality,
            Some(Temporality::Fixed { month: 3, day: 1 })
        );
        assert_eq!(h[0].precedence, Some(1));
        assert_eq!(h[0].nature, Some(Nature::Sollemnitas));
        assert_eq!(h[0].color, Some(Color::Viridis));
        assert_eq!(h[0].has_vigil_mass, Some(true));
        assert_eq!((h[1].from, h[1].to), (2000, 9999));
        assert_eq!(h[1].nature, Some(Nature::Dominica));
        assert_eq!(h[1].color, Some(Color::Albus));
    }

    // --- Couleurs : domaine fermé aux six noms latins ---

    const COLOR_MAPPING: [(&str, Color); 6] = [
        ("albus", Color::Albus),
        ("rubeus", Color::Rubeus),
        ("viridis", Color::Viridis),
        ("violaceus", Color::Violaceus),
        ("rosaceus", Color::Rosaceus),
        ("niger", Color::Niger),
    ];

    #[test]
    fn color_six_latin_values_accepted() {
        for (yaml, expected) in COLOR_MAPPING {
            assert!(
                matches!(parse_color(yaml), Ok(ref c) if *c == expected),
                "{yaml}"
            );
        }
    }

    #[test]
    fn color_aureus_and_gold_rejected() {
        for s in ["aureus", "gold"] {
            assert!(
                matches!(parse_color(s), Err(RegistryError::UnknownColorString(ref v)) if v == s),
                "{s}"
            );
        }
    }

    #[test]
    fn color_english_aliases_rejected() {
        for s in ["white", "red", "green", "purple", "violet", "rose", "black"] {
            assert!(
                matches!(parse_color(s), Err(RegistryError::UnknownColorString(ref v)) if v == s),
                "{s}"
            );
        }
    }

    #[test]
    fn color_unknown_or_non_exact_strings_rejected_without_default() {
        // Aucune normalisation (casse, espaces) ni valeur par défaut : en
        // particulier, rien ne se convertit implicitement en `albus`.
        for s in ["", "bleu", "Albus", "ALBUS", " albus", "albus ", "rubeus\n"] {
            assert!(
                matches!(parse_color(s), Err(RegistryError::UnknownColorString(ref v)) if v == s),
                "{s:?}"
            );
        }
    }

    #[test]
    fn color_rejection_reaches_the_yaml_boundary_with_exact_value() {
        for bad in ["aureus", "gold", "white", "Albus"] {
            let yaml = format!(
                "version: 1\nclass: dominus\nhistory:\n  - mobile:\n      anchor: pascha\n      offset: 0\n    precedence: 1\n    nature: sollemnitas\n    color: {bad}\n"
            );
            let err = parse_source_feast("test_slug", &yaml).unwrap_err();
            assert!(
                matches!(&err, ForgeError::Registry(RegistryError::UnknownColorString(v)) if v == bad),
                "{bad}: {err:?}"
            );
        }
    }

    // --- Boundary Normalization : Precedence ---

    /// Une valeur YAML 0 (hors plage 1–13) doit être rejetée par Serde.
    #[test]
    fn precedence_yaml_zero_rejected() {
        let yaml = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: pascha
      offset: 0
    precedence: 0
    nature: sollemnitas
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: dominus
history:
  - mobile:
      anchor: pascha
      offset: 0
    precedence: 14
    nature: sollemnitas
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: sanctus
history:
  - date:
      month: 5
      day: 1
    precedence: 13
    nature: feria
    color: viridis
"#;
        let def = parse_source_feast("test_slug", yaml).unwrap();
        assert_eq!(def.history.unwrap()[0].precedence, Some(12)); // 13 − 1 = 12 interne
    }

    /// Les clés `id` et `category` ne sont pas acceptées
    /// (`deny_unknown_fields`).
    #[test]
    fn id_and_category_are_rejected() {
        let base = "version: 1\nhistory:\n  - date:\n      month: 5\n      day: 1\n    precedence: 13\n    nature: feria\n    color: viridis\n";
        assert!(parse_source_feast("test_slug", base).is_ok());

        for (line, key) in [("id: 12", "id"), ("category: 1", "category")] {
            let yaml = format!("{line}\n{base}");
            let err = parse_source_feast("test_slug", &yaml).unwrap_err();
            assert!(
                matches!(&err, ForgeError::Parse(ParseError::MalformedYaml(m)) if m.contains(key)),
                "{err:?}"
            );
        }
    }

    /// La valeur limite basse YAML 1 (→ 0 interne) doit être acceptée.
    #[test]
    fn precedence_yaml_one_maps_to_zero_internal() {
        let yaml = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: pascha
      offset: 0
    precedence: 1
    nature: sollemnitas
    color: albus
"#;
        let def = parse_source_feast("test_slug", yaml).unwrap();
        assert_eq!(def.history.unwrap()[0].precedence, Some(0)); // 1 − 1 = 0 interne = TriduumSacrum
    }

    #[test]
    fn precedence_yaml_thirteen_maps_to_twelve_internal() {
        let yaml = r#"
version: 1
class: sanctus
history:
  - date:
      month: 5
      day: 1
    precedence: 13
    nature: feria
    color: viridis
"#;
        let def = parse_source_feast("test_slug", yaml).unwrap();
        assert_eq!(def.history.unwrap()[0].precedence, Some(12));
    }

    #[test]
    fn v4a_offset_on_ordinal_anchor() {
        let yaml = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: tempus_ordinarium
      offset: 7
      ordinal: 3
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::OffsetOnOrdinalAnchor { .. })
        ));
    }

    #[test]
    fn v4a_ordinal_on_non_ordinal_anchor() {
        let yaml = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: pascha
      ordinal: 1
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: dominus
history:
  - date:
      month: 5
      day: 1
    precedence: 8
    nature: memoria
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: dominus
history:
  - date:
      month: 5
      day: 1
    precedence: 10
    nature: memoria
    color: albus
"#;
        assert!(parse_source_feast("test_slug", yaml).is_ok());
    }

    /// YAML 11 -> interne 10 (MemoriaeObligatoriaePropria) : valide.
    #[test]
    fn v_natura_memoria_valid_obligatoria_propria() {
        let yaml = r#"
version: 1
class: dominus
history:
  - date:
      month: 5
      day: 1
    precedence: 11
    nature: memoria
    color: albus
"#;
        assert!(parse_source_feast("test_slug", yaml).is_ok());
    }

    /// YAML 12 -> interne 11 (MemoriaeAdLibitum) : valide.
    #[test]
    fn v_natura_memoria_valid_ad_libitum() {
        let yaml = r#"
version: 1
class: dominus
history:
  - date:
      month: 5
      day: 1
    precedence: 12
    nature: memoria
    color: albus
"#;
        assert!(parse_source_feast("test_slug", yaml).is_ok());
    }

    // --- V-Vigilia ---

    /// YAML precedence: 12 → interne 11. Memoria + has_vigil_mass → VigiliaNonSollemnitas.
    #[test]
    fn v_vigilia_non_sollemnitas() {
        let yaml = r#"
version: 1
class: dominus
history:
  - date:
      month: 5
      day: 1
    precedence: 12
    nature: memoria
    color: albus
    has_vigil_mass: true
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: dominus
history:
  - mobile:
      anchor: pentecostes
      offset: 0
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let def = parse_source_feast("test_slug", yaml).unwrap();
        match def.history.unwrap()[0]
            .temporality
            .clone()
            .expect("temporality attendue dans ce test")
        {
            Temporality::Mobile { anchor, offset } => {
                assert_eq!(anchor, MobileAnchor::Pascha);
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
class: dominus
history:
  - date:
      month: 3
      day: 19
    precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        offset: 2
        mobile:
          anchor: pascha
          offset: 3
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::TransferAmbiguous { .. })
        ));
    }

    // --- V-T8 : `collides` non vide ---

    const TRANSFER_HEAD: &str = "version: 1\nclass: dominus\nhistory:\n  - date: { month: 3, day: 19 }\n    precedence: 2\n    nature: sollemnitas\n    color: albus\n    transfers:\n";

    #[test]
    fn transfer_collides_empty_list_rejected() {
        let yaml = format!("{TRANSFER_HEAD}      - collides: []\n        offset: 2\n");
        let err = parse_source_feast("test_slug", &yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::TransferCollidesEmpty { ref slug, from: 1969 })
                if slug == "test_slug"
        ));
    }

    #[test]
    fn transfer_collides_absent_rejected() {
        let yaml = format!("{TRANSFER_HEAD}      - offset: 2\n");
        let err = parse_source_feast("test_slug", &yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::MalformedYaml(_))
        ));
    }

    #[test]
    fn transfer_collides_null_rejected() {
        let yaml = format!("{TRANSFER_HEAD}      - collides: ~\n        offset: 2\n");
        let err = parse_source_feast("test_slug", &yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::MalformedYaml(_))
        ));
    }

    #[test]
    fn transfer_collides_single_slug_and_non_empty_list_accepted() {
        for collides in ["other_slug", "[other_slug]", "[a_slug, b_slug]"] {
            let yaml = format!("{TRANSFER_HEAD}      - collides: {collides}\n        offset: 2\n");
            let def = parse_source_feast("test_slug", &yaml).unwrap();
            let transfers = def.history.unwrap()[0].transfers.clone().unwrap();
            assert_eq!(transfers.len(), 1, "{collides}");
            assert!(!transfers[0].collides.is_empty(), "{collides}");
        }
    }

    #[test]
    fn transfer_collides_duplicate_still_rejected() {
        let yaml =
            format!("{TRANSFER_HEAD}      - collides: [a_slug, a_slug]\n        offset: 2\n");
        let err = parse_source_feast("test_slug", &yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::TransferDuplicateCollides { .. })
        ));
    }

    // --- V-T5 ---

    #[test]
    fn transfer_mobile_invalid_anchor_tempus_ordinarium() {
        let yaml = r#"
version: 1
class: dominus
history:
  - date:
      month: 3
      day: 19
    precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        mobile:
          anchor: tempus_ordinarium
          offset: 0
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: dominus
history:
  - date:
      month: 3
      day: 19
    precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        offset: 0
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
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
class: dominus
history:
  - date:
      month: 3
      day: 19
    precedence: 2
    nature: sollemnitas
    color: albus
    transfers:
      - collides: other_slug
        mobile:
          anchor: pentecostes
          offset: 3
"#;
        let def = parse_source_feast("test_slug", yaml).unwrap();
        let t = &def.history.unwrap()[0].transfers.clone().unwrap()[0];
        match &t.target {
            TransferTarget::Mobile { anchor, offset } => {
                assert_eq!(*anchor, TransferAnchor::Pascha);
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
class: dominus
history:
  - date:
      month: 1
      day: 1
    precedence: 2
    nature: sollemnitas
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::UnsupportedSchemaVersion(2))
        ));
    }

    // --- parse_class — ADR-012 ---

    #[test]
    fn class_dominus_parsed() {
        let yaml = r#"
version: 1
class: dominus
history:
  - mobile:
      anchor: pascha
      offset: 68
    precedence: 3
    nature: sollemnitas
    color: albus
"#;
        let def = parse_source_feast("sacratissimi_cordis", yaml).unwrap();
        assert_eq!(def.class, Some(LiturgicalClass::Dominus));
    }

    #[test]
    fn class_sanctus_parsed() {
        let yaml = r#"
version: 1
class: sanctus
history:
  - date:
      month: 6
      day: 29
    precedence: 3
    nature: sollemnitas
    color: rubeus
"#;
        let def = parse_source_feast("petri_et_pauli", yaml).unwrap();
        assert_eq!(def.class, Some(LiturgicalClass::Sanctus));
    }

    #[test]
    fn class_canonical_values_keep_resolution_weights() {
        let expected = [
            ("dominus", LiturgicalClass::Dominus, 0u8),
            ("virgo", LiturgicalClass::Virgo, 1),
            ("sanctus", LiturgicalClass::Sanctus, 2),
            ("proprium", LiturgicalClass::Proprium, 3),
        ];
        for (raw, class, weight) in expected {
            assert_eq!(parse_class(raw).unwrap(), class, "{raw}");
            assert_eq!(class as u8, weight, "{raw}");
            let yaml = format!(
                "version: 1
class: {raw}
"
            );
            assert_eq!(parse_source_feast("x", &yaml).unwrap().class, Some(class));
        }
    }

    #[test]
    fn class_former_and_non_canonical_values_rejected() {
        for raw in [
            "lord", "virgin", "saint", "proper", "Dominus", "VIRGO", "hero", "",
        ] {
            assert!(
                matches!(
                    parse_class(raw),
                    Err(RegistryError::UnknownClassString(ref s)) if s == raw
                ),
                "{raw:?}"
            );
            let yaml = format!(
                "version: 1
class: \"{raw}\"
"
            );
            assert!(parse_source_feast("x", &yaml).is_err(), "{raw:?}");
        }
    }

    #[test]
    fn class_absent_yields_none() {
        let yaml = r#"
version: 1
history:
  - date:
      month: 5
      day: 1
    precedence: 10
    nature: memoria
    color: albus
"#;
        let def = parse_source_feast("test_slug", yaml).unwrap();
        assert_eq!(def.class, None);
    }

    #[test]
    fn class_unknown_rejected() {
        let yaml = r#"
version: 1
class: angel
history:
  - date:
      month: 5
      day: 1
    precedence: 3
    nature: sollemnitas
    color: albus
"#;
        let err = parse_source_feast("test_slug", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Registry(RegistryError::UnknownClassString(_))
        ));
    }

    // --- Iosephi — transfers par tranche (schème v1.7.0) ---
    //
    // YAML precedence: 5 → interne 4 (SollemnitatesGenerales).

    const YAML_IOSEPHI: &str = r#"
version: 1
class: sanctus
history:
  - date:
      month: 3
      day: 19
    from: 1969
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
  - date:
      month: 3
      day: 19
    from: 2008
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
    fn parse_iosephi_transfers_per_period() {
        let feast = parse_source_feast("iosephi_sponsi_beatae_mariae_virginis", YAML_IOSEPHI)
            .expect("parse doit réussir");

        let history = feast.history.unwrap();
        assert_eq!(history.len(), 2);

        let v1969 = history[0].transfers.as_deref().unwrap();
        assert_eq!(v1969.len(), 1, "1 TransferDef multi-collides");
        assert_eq!(
            v1969[0].collides.len(),
            8,
            "8 slugs Semaine Sainte (post-Octave)"
        );

        let v2008 = history[1].transfers.as_deref().unwrap();
        assert_eq!(v2008.len(), 1, "1 TransferDef multi-collides");
        assert_eq!(
            v2008[0].collides.len(),
            8,
            "8 slugs Semaine Sainte (pré-Octave)"
        );

        for t in v2008 {
            match &t.target {
                TransferTarget::Mobile { anchor, offset } => {
                    assert_eq!(*anchor, TransferAnchor::Pascha);
                    assert_eq!(*offset, -8i32);
                }
                _ => panic!("attendu TransferTarget::Mobile"),
            }
        }
    }

    // =======================================================================
    // Contrat YAML v1 courant : parse_source_feast
    // =======================================================================

    fn malformed_mentions(err: ForgeError, needle: &str) -> bool {
        matches!(&err, ForgeError::Parse(ParseError::MalformedYaml(m)) if m.contains(needle))
    }

    #[test]
    fn v1_full_feast_parsed() {
        let yaml = r#"
version: 1
class: dominus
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
    has_vigil_mass: true
"#;
        let f = parse_source_feast("in_epiphania_domini", yaml).unwrap();
        assert_eq!(f.slug, "in_epiphania_domini");
        assert_eq!(f.class, Some(LiturgicalClass::Dominus));
        let h = f.history.unwrap();
        assert_eq!((h[0].from, h[0].to), (1969, 1999));
        assert_eq!(
            h[0].temporality,
            Some(Temporality::Fixed { month: 1, day: 6 })
        );
        assert_eq!(h[0].precedence, Some(1)); // 2 − 1 interne
        assert_eq!(h[0].has_vigil_mass, None);
        assert_eq!(h[0].transfers, None);
        assert_eq!((h[1].from, h[1].to), (2000, 9999));
        assert_eq!(
            h[1].temporality,
            Some(Temporality::Mobile {
                anchor: MobileAnchor::Epiphania,
                offset: 0
            })
        );
        assert_eq!(h[1].has_vigil_mass, Some(true));
    }

    #[test]
    fn v1_presence_explicit_false_and_empty_list_preserved() {
        let yaml = r#"
version: 1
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
        assert_eq!((h[0].from, h[0].to), (1969, 9999));
    }

    #[test]
    fn v1_null_equals_absence() {
        let yaml = r#"
version: 1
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

        let f = parse_source_feast("x", "version: 1\nhistory: ~\n").unwrap();
        assert_eq!(f.history, None);
    }

    #[test]
    fn v1_history_absent_is_none() {
        let f = parse_source_feast("x", "version: 1\nclass: sanctus\n").unwrap();
        assert_eq!(f.history, None);
        assert_eq!(f.class, Some(LiturgicalClass::Sanctus));
    }

    #[test]
    fn v1_empty_history_rejected() {
        let err = parse_source_feast("x", "version: 1\nhistory: []\n").unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::EmptyFeastHistory { .. })
        ));
    }

    #[test]
    fn v1_root_date_rejected() {
        let yaml = "version: 1\ndate: { month: 1, day: 1 }\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "date"
        ));
    }

    #[test]
    fn v1_root_mobile_rejected() {
        let yaml =
            "version: 1\nmobile: { anchor: pascha, offset: 0 }\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "mobile"
        ));
    }

    #[test]
    fn v1_id_rejected() {
        let yaml = "version: 1\nid: 12\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "id"
        ));
    }

    #[test]
    fn v1_scope_rejected() {
        let yaml = "version: 1\nscope: universal\nhistory:\n  - precedence: 3\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "scope"
        ));
    }

    #[test]
    fn v1_unknown_entry_field_rejected() {
        let yaml = "version: 1\nhistory:\n  - precedence: 3\n    season: x\n";
        assert!(malformed_mentions(
            parse_source_feast("x", yaml).unwrap_err(),
            "season"
        ));
    }

    #[test]
    fn v1_unsupported_version_rejected() {
        let err = parse_source_feast("x", "version: 2\n").unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::UnsupportedSchemaVersion(2))
        ));
    }

    #[test]
    fn v1_entry_date_and_mobile_ambiguous() {
        let yaml = "version: 1\nhistory:\n  - date: { month: 1, day: 1 }\n    mobile: { anchor: pascha, offset: 1 }\n";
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
history:
  - from: 1969
    to: 1999
    mobile: { anchor: tempus_ordinarium, ordinal: 2 }
  - from: 2000
    mobile: { anchor: pentecostes, offset: 1 }
"#;
        let h = parse_source_feast("x", yaml).unwrap().history.unwrap();
        assert_eq!(
            h[0].temporality,
            Some(Temporality::Ordinal {
                ordinal: SundayOrdinal::new(2).unwrap()
            })
        );
        assert_eq!(
            h[1].temporality,
            Some(Temporality::Mobile {
                anchor: MobileAnchor::Pascha,
                offset: 50
            })
        );
    }

    #[test]
    fn v1_entry_invalid_date_rejected() {
        let yaml = "version: 1\nhistory:\n  - date: { month: 2, day: 30 }\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidDate { .. })
        ));
    }

    #[test]
    fn v1_overlap_rejected() {
        let yaml = "version: 1\nhistory:\n  - from: 1969\n    to: 2000\n  - from: 2000\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Registry(RegistryError::TemporalOverlap)
        ));
    }

    #[test]
    fn v1_range_out_of_domain_rejected() {
        let yaml = "version: 1\nhistory:\n  - from: 1968\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Registry(RegistryError::InvalidTemporalRange { .. })
        ));
    }

    #[test]
    fn v1_memoria_with_local_precedence_checked_at_parse() {
        let yaml = "version: 1\nhistory:\n  - precedence: 8\n    nature: memoria\n";
        let err = parse_source_feast("x", yaml).unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidMemoriaPrecedence { .. })
        ));
    }

    #[test]
    fn v1_invalid_slug_rejected() {
        let err = parse_source_feast("Bad", "version: 1\n").unwrap_err();
        assert!(matches!(
            err,
            ForgeError::Parse(ParseError::InvalidSlugSyntax(_))
        ));
    }

    // ── Modèle temporel uniforme `from`/`to` (célébrations) ──────────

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

    /// Même cas, deux chemins : la fonction pure et `parse_source_feast`.
    /// Les deux issues doivent être identiques.
    fn bounds_on_source_parser(raw: &[(Option<u16>, Option<u16>)]) -> Bounds {
        let pure = classify(resolve_history_bounds("s", raw));
        let body = entries_yaml(raw);
        let source = classify(
            parse_source_feast("s", &format!("version: 1\nhistory:\n{body}"))
                .map(|f| f.history.unwrap().iter().map(|e| (e.from, e.to)).collect()),
        );
        assert_eq!(pure, source, "parse_source_feast diverge : {raw:?}");
        pure
    }

    #[test]
    fn history_bounds_uniform_model_on_source_parser() {
        use Bounds::*;
        let n = None;
        type RawEntries = Vec<(Option<u16>, Option<u16>)>;
        let cases: Vec<(RawEntries, Bounds)> = vec![
            // Entrée unique : `from` absent = 1969, `to` absent = 9999.
            (vec![(n, n)], Ok(vec![(1969, 9999)])),
            (vec![(Some(1980), n)], Ok(vec![(1980, 9999)])),
            (vec![(n, Some(2000))], Ok(vec![(1969, 2000)])),
            // Inférence : `to` = `from` suivant − 1 ; dernière ouverte.
            (
                vec![(Some(1969), n), (Some(2008), n)],
                Ok(vec![(1969, 2007), (2008, 9999)]),
            ),
            (
                vec![(Some(1969), n), (Some(1990), n), (Some(2020), Some(2030))],
                Ok(vec![(1969, 1989), (1990, 2019), (2020, 2030)]),
            ),
            // `to` explicite respecté ; lacune autorisée ; borne contiguë.
            (
                vec![(Some(1969), Some(1975)), (Some(1990), n)],
                Ok(vec![(1969, 1975), (1990, 9999)]),
            ),
            (
                vec![(Some(1969), Some(1989)), (Some(1990), n)],
                Ok(vec![(1969, 1989), (1990, 9999)]),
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
            (vec![(n, Some(10000))], Range),
            (vec![(Some(2000), Some(1999))], Range),
        ];
        for (raw, expected) in cases {
            assert_eq!(bounds_on_source_parser(&raw), expected, "{raw:?}");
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

    /// Forme réelle des historiques du corpus (ex. `ioseph_sponsi_beatae_mariae_virginis`,
    /// première entrée `from: 1969`, sans `to`) : `to` est déduit, sans
    /// `TemporalOverlap`.
    #[test]
    fn migrated_two_entry_history_infers_to() {
        let yaml = "version: 1\nclass: sanctus\nhistory:\n  - from: 1969\n    date:\n      month: 3\n      day: 19\n    precedence: 3\n    nature: sollemnitas\n    color: albus\n  - from: 2008\n    date:\n      month: 3\n      day: 19\n    precedence: 3\n    nature: sollemnitas\n    color: albus\n";
        let f = parse_source_feast("ioseph", yaml).unwrap();
        let b: Vec<(u16, u16)> = f.history.unwrap().iter().map(|e| (e.from, e.to)).collect();
        assert_eq!(b, vec![(1969, 2007), (2008, 9999)]);

        // Premier `from` absent d'un historique multi-entrées : rejeté
        // explicitement (`HistoryMissingFrom`), pas par un chevauchement implicite.
        let unmigrated = yaml.replacen("  - from: 1969\n    date", "  - date", 1);
        assert!(matches!(
            parse_source_feast("ioseph", &unmigrated),
            Err(ForgeError::Registry(RegistryError::HistoryMissingFrom {
                index: 0,
                ..
            }))
        ));
    }

    // --- V-T6 — amplitude des offsets de transfert ---

    fn parse_with_transfer(target: &str) -> Result<(), ForgeError> {
        let yaml = format!(
            "version: 1\nclass: dominus\nhistory:\n  - date: {{ month: 3, day: 19 }}\n    precedence: 2\n    nature: sollemnitas\n    color: albus\n    transfers:\n      - collides: other_slug\n        {target}\n"
        );
        parse_source_feast("test_slug", &yaml).map(|_| ())
    }

    /// Les trois formes porteuses d'un offset : directe, ancre primitive, et
    /// alias `pentecostes` (borne appliquée avant le desugaring `+ 49`).
    fn offset_forms(offset: i32) -> [String; 3] {
        [
            format!("offset: {offset}"),
            format!("mobile: {{ anchor: pascha, offset: {offset} }}"),
            format!("mobile: {{ anchor: pentecostes, offset: {offset} }}"),
        ]
    }

    #[test]
    fn transfer_offset_within_one_year_accepted() {
        for offset in [-365, -1, 1, 365] {
            for target in offset_forms(offset) {
                parse_with_transfer(&target).unwrap_or_else(|e| panic!("{target} : {e:?}"));
            }
        }
    }

    #[test]
    fn transfer_offset_beyond_one_year_rejected() {
        // 65_536 + 1 retombait sur un jour valide par troncature `as u16` ;
        // les extrêmes `i32` débordaient au desugaring.
        for offset in [-366, 366, -65_535, 65_537, i32::MIN, i32::MAX] {
            for target in offset_forms(offset) {
                match parse_with_transfer(&target) {
                    Err(ForgeError::Parse(ParseError::TransferOffsetOutOfRange {
                        offset: found,
                        ..
                    })) => assert_eq!(found, offset, "{target}"),
                    other => panic!("{target} : {other:?}"),
                }
            }
        }
    }

    // --- V4b — amplitude de l'offset de temporalité mobile ---

    fn parse_with_mobile(anchor: &str, offset: i32) -> Result<(), ForgeError> {
        let yaml = format!(
            "version: 1\nclass: dominus\nhistory:\n  - mobile: {{ anchor: {anchor}, offset: {offset} }}\n    precedence: 2\n    nature: sollemnitas\n    color: albus\n"
        );
        parse_source_feast("test_slug", &yaml).map(|_| ())
    }

    #[test]
    fn mobile_offset_within_one_year_accepted() {
        for anchor in ["pascha", "pentecostes"] {
            for offset in [-365, 0, 365] {
                parse_with_mobile(anchor, offset)
                    .unwrap_or_else(|e| panic!("{anchor} {offset} : {e:?}"));
            }
        }
    }

    #[test]
    fn mobile_offset_beyond_one_year_rejected() {
        for anchor in ["pascha", "pentecostes"] {
            for offset in [-366, 366, i32::MIN, i32::MAX] {
                match parse_with_mobile(anchor, offset) {
                    Err(ForgeError::Parse(ParseError::MobileOffsetOutOfRange {
                        offset: found,
                        ..
                    })) => assert_eq!(found, offset, "{anchor}"),
                    other => panic!("{anchor} {offset} : {other:?}"),
                }
            }
        }
    }

    // --- Domaine de `ordinal` ---

    fn parse_mobile_block(mobile: &str) -> Result<Option<Temporality>, ForgeError> {
        let yaml = format!(
            "version: 1\nclass: dominus\nhistory:\n  - mobile: {{ {mobile} }}\n    precedence: 6\n    nature: dominica\n    color: viridis\n"
        );
        parse_source_feast("test_slug", &yaml)
            .map(|f| f.history.expect("une entrée")[0].temporality.clone())
    }

    /// Message complet attendu : identique en Debug et en Release.
    fn rejection(mobile: &str) -> String {
        parse_mobile_block(mobile).unwrap_err().to_string()
    }

    #[test]
    fn ordinal_domain_is_2_to_34() {
        for ordinal in [2u8, 33, 34] {
            assert_eq!(
                parse_mobile_block(&format!("anchor: tempus_ordinarium, ordinal: {ordinal}"))
                    .unwrap(),
                Some(Temporality::Ordinal {
                    ordinal: SundayOrdinal::new(ordinal).unwrap()
                })
            );
        }
        for ordinal in [0u8, 1, 35, 255] {
            assert_eq!(SundayOrdinal::new(ordinal), None);
            assert_eq!(
                rejection(&format!("anchor: tempus_ordinarium, ordinal: {ordinal}")),
                format!("Parse(OrdinalOutOfRange {{ slug: \"test_slug\", ordinal: {ordinal} }})")
            );
        }
    }

    // --- Fermeture des ancres ---

    #[test]
    fn declarable_mobile_anchors() {
        for (value, anchor, offset) in [
            ("pascha", MobileAnchor::Pascha, 1),
            ("pentecostes", MobileAnchor::Pascha, 50),
            ("adventus", MobileAnchor::Adventus, 1),
            ("nativitas", MobileAnchor::Nativitas, 1),
            ("epiphania", MobileAnchor::Epiphania, 1),
            ("epiphania_dominica", MobileAnchor::EpiphaniaDominica, 1),
        ] {
            assert_eq!(
                parse_mobile_block(&format!("anchor: {value}, offset: 1")).unwrap(),
                Some(Temporality::Mobile { anchor, offset }),
                "{value}"
            );
        }
    }

    #[test]
    fn undeclarable_mobile_anchors_are_rejected() {
        for value in [
            "pashca",
            "Pascha",
            "inconnue",
            "tempus_ordinarium_post_epiphaniam",
        ] {
            let expected = format!(
                "Parse(UnknownMobileAnchor {{ slug: \"test_slug\", anchor: \"{value}\" }})"
            );
            assert_eq!(rejection(&format!("anchor: {value}")), expected);
            // L'ancre fautive est signalée avant `ordinal` et `offset`.
            assert_eq!(
                rejection(&format!("anchor: {value}, ordinal: 3, offset: 999")),
                expected
            );
        }
    }

    #[test]
    fn transfer_anchor_domain_is_primitive_only() {
        for (value, anchor, offset) in [
            ("pascha", TransferAnchor::Pascha, 1),
            ("pentecostes", TransferAnchor::Pascha, 50),
            ("adventus", TransferAnchor::Adventus, 1),
            ("nativitas", TransferAnchor::Nativitas, 1),
            ("epiphania", TransferAnchor::Epiphania, 1),
        ] {
            assert_eq!(
                transfer_anchor(value),
                Some((anchor, offset - 1)),
                "{value}"
            );
            parse_with_transfer(&format!("mobile: {{ anchor: {value}, offset: 1 }}"))
                .unwrap_or_else(|e| panic!("{value} : {e:?}"));
        }
        for value in [
            "epiphania_dominica",
            "tempus_ordinarium",
            "tempus_ordinarium_post_epiphaniam",
            "pashca",
        ] {
            match parse_with_transfer(&format!("mobile: {{ anchor: {value}, offset: 1 }}")) {
                Err(ForgeError::Parse(ParseError::TransferMobileInvalidAnchor {
                    slug,
                    anchor,
                    ..
                })) => {
                    assert_eq!(slug, "test_slug");
                    assert_eq!(anchor, value);
                }
                other => panic!("{value} : {other:?}"),
            }
        }
    }
}
