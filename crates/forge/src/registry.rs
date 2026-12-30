use crate::feriae::FeriaCatalogue;
use std::collections::BTreeMap;

// ---------------------------------------------------------------------------
// Enums sémantiques — INV-FORGE-DERIVE : PartialOrd + Ord requis
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Nature {
    Sollemnitas,
    Festum,
    Dominica,
    Memoria,
    Commemoratio,
    Feria,
}

/// Couleur liturgique : exactement les six valeurs représentables dans le Core
/// (domaine YAML fermé, noms latins en minuscules).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Color {
    Albus,
    Rubeus,
    Viridis,
    Violaceus,
    Rosaceus,
    Niger,
}

/// Classe liturgique du sujet de la fête — ADR-012.
///
/// Axe orthogonal à la préséance. Utilisé exclusivement par la Forge (AOT)
/// pour calculer le `sort_weight` de `ResolutionKey`.
/// L'Engine ignore ce champ — il consomme un output déjà résolu.
///
/// Encodage : dominus=0, virgo=1, sanctus=2, proprium=3.
/// Valeur plus faible = priorité plus haute à rang de préséance égal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiturgicalClass {
    Dominus = 0,  // Fêtes du Seigneur
    Virgo = 1,    // Fêtes de la Vierge Marie
    Sanctus = 2,  // Fêtes des Saints
    Proprium = 3, // Propres locaux (patron, titulaire, dédicace)
}

// ---------------------------------------------------------------------------
// Ancres — ensembles fermés (contrat §4.3 et §4.5)
// ---------------------------------------------------------------------------

/// Ancre d'une temporalité mobile, après desucrage de `pentecostes`.
///
/// `tempus_ordinarium` n'en fait pas partie : c'est la voie ordinale
/// ([`Temporality::Ordinal`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MobileAnchor {
    Pascha,
    Adventus,
    Nativitas,
    Epiphania,
    EpiphaniaDominica,
}

impl MobileAnchor {
    /// Clé de l'ancre dans l'`AnchorTable`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Pascha => "pascha",
            Self::Adventus => "adventus",
            Self::Nativitas => "nativitas",
            Self::Epiphania => "epiphania",
            Self::EpiphaniaDominica => "epiphania_dominica",
        }
    }
}

/// Ancre primitive d'une cible de transfert, après desucrage de
/// `pentecostes`. Domaine distinct de [`MobileAnchor`] :
/// `epiphania_dominica` n'y figure pas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransferAnchor {
    Pascha,
    Adventus,
    Nativitas,
    Epiphania,
}

impl TransferAnchor {
    /// Clé de l'ancre dans l'`AnchorTable`.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Pascha => "pascha",
            Self::Adventus => "adventus",
            Self::Nativitas => "nativitas",
            Self::Epiphania => "epiphania",
        }
    }
}

// ---------------------------------------------------------------------------
// SundayOrdinal — domaine fermé 2..=34
// ---------------------------------------------------------------------------

/// Ordinal d'un dimanche du Temps Ordinaire. Le dimanche I n'existe pas (le
/// Baptême du Seigneur occupe cette place) : une valeur hors `2..=34` n'est
/// pas représentable.
///
/// Voie publique de résolution d'un dimanche ordinal :
///
/// ```
/// use liturgical_calendar_forge::canonicalization::resolve_tempus_ordinarium_dispatch;
/// use liturgical_calendar_forge::registry::SundayOrdinal;
///
/// assert!(SundayOrdinal::new(1).is_none());
/// assert!(SundayOrdinal::new(35).is_none());
/// let last = SundayOrdinal::new(34).unwrap();
/// assert_eq!(resolve_tempus_ordinarium_dispatch(2026, 11, 333, last), 326);
/// ```
///
/// Aucun `u8` n'y entre :
///
/// ```compile_fail
/// use liturgical_calendar_forge::canonicalization::resolve_tempus_ordinarium_dispatch;
/// resolve_tempus_ordinarium_dispatch(2026, 11, 333, 1u8);
/// ```
///
/// La valeur ne se construit pas sans contrôle :
///
/// ```compile_fail
/// use liturgical_calendar_forge::registry::SundayOrdinal;
/// let _ = SundayOrdinal(1);
/// ```
///
/// La formule du Segment II n'est exportée ni à la racine ni par son module :
///
/// ```compile_fail
/// use liturgical_calendar_forge::resolve_tempus_ordinarium;
/// ```
///
/// ```compile_fail
/// use liturgical_calendar_forge::canonicalization::resolve_tempus_ordinarium;
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SundayOrdinal(u8);

impl SundayOrdinal {
    pub const MIN: u8 = 2;
    pub const MAX: u8 = 34;

    /// `None` hors de `MIN..=MAX`.
    pub const fn new(value: u8) -> Option<Self> {
        if value >= Self::MIN && value <= Self::MAX {
            Some(Self(value))
        } else {
            None
        }
    }

    pub const fn get(self) -> u8 {
        self.0
    }
}

// ---------------------------------------------------------------------------
// Temporality — exclusif (un seul bloc YAML)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Temporality {
    /// Fête à date fixe : mois + jour (pseudo-DOY calculé à la canonicalisation)
    Fixed { month: u8, day: u8 },
    /// Fête mobile relative à une ancre (post-desucrage pentecostes)
    Mobile { anchor: MobileAnchor, offset: i32 },
    /// Fête de Tempus Ordinarium
    Ordinal { ordinal: SundayOrdinal },
}

