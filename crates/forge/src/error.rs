use std::fmt;

use crate::composition::{CompositionError, SourceId};
use crate::registry::LiturgicalClass;

// ParseError — violations détectées fichier par fichier

#[derive(Debug)]
pub enum ParseError {
    /// V6 — slug invalide (regex [a-z][a-z0-9_]*)
    InvalidSlugSyntax(String),
    /// V1 — YAML malformé ou champ inconnu (deny_unknown_fields)
    MalformedYaml(String),
    /// V1 — version != 1
    UnsupportedSchemaVersion(u32),
    /// Champ `class` absent après merge — détecté avant le pipeline annuel.
    MissingClassAfterMerge { slug: String },
    /// Temporalité : date: ET mobile: simultanément
    AmbiguousTemporalityField { slug: String },
    /// Temporalité : ni date: ni mobile:
    MissingTemporalityField { slug: String },
    /// Lot 2 — contrat v1 : `history: []` explicite (une clé absente est
    /// admise pour un delta de métadonnées racine, une liste vide jamais).
    EmptyFeastHistory { slug: String },
    /// Lot 2 — parseur legacy : bloc racine `date`/`mobile` sans aucune
    /// tranche `history`. La temporalité étant portée par les tranches, ce
    /// delta ne peut plus être représenté ; rejet plutôt que perte silencieuse.
    LegacyTemporalityWithoutHistory { slug: String },
    /// V4a — anchor=tempus_ordinarium + offset présent
    OffsetOnOrdinalAnchor { slug: String },
    /// V4a — anchor=tempus_ordinarium + ordinal absent
    MissingOrdinal { slug: String },
    /// V4a — ordinal hors [1,34]
    OrdinalOutOfRange { slug: String, ordinal: u8 },
    /// V4a — anchor≠tempus_ordinarium + ordinal présent
    OrdinalOnNonOrdinalAnchor { slug: String, anchor: String },
    /// V-Natura-Memoria — nature=memoria + precedence ∉ {11,12}
    InvalidMemoriaPrecedence {
        slug: String,
        from: u16,
        found_precedence: u8,
    },
    /// V-Vigilia — has_vigil_mass=true + nature≠sollemnitas
    VigiliaNonSollemnitas {
        slug: String,
        from: u16,
        nature: String,
    },
    /// V3a — date invalide (mois/jour incohérent)
    InvalidDate { slug: String, month: u8, day: u8 },
    /// V-T1 — plus d'un champ parmi offset/date/mobile dans un transfer
    TransferAmbiguous { slug: String, collides: String },
    /// V-T1 — aucun champ dans un transfer
    TransferEmpty { slug: String, collides: String },
    /// V-T2 — collides référence un slug absent du registry
    UnknownCollidesTarget { slug: String, collides: String },
    /// V-T3 — collides dupliqué dans la liste transfers d'une entrée history
    TransferDuplicateCollides {
        slug: String,
        from: u16,
        collides: String,
    },
    /// V-T4 — offset direct == 0 (valeur invalide)
    TransferOffsetZero {
        slug: String,
        collides: String,
        offset: i32,
    },
    /// V-T5 — anchor mobile de transfer n'est pas une ancre primitive
    TransferMobileInvalidAnchor {
        slug: String,
        collides: String,
        anchor: String,
    },
    /// V-I1 — i18n/la/{slug}.yaml absent ou clé {from}.{field} manquante.
    /// Fatale : chaque entrée history[] doit avoir un titre latin.
    I18nMissingLatinKey {
        slug: String,
        from: u16,
        field: String,
    },
    /// V-I2 — Clé orpheline dans un dictionnaire i18n.
    I18nOrphanKey {
        slug: String,
        lang: String,
        from: u16,
        field: String,
    },
    /// V-I3 — Label i18n présent mais invalide.
    I18nInvalidLabel {
        slug: String,
        lang: String,
        from: u16,
        reason: &'static str,
    },
    /// Lot 4 (D-3) — entrée d'un dictionnaire de source invalide : champ
    /// vide, entrée sans `label` ni `annotation`, `history` vide, version.
    /// `index` : position de l'entrée dans `history` (0 si sans objet).
    I18nInvalidEntry {
        source: String,
        lang: String,
        slug: String,
        index: usize,
        reason: &'static str,
    },
    /// Lot 4 (D-1) — bornes `from`/`to` d'un historique i18n invalides ;
    /// `cause` est l'erreur de `resolve_history_bounds`.
    I18nInvalidBounds {
        source: String,
        lang: String,
        slug: String,
        cause: String,
    },
    /// Lot 4 (D-6.1) — entrée d'une source de la composition dont le slug est
    /// absent du registre effectif de la cible.
    I18nOrphanSlug {
        source: String,
        lang: String,
        slug: String,
    },
    /// Lot 4 (D-4) — aucun label latin résoluble dans la composition
    /// complète pour une période structurelle `[from, to]`.
    I18nNoLatinLabel { slug: String, from: u16, to: u16 },
    /// Lot 4 (D-8) — célébration du registre effectif sans FeastID.
    I18nMissingFeastId { slug: String },
}

