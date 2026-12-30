//! Engine de lecture du format binaire `.kald` v8 — `no_std`, `no_alloc`.
//!
//! Surface FFI : [`kal_validate_header`], [`kal_validate_header_fast`],
//! [`kal_read_entry`], [`kal_read_feast`], [`kal_read_secondary`],
//! [`kal_scan_flags`], [`kal_open_pair`], [`kal_lits_get`].
//!
//! [`kal_scan_flags`] parcourt la Timeline sur une plage d'années et sélectionne
//! les slots dont la célébration primaire vérifie
//! `FeastEntry.flags & flag_mask == flag_value`. Elle valide le header sans
//! vérifier le SHA-256.

#![cfg_attr(not(test), no_std)]
#![warn(missing_docs)]

/// Structures `FeastEntry`, `TimelineEntry` et constantes de layout.
pub mod entry;
/// Interface C-ABI : fonctions FFI et codes de retour.
pub mod ffi;
/// Structure `Header` v8 et validation du fichier `.kald`.
pub mod header;
/// Projecteur zero-copy sur un buffer `.lits`.
pub mod lits_provider;
/// Types de domaine canoniques : `Precedence`, `Nature`, `Color`,
/// `Disposition`, `LiturgicalPeriod`.
pub mod types;

// ── Types principaux ─────────────────────────────────────────────────────────

pub use entry::{FeastEntry, TimelineEntry};
pub use header::Header;
pub use lits_provider::KalLitsHandle;
pub use types::{Color, Disposition, DomainError, LiturgicalPeriod, Nature, Precedence};

// ── Surface FFI ──────────────────────────────────────────────────────────────

pub use ffi::{
    kal_lits_get, kal_open_pair, kal_read_entry, kal_read_feast, kal_read_secondary,
    kal_scan_flags, kal_validate_header, kal_validate_header_fast,
};

// ── Codes de retour — ABI C ──────────────────────────────────────────────────

pub use ffi::{
    KAL_ENGINE_OK, KAL_ERR_BUF_TOO_SMALL, KAL_ERR_CHECKSUM, KAL_ERR_FILE_SIZE, KAL_ERR_INDEX_OOB,
    KAL_ERR_MAGIC, KAL_ERR_NULL_PTR, KAL_ERR_POOL_OOB, KAL_ERR_RESERVED, KAL_ERR_RITE,
    KAL_ERR_SCHEMA, KAL_ERR_VERSION,
};

pub use ffi::{
    KAL_ERR_COMPAT_MISMATCH, KAL_ERR_LITS_BUF_TOO_SMALL, KAL_ERR_LITS_CHECKSUM,
    KAL_ERR_LITS_CONTENT, KAL_ERR_LITS_LAYOUT, KAL_ERR_LITS_MAGIC, KAL_ERR_LITS_VERSION,
    KAL_LITS_ABSENT,
};
