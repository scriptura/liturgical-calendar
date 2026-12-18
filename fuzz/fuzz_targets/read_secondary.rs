#![no_main]
//! Cible fuzz : `kal_read_secondary` (KALD v7).
//!
//! Invariants : aucun panic ni accès hors bornes ; la sortie n'est écrite que
//! dans la limite de `capacity` ; sur un en-tête accepté, la lecture réussit si
//! et seulement si la tranche demandée tient dans le Secondary Pool.

mod common;

use libfuzzer_sys::fuzz_target;
use liturgical_calendar_core::ffi::{
    KAL_ERR_BUF_TOO_SMALL, KAL_ERR_POOL_OOB, kal_read_secondary, kal_validate_header,
};
use std::mem::MaybeUninit;

fuzz_target!(|data: &[u8]| {
    let mut input = common::Input(data);
    let (offset, count, capacity) = (input.u16(), input.u8(), input.u8());
    let buf = common::kald(&mut input);

    // Allocation à la taille exacte : ASan détecte tout dépassement.
    let mut ids = vec![0u16; usize::from(capacity)];
    let rc = unsafe {
        kal_read_secondary(
            buf.as_ptr(),
            buf.len(),
            offset,
            count,
            ids.as_mut_ptr(),
            capacity,
        )
    };

    let mut header = MaybeUninit::uninit();
    if unsafe { kal_validate_header(buf.as_ptr(), buf.len(), header.as_mut_ptr()) } != 0 {
        return;
    }
    let h = unsafe { header.assume_init() };

    let expected = if count == 0 {
        0
    } else if capacity < count {
        KAL_ERR_BUF_TOO_SMALL
    } else if (u64::from(offset) + u64::from(count)) * 2 <= u64::from(h.pool_size) {
        0
    } else {
        KAL_ERR_POOL_OOB
    };
    assert_eq!(rc, expected);
});
