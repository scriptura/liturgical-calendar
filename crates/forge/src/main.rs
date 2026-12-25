use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use clap::{Parser, ValueEnum};
use liturgical_calendar_forge::{
    FeastIdTable, ForgeError,
    artifacts::{self, CompatId},
    build_effective_registry, compile_effective_with_i18n,
    composition::{CompositionError, CompositionGraph, DRAFT_MARKER, SourceId, has_draft_marker},
    identity::list_rite_sources,
    sync_feast_registry_lock,
    variant_lock::VariantRegistryLock,
    years::{DEFAULT_END_YEAR, DEFAULT_START_YEAR, YearRange},
};

// ── Arguments CLI ─────────────────────────────────────────────────────────────

const HELP_EXAMPLES: &str = "\
Exemples :
  kal-forge                                   calendrier général (.kald + .lits)
  kal-forge -t conferentiarum/galliae         cette conférence seule
  kal-forge -t generale -t dioecesana/sancti_stephani
  kal-forge --emit lits                       libellés seuls, à côté d'un .kald compatible
  kal-forge --reserve-variants                réserve les variant_id manquants
  kal-forge --from-year 1990 --to-year 2030   plage personnalisée

Plage compilée : de 1969 à 2399 par défaut, extensible jusqu'à 9999. Hors plage
par défaut, les noms portent les bornes : <radical>_1990_2030.kald et
<radical>_<langue>_1990_2030.lits.

Une source portant une entrée DRAFT à sa racine est ignorée : elle ne peut être
ni ciblée ni incluse.

Seul le rite « romanus » est pris en charge : --rite désigne le dossier
<CORPUS>/<RITE>/ et le champ `rite` des artefacts, pas un jeu de règles.

Les chemins relatifs partent du répertoire courant. La compilation met à jour
feast_registry.lock dans <CORPUS>/<RITE>/. Elle ne modifie jamais
variant_registry.lock : une cible sans réservation est refusée avant toute
écriture. --reserve-variants réserve toutes les sources non DRAFT du rite, sans
compiler.

--emit kald|lits compile intégralement et ne limite que la publication. Une
publication qui laisserait un couple .kald / .lits incompatible est refusée ;
aucun fichier n'est supprimé.

Codes de retour : 0 succès ; 1 échec d'exécution, de compilation ou d'accès ;
2 invocation ou sélection invalide.";

#[derive(Parser, Debug)]
#[command(
    name = "kal-forge",
    version,
    about = "Compile des propres liturgiques en artefacts .kald et .lits (un par langue)",
    after_help = HELP_EXAMPLES
)]
struct Args {
    /// Rite à compiler : seul « romanus » est accepté.
    #[arg(short, long, default_value = "romanus")]
    rite: String,

    /// Propre à compiler, répétable : `generale`, `conferentiarum/<slug>`,
    /// `dioecesana/<slug>` ou `alia/<slug>`. Seules les cibles indiquées sont
    /// compilées ; sans cette option : `generale`.
    #[arg(
        short,
        long = "target",
        default_value = SourceId::GENERALE,
        value_name = "CIBLE"
    )]
    targets: Vec<String>,

    /// Racine du corpus YAML.
    #[arg(short, long, default_value = "./corpus", value_name = "DIR")]
    corpus: PathBuf,

    /// Répertoire de sortie des artefacts (créé au besoin).
    #[arg(short, long, default_value = "./artifacts", value_name = "DIR")]
    out: PathBuf,

    /// Première année compilée (au moins 1969).
    #[arg(long, default_value_t = DEFAULT_START_YEAR, value_name = "ANNÉE")]
    from_year: u16,

    /// Dernière année compilée (au plus 9999).
    #[arg(long, default_value_t = DEFAULT_END_YEAR, value_name = "ANNÉE")]
    to_year: u16,

    /// Artefacts à publier.
    #[arg(long, value_enum, default_value_t = Emit::All)]
    emit: Emit,

    /// Réserve un `variant_id` à chaque source du rite qui n'en a pas, puis
    /// s'arrête : aucune compilation.
    #[arg(long, conflicts_with_all = ["targets", "out", "emit", "from_year", "to_year"])]
    reserve_variants: bool,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum Emit {
    /// Le `.kald` et les `.lits`.
    All,
    /// Le `.kald` seul.
    Kald,
    /// Les `.lits` seuls (exige un `.kald` compatible).
    Lits,
}

