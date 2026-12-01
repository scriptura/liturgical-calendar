use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::Parser;
use liturgical_calendar_forge::{
    ForgeError, I18nConfig, compile,
    i18n::{DictStore, discover_and_load_i18n},
    ingestion::ingest_corpus_scoped,
    variant_lock::VariantRegistryLock,
};

// ── Arguments CLI ─────────────────────────────────────────────────────────────

#[derive(Parser, Debug)]
#[command(
    name = "kal-forge",
    version,
    about = "Compile un scope liturgique YAML → .kald (+ .lits optionnel)"
)]
struct Args {
    /// Rite à compiler.
    #[arg(short, long, default_value = "romanus")]
    rite: String,

    /// Scope à compiler. Si absent, compile tous les scopes non-DRAFT du rite.
    #[arg(short, long)]
    scope: Option<String>,

    /// Racine du corpus YAML.
    #[arg(short, long, default_value = "./corpus")]
    corpus: PathBuf,

    /// Répertoire de sortie des artefacts.
    #[arg(short, long, default_value = "./artifacts")]
    out: PathBuf,

    /// Inclure les scopes marqués DRAFT (ignorés par défaut).
    #[arg(short = 'd', long, default_value_t = false)]
    include_drafts: bool,

    /// Produit un .lits par langue découverte dans la hiérarchie i18n du rite.
    #[arg(short, long, default_value_t = false)]
    i18n: bool,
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
        Err(e) => {
            eprintln!("[kal-forge] erreur : {e}");
            std::process::exit(1);
        }
    }
}

/// Retourne les scope_keys en échec du mode batch (vide si tout a réussi).
/// En mode cible unique, l'erreur est propagée directement.
fn run(args: &Args) -> Result<Vec<String>, ForgeError> {
    let rite_root = args.corpus.join(&args.rite);

    std::fs::create_dir_all(&args.out).map_err(ForgeError::Io)?;

    match &args.scope {
        Some(scope) => compile_scope(args, &rite_root, scope).map(|()| Vec::new()),
        None => {
            let scopes = discover_scopes(&args.corpus, &args.rite, args.include_drafts)
                .map_err(ForgeError::Io)?;
            if scopes.is_empty() {
                eprintln!(
                    "[kal-forge] aucun scope trouvé dans {}",
                    rite_root.display()
                );
                return Ok(Vec::new());
            }
            let mut failed = Vec::new();
            for scope_key in scopes {
                // scope_key = "romanus/universale" → extraire la partie après le rite
                let scope = scope_key
                    .strip_prefix(&format!("{}/", args.rite))
                    .unwrap_or(&scope_key);
                if let Err(e) = compile_scope(args, &rite_root, scope) {
                    eprintln!("[kal-forge] erreur sur {scope_key} : {e}");
                    failed.push(scope_key);
                }
            }
            Ok(failed)
        }
    }
}

fn compile_scope(args: &Args, rite_root: &Path, scope: &str) -> Result<(), ForgeError> {
    // ── Résolution des chemins ────────────────────────────────────────────────
    let corpus_root = rite_root.join(scope);

    if !corpus_root.exists() {
        return Err(ForgeError::Io(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("scope introuvable : {}", corpus_root.display()),
        )));
    }

    // ── Détection sentinelle DRAFT ────────────────────────────────────────────
    if !args.include_drafts && corpus_root.join("DRAFT").exists() {
        eprintln!(
            "[kal-forge] scope ignoré (DRAFT) : {}/{}  — utilisez -d pour forcer",
            args.rite, scope
        );
        return Ok(());
    }

    // ── Chargement du variant_registry.lock ───────────────────────────────────
    let variant_lock_path = rite_root.join("variant_registry.lock");
    let mut variant_lock = VariantRegistryLock::load(&variant_lock_path)?;

    let scope_key = format!("{}/{}", args.rite, scope);
    let variant_id = variant_lock.allocate(&scope_key)?;
    variant_lock.save(&variant_lock_path)?;

    eprintln!("[kal-forge] scope={scope_key}  variant_id={variant_id:#06x}");

    // ── Ingest corpus ─────────────────────────────────────────────────────────
    let registry = ingest_corpus_scoped(rite_root, scope)?;
    eprintln!("[kal-forge] {} fêtes chargées", registry.len());

    // ── Résolution chemin de sortie ───────────────────────────────────────────
    let flat_name = scope_key.replace('/', "_");
    let kald_path = args.out.join(format!("{flat_name}.kald"));

    // ── i18n config ───────────────────────────────────────────────────────────
    // `compile()` écrit des `{lang}.lits` : chaque cible reçoit son répertoire.
    let staging = if args.i18n {
        Some(LitsStaging::create(&args.out, &flat_name).map_err(ForgeError::Io)?)
    } else {
        None
    };
    let i18n_config = staging.as_ref().map(|staging| I18nConfig {
        i18n_root: rite_root,
        scope_path: Some(scope),
        lits_dir: staging.path.as_path(),
    });

    // ── Compilation ───────────────────────────────────────────────────────────
    let feast_lock_path = rite_root.join("feast_registry.lock");
    let checksum = compile(
        registry,
        &kald_path,
        variant_id,
        i18n_config,
        &feast_lock_path,
    )?;

    let build_id = u64::from_le_bytes(checksum[..8].try_into().unwrap());
    eprintln!("[kal-forge] ✓  {}", kald_path.display());
    eprintln!("[kal-forge]    build_id = {build_id:#018x}");

    // ── Publication des .lits : {lang}.lits → {flat_name}_{lang}.lits ─────────
    if let Some(staging) = &staging {
        publish_lits(&staging.path, rite_root, scope, &args.out, &flat_name)?;
    }

    Ok(())
}

