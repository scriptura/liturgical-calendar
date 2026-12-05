pub use crate::lock::FeastRegistryLock;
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

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Color {
    Albus,
    Rubeus,
    Viridis,
    Violaceus,
    Rosaceus,
    Niger,
    Aureus,
}

/// Période liturgique (champ `season` dans history)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum LiturgicalPeriod {
    TempusOrdinarium,
    TempusAdventus,
    TempusNativitatis,
    TempusQuadragesimae,
    TriduumPaschale,
    TempusPaschale,
    /// Phase opérationnelle (Semaine Sainte)
    DiesSancti,
}

/// Classe liturgique du sujet de la fête — ADR-012.
///
/// Axe orthogonal à la préséance. Utilisé exclusivement par la Forge (AOT)
/// pour calculer le `sort_weight` de `ResolutionKey`.
/// L'Engine ignore ce champ — il consomme un output déjà résolu.
///
/// Encodage : lord=0, virgin=1, saint=2, proper=3.
/// Valeur plus faible = priorité plus haute à rang de préséance égal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LiturgicalClass {
    Lord = 0,   // Fêtes du Seigneur
    Virgin = 1, // Fêtes de la Vierge Marie
    Saint = 2,  // Fêtes des Saints
    Proper = 3, // Propres locaux (patron, titulaire, dédicace)
}

// ---------------------------------------------------------------------------
// Scope — déduit du chemin du corpus
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Scope {
    Universal,
    National(String), // code ISO-3166-1
    Diocesan(String), // identifiant diocésain
}

// ---------------------------------------------------------------------------
// Temporality — exclusif (un seul bloc YAML)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Temporality {
    /// Fête à date fixe : mois + jour (pseudo-DOY calculé à la canonicalisation)
    Fixed { month: u8, day: u8 },
    /// Fête mobile relative à une ancre (post-desucrage pentecostes)
    Mobile { anchor: String, offset: i32 },
    /// Fête de Tempus Ordinarium — ordinal ∈ [1,34]
    Ordinal { ordinal: u8 },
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
    Mobile { anchor: String, offset: i32 },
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
// FeastHistoryEntry — une tranche temporelle d'un feast
// ---------------------------------------------------------------------------

/// Correspondance avec `FeastVersionDef` du schème v1.7.0.
///
/// Lot 2 : la temporalité est portée par chaque tranche (elle peut évoluer
/// historiquement). `None` n'est admis que dans les deltas du chemin legacy ;
/// le registre effectif (`effective::build_effective_registry`) garantit
/// `Some` sur chaque segment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeastHistoryEntry {
    pub from: u16,
    pub to: u16,
    pub temporality: Option<Temporality>,
    pub precedence: Option<u8>,
    pub nature: Option<Nature>,
    pub color: Option<Color>,
    pub period: Option<LiturgicalPeriod>,
    pub has_vigil_mass: bool,
    /// Règles de transfert scoped à cette tranche temporelle (vide si absent dans le YAML)
    pub transfers: Vec<TransferDef>,
    /// Spécificité de la source effective de la tranche (Lot 3d, A5) — 3ᵉ
    /// critère de résolution après `precedence` et `class`, et critère de
    /// V7b / §3.1. Plus grand = plus spécifique.
    ///
    /// - registre effectif : position, dans la chaîne de composition de
    ///   l'époque du segment (`generale` = 0), de la source active la plus
    ///   spécifique. Valeur **relative au couple cible/année**, jamais une
    ///   donnée d'identité ;
    /// - chemin legacy : rang historique de `Scope` ([`legacy_specificity`]).
    pub specificity: usize,
}

/// Spécificité du chemin **legacy** : rang historique de `Scope`
/// (`Universal` 0, `National` 1, `Diocesan` 2). Jamais utilisée par le
/// registre effectif (D3d-4).
pub fn legacy_specificity(scope: &Scope) -> usize {
    match scope {
        Scope::Universal => 0,
        Scope::National(_) => 1,
        Scope::Diocesan(_) => 2,
    }
}

