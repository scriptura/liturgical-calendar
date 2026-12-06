use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Parser;
use liturgical_calendar_forge::{
    FeastIdTable, ForgeError, build_effective_registry, compile_effective_with_i18n,
    composition::SourceId, sync_feast_registry_lock, variant_lock::VariantRegistryLock,
};

// ── Arguments CLI ─────────────────────────────────────────────────────────────

#[derive(Parser, Debug)]
#[command(
    name = "kal-forge",
    version,
    about = "Compile des propres liturgiques explicites → .kald + .lits (un par locale)"
)]
struct Args {
    /// Rite à compiler.
    #[arg(short, long, default_value = "romanus")]
    rite: String,

    /// Propre racine à compiler (répétable, obligatoire) : `generale`,
    /// `conferentiarum/<slug>`, `dioecesana/<slug>` ou `alia/<slug>`.
    /// Aucune cible n'est déduite : seules les cibles listées sont compilées.
    #[arg(short, long = "target", required = true, value_name = "SOURCE_ID")]
    targets: Vec<String>,

    /// Racine du corpus YAML.
    #[arg(short, long, default_value = "./corpus")]
    corpus: PathBuf,

    /// Répertoire de sortie des artefacts.
    #[arg(short, long, default_value = "./artifacts")]
    out: PathBuf,
}

// ── Point d'entrée ────────────────────────────────────────────────────────────

fn main() {
    let args = Args::parse();

    match run(&args) {
        Ok(failed) if failed.is_empty() => {}
        Ok(failed) => {
            eprintln!(
                "[kal-forge] {} cible(s) en échec : {}",
                failed.len(),
                failed.join(", ")
            );
            std::process::exit(1);
        }
        Err(msg) => {
            eprintln!("[kal-forge] erreur : {msg}");
            std::process::exit(1);
        }
    }
}

/// Retourne les clés de cible en échec (vide si tout a réussi).
///
/// `Err` : échec de l'invocation entière (sélection invalide, scan global
/// d'identités, lock illisible) — aucune cible n'est alors compilée.
fn run(args: &Args) -> Result<Vec<String>, String> {
    let rite_root = args.corpus.join(&args.rite);

    // ── Sélection : validation complète avant tout effet de bord ─────────────
    let targets = select_targets(&rite_root, &args.targets)?;

    std::fs::create_dir_all(&args.out)
        .map_err(|e| format!("création de {} : {e}", args.out.display()))?;

    // ── État global, chargé une fois et partagé entre les cibles ─────────────
    // FeastID : table globale du rite (scan d'identités de toutes les sources,
    // synchronisation et persistance de `feast_registry.lock`).
    let feast_lock_path = rite_root.join("feast_registry.lock");
    let table = sync_feast_registry_lock(&rite_root, &feast_lock_path)
        .map_err(|e| format!("table globale des FeastID : {e}"))?;

    let variant_lock_path = rite_root.join("variant_registry.lock");
    let mut variant_lock = VariantRegistryLock::load(&variant_lock_path)
        .map_err(|e| format!("variant_registry.lock : {e}"))?;

    // ── Compilation : ordre trié, une erreur contextualisée par cible ────────
    let mut failed = Vec::new();
    for target in &targets {
        let key = format!("{}/{}", args.rite, target.as_str());
        let ctx = Shared {
            rite_root: &rite_root,
            out: &args.out,
            table: &table,
        };
        if let Err(e) = compile_target(&ctx, &mut variant_lock, &variant_lock_path, target, &key) {
            eprintln!("[kal-forge] erreur sur {key} : {e}");
            failed.push(key);
        }
    }
    Ok(failed)
}

/// Parse, valide et ordonne les cibles. Toutes les erreurs de sélection sont
/// rapportées ensemble ; une seule suffit à rejeter l'invocation.
fn select_targets(rite_root: &Path, raw_targets: &[String]) -> Result<Vec<SourceId>, String> {
    let mut seen = BTreeSet::new();
    let mut errors = Vec::new();

    for raw in raw_targets {
        match SourceId::parse(raw) {
            Err(e) => errors.push(format!("cible invalide « {raw} » : {e}")),
            Ok(id) if !seen.insert(id.clone()) => {
                errors.push(format!("cible dupliquée : {}", id.as_str()));
            }
            Ok(id) => {
                let dir = rite_root.join(id.as_str());
                if !dir.is_dir() {
                    errors.push(format!(
                        "cible introuvable : {} ({})",
                        id.as_str(),
                        dir.display()
                    ));
                }
            }
        }
    }

    if errors.is_empty() {
        // BTreeSet : ordre de traitement déterministe, indépendant de la ligne de commande.
        Ok(seen.into_iter().collect())
    } else {
        Err(errors.join("\n[kal-forge] erreur : "))
    }
}

