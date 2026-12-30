//! `kal-read` — consultation et inspection des artefacts `.kald` / `.lits`.
//!
//! Lecture seule. La sortie est construite entièrement avant d'être écrite :
//! une erreur ne laisse aucun résultat partiel sur `stdout`.

use std::fmt::Write as _;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use clap::{ArgGroup, Args, Parser, Subcommand, ValueEnum};
use liturgical_calendar_core::{
    Header, KAL_ENGINE_OK,
    entry::{FeastEntry, TimelineEntry},
    kal_read_entry, kal_read_feast, kal_read_secondary,
    lits_provider::{LitsEntry, LitsProvider},
};
use liturgical_calendar_forge::{
    MONTH_STARTS, artifacts,
    composition::{CompositionError, SourceId},
    is_leap_year,
    years::{DEFAULT_END_YEAR, DEFAULT_START_YEAR, YearRange},
};

// ── Arguments CLI ─────────────────────────────────────────────────────────────

const DEFAULT_RITE: &str = "romanus";
const DEFAULT_ARTIFACTS: &str = "./artifacts";
const DEFAULT_LANG: &str = "la";
/// Slot du 29 février : remplissage les années communes.
const LEAP_SLOT: u16 = 59;

const HELP_EXAMPLES: &str = "\
Exemples :
  kal-read day 2026-12-25
  kal-read day 2026-12-25 -t dioecesana/sancti_stephani --lang fr_FR
  kal-read list 2026
  kal-read list --from 2026-03-01 --to 2026-03-31 --role secondary
  kal-read list 2026 --format tsv > 2026.tsv
  kal-read day 2026-12-25 --from-year 1990 --to-year 2030

--from-year et --to-year désignent les artefacts à ouvrir, tels que compilés par
kal-forge avec les mêmes options (défauts : 1969 et 2399). Elles ne filtrent pas
les années consultables, bornées par l'en-tête du .kald.

Codes de retour : 0 succès ; 1 artefact absent, illisible ou incohérent ;
2 invocation ou sélection invalide, y compris hors de la couverture de l'artefact.";

const DAY_EXAMPLES: &str = "\
Exemples :
  kal-read day 2026-12-25
  kal-read day --year 2026 --doy 59 --raw
  kal-read day 2026-12-25 --kald /tmp/essai.kald --lits /tmp/essai.lits

--doy est une position de 0 à 365 dans les 366 emplacements d'une année, et non
le numéro du jour civil : 59 est le 29 février, un remplissage les années communes.";

const LIST_EXAMPLES: &str = "\
Exemples :
  kal-read list 2026
  kal-read list --from 2026-03-01 --to 2026-03-31
  kal-read list 2026 --role primary --format labels

Les jours sans célébration sont omis. Les bornes --from et --to sont incluses.";

#[derive(Parser, Debug)]
#[command(
    name = "kal-read",
    version,
    about = "Consulte un calendrier liturgique compilé (.kald / .lits)",
    after_help = HELP_EXAMPLES
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand, Debug)]
enum Command {
    /// Lit une journée, par date civile ou par position (--year et --doy).
    Day(DayArgs),
    /// Liste les célébrations d'une année ou d'une période.
    List(ListArgs),
}

#[derive(Args, Debug)]
#[command(
    group(ArgGroup::new("when").required(true).args(["date", "year"])),
    after_help = DAY_EXAMPLES
)]
struct DayArgs {
    /// Date civile.
    #[arg(value_name = "AAAA-MM-JJ", value_parser = parse_date)]
    date: Option<Date>,

    /// Année, avec --doy (au lieu d'une date).
    #[arg(long, requires = "doy")]
    year: Option<u16>,

    /// Position de 0 à 365 dans l'année, avec --year.
    #[arg(
        long,
        requires = "year",
        conflicts_with = "date",
        value_parser = clap::value_parser!(u16).range(0..=365)
    )]
    doy: Option<u16>,

    #[command(flatten)]
    source: Source,

    #[command(flatten)]
    view: View,

    /// Ajoute les champs binaires de l'emplacement (format text seulement).
    #[arg(long)]
    raw: bool,
}

#[derive(Args, Debug)]
#[command(
    group(ArgGroup::new("period").required(true).args(["year", "from"])),
    after_help = LIST_EXAMPLES
)]
struct ListArgs {
    /// Année entière (au lieu de --from et --to).
    #[arg(value_name = "ANNÉE")]
    year: Option<u16>,

