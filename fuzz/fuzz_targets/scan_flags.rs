#![no_main]
//! Cible fuzz : `kal_scan_flags` (KALD v7).
//!
//! Invariants : aucun panic ni accès hors bornes ; aucune écriture au-delà de
//! `capacity` ; tout slot écrit appartient à la Timeline.

mod common;

use libfuzzer_sys::fuzz_target;
use liturgical_calendar_core::ffi::{kal_scan_flags, kal_validate_header};
use std::mem::MaybeUninit;

fuzz_target!(|data: &[u8]| {
    let mut input = common::Input(data);
    let (from, to) = (input.u16(), input.u16());
    let (mask, value) = (input.u16(), input.u16());
    let capacity = u32::from(input.u8());
    let buf = common::kald(&mut input);

    let mut out = vec![0u32; capacity as usize];
    let mut count = 0u32;
    let rc = unsafe {
        kal_scan_flags(
            buf.as_ptr(),
            buf.len(),
            from,
            to,
            mask,
            value,
            out.as_mut_ptr(),
            capacity,
            &mut count,
        )
    };

    let mut header = MaybeUninit::uninit();
    if unsafe { kal_validate_header(buf.as_ptr(), buf.len(), header.as_mut_ptr()) } != 0 {
        return;
    }
    let h = unsafe { header.assume_init() };
    if rc == 0 || count > capacity {
        assert!(count <= h.entry_count);
        let written = count.min(capacity) as usize;
        assert!(out[..written].iter().all(|&slot| slot < h.entry_count));
        assert!(out[..written].windows(2).all(|w| w[0] < w[1]));
    }
});