/// Entrées partagées entre cibles (lecture seule).
struct Shared<'a> {
    rite_root: &'a Path,
    out: &'a Path,
    table: &'a FeastIdTable,
}

fn compile_target(
    ctx: &Shared<'_>,
    variant_lock: &mut VariantRegistryLock,
    variant_lock_path: &Path,
    target: &SourceId,
    key: &str,
) -> Result<(), ForgeError> {
    // ── variant_id : allocateur existant, réservation persistée ──────────────
    let known = variant_lock.get(key).is_some();
    let variant_id = variant_lock.allocate(key)?;
    if !known {
        variant_lock.save(variant_lock_path)?;
    }
    eprintln!("[kal-forge] cible={key}  variant_id={variant_id:#06x}");

    // ── FeastID : projection de la table globale sur le registre effectif ───
    let registry = build_effective_registry(ctx.rite_root, target)?;
    let feast_ids = ctx.table.ids_for(&registry)?;
    eprintln!("[kal-forge] {} célébrations effectives", registry.len());
    drop(registry);

    // ── Compilation dans un staging propre à la cible ────────────────────────
    let flat_name = key.replace('/', "_");
    let staging = Staging::create(ctx.out, &flat_name).map_err(ForgeError::Io)?;
    let staged_kald = staging.path.join("target.kald");

    let checksum = compile_effective_with_i18n(
        ctx.rite_root,
        target,
        &feast_ids,
        &staged_kald,
        variant_id,
        &staging.path,
    )?;
    let build_id = u64::from_le_bytes(checksum[..8].try_into().unwrap());
    eprintln!("[kal-forge]    build_id = {build_id:#018x}");

    publish(&staging.path, ctx.out, &flat_name)
}

// ── Artefacts ─────────────────────────────────────────────────────────────────

/// Répertoire de travail propre à une cible et à une invocation, supprimé à la
/// destruction.
struct Staging {
    path: PathBuf,
}

impl Staging {
    /// Crée un répertoire neuf sous `out` (même système de fichiers que la
    /// destination). Échoue s'il existe déjà : aucun contenu antérieur réutilisé.
    fn create(out: &Path, flat_name: &str) -> std::io::Result<Self> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| elapsed.as_nanos());
        let path = out.join(format!(
            ".staging-{flat_name}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir(&path)?;
        Ok(Self { path })
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.path) {
            eprintln!(
                "[kal-forge] avertissement : suppression de {} impossible : {e}",
                self.path.display()
            );
        }
    }
}

/// Publie le contenu du staging dans `out` : `{locale}.lits` →
/// `{flat_name}_{locale}.lits` (ordre alphabétique), puis `target.kald` →
/// `{flat_name}.kald` en dernier. Seuls les fichiers produits pour cette cible
/// sont énumérés ; `out` n'est pas lu.
fn publish(staging: &Path, out: &Path, flat_name: &str) -> Result<(), ForgeError> {
    let mut locales = Vec::new();
    for entry in std::fs::read_dir(staging).map_err(ForgeError::Io)? {
        let path = entry.map_err(ForgeError::Io)?.path();
        if path.extension().is_some_and(|ext| ext == "lits")
            && let Some(locale) = path.file_stem().and_then(|s| s.to_str())
        {
            locales.push(locale.to_owned());
        }
    }
    locales.sort();

    for locale in &locales {
        let target = out.join(format!("{flat_name}_{locale}.lits"));
        std::fs::rename(staging.join(format!("{locale}.lits")), &target).map_err(ForgeError::Io)?;
        eprintln!("[kal-forge] ✓  {}", target.display());
    }

    let kald = out.join(format!("{flat_name}.kald"));
    std::fs::rename(staging.join("target.kald"), &kald).map_err(ForgeError::Io)?;
    eprintln!("[kal-forge] ✓  {}", kald.display());
    Ok(())
}
