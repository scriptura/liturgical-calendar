#![no_main]
//! Cible fuzz : `kal_validate_header` et `kal_validate_header_fast` (KALD v7).
//!
//! Invariants : aucun panic ni accès hors bornes ; tout tampon accepté par la
//! validation complète l'est par la validation rapide ; la longueur d'un tampon
//! accepté est exactement celle que l'en-tête décrit.

mod common;

use libfuzzer_sys::fuzz_target;
use liturgical_calendar_core::ffi::{kal_validate_header, kal_validate_header_fast};
use std::mem::MaybeUninit;

fuzz_target!(|data: &[u8]| {
    let buf = common::kald(&mut common::Input(data));
    let mut header = MaybeUninit::uninit();

    let full = unsafe { kal_validate_header(buf.as_ptr(), buf.len(), header.as_mut_ptr()) };
    let fast = unsafe { kal_validate_header_fast(buf.as_ptr(), buf.len(), std::ptr::null_mut()) };

    if full == 0 {
        assert_eq!(fast, 0);
        let h = unsafe { header.assume_init() };
        let expected = 96
            + u64::from(h.registry_count) * 4
            + u64::from(h.entry_count) * 8
            + u64::from(h.pool_size);
        assert_eq!(buf.len() as u64, expected);
    } else {
        assert!((-11..0).contains(&full), "code non documenté : {full}");
    }
});