// ── Point d'entrée ────────────────────────────────────────────────────────────

/// Échec de l'invocation entière : aucun artefact n'est publié.
enum CliError {
    /// Arguments ou sélection invalides (code 2).
    Usage(Vec<String>),
    /// Accès ou exécution (code 1).
    Runtime(String),
}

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
        Err(CliError::Usage(errors)) => {
            for msg in errors {
                eprintln!("[kal-forge] erreur : {msg}");
            }
            std::process::exit(2);
        }
        Err(CliError::Runtime(msg)) => {
            eprintln!("[kal-forge] erreur : {msg}");
            std::process::exit(1);
        }
    }
}

/// Retourne les clés de cible en échec (vide si tout a réussi).
fn run(args: &Args) -> Result<Vec<String>, CliError> {
    // ── Sélection : validation complète avant tout effet de bord ─────────────
    let (targets, years) = select_targets(args)?;
    let rite_root = args.corpus.join(&args.rite);
    if !args.reserve_variants {
        reject_draft_dependencies(&rite_root, &targets)?;
    }
    let variant_lock_path = rite_root.join("variant_registry.lock");
    let mut variant_lock = VariantRegistryLock::load(&variant_lock_path)
        .map_err(|e| CliError::Runtime(format!("variant_registry.lock : {e}")))?;

    if args.reserve_variants {
        reserve_variants(
            &args.rite,
            &rite_root,
            &mut variant_lock,
            &variant_lock_path,
        )?;
        return Ok(Vec::new());
    }

    // Toutes les réservations sont exigées avant le premier effet de bord.
    let targets = reserved_targets(args, targets, &variant_lock)?;

    std::fs::create_dir_all(&args.out)
        .map_err(|e| CliError::Runtime(format!("création de {} : {e}", args.out.display())))?;

    // ── État global, chargé une fois et partagé entre les cibles ─────────────
    // FeastID : table globale du rite (scan d'identités de toutes les sources,
    // synchronisation et persistance de `feast_registry.lock`).
    let feast_lock_path = rite_root.join("feast_registry.lock");
    let table = sync_feast_registry_lock(&rite_root, &feast_lock_path)
        .map_err(|e| CliError::Runtime(format!("table globale des FeastID : {e}")))?;

    // ── Compilation : ordre trié, une erreur contextualisée par cible ────────
    let ctx = Shared {
        rite: &args.rite,
        rite_root: &rite_root,
        out: &args.out,
        emit: args.emit,
        table: &table,
        years,
    };
    let mut failed = Vec::new();
    let mut plan = Vec::new();
    for (target, key, variant_id) in &targets {
        match compile_target(&ctx, target, key, *variant_id) {
            Ok(compiled) => plan.push(compiled),
            Err(e) => {
                eprintln!("[kal-forge] erreur sur {key} : {e}");
                failed.push(key.clone());
            }
        }
    }

    // ── Publication : le plan entier est contrôlé avant la première écriture ─
    check_names(&ctx, &plan)?;
    for compiled in &plan {
        if let Err(e) = publish_target(&ctx, compiled) {
            eprintln!("[kal-forge] erreur sur {} : {e}", compiled.key);
            failed.push(compiled.key.to_owned());
        }
    }
    failed.sort();
    Ok(failed)
}

/// Refuse l'invocation, avant tout effet de bord, si la composition d'une cible
/// atteint une source `DRAFT` (ADR-017). Sans ce contrôle anticipé, la
/// synchronisation globale des FeastID écrirait le lock, ou échouerait sur un
/// diagnostic qui ne nomme pas la dépendance fautive.
///
/// Les autres erreurs de composition restent rapportées cible par cible.
fn reject_draft_dependencies(rite_root: &Path, targets: &[SourceId]) -> Result<(), CliError> {
    let errors: Vec<String> = targets
        .iter()
        .filter_map(|target| match CompositionGraph::load(rite_root, target) {
            Err(CompositionError::DraftInclude {
                declaring,
                included,
                path,
            }) => Some(format!(
                "cible {target} : {declaring} inclut la source DRAFT {included} ({})",
                path.display()
            )),
            Err(e @ CompositionError::DraftGenerale { .. }) => {
                Some(format!("cible {target} : {e}"))
            }
            _ => None,
        })
        .collect();
    if errors.is_empty() {
        Ok(())
    } else {
        Err(CliError::Runtime(errors.join("\n[kal-forge] erreur : ")))
    }
}