    /// Première date incluse, avec --to.
    #[arg(long, requires = "to", value_name = "AAAA-MM-JJ", value_parser = parse_date)]
    from: Option<Date>,

    /// Dernière date incluse, avec --from.
    #[arg(
        long,
        requires = "from",
        conflicts_with = "year",
        value_name = "AAAA-MM-JJ",
        value_parser = parse_date
    )]
    to: Option<Date>,

    #[command(flatten)]
    source: Source,

    #[command(flatten)]
    view: View,
}

/// Aucune valeur par défaut n'est déclarée à `clap` : seules les options
/// réellement saisies entrent en conflit avec `--kald`.
#[derive(Args, Debug)]
struct Source {
    /// Rite [défaut : romanus].
    #[arg(short, long, help_heading = "Artefacts par convention")]
    rite: Option<String>,

    /// Propre : generale, conferentiarum/<slug>, dioecesana/<slug>,
    /// alia/<slug> [défaut : generale].
    #[arg(
        short,
        long,
        value_name = "CIBLE",
        help_heading = "Artefacts par convention"
    )]
    target: Option<String>,

    /// Répertoire des artefacts [défaut : ./artifacts].
    #[arg(long, value_name = "DIR", help_heading = "Artefacts par convention")]
    artifacts: Option<PathBuf>,

    /// Langue des libellés [défaut : la].
    #[arg(long, help_heading = "Artefacts par convention")]
    lang: Option<String>,

    /// Lecture structurelle, sans ouvrir de .lits.
    #[arg(
        long,
        conflicts_with = "lang",
        help_heading = "Artefacts par convention"
    )]
    no_labels: bool,

    /// Première année des artefacts à ouvrir [défaut : 1969].
    #[arg(long, value_name = "ANNÉE", help_heading = "Artefacts par convention")]
    from_year: Option<u16>,

    /// Dernière année des artefacts à ouvrir [défaut : 2399].
    #[arg(long, value_name = "ANNÉE", help_heading = "Artefacts par convention")]
    to_year: Option<u16>,

    /// Fichier .kald désigné directement.
    #[arg(
        long,
        value_name = "FICHIER",
        conflicts_with_all = [
            "rite", "target", "artifacts", "lang", "no_labels", "from_year", "to_year"
        ],
        help_heading = "Fichiers explicites"
    )]
    kald: Option<PathBuf>,

    /// Fichier .lits compagnon de --kald (jamais recherché automatiquement).
    #[arg(
        long,
        value_name = "FICHIER",
        requires = "kald",
        help_heading = "Fichiers explicites"
    )]
    lits: Option<PathBuf>,
}

#[derive(Args, Debug, Clone, Copy)]
struct View {
    /// Célébrations à afficher.
    #[arg(long, value_enum, default_value_t = Role::All)]
    role: Role,

    /// Format de sortie.
    #[arg(long, value_enum, default_value_t = Format::Text)]
    format: Format,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum Role {
    All,
    Primary,
    Secondary,
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
enum Format {
    /// Lecture humaine.
    Text,
    /// Colonnes séparées par des tabulations, avec en-tête.
    Tsv,
    /// Un libellé par ligne.
    Labels,
}

// ── Dates et positions ────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Date {
    year: u16,
    month: u8,
    day: u8,
}

impl Date {
    /// Position dans les 366 emplacements de l'année.
    fn doy(self) -> u16 {
        MONTH_STARTS[usize::from(self.month - 1)] + u16::from(self.day) - 1
    }

