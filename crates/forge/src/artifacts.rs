//! Artefacts publiés : convention de nommage et contrôles de lecture partagés
//! par `kal-forge` (publication) et `kal-read` (consultation).
//!
//! Le `build_id` d'un `.lits` garantit sa compatibilité avec un `.kald`. Il ne
//! dit rien de la fraîcheur de ses libellés par rapport au corpus : le `.lits`
//! n'a pas d'empreinte propre.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::{
    Header, KAL_ENGINE_OK, kal_validate_header, lits_provider::LitsProvider,
};

use crate::composition::SourceId;

/// 8 premiers octets du SHA-256 du `.kald`.
pub type BuildId = [u8; 8];

/// Radical des artefacts d'une cible : `<rite>_<cible aplatie>`.
pub fn artifact_stem(rite: &str, target: &SourceId) -> String {
    format!("{rite}_{}", target.as_str().replace('/', "_"))
}

pub fn kald_file_name(stem: &str) -> String {
    format!("{stem}.kald")
}

pub fn lits_file_name(stem: &str, locale: &str) -> String {
    format!("{stem}_{locale}.lits")
}

/// Un nom de rite est un segment de chemin : mêmes règles qu'un slug.
pub fn is_valid_rite(rite: &str) -> bool {
    crate::parsing::validate_slug(rite).is_ok()
}

/// Nom de locale acceptable : tient dans l'en-tête `.lits`, sans séparateur de chemin.
pub fn is_valid_locale(locale: &str) -> bool {
    !locale.is_empty()
        && crate::lits_writer::validate_locale(locale).is_ok()
        && locale
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// Représentation unique d'un `build_id` (celle du journal de la Forge).
pub fn format_build_id(id: BuildId) -> String {
    format!("{:#018x}", u64::from_le_bytes(id))
}

pub fn build_id_of(header: &Header) -> BuildId {
    let mut id = [0u8; 8];
    id.copy_from_slice(&header.checksum[..8]);
    id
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

/// Libellé d'un code `KAL_ERR_*`.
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
        _ => "erreur inconnue",
    }
}

/// Contrôle de structure d'un `.lits` ; retourne son `build_id`.
pub fn validate_lits(bytes: &[u8]) -> Result<BuildId, String> {
    let provider =
        LitsProvider::new(bytes).map_err(|e| format!("fichier .lits invalide ({e:?})"))?;
    let mut id = [0u8; 8];
    id.copy_from_slice(provider.build_id());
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

/// `.lits` présents dans `dir` et appartenant au radical `stem`, par locale.
///
/// Un préfixe ne suffit pas (`…_sancti_` préfixe `…_sancti_stephani_la.lits`) :
/// le nom doit valoir exactement `<stem>_<locale de l'en-tête>.lits`.
pub fn companion_lits(dir: &Path, stem: &str) -> io::Result<BTreeMap<String, PathBuf>> {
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
            && name == lits_file_name(stem, locale)
        {
            found.insert(locale.to_owned(), entry.path());
        }
    }
    Ok(found)
}
