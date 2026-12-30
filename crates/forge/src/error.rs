use std::fmt;

use crate::composition::{CompositionError, SourceId};
use crate::registry::{LiturgicalClass, Nature, TransferTarget};

// ParseError — violations détectées fichier par fichier

#[derive(Debug)]
pub enum ParseError {
    /// V6 — slug invalide (regex [a-z][a-z0-9_]*)
    InvalidSlugSyntax(String),
    /// V1 — YAML malformé ou champ inconnu (deny_unknown_fields)
    MalformedYaml(String),
    /// V1 — version != 1
    UnsupportedSchemaVersion(u32),
    /// Champ `class` absent après fusion — détecté avant le pipeline annuel.
    MissingClassAfterMerge { slug: String },
    /// Temporalité : date: ET mobile: simultanément
    AmbiguousTemporalityField { slug: String },
    /// Contrat v1 : `history: []` explicite (une clé absente est
    /// admise pour un delta de métadonnées racine, une liste vide jamais).
    EmptyFeastHistory { slug: String },
    /// V4b — offset de temporalité mobile d'amplitude > 365 jours.
    /// `offset` porte la valeur déclarée dans le YAML.
    MobileOffsetOutOfRange { slug: String, offset: i32 },
    /// V4a — anchor=tempus_ordinarium + offset présent
    OffsetOnOrdinalAnchor { slug: String },
    /// V4a — anchor=tempus_ordinarium + ordinal absent
    MissingOrdinal { slug: String },
    /// V4a — ordinal hors 2..=34
    OrdinalOutOfRange { slug: String, ordinal: u8 },
    /// V4a — `anchor` d'une temporalité mobile hors du domaine déclarable.
    /// `anchor` porte la valeur YAML.
    UnknownMobileAnchor { slug: String, anchor: String },
    /// Nom de répertoire `i18n/<locale>/` plus long que le champ `lang` de
    /// l'en-tête `.lits`. `octets` : longueur UTF-8.
    LocaleNameTooLong { locale: String, octets: usize },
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
    /// V-T8 — `collides` est une liste vide : la règle ne pourrait jamais s'appliquer
    TransferCollidesEmpty { slug: String, from: u16 },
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
    /// V-T6 — offset de transfert (direct ou mobile) d'amplitude > 365 jours.
    /// `offset` porte la valeur déclarée dans le YAML.
    TransferOffsetOutOfRange {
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
    /// D-3 — entrée d'un dictionnaire de source invalide : champ
    /// vide, entrée sans `label` ni `annotation`, `history` vide, version.
    /// `index` : position de l'entrée dans `history` (0 si sans objet).
    I18nInvalidEntry {
        source: String,
        lang: String,
        slug: String,
        index: usize,
        reason: &'static str,
    },
    /// D-1 — bornes `from`/`to` d'un historique i18n invalides ;
    /// `cause` est l'erreur de `resolve_history_bounds`.
    I18nInvalidBounds {
        source: String,
        lang: String,
        slug: String,
        cause: String,
    },
    /// D-6.1 — entrée d'une source de la composition dont le slug est
    /// absent du registre effectif de la cible.
    I18nOrphanSlug {
        source: String,
        lang: String,
        slug: String,
    },
    /// D-4 — aucun label latin résoluble dans la composition
    /// complète pour une période structurelle `[from, to]`.
    I18nNoLatinLabel { slug: String, from: u16, to: u16 },
    /// D-8 — célébration du registre effectif sans FeastID.
    I18nMissingFeastId { slug: String },
}

// RegistryError — violations de cohérence globale

#[derive(Debug)]
pub enum RegistryError {
    /// Classe liturgique inconnue (ADR-012)
    UnknownClassString(String),
    /// V5 — nature string inconnue (avec hint optionnel)
    UnknownNatureString(String),
    /// Couleur inconnue
    UnknownColorString(String),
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

/// Violation de l'invariant du 1er janvier constatée par la sonde de bord.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryAnomaly {
    /// Célébration absente du registre effectif (non déclarée ou exclue).
    Absent,
    /// Aucune entrée `history` applicable à l'année de bord.
    Inactive,
    /// L'entrée applicable n'est pas à date fixe au 1er janvier.
    NotFixedJanuary1,
    /// L'entrée applicable n'est pas une solennité.
    NotSollemnitas,
    /// Préséance trop faible (YAML au-delà de 2) : une autre célébration
    /// pourrait l'emporter.
    Outrankable,
}

#[derive(Debug)]
pub enum ForgeError {
    // ── Parsing, registre, composition ─────────────────────────────────────
    Parse(ParseError),
    Registry(RegistryError),
    /// Identité des sources et composition.
    Composition(CompositionError),
    /// Ancre non résolue lors du calcul de PreResolvedTransfers.
    UnresolvedAnchor {
        anchor: String,
    },
    Io(std::io::Error),