// RegistryError — violations de cohérence globale

#[derive(Debug)]
pub enum RegistryError {
    /// V2-Bis — precedence > 12
    InvalidPrecedenceValue(u8),
    /// Classe liturgique inconnue (ADR-012)
    UnknownClassString(String),
    /// V5 — nature string inconnue (avec hint optionnel)
    UnknownNatureString(String),
    /// Couleur inconnue
    UnknownColorString(String),
    /// Période inconnue
    UnknownPeriodString(String),
    /// V3b — from > to, from < 1969, ou to > 2399
    InvalidTemporalRange { from: u16, to: u16 },
    /// V2d — deux entrées history actives la même année
    TemporalOverlap,
    /// Historique multi-entrées : `from` absent sur l'entrée `index`
    /// (obligatoire dès qu'il y a plusieurs entrées, comme `composition.yaml`).
    HistoryMissingFrom { slug: String, index: usize },
    /// Historique multi-entrées : `from` de l'entrée `index` non strictement
    /// supérieur au précédent (ordre du document).
    HistoryPeriodsUnordered { slug: String, index: usize },
}

// ForgeError — enveloppe top-level

#[derive(Debug)]
pub enum ForgeError {
    // ── Variants Session A ─────────────────────────────────────────────────
    Parse(ParseError),
    Registry(RegistryError),
    /// Lot 1 — identité des sources et composition.
    Composition(CompositionError),
    /// Ancre non résolue lors du calcul de PreResolvedTransfers.
    UnresolvedAnchor {
        anchor: String,
    },
    Io(std::io::Error),

    // ── Variants Lot 2 — registre effectif ─────────────────────────────────
    /// Répertoire `generale/` absent sous `corpus/<rite>/`.
    GeneraleMissing {
        path: std::path::PathBuf,
    },
    /// Deux fichiers d'une même source portent le même slug.
    DuplicateSlugInSource {
        source: SourceId,
        slug: String,
        first: std::path::PathBuf,
        second: std::path::PathBuf,
    },
    /// Slug sans `history` dans `source` alors qu'aucune source moins
    /// spécifique de la chaîne ne l'introduit (avec historique) ; `year` est
    /// la première année de composition où le défaut se manifeste.
    FeastWithoutHistory {
        source: SourceId,
        slug: String,
        year: u16,
    },
    /// Deux déclarations explicites de `class` divergentes pour un même slug.
    ClassConflict {
        slug: String,
        first_source: SourceId,
        first_class: LiturgicalClass,
        second_source: SourceId,
        second_class: LiturgicalClass,
    },
    /// La source introductrice du slug diffère selon l'époque de composition
    /// et déclare une `category` différente : la règle de première
    /// introduction ne désigne pas une valeur unique.
    CategoryConflict {
        slug: String,
        first_source: SourceId,
        first_category: u8,
        second_source: SourceId,
        second_category: u8,
    },
    /// Segment effectif actif sans temporalité après fusion.
    MissingTemporality {
        slug: String,
        from: u16,
        to: u16,
    },
    /// Segment effectif actif sans champ requis après fusion
    /// (`precedence`, `nature`, `color`).
    MissingEffectiveField {
        slug: String,
        from: u16,
        to: u16,
        field: &'static str,
    },

    // ── Variants Session B ─────────────────────────────────────────────────
    /// V7 — Deux Solennités irréconciliables sur le même slot DOY.
    SolemnityCollision {
        slug_a: String,
        slug_b: String,
        precedence: u8,
        doy: u16,
        year: u16,
    },
    /// V8 — Fête transférable sans slot libre dans [doy+1, doy+7].
    TransferFailed {
        slug: String,
        origin_doy: u16,
        blocked_at: u16,
        year: u16,
    },
    /// Lot 3d — postcondition de conservation : une célébration placée en
    /// passe 1 n'apparaît pas exactement une fois (primaire ou secondaire,
    /// à sa date naturelle ou à sa destination de transfert) dans le
    /// calendrier résolu. `occurrences` : nombre trouvé (0 = perte
    /// silencieuse, ≥ 2 = duplication). Seule exception : `Dominica` /
    /// `Feria` de précédence < 6 évincées dans `elect` (attendues à 0).
    CelebrationCardinalityViolation {
        slug: String,
        year: u16,
        origin_doy: u16,
        occurrences: usize,
    },
    /// V9 — FeastID muté entre élection et packing (corruption pipeline).
    FeastIDMutated {
        slug: String,
        expected_id: u16,
        found_id: u16,
        doy: u16,
        year: u16,
    },
    /// V10 — Padding Entry absente à doy=59 pour année non-bissextile.
    PaddingEntryMissing {
        year: u16,
        doy: u16,
    },
    /// V11 — Secondary Pool dépasse u16::MAX entrées (déduplication insuffisante).
    SecondaryPoolOverflow {
        pool_len: u32,
        max_capacity: u32,
    },
    /// V12 — secondary_count dépasse u8::MAX pour un slot DOY.
    SecondaryCountOverflow {
        doy: u16,
        year: u16,
        count: usize,
    },
    /// Passe 5 — Table finale incohérente après clôture transitive.
    ResolutionIncomplete {
        doy: u16,
        year: u16,
        detail: String,
    },