    /// Date de la position `doy` ; `None` pour le remplissage d'une année commune.
    fn from_position(year: u16, doy: u16) -> Option<Self> {
        if doy == LEAP_SLOT && !is_leap_year(year) {
            return None;
        }
        let month = MONTH_STARTS.iter().rposition(|&start| start <= doy)?;
        Some(Date {
            year,
            month: month as u8 + 1,
            day: (doy - MONTH_STARTS[month]) as u8 + 1,
        })
    }
}

impl std::fmt::Display for Date {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

/// `AAAA-MM-JJ` strict, date civile existante.
fn parse_date(raw: &str) -> Result<Date, String> {
    let bytes = raw.as_bytes();
    let well_formed = bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| match i {
            4 | 7 => *b == b'-',
            _ => b.is_ascii_digit(),
        });
    if !well_formed {
        return Err("format attendu : AAAA-MM-JJ".to_owned());
    }
    let year: u16 = raw[..4].parse().map_err(|_| "année invalide".to_owned())?;
    let month: u8 = raw[5..7].parse().map_err(|_| "mois invalide".to_owned())?;
    let day: u8 = raw[8..].parse().map_err(|_| "jour invalide".to_owned())?;
    let date = Date { year, month, day };
    if !(1..=12).contains(&month) || day == 0 {
        return Err("date inexistante".to_owned());
    }
    // Aller-retour par la position : rejette les débordements de mois et le 29/02 commun.
    if date.doy() > 365 || Date::from_position(year, date.doy()) != Some(date) {
        return Err("date inexistante".to_owned());
    }
    Ok(date)
}

// ── Point d'entrée ────────────────────────────────────────────────────────────

#[derive(Debug)]
enum Failure {
    /// Invocation ou sélection invalide (code 2).
    Usage(String),
    /// Accès, lecture ou cohérence des artefacts (code 1).
    Runtime(String),
}

fn main() {
    let cli = Cli::parse();
    let result = run(&cli.command).and_then(|out| write_stdout(&out));
    if let Err(failure) = result {
        let (code, msg) = match failure {
            Failure::Usage(msg) => (2, msg),
            Failure::Runtime(msg) => (1, msg),
        };
        eprintln!("[kal-read] erreur : {msg}");
        std::process::exit(code);
    }
}

/// Un lecteur qui ferme le tube (`| head`) n'est pas une erreur.
fn write_stdout(out: &str) -> Result<(), Failure> {
    let mut stdout = std::io::stdout().lock();
    match stdout
        .write_all(out.as_bytes())
        .and_then(|()| stdout.flush())
    {
        Err(e) if e.kind() != ErrorKind::BrokenPipe => {
            Err(Failure::Runtime(format!("écriture de la sortie : {e}")))
        }
        _ => Ok(()),
    }
}

fn run(command: &Command) -> Result<String, Failure> {
    match command {
        Command::Day(args) => run_day(args),
        Command::List(args) => run_list(args),
    }
}

// ── Sélection et chargement ───────────────────────────────────────────────────

enum Selection<'a> {
    Explicit {
        kald: &'a Path,
        lits: Option<&'a Path>,
    },
    Conventional {
        rite: &'a str,
        target: SourceId,
        dir: &'a Path,
        /// `None` : --no-labels.
        lang: Option<&'a str>,
        /// Plage des artefacts, qui détermine leurs noms.
        years: YearRange,
    },
}

/// Règles d'arguments non exprimables dans `clap`, toutes vérifiées avant toute lecture.
fn select<'a>(source: &'a Source, view: View) -> Result<Selection<'a>, Failure> {
    let usage = |msg: &str| Err(Failure::Usage(msg.to_owned()));
    // `clap` ignore `requires` quand l'option requise est elle-même en conflit.
    if source.lits.is_some() && source.kald.is_none() {
        return usage("--lits exige --kald");
    }

    let selection = if let Some(kald) = &source.kald {
        Selection::Explicit {
            kald,
            lits: source.lits.as_deref(),
        }
    } else {
        let rite = source.rite.as_deref().unwrap_or(DEFAULT_RITE);
        if !artifacts::is_valid_rite(rite) {
            return usage(&format!("nom de rite invalide : « {rite} »"));
        }
        let raw = source.target.as_deref().unwrap_or(SourceId::GENERALE);
        let target = SourceId::parse(raw).map_err(|e| {
            let reason = match e {
                CompositionError::InvalidSourceId { reason, .. } => reason.to_owned(),
                other => other.to_string(),
            };
            Failure::Usage(format!("cible invalide « {raw} » : {reason}"))
        })?;
        let lang = (!source.no_labels).then(|| source.lang.as_deref().unwrap_or(DEFAULT_LANG));
        if let Some(lang) = lang
            && !artifacts::is_valid_locale(lang)
        {
            return usage(&format!("nom de langue invalide : « {lang} »"));
        }
        let years = YearRange::new(
            source.from_year.unwrap_or(DEFAULT_START_YEAR),
            source.to_year.unwrap_or(DEFAULT_END_YEAR),
        )
        .map_err(|e| Failure::Usage(e.to_string()))?;
        Selection::Conventional {
            rite,
            target,
            years,
            dir: source
                .artifacts
                .as_deref()
                .unwrap_or(Path::new(DEFAULT_ARTIFACTS)),
            lang,
        }
    };

    let has_labels = match &selection {
        Selection::Explicit { lits, .. } => lits.is_some(),
        Selection::Conventional { lang, .. } => lang.is_some(),
    };
    if view.format == Format::Labels && !has_labels {
        return usage("--format labels exige des libellés (.lits)");
    }
    Ok(selection)
}

