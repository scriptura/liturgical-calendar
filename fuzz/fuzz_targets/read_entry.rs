#![no_main]
//! Cible fuzz : `kal_read_entry` et `kal_read_feast` (KALD v7).
//!
//! Invariants : aucun panic ni accès hors bornes, y compris sur un tampon
//! jamais validé ; sur un en-tête accepté, tout slot couvert est lisible, tout
//! autre est refusé, et le registre est borné par `registry_count`.

mod common;

use libfuzzer_sys::fuzz_target;
use liturgical_calendar_core::{
    entry::{FeastEntry, TimelineEntry},
    ffi::{KAL_ERR_INDEX_OOB, kal_read_entry, kal_read_feast, kal_validate_header},
};
use std::mem::MaybeUninit;

fuzz_target!(|data: &[u8]| {
    let mut input = common::Input(data);
    let (year, doy, index) = (input.u16(), input.u16(), input.u16());
    let buf = common::kald(&mut input);

    let mut entry = TimelineEntry::zeroed();
    let mut feast = FeastEntry::zeroed();
    let rc = unsafe { kal_read_entry(buf.as_ptr(), buf.len(), year, doy, &mut entry) };
    let rc_feast = unsafe { kal_read_feast(buf.as_ptr(), buf.len(), index, &mut feast) };

    let mut header = MaybeUninit::uninit();
    if unsafe { kal_validate_header(buf.as_ptr(), buf.len(), header.as_mut_ptr()) } != 0 {
        return;
    }
    let h = unsafe { header.assume_init() };

    let covered = doy <= 365 && year >= h.epoch && year < h.epoch.saturating_add(h.range);
    assert_eq!(rc, if covered { 0 } else { KAL_ERR_INDEX_OOB });

    let known = index != 0 && u32::from(index) <= h.registry_count;
    assert_eq!(rc_feast, if known { 0 } else { KAL_ERR_INDEX_OOB });
});