    // ── Registre effectif ──────────────────────────────────────────────────
    /// V-T7 — segment effectif non transférable portant une règle de
    /// transfert : `precedence` 7 à 13, ou `nature` `dominica` / `feria`.
    /// `precedence` est exprimée dans le domaine YAML (1–13).
    TransferOnNonTransferable {
        slug: String,
        from: u16,
        to: u16,
        precedence: u8,
        nature: Nature,
    },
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

    // ── Exclusions de composition (ADR-016) ────────────────────────────────
    /// `source` exclut un slug qu'aucune source moins spécifique ne fournit
    /// sur `[from, to]` pour la cible.
    OrphanExclusion {
        target: SourceId,
        source: SourceId,
        slug: String,
        from: u16,
        to: u16,
    },
    /// `source` exclut et déclare (avec un `history` actif) le même slug sur
    /// `[from, to]`.
    ExcludedSlugDeclared {
        target: SourceId,
        source: SourceId,
        slug: String,
        from: u16,
        to: u16,
    },

    // ── Résolution, matérialisation, packing ───────────────────────────────
    /// Trois mémoires obligatoires ou plus le même jour, dont une au moins en
    /// `ambae_ad_libitum` : la règle de 1998 ne couvre que deux occurrences.
    TooManyObligatoryMemorials {
        year: u16,
        doy: u16,
        slugs: Vec<String>,
    },
    /// Une date de référence de la projection des féries n'a pas exactement une
    /// occurrence en janvier dans le calendrier résolu.
    FerialAnchorInvalid {
        year: u16,
        slug: &'static str,
        doys: Vec<u16>,
    },
    /// Le catalogue fériel du rite n'a pas d'identité pour un jour férial.
    FerialIdentityMissing {
        year: u16,
        doy: u16,
        family: crate::feriae::FeriaFamily,
    },
    /// Combinaison (préséance de la principale, occurrence) absente de la table
    /// des dispositions.
    DispositionOutOfTable {
        year: u16,
        doy: u16,
        slug: String,
        primary_precedence: u8,
    },
    /// La politique de coïncidence agit sur une célébration qui n'est pas une
    /// mémoire.
    CoincidenceOnNonMemorial {
        year: u16,
        doy: u16,
        slug: String,
    },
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
    /// Conservation : un candidat de la passe 1 n'a pas exactement une issue
    /// (placement ou omission D1), ou un slug hors de l'univers des candidats
    /// figure dans le résultat (`origin_doy = u16::MAX`). `occurrences` :
    /// placements trouvés ; `omissions` : omissions D1 enregistrées.
    CelebrationCardinalityViolation {
        slug: String,
        year: u16,
        origin_doy: u16,
        occurrences: usize,
        omissions: usize,
    },
    /// Une règle de transfert applicable désigne explicitement le 29 février
    /// d'une année commune. Aucun report au 28 février ni au 1er mars.
    TransferTargetLeapDayAbsent {
        slug: String,
        year: u16,
        origin_doy: u16,
        collision_doy: u16,
        target: TransferTarget,
    },
    /// Une célébration occupe le slot 59 d'une année commune, qui n'est pas un
    /// jour : détecté après résolution, et de nouveau avant matérialisation.
    LeapSlotOccupied {
        year: u16,
        slug: String,
    },
    /// La fin du Temps de Noël se déduit de l'occurrence unique du Baptême du
    /// Seigneur dans le calendrier résolu de la cible. `doys` : positions
    /// (pseudo-DOY) des occurrences trouvées — vide si absent, plusieurs si
    /// multiple, une seule si elle sort de janvier. Aucun repli sur la borne
    /// dominicale générique.
    ChristmasEndInvalid {
        year: u16,
        slug: &'static str,
        doys: Vec<u16>,
    },
    /// La sonde de bord des vêpres ne peut pas être construite : le registre
    /// effectif de `target` viole l'invariant du 1er janvier de `year`, année
    /// qui suit la plage compilée.
    BoundaryProbeInvalid {
        target: String,
        year: u16,
        slug: &'static str,
        anomaly: BoundaryAnomaly,
    },
    /// Une règle de transfert applicable désigne un jour hors de l'année
    /// civile de la collision. `origin_doy` : date naturelle de la
    /// célébration ; `collision_doy` : jour où la règle s'applique.
    TransferDestinationOutOfYear {
        slug: String,
        year: u16,
        origin_doy: u16,
        collision_doy: u16,
        target: TransferTarget,
    },
    /// Translation demandée depuis un pseudo-DOY qui n'est pas un jour de
    /// `year` (slot 59 en année commune, ou au-delà de 365).
    InvalidDayOrigin {
        year: u16,
        doy: u16,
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

    // ── Féries ─────────────────────────────────────────────────────────────
    /// Déclaration fériale ou lexique invalide, incomplet ou incohérent.
    InvalidFeriae {
        context: String,
        reason: String,
    },

    // ── Feast Registry ─────────────────────────────────────────────────────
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
    ArtifactCompatIdMismatch {
        lits_path: std::path::PathBuf,
        lits_compat_id: [u8; 32],
        kald_compat_id: [u8; 32],
    },
    /// Un artefact écrit n'a pas pu être relu ou revalidé.
    ArtifactVerificationFailed {
        kald_path: std::path::PathBuf,
        reason: String,
    },
    /// Inventaire d'identité : aucune source du rite n'introduit ce slug
    /// (aucun `history` non vide) ; sources qui le déclarent, triées.
    IdentityWithoutIntroducer {
        slug: String,
        sources: Vec<SourceId>,
    },
    /// Slug d'un registre cible absent de la table globale des FeastID.
    MissingFeastId {
        slug: String,
    },
    /// Plus de FeastID disponibles (`65535` déjà émis).
    FeastIDExhausted,
    /// Plus de variant_id disponibles (> 65 535 cibles — cas théorique).
    VariantIDExhausted,
    /// Fichier .lock illisible ou corrompu.
    LockFileMalformed(String),
    /// Champ obligatoire absent après fusion des sources.
    MissingResolvedField {
        feast_id: u16,
        year: u16,
        doy: u16,
        field: &'static str,
    },
    /// Nom de rite hors grammaire ou de plus de 16 octets : jamais tronqué.
    InvalidRite {
        rite: String,
    },
    /// Nom de rite bien formé, mais dont le calendrier n'est pas pris en charge
    /// (seul `artifacts::SUPPORTED_RITE` l'est).
    UnsupportedRite {
        rite: String,
    },
    /// Une section dépasse la capacité d'un champ de taille du format.
    ArtifactTooLarge {
        section: &'static str,
    },
    /// Validation post-écriture `kal_validate_header` échouée.
    KaldValidationFailed {
        code: i32,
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
