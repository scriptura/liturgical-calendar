#![no_main]
//! Cible fuzz : `kal_open_pair` puis `kal_lits_get` (couple KALD v7 / LITS v2).
//!
//! Invariants : un échec laisse la poignée fermée (`KAL_ERR_NULL_PTR`, jamais
//! « absent ») ; un succès implique `compat_id` == checksum du `.kald`.

mod common;

use libfuzzer_sys::fuzz_target;
use liturgical_calendar_core::{
    ffi::{KAL_ERR_NULL_PTR, KAL_LITS_ABSENT, kal_lits_get, kal_open_pair},
    lits_provider::KalLitsHandle,
};
use std::ptr::{null, null_mut};

fuzz_target!(|data: &[u8]| {
    let mut input = common::Input(data);
    let (feast_id, year) = (input.u16(), input.u16());
    let foreign = input.u8() & 7 == 0;
    let kald = common::kald(&mut input);
    // Par défaut le `.lits` désigne ce `.kald` ; sinon le couple est étranger.
    let compat = kald.get(64..96).filter(|_| !foreign);
    let lits = common::lits(&mut input, compat);

    let mut handle = KalLitsHandle::CLOSED;
    let rc = unsafe {
        kal_open_pair(
            kald.as_ptr(),
            kald.len(),
            lits.as_ptr(),
            lits.len(),
            null_mut(),
            &mut handle,
        )
    };

    let (mut label, mut label_len) = (null(), 0usize);
    let read = unsafe {
        kal_lits_get(
            &handle,
            feast_id,
            year,
            &mut label,
            &mut label_len,
            null_mut(),
            null_mut(),
        )
    };

    if rc == 0 {
        assert_eq!(lits[24..56], kald[64..96]);
        assert!(read == 0 || read == KAL_LITS_ABSENT);
        let expected = common::linear_lookup(&lits, feast_id, year).map(|(l, _)| l);
        let got = (read == 0).then(|| unsafe { std::slice::from_raw_parts(label, label_len) });
        assert_eq!(got, expected);
    } else {
        assert_eq!(read, KAL_ERR_NULL_PTR);
        assert!(label.is_null() && label_len == 0);
    }
});