struct Loaded {
    kald: Vec<u8>,
    header: Header,
    lits: Option<LitsFile>,
}

/// `.lits` lu, pas encore validé : voir [`Loaded::provider`].
struct LitsFile {
    path: PathBuf,
    bytes: Vec<u8>,
    /// Langue demandée par convention de nommage.
    lang: Option<String>,
}

fn read(path: &Path) -> Result<Vec<u8>, Failure> {
    std::fs::read(path).map_err(|e| Failure::Runtime(format!("lecture {} : {e}", path.display())))
}

/// Lit les artefacts et valide le `.kald`, SHA-256 compris.
fn load(selection: &Selection<'_>) -> Result<Loaded, Failure> {
    let (kald_path, lits_path, expected_lang, expected_years) = match selection {
        Selection::Explicit { kald, lits } => {
            (kald.to_path_buf(), lits.map(Path::to_path_buf), None, None)
        }
        Selection::Conventional {
            rite,
            target,
            dir,
            lang,
            years,
        } => {
            let years = *years;
            let stem = artifacts::artifact_stem(rite, target);
            let kald = dir.join(artifacts::kald_file_name(&stem, years));
            // Une erreur d'accès n'est pas une absence : la lecture la rapportera.
            if matches!(kald.try_exists(), Ok(false)) {
                let range = if years == YearRange::DEFAULT {
                    String::new()
                } else {
                    format!(
                        " --from-year {} --to-year {}",
                        years.from_year(),
                        years.to_year()
                    )
                };
                return Err(Failure::Runtime(format!(
                    "artefact introuvable : {} (à générer : kal-forge --rite {rite} --target {} --out {}{range})",
                    kald.display(),
                    target.as_str(),
                    dir.display()
                )));
            }
            let lits = lang.map(|l| dir.join(artifacts::lits_file_name(&stem, l, years)));
            if let Some(path) = &lits
                && matches!(path.try_exists(), Ok(false))
            {
                let available = artifacts::companion_lits(dir, &stem, years)
                    .map_err(|e| Failure::Runtime(format!("lecture {} : {e}", dir.display())))?;
                let list = if available.is_empty() {
                    "aucune".to_owned()
                } else {
                    available.into_keys().collect::<Vec<_>>().join(", ")
                };
                return Err(Failure::Runtime(format!(
                    "langue indisponible : {} est absent (langues disponibles : {list})",
                    path.display()
                )));
            }
            (kald, lits, *lang, Some(years))
        }
    };

    let kald = read(&kald_path)?;
    let header = artifacts::validate_kald(&kald)
        .map_err(|e| Failure::Runtime(format!("{} : {e}", kald_path.display())))?;
    // Résolution par convention seulement : --kald désigne le fichier voulu.
    if let Some(years) = expected_years
        && !artifacts::kald_covers_exactly(&header, years)
    {
        return Err(Failure::Runtime(format!(
            "{} : couvre {}–{}, et non la plage demandée {}–{} (collision de noms ou fichier \
             renommé) ; désignez-le avec --kald s'il s'agit bien du fichier voulu",
            kald_path.display(),
            header.epoch,
            u32::from(header.epoch) + u32::from(header.range) - 1,
            years.from_year(),
            years.to_year()
        )));
    }

    let lits = match lits_path {
        None => None,
        Some(path) => Some(LitsFile {
            bytes: read(&path)?,
            path,
            lang: expected_lang.map(str::to_owned),
        }),
    };

    Ok(Loaded { kald, header, lits })
}

impl Loaded {
    /// Refuse toute année hors de la couverture déclarée par l'artefact.
    fn check_year(&self, year: u16) -> Result<(), Failure> {
        let first = self.header.epoch;
        let last = first.saturating_add(self.header.range).saturating_sub(1);
        if (first..=last).contains(&year) {
            Ok(())
        } else {
            Err(Failure::Usage(format!(
                "année {year} hors de la couverture de l'artefact ({first}–{last})"
            )))
        }
    }