/// Clé d'une cible dans `variant_registry.lock`.
fn variant_key(rite: &str, source: &SourceId) -> String {
    format!("{rite}/{}", source.as_str())
}

/// Associe à chaque cible sa réservation ; rapporte ensemble toutes celles qui
/// manquent.
fn reserved_targets(
    args: &Args,
    targets: Vec<SourceId>,
    lock: &VariantRegistryLock,
) -> Result<Vec<(SourceId, String, u16)>, CliError> {
    let mut reserved = Vec::new();
    let mut missing = Vec::new();
    for target in targets {
        let key = variant_key(&args.rite, &target);
        match lock.get(&key) {
            Some(id) => reserved.push((target, key, id)),
            None => missing.push(key),
        }
    }
    if missing.is_empty() {
        Ok(reserved)
    } else {
        Err(CliError::Runtime(format!(
            "variant_id non réservé : {}\n  réservez avec : kal-forge --reserve-variants \
             --rite {} --corpus {}",
            missing.join(", "),
            args.rite,
            args.corpus.display()
        )))
    }
}

/// Réserve toutes les sources publiées (non `DRAFT`), qu'elles compilent ou
/// non. Les réservations existantes des sources `DRAFT` sont conservées.
fn reserve_variants(
    rite: &str,
    rite_root: &Path,
    lock: &mut VariantRegistryLock,
    lock_path: &Path,
) -> Result<(), CliError> {
    let runtime = |e: ForgeError| CliError::Runtime(format!("réservation des variant_id : {e}"));
    let keys: BTreeSet<String> = list_rite_sources(rite_root)
        .map_err(runtime)?
        .iter()
        .map(|source| variant_key(rite, source))
        .collect();
    let added = lock.reserve(&keys).map_err(runtime)?;
    if added.is_empty() {
        eprintln!("[kal-forge] aucune réservation manquante");
        return Ok(());
    }
    lock.save(lock_path).map_err(runtime)?;
    for (key, id) in added {
        eprintln!("[kal-forge] réservé  {key}  variant_id={id:#06x}");
    }
    Ok(())
}

/// `true` si `path` est un répertoire. Une erreur d'accès n'est pas une absence.
fn is_directory(path: &Path) -> Result<bool, CliError> {
    match std::fs::metadata(path) {
        Ok(meta) => Ok(meta.is_dir()),
        Err(e)
            if matches!(
                e.kind(),
                std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
            ) =>
        {
            Ok(false)
        }
        Err(e) => Err(CliError::Runtime(format!(
            "accès à {} : {e}",
            path.display()
        ))),
    }
}

/// `true` si la source de répertoire `dir` porte le marqueur `DRAFT`.
fn is_draft(dir: &Path) -> Result<bool, CliError> {
    has_draft_marker(dir).map_err(|e| CliError::Runtime(format!("accès à {} : {e}", dir.display())))
}