// ---------------------------------------------------------------------------
// FeastDef — fête canonique après parsing + validation
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeastDef {
    pub slug: String,
    /// Scope **legacy** (Lot 3d, D3d-3) :
    ///
    /// - `Some` : registre du chemin legacy (`parse_feast_from_yaml`) ; seule
    ///   entrée de `allocate_feast_ids` (compartiment legacy du FeastID) ;
    /// - `None` : registre effectif (`effective.rs`). Ni la résolution ni le
    ///   chemin effectif ne lisent ce champ ; la spécificité est portée par
    ///   chaque tranche (`FeastHistoryEntry::specificity`).
    pub scope: Option<Scope>,
    /// Catégorie **legacy** (0 = temporale universel, 1 = sanctorale, …).
    ///
    /// - `Some` : registre du chemin legacy (`parse_feast_from_yaml`), seule
    ///   entrée de `allocate_feast_ids` ;
    /// - `None` : registre effectif (`effective.rs`). La catégorie encodée
    ///   dans le FeastID relève exclusivement de l'univers d'identité global
    ///   du rite (`identity.rs`).
    pub category: Option<u8>,
    /// Classe liturgique du sujet — ADR-012. Propriété identitaire, non historisée.
    /// None autorisé dans les deltas (continentalia/nationalia) sans surcharge de classe.
    /// Obligatoire après merge pour toute fête active dans une année résolue.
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
}

impl FeastRegistry {
    pub fn new() -> Self {
        Self {
            feasts: BTreeMap::new(),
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

    /// Fusionne un delta dans l'entrée existante, ou insère si absente.
    ///
    /// **Chemin legacy uniquement** (`ingest_corpus*`). Le nouveau pipeline
    /// utilise `effective::build_effective_registry`.
    ///
    /// Règles de merge (ADR-012) :
    /// - `temporality` : conserve l'existante si le delta n'en a pas.
    /// - `history`     : remplace si le delta en fournit une (non-vide).
    /// - `class`       : delta prime si `Some` — None = héritage de l'universale.
    /// - `id`          : delta prime si `Some`.
    /// - `scope`       : toujours celui du delta (plus local) ; la spécificité
    ///   legacy de toutes les tranches résultantes est recalculée depuis ce
    ///   scope (comportement historique de `scope_bits`, D3d-4).
    ///
    /// Lot 2 : la temporalité legacy (bloc racine du YAML) est recopiée
    /// uniformément dans chaque tranche par `parse_feast_from_yaml`. Le merge
    /// reproduit donc l'ancienne règle en réappliquant la temporalité retenue
    /// (delta sinon existante) à toutes les tranches résultantes.
    pub fn merge(&mut self, delta: FeastDef) {
        match self.feasts.get_mut(&delta.slug) {
            None => {
                // Nouvelle fête propre à ce scope — insertion directe.
                self.feasts.insert(delta.slug.clone(), delta);
            }
            Some(existing) => {
                let legacy_temporality =
                    |h: &[FeastHistoryEntry]| h.iter().find_map(|e| e.temporality.clone());
                let temporality = legacy_temporality(&delta.history)
                    .or_else(|| legacy_temporality(&existing.history));
                if !delta.history.is_empty() {
                    existing.history = delta.history;
                }
                for entry in &mut existing.history {
                    entry.temporality = temporality.clone();
                }
                if delta.class.is_some() {
                    existing.class = delta.class;
                }
                let specificity = delta.scope.as_ref().map_or(0, legacy_specificity);
                for entry in &mut existing.history {
                    entry.specificity = specificity;
                }
                existing.scope = delta.scope;
            }
        }
    }
}

impl Default for FeastRegistry {
    fn default() -> Self {
        Self::new()
    }
}