    // ── Variants Session C (v5) ────────────────────────────────────────────
    /// Feast Registry saturé — plus de 65 535 fêtes distinctes dans le corpus.
    RegistryOverflow,
    /// `feast_id` présent dans une année résolue mais absent du Feast Registry.
    /// Indique un bug dans la Pass 1 (`build_feast_registry`) : invariant normalement
    /// inviolable en production.
    FeastNotInRegistry {
        feast_id: u16,
        year: u16,
        doy: u16,
    },

    // ── Variants artefacts ─────────────────────────────────────────────────
    /// Le `.lits` existant a été produit depuis un `.kald` différent.
    ArtifactBuildIdMismatch {
        lits_path: std::path::PathBuf,
        lits_build_id: [u8; 8],
        kald_build_id: [u8; 8],
    },
    /// Le `.kald` sur disque n'a pas pu être relu pour vérification du build ID.
    ArtifactVerificationFailed {
        kald_path: std::path::PathBuf,
        reason: String,
    },
    /// Chemin legacy (`allocate_feast_ids`) : fête sans catégorie legacy,
    /// typiquement un registre effectif (`category: None`). Détecté avant
    /// toute mutation ou écriture du lock.
    LegacyCategoryMissing {
        slug: String,
    },
    /// Chemin legacy (`allocate_feast_ids`) : fête sans `scope` legacy,
    /// typiquement un registre effectif (`scope: None`). Détecté dans la même
    /// pré-passe que `LegacyCategoryMissing`, avant toute mutation ou écriture
    /// du lock.
    LegacyScopeMissing {
        slug: String,
    },
    /// Composante de FeastID hors plage (`scope > 2`, `category > 3`,
    /// séquence hors `1..=4095`) : jamais tronquée.
    FeastIdComponentOutOfRange {
        scope: u8,
        category: u8,
        sequence: u16,
    },
    /// Inventaire d'identité : `category` hors `[0, 3]`.
    InvalidFeastCategory {
        source: SourceId,
        slug: String,
        category: i64,
    },
    /// Inventaire d'identité : aucune source du rite n'introduit ce slug
    /// (aucun `history` non vide) ; sources qui le déclarent, triées.
    IdentityWithoutIntroducer {
        slug: String,
        sources: Vec<SourceId>,
    },
    /// L'ID épinglé dans le lock encode une catégorie différente de celle de
    /// l'univers d'identité. Jamais contourné par une réallocation.
    FeastIdCategoryMismatch {
        slug: String,
        lock_id: u16,
        category: u8,
    },
    /// Slug d'un registre cible absent de la table globale des FeastID.
    MissingFeastId {
        slug: String,
    },
    /// Plus d'IDs disponibles pour ce couple (scope, category).
    FeastIDExhausted {
        scope: u8,
        category: u8,
    },
    /// Plus de variant_id disponibles (> 65 535 scopes — cas théorique).
    VariantIDExhausted,
    /// Fichier .lock illisible ou corrompu.
    LockFileMalformed(String),
    /// Post-merge : champ obligatoire absent après fusion universale + override.
    MissingResolvedField {
        feast_id: u16,
        year: u16,
        doy: u16,
        field: &'static str,
    },
    /// Validation post-écriture `kal_validate_header` échouée.
    KaldValidationFailed {
        code: i32,
    },
    /// Un transfert rétrograde ou prévisionnel pointe en dehors du calendrier [0, 365].
    TargetOutOfRange {
        slug: String,
        doy: i32,
        year: u16,
    },
}

impl From<ParseError> for ForgeError {
    fn from(e: ParseError) -> Self {
        ForgeError::Parse(e)
    }
}
impl From<RegistryError> for ForgeError {
    fn from(e: RegistryError) -> Self {
        ForgeError::Registry(e)
    }
}
impl From<CompositionError> for ForgeError {
    fn from(e: CompositionError) -> Self {
        ForgeError::Composition(e)
    }
}
impl From<std::io::Error> for ForgeError {
    fn from(e: std::io::Error) -> Self {
        ForgeError::Io(e)
    }
}

impl fmt::Display for ForgeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self)
    }
}
impl std::error::Error for ForgeError {}