// ── Artefacts i18n ────────────────────────────────────────────────────────────

/// Répertoire de travail `.lits` propre à une cible, supprimé à la destruction.
struct LitsStaging {
    path: PathBuf,
}

impl LitsStaging {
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

impl Drop for LitsStaging {
    fn drop(&mut self) {
        if let Err(e) = std::fs::remove_dir_all(&self.path) {
            eprintln!(
                "[kal-forge] avertissement : suppression de {} impossible : {e}",
                self.path.display()
            );
        }
    }
}

/// Déplace les `.lits` de la cible vers `out` sous leur nom qualifié.
/// La liste des langues est celle que `compile()` consomme ; `out` n'est pas lu.
fn publish_lits(
    staging: &Path,
    rite_root: &Path,
    scope: &str,
    out: &Path,
    flat_name: &str,
) -> Result<(), ForgeError> {
    let langs = discover_and_load_i18n(rite_root, Some(scope), &mut DictStore::new())?;
    for lang in &langs {
        let target = out.join(format!("{flat_name}_{lang}.lits"));
        std::fs::rename(staging.join(format!("{lang}.lits")), &target).map_err(ForgeError::Io)?;
        eprintln!("[kal-forge] ✓  {}", target.display());
    }
    Ok(())
}

// ── Helpers ───────────────────────────────────────────────────────────────────

/// Scanne `corpus/<rite>/` et retourne les scope_keys compilables.
///
/// Couvre deux niveaux :
/// - Scopes plats : `universale` → `"romanus/universale"`
/// - Scopes imbriqués : `nationalia/FR` → `"romanus/nationalia/FR"`
///
/// Exclut les scopes marqués `DRAFT` sauf si `include_drafts = true`.
/// Résultat trié lexicographiquement — déterminisme de compilation.
fn discover_scopes(
    corpus: &Path,
    rite: &str,
    include_drafts: bool,
) -> std::io::Result<Vec<String>> {
    let rite_dir = corpus.join(rite);
    let mut scopes = Vec::new();

    for entry in std::fs::read_dir(&rite_dir)? {
        let entry = entry?;
        let path = entry.path();

        if !path.is_dir() {
            continue;
        }

        let name = match path.file_name().and_then(|n| n.to_str()) {
            Some(n) => n.to_owned(),
            None => continue,
        };

        // Exclure les fichiers de métadonnées
        if name.ends_with(".lock") {
            continue;
        }

        if path.join("DRAFT").exists() && !include_drafts {
            continue;
        }

        // Vérifier si ce répertoire contient directement des données corpus
        // (sanctorale/ ou temporale/) — scope plat.
        let has_corpus = path.join("sanctorale").exists() || path.join("temporale").exists();

        if has_corpus {
            scopes.push(format!("{rite}/{name}"));
        } else {
            // Scope conteneur (ex: nationalia/, continentalia/) — descendre d'un niveau.
            for sub in std::fs::read_dir(&path)? {
                let sub = sub?;
                let spath = sub.path();
                if !spath.is_dir() {
                    continue;
                }
                if spath.join("DRAFT").exists() && !include_drafts {
                    continue;
                }
                let subname = match spath.file_name().and_then(|n| n.to_str()) {
                    Some(n) => n.to_owned(),
                    None => continue,
                };
                scopes.push(format!("{rite}/{name}/{subname}"));
            }
        }
    }

    scopes.sort();
    Ok(scopes)
}
