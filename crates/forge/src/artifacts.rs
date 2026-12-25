//! Artefacts publiés : convention de nommage et contrôles de lecture partagés
//! par `kal-forge` (publication) et `kal-read` (consultation).
//!
//! Trois propriétés distinctes : compatibilité (`compat_id` = checksum du
//! `.kald`), intégrité (`content_sha256` du `.lits`) et fraîcheur des libellés
//! par rapport au corpus, qui n'est pas garantie.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::{
    Header, KAL_ENGINE_OK, header::RITE_LEN, kal_validate_header, lits_provider::LitsProvider,
};

use crate::composition::SourceId;
use crate::years::YearRange;

/// Checksum complet du `.kald`, porté par ses `.lits`.
pub type CompatId = [u8; 32];

/// Radical des artefacts d'une cible : `<rite>_<cible aplatie>`.
pub fn artifact_stem(rite: &str, target: &SourceId) -> String {
    format!("{rite}_{}", target.as_str().replace('/', "_"))
}

/// Suffixe `_<début>_<fin>` ; vide pour la plage par défaut.
fn year_suffix(years: YearRange) -> String {
    if years == YearRange::DEFAULT {
        String::new()
    } else {
        format!("_{}_{}", years.from_year(), years.to_year())
    }
}

pub fn kald_file_name(stem: &str, years: YearRange) -> String {
    format!("{stem}{}.kald", year_suffix(years))
}

pub fn lits_file_name(stem: &str, locale: &str, years: YearRange) -> String {
    format!("{stem}_{locale}{}.lits", year_suffix(years))
}

/// `true` si l'en-tête `.kald` couvre exactement `years`.
///
/// Les noms d'artefacts ne sont pas injectifs : un slug peut se terminer par
/// `_<début>_<fin>` (`x_1990_2030` en plage par défaut porte le nom de `x` sur
/// 1990–2030). La plage déclarée par l'en-tête lève l'ambiguïté.
pub fn kald_covers_exactly(header: &Header, years: YearRange) -> bool {
    header.epoch == years.from_year() && header.range == years.year_count()
}

/// Un nom de rite est un segment de chemin (mêmes règles qu'un slug) et tient
/// en entier dans l'en-tête `.kald`.
pub fn is_valid_rite(rite: &str) -> bool {
    crate::parsing::validate_slug(rite).is_ok() && rite.len() <= RITE_LEN
}

/// Seul rite dont le calendrier est pris en charge. Les règles calendaires de
/// la Forge (comput, Avent, Carême, Temps ordinaire, périodes, semaines,
/// préséance, fin du Temps de Noël) sont celles du calendrier romain : le champ
/// `rite` identifie le corpus et les artefacts, il ne sélectionne aucune règle.
pub const SUPPORTED_RITE: &str = "romanus";

/// `rite` est-il le rite pris en charge ? Distinct de [`is_valid_rite`] :
/// un nom bien formé peut n'être pas pris en charge.
pub fn is_supported_rite(rite: &str) -> bool {
    rite == SUPPORTED_RITE
}

/// Nom de locale acceptable : tient dans l'en-tête `.lits`, sans séparateur de chemin.
pub fn is_valid_locale(locale: &str) -> bool {
    !locale.is_empty()
        && crate::lits_writer::validate_locale(locale).is_ok()
        && locale
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Représentation unique d'un `compat_id` : 64 chiffres hexadécimaux, dans
/// l'ordre des octets du fichier.
pub fn format_compat_id(id: CompatId) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn compat_id_of(header: &Header) -> CompatId {
    header.checksum
}

/// Validation complète d'un `.kald`, SHA-256 compris.
pub fn validate_kald(bytes: &[u8]) -> Result<Header, String> {
    let mut header = std::mem::MaybeUninit::<Header>::uninit();
    // SAFETY : `bytes` est valide pour `len` octets et `header` est inscriptible.
    let rc = unsafe { kal_validate_header(bytes.as_ptr(), bytes.len(), header.as_mut_ptr()) };
    if rc != KAL_ENGINE_OK {
        return Err(format!("{} (code {rc})", kal_error_text(rc)));
    }
    // SAFETY : écrit par `kal_validate_header` en cas de succès.
    Ok(unsafe { header.assume_init() })
}

/// Libellé d'un code d'erreur `.kald` (`KAL_ERR_*`, de -1 à -11).
pub fn kal_error_text(code: i32) -> &'static str {
    match code {
        -1 => "pointeur nul",
        -2 => "fichier trop court",
        -3 => "ce n'est pas un fichier .kald",
        -4 => "version de format non supportée",
        -5 => "SHA-256 incorrect, fichier corrompu",
        -6 => "taille de fichier incohérente",
        -7 => "index hors limites",
        -8 => "pool secondaire hors limites",
        -9 => "octets réservés non nuls",
        -10 => "schéma binaire incompatible",
        -11 => "champ rite mal formé",
        _ => "erreur inconnue",
    }
}

/// Validation d'un `.lits`, empreinte comprise ; retourne son `compat_id`.
pub fn validate_lits(bytes: &[u8]) -> Result<CompatId, String> {
    let provider =
        LitsProvider::new(bytes).map_err(|e| format!("fichier .lits invalide ({e:?})"))?;
    let mut id = [0u8; 32];
    id.copy_from_slice(provider.compat_id());
    Ok(id)
}

/// Locale déclarée dans l'en-tête d'un `.lits`, si l'en-tête est lisible.
pub fn lits_header_locale(bytes: &[u8]) -> Option<&str> {
    if bytes.len() < 12 || &bytes[..4] != b"LITS" {
        return None;
    }
    let field = &bytes[6..12];
    let end = field.iter().position(|&b| b == 0).unwrap_or(field.len());
    std::str::from_utf8(&field[..end]).ok()
}

/// `.lits` présents dans `dir` pour le radical `stem` et la plage `years`, par
/// locale.
///
/// Un préfixe ne suffit pas (`…_sancti_` préfixe `…_sancti_stephani_la.lits`) :
/// le nom doit valoir exactement [`lits_file_name`] pour la locale de l'en-tête.
pub fn companion_lits(
    dir: &Path,
    stem: &str,
    years: YearRange,
) -> io::Result<BTreeMap<String, PathBuf>> {
    let mut found = BTreeMap::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(found),
        Err(e) => return Err(e),
    };
    let prefix = format!("{stem}_");
    for entry in entries {
        let entry = entry?;
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if !name.starts_with(&prefix) || !name.ends_with(".lits") || !entry.path().is_file() {
            continue;
        }
        let bytes = std::fs::read(entry.path())?;
        if let Some(locale) = lits_header_locale(&bytes)
            && name == lits_file_name(stem, locale, years)
        {
            found.insert(locale.to_owned(), entry.path());
        }
    }
    Ok(found)
}