/// Parse, valide et ordonne les cibles. Toutes les erreurs de sélection sont
/// rapportées ensemble ; une seule suffit à rejeter l'invocation.
fn select_targets(args: &Args) -> Result<(Vec<SourceId>, YearRange), CliError> {
    let mut seen = BTreeSet::new();
    let mut errors = Vec::new();

    let rite_ok = artifacts::is_valid_rite(&args.rite) && artifacts::is_supported_rite(&args.rite);
    if !artifacts::is_valid_rite(&args.rite) {
        errors.push(format!(
            "nom de rite invalide : « {} » ([a-z][a-z0-9_]*, 16 octets maximum)",
            args.rite
        ));
    } else if !rite_ok {
        errors.push(format!(
            "rite non pris en charge : « {} » (seul « {} » est accepté)",
            args.rite,
            artifacts::SUPPORTED_RITE
        ));
    }

    let years = YearRange::new(args.from_year, args.to_year)
        .map_err(|e| errors.push(e.to_string()))
        .ok();

    for raw in &args.targets {
        match SourceId::parse(raw) {
            Err(e) => {
                let reason = match e {
                    CompositionError::InvalidSourceId { reason, .. } => reason.to_owned(),
                    other => other.to_string(),
                };
                // Le motif « forme attendue » énumère déjà les formes admises.
                let hint = if reason.starts_with("forme attendue") {
                    ""
                } else {
                    " (formes admises : generale, conferentiarum/<slug>, \
                     dioecesana/<slug>, alia/<slug>)"
                };
                errors.push(format!("cible invalide « {raw} » : {reason}{hint}"));
            }
            Ok(id) => {
                if !seen.insert(id.clone()) {
                    errors.push(format!("cible dupliquée : {}", id.as_str()));
                }
            }
        }
    }

    let rite_root = args.corpus.join(&args.rite);
    if !is_directory(&args.corpus)? {
        errors.push(format!("corpus introuvable : {}", args.corpus.display()));
    } else if rite_ok && !is_directory(&rite_root)? {
        errors.push(format!(
            "rite introuvable : {} ({})",
            args.rite,
            rite_root.display()
        ));
    } else if rite_ok {
        for id in &seen {
            let dir = rite_root.join(id.as_str());
            if !is_directory(&dir)? {
                errors.push(format!(
                    "cible introuvable : {} ({})",
                    id.as_str(),
                    dir.display()
                ));
            } else if is_draft(&dir)? {
                let marker = dir.join(DRAFT_MARKER);
                errors.push(if id.is_generale() {
                    format!(
                        "generale ne peut pas être DRAFT : retirez {}",
                        marker.display()
                    )
                } else {
                    format!("cible DRAFT : {id} ({})", marker.display())
                });
            }
        }
    }

    match years {
        // BTreeSet : ordre de traitement déterministe, indépendant de la ligne de commande.
        Some(years) if errors.is_empty() => Ok((seen.into_iter().collect(), years)),
        _ => Err(CliError::Usage(errors)),
    }
}

/// Échec propre à une cible : les autres sont compilées.
enum TargetError {
    Forge(ForgeError),
    /// Publication refusée : elle rendrait un couple `.kald` / `.lits` incohérent.
    Refused(Vec<String>),
}

impl From<ForgeError> for TargetError {
    fn from(e: ForgeError) -> Self {
        TargetError::Forge(e)
    }
}

impl std::fmt::Display for TargetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TargetError::Forge(e) => write!(f, "{e}"),
            TargetError::Refused(reasons) => write!(
                f,
                "publication refusée, aucun fichier modifié\n  - {}",
                reasons.join("\n  - ")
            ),
        }
    }
}

/// Entrées partagées entre cibles (lecture seule).
struct Shared<'a> {
    rite: &'a str,
    rite_root: &'a Path,
    out: &'a Path,
    emit: Emit,
    table: &'a FeastIdTable,
    years: YearRange,
}

/// Cible compilée, en attente de publication dans son staging.
struct Compiled<'a> {
    key: &'a str,
    stem: String,
    compat_id: CompatId,
    locales: Vec<String>,
    staging: Staging,
}

fn compile_target<'a>(
    ctx: &Shared<'_>,
    target: &SourceId,
    key: &'a str,
    variant_id: u16,
) -> Result<Compiled<'a>, TargetError> {
    eprintln!("[kal-forge] cible={key}  variant_id={variant_id:#06x}");

    // ── FeastID : projection de la table globale sur le registre effectif ───
    let registry = build_effective_registry(ctx.rite_root, target)?;
    let feast_ids = ctx.table.ids_for(&registry)?;
    eprintln!("[kal-forge] {} célébrations effectives", registry.len());
    drop(registry);

    // ── Compilation dans un staging propre à la cible ────────────────────────
    let stem = artifacts::artifact_stem(ctx.rite, target);
    let staging = Staging::create(ctx.out, &stem).map_err(ForgeError::Io)?;
    let staged_kald = staging.path.join("target.kald");

    let compat_id: CompatId = compile_effective_with_i18n(
        ctx.rite_root,
        ctx.rite,
        target,
        &feast_ids,
        &staged_kald,
        variant_id,
        &staging.path,
        ctx.years,
    )?;
    eprintln!(
        "[kal-forge]    compat_id = {}",
        artifacts::format_compat_id(compat_id)
    );

    let locales = staged_locales(&staging.path)?;
    Ok(Compiled {
        key,
        stem,
        compat_id,
        locales,
        staging,
    })
}

