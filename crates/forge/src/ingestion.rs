use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::composition::{CompositionError, DRAFT_MARKER, SourceId, is_draft_source};
use crate::error::{ForgeError, ParseError};
use crate::parsing::{SourceFeast, parse_source_feast, validate_slug};
use crate::registry::{FeastRegistry, Nature};

// ---------------------------------------------------------------------------
// Chargement d'une source (contrat YAML v1)
// ---------------------------------------------------------------------------

/// Célébrations déclarées par une seule source, indexées par slug.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRegistry {
    pub source: SourceId,
    pub feasts: BTreeMap<String, SourceFeast>,
}

/// Charge les célébrations d'une source : `<rite_root>/<source>/{temporale,sanctorale}/**.yaml`,
/// parsées par le contrat v1 (`parse_source_feast`).
///
/// - `generale/` absent → [`ForgeError::GeneraleMissing`] ; un `generale/`
///   vide (ou sans `temporale/`/`sanctorale/`) est accepté ;
/// - autre source absente → [`CompositionError::UnknownSource`] ;
/// - source portant le marqueur `DRAFT` → [`CompositionError::DraftSource`],
///   ou [`CompositionError::DraftGenerale`] pour `generale`, avant toute lecture
///   de son contenu (ADR-017) ;
/// - deux fichiers de même slug dans la source → [`ForgeError::DuplicateSlugInSource`] ;
/// - fichiers vides ignorés.
///
/// Aucune composition, aucune fusion : seule couche d'I/O du registre effectif.
pub fn load_source(rite_root: &Path, source: &SourceId) -> Result<SourceRegistry, ForgeError> {
    let dir = rite_root.join(source.as_str());
    if !dir.is_dir() {
        return Err(if source.is_generale() {
            ForgeError::GeneraleMissing { path: dir }
        } else {
            CompositionError::UnknownSource {
                source: source.clone(),
                referenced_by: None,
            }
            .into()
        });
    }
    if is_draft_source(rite_root, source)? {
        let path = dir.join(DRAFT_MARKER);
        return Err(if source.is_generale() {
            CompositionError::DraftGenerale { path }
        } else {
            CompositionError::DraftSource {
                source: source.clone(),
                path,
            }
        }
        .into());
    }

    let mut feasts: BTreeMap<String, SourceFeast> = BTreeMap::new();
    let mut origins: BTreeMap<String, PathBuf> = BTreeMap::new();

    for sub in &["temporale", "sanctorale"] {
        let sub_dir = dir.join(sub);
        if !sub_dir.is_dir() {
            continue;
        }
        let mut files: Vec<PathBuf> = Vec::new();
        collect_yaml_recursive(&sub_dir, &mut files)?;
        files.sort();

        for path in files {
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            validate_slug(&stem).map_err(ForgeError::Parse)?;

            let content = fs::read_to_string(&path)?;
            if content.trim().is_empty() {
                continue;
            }
            if let Some(first) = origins.get(&stem) {
                return Err(ForgeError::DuplicateSlugInSource {
                    source: source.clone(),
                    slug: stem,
                    first: first.clone(),
                    second: path,
                });
            }
            let feast = parse_source_feast(&stem, &content)?;
            origins.insert(stem.clone(), path);
            feasts.insert(stem, feast);
        }
    }

    Ok(SourceRegistry {
        source: source.clone(),
        feasts,
    })
}

pub(crate) fn collect_yaml_recursive(
    dir: &Path,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), ForgeError> {
    for entry in fs::read_dir(dir).map_err(ForgeError::Io)? {
        let entry = entry.map_err(ForgeError::Io)?;
        let path = entry.path();
        if path.is_dir() {
            collect_yaml_recursive(&path, out)?;
        } else if matches!(
            path.extension().and_then(|x| x.to_str()),
            Some("yaml") | Some("yml")
        ) {
            out.push(path);
        }
    }
    Ok(())
}

/// V-T7 — vérification post-fusion : seul un segment transférable
/// (préséance interne < 6, hors `Dominica` / `Feria`) porte des règles de
/// transfert. Sur tout autre segment la résolution ne les consulterait jamais.
/// Une liste vide (`transfers: []`) reste valide.
pub(crate) fn validate_transfer_eligibility(registry: &FeastRegistry) -> Result<(), ForgeError> {
    for feast in registry.iter() {
        for entry in &feast.history {
            if entry.transfers.is_empty() {
                continue;
            }
            // `precedence` et `nature` sont garantis sur un segment effectif.
            let (Some(precedence), Some(nature)) = (entry.precedence, &entry.nature) else {
                continue;
            };
            if precedence >= 6 || matches!(nature, Nature::Dominica | Nature::Feria) {
                return Err(ForgeError::TransferOnNonTransferable {
                    slug: feast.slug.clone(),
                    from: entry.from,
                    to: entry.to,
                    precedence: precedence + 1,
                    nature: nature.clone(),
                });
            }
        }
    }
    Ok(())
}

/// V-T2 — vérification post-fusion du registre effectif.
pub(crate) fn validate_collides_targets(registry: &FeastRegistry) -> Result<(), ForgeError> {
    for feast in registry.iter() {
        for entry in &feast.history {
            for transfer in &entry.transfers {
                for c in &transfer.collides {
                    if !registry.contains(c.as_str()) {
                        return Err(ParseError::UnknownCollidesTarget {
                            slug: feast.slug.clone(),
                            collides: c.clone(),
                        }
                        .into());
                    }
                }
            }
        }
    }
    Ok(())
}