// ---------------------------------------------------------------------------
// TransferTarget — cible d'un transfert en cas de collision
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferTarget {
    /// Décalage avant fixe (≥ 1 jours)
    Offset(i32),
    /// Date fixe absolue
    Date { month: u8, day: u8 },
    /// Cible mobile (ancre primitive uniquement, offset signé admis)
    Mobile { anchor: TransferAnchor, offset: i32 },
}

// ---------------------------------------------------------------------------
// TransferDef — une règle de transfert
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferDef {
    /// Slug de la fête avec laquelle la collision est déclarée
    pub collides: Vec<String>,
    pub target: TransferTarget,
}

// ---------------------------------------------------------------------------
// MemorialCoincidencePolicy
// ---------------------------------------------------------------------------

/// Politique de coïncidence d'une mémoire avec une autre mémoire obligatoire.
/// Consommée par l'élection (AOT), jamais sérialisée.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MemorialCoincidencePolicy {
    /// `ambae_ad_libitum` : les deux mémoires deviennent facultatives.
    BothOptional,
    /// `praecedentia_ordinaria` : résolution ordinaire. Déclarée, elle
    /// neutralise une politique héritée.
    #[default]
    DefaultPrecedence,
}

// ---------------------------------------------------------------------------
// FeastHistoryEntry — une tranche temporelle d'un feast
// ---------------------------------------------------------------------------

/// Correspondance avec `FeastVersionDef` du schème v1.7.0.
///
/// La temporalité est portée par chaque tranche (elle peut évoluer
/// historiquement). Le registre effectif
/// (`effective::build_effective_registry`) garantit `Some` sur chaque segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeastHistoryEntry {
    pub from: u16,
    pub to: u16,
    pub temporality: Option<Temporality>,
    pub precedence: Option<u8>,
    pub nature: Option<Nature>,
    pub color: Option<Color>,
    pub has_vigil_mass: bool,
    /// Règles de transfert propres à cette tranche temporelle (vide si absent dans le YAML)
    pub transfers: Vec<TransferDef>,
    /// Spécificité de la source effective de la tranche — 3ᵉ
    /// critère de résolution après `precedence` et `class`, et critère de
    /// V7b. Plus grand = plus spécifique.
    ///
    /// Position, dans la chaîne de composition de l'époque du segment
    /// (`generale` = 0), de la source active la plus spécifique. Valeur
    /// **relative au couple cible/année**, jamais une donnée d'identité.
    pub specificity: usize,
    /// Politique effective du segment ; absente de toute la chaîne =
    /// `DefaultPrecedence`.
    pub memorial_coincidence_policy: MemorialCoincidencePolicy,
}

// ---------------------------------------------------------------------------
// FeastDef — fête canonique après parsing + validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeastDef {
    pub slug: String,
    /// Classe liturgique du sujet — ADR-012. Propriété identitaire, non historisée.
    /// Obligatoire pour toute fête active dans une année résolue.
    pub class: Option<LiturgicalClass>,
    pub history: Vec<FeastHistoryEntry>,
}

impl FeastDef {
    /// Retourne la tranche `history[]` active pour l'année `year`.
    /// `None` si aucune entrée ne couvre l'année (fête hors plage ou future).
    pub fn active_version_for(&self, year: u16) -> Option<&FeastHistoryEntry> {
        self.history.iter().find(|e| year >= e.from && year <= e.to)
    }
}

// ---------------------------------------------------------------------------
// FeastRegistry — INV-FORGE-2 : BTreeMap, pas de HashMap
// ---------------------------------------------------------------------------

#[derive(Debug, PartialEq, Eq)]
pub struct FeastRegistry {
    /// slug → FeastDef, ordre lexicographique garanti
    pub(crate) feasts: BTreeMap<String, FeastDef>,
    /// Slugs retirés de la cible par `exclude` (ADR-016), sur tout ou partie
    /// du domaine, avec les intervalles d'absence dus à l'exclusion. La
    /// projection i18n en a besoin pour ne traiter leurs dictionnaires hérités
    /// ni comme orphelins, ni comme jamais actifs.
    pub(crate) excluded: BTreeMap<String, Vec<(u16, u16)>>,
    /// Catalogue fériel typé (ADR-014) : identités, libellés et projection
    /// calendaire, sans `FeastDef`.
    pub(crate) ferial: FeriaCatalogue,
}

impl FeastRegistry {
    pub fn new() -> Self {
        Self {
            feasts: BTreeMap::new(),
            excluded: BTreeMap::new(),
            ferial: FeriaCatalogue::default(),
        }
    }

    /// Insère ou remplace (slug = clé)
    pub fn insert(&mut self, def: FeastDef) {
        self.feasts.insert(def.slug.clone(), def);
    }

    pub fn contains(&self, slug: &str) -> bool {
        self.feasts.contains_key(slug)
    }

    pub fn get(&self, slug: &str) -> Option<&FeastDef> {
        self.feasts.get(slug)
    }

    /// Itération en ordre lexicographique de slug (BTreeMap garanti)
    pub fn iter(&self) -> impl Iterator<Item = &FeastDef> {
        self.feasts.values()
    }

    pub fn len(&self) -> usize {
        self.feasts.len()
    }
    pub fn is_empty(&self) -> bool {
        self.feasts.is_empty()
    }
}

impl Default for FeastRegistry {
    fn default() -> Self {
        Self::new()
    }
}
