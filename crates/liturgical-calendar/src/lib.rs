//! Façade du calendrier liturgique catholique (Novus Ordo).
//!
//! Ce crate est le point d'entrée des utilisateurs Rust. Il ré-exporte, sans
//! logique propre, une partie de la surface publique de
//! [`liturgical-calendar-core`](https://docs.rs/liturgical-calendar-core) :
//!
//! - validation et lecture : [`kal_validate_header`], [`kal_read_entry`],
//!   [`kal_read_feast`], [`kal_read_secondary`] ;
//! - structures : [`Header`], [`TimelineEntry`], [`FeastEntry`] ;
//! - types de domaine : [`Precedence`], [`Nature`], [`Color`],
//!   [`LiturgicalPeriod`], [`DomainError`] ;
//! - codes de retour : [`KAL_ENGINE_OK`] et les constantes `KAL_ERR_*` listées
//!   ci-dessous (la liste complète, dont `KAL_ERR_RITE` et les codes `.lits`,
//!   est celle de `liturgical-calendar-core`) ;
//! - labels i18n : [`lits_provider`].
//!
//! `kal_scan_flags` et `kal_validate_header_fast` ne sont pas ré-exportées :
//! elles s'appellent depuis `liturgical-calendar-core`.
//!
//! # Plage temporelle
//!
//! La façade ne fixe aucune plage d'années. Les limites sont celles de
//! l'artefact `.kald` chargé : les champs `epoch` et `range` de son [`Header`]
//! couvrent les années `epoch..epoch + range`. Hors de cette plage,
//! [`kal_read_entry`] retourne [`KAL_ERR_INDEX_OOB`].
//!
//! # Accès à une entrée
//!
//! ```rust,no_run
//! use liturgical_calendar::{
//!     kal_read_entry, kal_read_feast,
//!     TimelineEntry, FeastEntry, KAL_ENGINE_OK,
//! };
//!
//! let kald: Vec<u8> = std::fs::read("romanus_generale.kald").unwrap();
//! let mut entry = TimelineEntry::zeroed();
//!
//! let rc = unsafe { kal_read_entry(kald.as_ptr(), kald.len(), 2025, 109, &mut entry) };
//! assert_eq!(rc, KAL_ENGINE_OK);
//!
//! if !entry.is_padding() {
//!     // Résolution des invariants de la fête via le Feast Registry.
//!     let mut feast = FeastEntry::zeroed();
//!     let rc2 = unsafe {
//!         kal_read_feast(kald.as_ptr(), kald.len(), entry.primary_index, &mut feast)
//!     };
//!     assert_eq!(rc2, KAL_ENGINE_OK);
//!
//!     let nature     = feast.nature().unwrap();
//!     let precedence = feast.precedence().unwrap();
//!     let color      = feast.color().unwrap();
//!     let _ = (nature, precedence, color);
//! }
//! ```
//!
//! # Labels i18n
//!
//! ```rust,no_run
//! use liturgical_calendar::{
//!     kal_read_entry, kal_read_feast, TimelineEntry, FeastEntry, KAL_ENGINE_OK,
//! };
//! use liturgical_calendar::lits_provider::LitsProvider;
//!
//! let kald: Vec<u8> = std::fs::read("romanus_generale.kald").unwrap();
//! let lits: Vec<u8> = std::fs::read("romanus_generale_la.lits").unwrap();
//! let provider = LitsProvider::new(&lits).unwrap();
//!
//! let mut entry = TimelineEntry::zeroed();
//! unsafe { kal_read_entry(kald.as_ptr(), kald.len(), 2025, 109, &mut entry) };
//!
//! if !entry.is_padding() {
//!     let mut feast = FeastEntry::zeroed();
//!     unsafe { kal_read_feast(kald.as_ptr(), kald.len(), entry.primary_index, &mut feast) };
//!
//!     // Ok(None) : absence réelle ; Err : anomalie de lecture.
//!     if let Some(lits_entry) = provider.get(feast.feast_id, 2025).unwrap() {
//!         println!("{}", lits_entry.label);
//!     }
//! }
//! ```

#![cfg_attr(not(test), no_std)]
#![warn(missing_docs)]

// ── Ré-exportations ───────────────────────────────────────────────────────────

pub use liturgical_calendar_core::{
    FeastEntry,
    Header,

    // FFI — codes de retour
    KAL_ENGINE_OK,
    KAL_ERR_BUF_TOO_SMALL,
    KAL_ERR_CHECKSUM,
    KAL_ERR_FILE_SIZE,
    KAL_ERR_INDEX_OOB,
    KAL_ERR_MAGIC,
    KAL_ERR_NULL_PTR,
    KAL_ERR_POOL_OOB,
    KAL_ERR_RESERVED,
    KAL_ERR_SCHEMA,
    KAL_ERR_VERSION,

    // Structures principales
    TimelineEntry,
    // FFI — lecture
    kal_read_entry,
    kal_read_feast,
    kal_read_secondary,
    kal_validate_header,

    // Provider i18n
    lits_provider,
    // Types de domaine
    types::{Color, DomainError, LiturgicalPeriod, Nature, Precedence},
};
