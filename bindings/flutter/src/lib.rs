//! Wrapper Flutter — `liturgical-calendar-core`.
//!
//! La `cdylib` n'ajoute aucune fonction : elle exporte la C-ABI du Core, dont
//! les symboles (`#[unsafe(no_mangle)]`) viennent du `rlib` lié statiquement.
//!
//! Le `pub use` ci-dessous rend cette dépendance effective : sans référence au
//! Core, le linker pourrait ne rien embarquer.

pub use liturgical_calendar_core::ffi::{
    kal_lits_get, kal_open_pair, kal_read_entry, kal_read_feast, kal_read_secondary,
    kal_scan_flags, kal_validate_header, kal_validate_header_fast,
};