    /// Valide entièrement le `.lits`, puis son `compat_id` et sa langue. À
    /// appeler une fois, avant toute lecture d'emplacement.
    fn provider(&self) -> Result<Option<LitsProvider<'_>>, Failure> {
        let Some(file) = &self.lits else {
            return Ok(None);
        };
        let fail = |msg: String| Failure::Runtime(format!("{} : {msg}", file.path.display()));
        let provider = LitsProvider::new(&file.bytes)
            .map_err(|e| fail(format!("fichier .lits invalide ({e:?})")))?;
        if !provider.matches(&self.header) {
            let mut found = [0u8; 32];
            found.copy_from_slice(provider.compat_id());
            return Err(fail(format!(
                "compat_id mismatch — .kald={} .lits={}",
                artifacts::format_compat_id(artifacts::compat_id_of(&self.header)),
                artifacts::format_compat_id(found)
            )));
        }
        if let Some(lang) = &file.lang
            && artifacts::lits_header_locale(&file.bytes) != Some(lang.as_str())
        {
            return Err(fail(format!(
                "la langue déclarée par le fichier n'est pas « {lang} »"
            )));
        }
        Ok(Some(provider))
    }
}

// ── Lecture d'un emplacement ──────────────────────────────────────────────────

struct Celebration {
    primary: bool,
    registry_index: u16,
    feast: FeastEntry,
}

fn kal_failure(what: &str, rc: i32) -> Failure {
    Failure::Runtime(format!(
        "{what} : {} (code {rc})",
        artifacts::kal_error_text(rc)
    ))
}

fn read_feast(kald: &[u8], index: u16) -> Result<FeastEntry, Failure> {
    let mut feast = FeastEntry::zeroed();
    // SAFETY : `kald` est valide pour sa longueur, `feast` est inscriptible.
    let rc = unsafe { kal_read_feast(kald.as_ptr(), kald.len(), index, &mut feast) };
    if rc != KAL_ENGINE_OK {
        return Err(kal_failure(&format!("célébration {index}"), rc));
    }
    Ok(feast)
}

/// Lit un emplacement ; `out` reçoit la principale puis les secondaires.
fn read_slot(
    kald: &[u8],
    year: u16,
    doy: u16,
    out: &mut Vec<Celebration>,
) -> Result<TimelineEntry, Failure> {
    out.clear();
    let mut entry = TimelineEntry::zeroed();
    // SAFETY : `kald` est valide pour sa longueur, `entry` est inscriptible.
    let rc = unsafe { kal_read_entry(kald.as_ptr(), kald.len(), year, doy, &mut entry) };
    if rc != KAL_ENGINE_OK {
        return Err(kal_failure("lecture de l'emplacement", rc));
    }

    if !entry.is_padding() {
        out.push(Celebration {
            primary: true,
            registry_index: entry.primary_index,
            feast: read_feast(kald, entry.primary_index)?,
        });
    }

    let count = entry.secondary_count;
    if count > 0 {
        let mut indices = [0u16; u8::MAX as usize];
        // SAFETY : `indices` offre `u8::MAX` cases, au moins `count`.
        let rc = unsafe {
            kal_read_secondary(
                kald.as_ptr(),
                kald.len(),
                entry.secondary_offset,
                count,
                indices.as_mut_ptr(),
                u8::MAX,
            )
        };
        if rc != KAL_ENGINE_OK {
            return Err(kal_failure("lecture des célébrations secondaires", rc));
        }
        for &registry_index in &indices[..usize::from(count)] {
            out.push(Celebration {
                primary: false,
                registry_index,
                feast: read_feast(kald, registry_index)?,
            });
        }
    }
    Ok(entry)
}

fn keep(role: Role, celebration: &Celebration) -> bool {
    match role {
        Role::All => true,
        Role::Primary => celebration.primary,
        Role::Secondary => !celebration.primary,
    }
}

// ── Rendu ─────────────────────────────────────────────────────────────────────

fn name<T: std::fmt::Debug, E>(value: Result<T, E>) -> String {
    value.map_or_else(|_| "invalide".to_owned(), |v| format!("{v:?}"))
}