fn publish_target(ctx: &Shared<'_>, c: &Compiled<'_>) -> Result<(), TargetError> {
    check_coherence(ctx, &c.stem, c.compat_id, &c.locales)?;
    publish(&c.staging.path, ctx, &c.stem, &c.locales)?;
    Ok(())
}

/// Refuse la publication entière si deux cibles visent un même fichier, ou si
/// une destination appartient à une autre compilation. Aucune écriture.
fn check_names(ctx: &Shared<'_>, plan: &[Compiled<'_>]) -> Result<(), CliError> {
    let mut reasons = Vec::new();
    let mut claimed: BTreeMap<PathBuf, &str> = BTreeMap::new();
    let mut claim = |path: &Path, key, reasons: &mut Vec<String>| {
        if let Some(other) = claimed.insert(path.to_path_buf(), key) {
            reasons.push(format!(
                "collision de noms : {} est produit par {other} et par {key} ; \
                 compilez ces cibles dans des --out distincts",
                path.display()
            ));
        }
    };
    for c in plan {
        if ctx.emit != Emit::Lits {
            let path = ctx.out.join(artifacts::kald_file_name(&c.stem, ctx.years));
            claim(&path, c.key, &mut reasons);
            check_kald_owner(&path, ctx.years, &mut reasons);
        }
        if ctx.emit != Emit::Kald {
            for locale in &c.locales {
                let path = ctx
                    .out
                    .join(artifacts::lits_file_name(&c.stem, locale, ctx.years));
                claim(&path, c.key, &mut reasons);
                check_lits_owner(&path, locale, &mut reasons);
            }
        }
    }
    if reasons.is_empty() {
        Ok(())
    } else {
        Err(CliError::Runtime(format!(
            "publication entière refusée, aucun artefact écrit\n  - {}",
            reasons.join("\n  - ")
        )))
    }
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

/// Locales des `.lits` produits dans le staging, triées.
fn staged_locales(staging: &Path) -> Result<Vec<String>, ForgeError> {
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
    Ok(locales)
}

/// Vérifie, avant tout déplacement, que la publication ne laissera dans `out`
/// aucun couple `.kald` / `.lits` de `compat_id` différents pour cette cible.
fn check_coherence(
    ctx: &Shared<'_>,
    stem: &str,
    compat_id: CompatId,
    locales: &[String],
) -> Result<(), TargetError> {
    let kald = ctx.out.join(artifacts::kald_file_name(stem, ctx.years));
    let lits: Vec<PathBuf> = locales
        .iter()
        .map(|l| ctx.out.join(artifacts::lits_file_name(stem, l, ctx.years)))
        .collect();
    let mut reasons = Vec::new();

    // Une destination occupée par un répertoire interromprait la publication à mi-course.
    let destinations = lits
        .iter()
        .filter(|_| ctx.emit != Emit::Kald)
        .chain((ctx.emit != Emit::Lits).then_some(&kald));
    for path in destinations {
        if path.is_dir() {
            reasons.push(format!("{} est un répertoire", path.display()));
        }
    }

    match ctx.emit {
        // Le `.kald` en place doit accompagner les `.lits` à publier.
        Emit::Lits => match std::fs::read(&kald) {
            Ok(bytes) => match artifacts::validate_kald(&bytes) {
                Ok(header) => mismatch(
                    &kald,
                    artifacts::compat_id_of(&header),
                    compat_id,
                    &mut reasons,
                ),
                Err(e) => reasons.push(format!("{} : {e}", kald.display())),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => reasons.push(format!(
                "{} est absent : compilez d'abord avec --emit all",
                kald.display()
            )),
            Err(e) => reasons.push(format!("lecture {} : {e}", kald.display())),
        },
        // Les `.lits` des locales produites restent en place : ils doivent convenir.
        Emit::Kald => {
            for path in &lits {
                check_kept_lits(path, compat_id, &mut reasons);
            }
        }
        Emit::All => {}
    }

    // Locales qui ne sont plus produites : leurs fichiers restent à côté du
    // `.kald` publié ou conservé, quel que soit le mode.
    let companions = artifacts::companion_lits(ctx.out, stem, ctx.years).map_err(ForgeError::Io)?;
    for (locale, path) in &companions {
        if !locales.contains(locale) {
            check_kept_lits(path, compat_id, &mut reasons);
        }
    }

    if reasons.is_empty() {
        Ok(())
    } else {
        Err(TargetError::Refused(reasons))
    }
}

/// Refuse de remplacer un `.kald` valide d'une autre plage : à nom égal, c'est
/// celui d'une autre cible. Un fichier absent, invalide ou qui est un répertoire
/// n'appartient à personne (le dernier cas est rapporté par ailleurs).
fn check_kald_owner(path: &Path, years: YearRange, reasons: &mut Vec<String>) {
    match std::fs::read(path) {
        Ok(bytes) => {
            if let Ok(header) = artifacts::validate_kald(&bytes)
                && !artifacts::kald_covers_exactly(&header, years)
            {
                reasons.push(format!(
                    "collision de noms : {} existe et couvre {}–{}, et non {}–{} ; \
                     publiez dans un autre --out",
                    path.display(),
                    header.epoch,
                    u32::from(header.epoch) + u32::from(header.range) - 1,
                    years.from_year(),
                    years.to_year()
                ));
            }
        }
        Err(_) if path.is_dir() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => reasons.push(format!("lecture {} : {e}", path.display())),
    }
}

/// Refuse de remplacer un `.lits` valide d'une autre langue : à nom égal, c'est
/// celui d'une autre cible.
fn check_lits_owner(path: &Path, locale: &str, reasons: &mut Vec<String>) {
    match std::fs::read(path) {
        Ok(bytes) => {
            if artifacts::validate_lits(&bytes).is_ok()
                && let Some(found) = artifacts::lits_header_locale(&bytes)
                && found != locale
            {
                reasons.push(format!(
                    "collision de noms : {} existe et porte la langue « {found} », et non \
                     « {locale} » ; publiez dans un autre --out",
                    path.display()
                ));
            }
        }
        Err(_) if path.is_dir() => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => reasons.push(format!("lecture {} : {e}", path.display())),
    }
}

/// Contrôle d'un `.lits` conservé ; un fichier absent ne pose aucun problème.
fn check_kept_lits(path: &Path, compat_id: CompatId, reasons: &mut Vec<String>) {
    match std::fs::read(path) {
        Ok(bytes) => match artifacts::validate_lits(&bytes) {
            Ok(found) => mismatch(path, found, compat_id, reasons),
            Err(e) => reasons.push(format!("{} : {e}", path.display())),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => reasons.push(format!("lecture {} : {e}", path.display())),
    }
}

fn mismatch(path: &Path, found: CompatId, compiled: CompatId, reasons: &mut Vec<String>) {
    if found != compiled {
        reasons.push(format!(
            "{} : compat_id {}, compilation {}",
            path.display(),
            artifacts::format_compat_id(found),
            artifacts::format_compat_id(compiled)
        ));
    }
}

/// Déplace du staging vers `out` les artefacts demandés : les `.lits` (ordre
/// alphabétique), puis le `.kald` en dernier. La suite n'est pas atomique.
fn publish(
    staging: &Path,
    ctx: &Shared<'_>,
    stem: &str,
    locales: &[String],
) -> Result<(), ForgeError> {
    if ctx.emit != Emit::Kald {
        for locale in locales {
            let target = ctx
                .out
                .join(artifacts::lits_file_name(stem, locale, ctx.years));
            std::fs::rename(staging.join(format!("{locale}.lits")), &target)
                .map_err(ForgeError::Io)?;
            eprintln!("[kal-forge] ✓  {}", target.display());
        }
    }
    if ctx.emit != Emit::Lits {
        let kald = ctx.out.join(artifacts::kald_file_name(stem, ctx.years));
        std::fs::rename(staging.join("target.kald"), &kald).map_err(ForgeError::Io)?;
        eprintln!("[kal-forge] ✓  {}", kald.display());
    }
    Ok(())
}