fn label<'a>(
    provider: Option<&LitsProvider<'a>>,
    celebration: &Celebration,
    year: u16,
) -> Result<Option<LitsEntry<'a>>, Failure> {
    let Some(provider) = provider else {
        return Ok(None);
    };
    provider
        .get(celebration.feast.feast_id, year)
        .map_err(|e| Failure::Runtime(format!("lecture du .lits ({e:?})")))
}

/// Libellé exigé par les formats destinés aux scripts.
fn required_label<'a>(
    provider: Option<&LitsProvider<'a>>,
    celebration: &Celebration,
    year: u16,
) -> Result<Option<LitsEntry<'a>>, Failure> {
    let entry = label(provider, celebration, year)?;
    if provider.is_some() && entry.is_none() {
        return Err(Failure::Runtime(format!(
            "libellé absent du .lits pour {:#06x} en {year}",
            celebration.feast.feast_id
        )));
    }
    Ok(entry)
}

/// Une cellule ne contient ni tabulation ni saut de ligne.
fn cell(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

const TSV_HEADER: &str =
    "date\trole\tlabel\tannotation\tprecedence\tnature\tcolor\tperiod\tweek\tdisposition\n";

/// Données communes aux lignes d'un même emplacement.
struct Slot {
    year: u16,
    date: Option<Date>,
    entry: TimelineEntry,
}

/// Ajoute les lignes `tsv` ou `labels` d'un emplacement.
fn push_rows(
    out: &mut String,
    view: View,
    provider: Option<&LitsProvider<'_>>,
    slot: &Slot,
    celebrations: &[Celebration],
) -> Result<(), Failure> {
    let Slot { year, date, entry } = *slot;
    let date = date.map_or_else(String::new, |d| d.to_string());
    for c in celebrations.iter().filter(|c| keep(view.role, c)) {
        let text = required_label(provider, c, year)?;
        if view.format == Format::Labels {
            if let Some(text) = text {
                let _ = writeln!(out, "{}", cell(text.label));
            }
            continue;
        }
        let _ = writeln!(
            out,
            "{date}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{:?}",
            if c.primary { "primary" } else { "secondary" },
            text.as_ref().map_or_else(String::new, |t| cell(t.label)),
            text.as_ref()
                .and_then(|t| t.annotation)
                .map_or_else(String::new, cell),
            name(c.feast.precedence()),
            name(c.feast.nature()),
            name(c.feast.color()),
            name(entry.liturgical_period()),
            entry.liturgical_week,
            c.feast.disposition(),
        );
    }
    Ok(())
}

fn run_day(args: &DayArgs) -> Result<String, Failure> {
    if args.raw && args.view.format != Format::Text {
        return Err(Failure::Usage(
            "--raw n'est disponible qu'avec --format text".to_owned(),
        ));
    }
    let (year, doy) = match (args.date, args.year, args.doy) {
        (Some(date), None, None) => (date.year, date.doy()),
        (None, Some(year), Some(doy)) => (year, doy),
        _ => {
            return Err(Failure::Usage(
                "indiquez une date, ou --year avec --doy".to_owned(),
            ));
        }
    };
    let selection = select(&args.source, args.view)?;
    let loaded = load(&selection)?;
    let provider = loaded.provider()?;
    loaded.check_year(year)?;

    let mut celebrations = Vec::new();
    let entry = read_slot(&loaded.kald, year, doy, &mut celebrations)?;
    let date = Date::from_position(year, doy);

    let mut out = String::new();
    if args.view.format != Format::Text {
        if args.view.format == Format::Tsv {
            out.push_str(TSV_HEADER);
        }
        push_rows(
            &mut out,
            args.view,
            provider.as_ref(),
            &Slot { year, date, entry },
            &celebrations,
        )?;
        return Ok(out);
    }

    match date {
        Some(date) => {
            let _ = writeln!(
                out,
                "{date} · {} · semaine {}",
                name(entry.liturgical_period()),
                entry.liturgical_week
            );
        }
        None => {
            let _ = writeln!(
                out,
                "year={year} doy={doy} · padding : pas de 29 février en {year}, aucune date civile"
            );
            if !celebrations.is_empty() {
                out.push_str("ANOMALIE : des données occupent cet emplacement de remplissage\n");
            }
        }
    }

    let mut shown = 0;
    for c in celebrations.iter().filter(|c| keep(args.view.role, c)) {
        shown += 1;
        let role = if c.primary {
            "principale"
        } else {
            "secondaire"
        };
        let _ = writeln!(out, "\n{role}");
        if provider.is_some() {
            match label(provider.as_ref(), c, year)? {
                Some(text) => {
                    let _ = writeln!(out, "  libellé    : {}", text.label);
                    if let Some(annotation) = text.annotation {
                        let _ = writeln!(out, "  annotation : {annotation}");
                    }
                }
                None => out.push_str("  libellé    : (libellé absent)\n"),
            }
        }
        let _ = writeln!(out, "  statut     : {:?}", c.feast.disposition());
        let _ = writeln!(out, "  nature     : {}", name(c.feast.nature()));
        let _ = writeln!(out, "  rang       : {}", name(c.feast.precedence()));
        let _ = writeln!(out, "  couleur    : {}", name(c.feast.color()));
        if c.feast.has_vigil_mass() {
            out.push_str("  messe de la veille : oui\n");
        }
    }
    if shown == 0 && date.is_some() {
        out.push_str(if celebrations.is_empty() {
            "\naucune célébration\n"
        } else {
            "\naucune célébration pour ce filtre\n"
        });
    }
    if entry.has_vesperae_i() {
        out.push_str("\nsoir : premières vêpres du lendemain\n");
    }
    if entry.has_vigilia() {
        out.push_str("\nsoir : vigile du lendemain\n");
    }

    if args.raw {
        let _ = writeln!(
            out,
            "\nbrut\n  compat_id={}\n  year={year} doy={doy}\n  primary_index={} \
             secondary_offset={} secondary_count={} occurrence_flags={:#04x} liturgical_week={}",
            artifacts::format_compat_id(artifacts::compat_id_of(&loaded.header)),
            entry.primary_index,
            entry.secondary_offset,
            entry.secondary_count,
            entry.occurrence_flags,
            entry.liturgical_week,
        );
        for c in celebrations.iter().filter(|c| keep(args.view.role, c)) {
            let _ = writeln!(
                out,
                "  registry_index={} feast_id={:#06x} flags={:#06x}",
                c.registry_index, c.feast.feast_id, c.feast.flags
            );
        }
    }
    Ok(out)
}

fn run_list(args: &ListArgs) -> Result<String, Failure> {
    let (from, to) = match (args.year, args.from, args.to) {
        (Some(year), None, None) => (
            Date {
                year,
                month: 1,
                day: 1,
            },
            Date {
                year,
                month: 12,
                day: 31,
            },
        ),
        (None, Some(from), Some(to)) => (from, to),
        _ => {
            return Err(Failure::Usage(
                "indiquez une année, ou --from avec --to".to_owned(),
            ));
        }
    };
    if from > to {
        return Err(Failure::Usage(format!(
            "période inversée : {from} est après {to}"
        )));
    }
    let selection = select(&args.source, args.view)?;
    let loaded = load(&selection)?;
    let provider = loaded.provider()?;
    // Les deux bornes sont contrôlées avant toute sortie : aucune troncature.
    loaded.check_year(from.year)?;
    loaded.check_year(to.year)?;

    let mut out = String::new();
    if args.view.format == Format::Tsv {
        out.push_str(TSV_HEADER);
    }
    let mut celebrations = Vec::new();
    for year in from.year..=to.year {
        for doy in 0..=365 {
            let Some(date) = Date::from_position(year, doy) else {
                continue;
            };
            if date < from || date > to {
                continue;
            }
            let entry = read_slot(&loaded.kald, year, doy, &mut celebrations)?;
            if args.view.format != Format::Text {
                let date = Some(date);
                push_rows(
                    &mut out,
                    args.view,
                    provider.as_ref(),
                    &Slot { year, date, entry },
                    &celebrations,
                )?;
                continue;
            }
            for c in celebrations.iter().filter(|c| keep(args.view.role, c)) {
                let text = match (&provider, label(provider.as_ref(), c, year)?) {
                    (_, Some(text)) => text.label.to_owned(),
                    (Some(_), None) => "(libellé absent)".to_owned(),
                    (None, None) => format!("[{:#06x}]", c.feast.feast_id),
                };
                let _ = writeln!(
                    out,
                    "{date}  {}  {text}  ({}, {}, {:?})",
                    if c.primary {
                        "principale"
                    } else {
                        "secondaire"
                    },
                    name(c.feast.nature()),
                    name(c.feast.color()),
                    c.feast.disposition(),
                );
            }
        }
    }
    Ok(out)
}
