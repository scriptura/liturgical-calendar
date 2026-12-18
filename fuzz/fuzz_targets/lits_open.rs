#![no_main]
//! Cible fuzz : `LitsProvider` (LITS v2).
//!
//! Invariants : la validation ne panique jamais ; après acceptation, `get` ne
//! retourne **jamais** d'erreur (une absence ne masque pas une corruption) et
//! coïncide avec une recherche linéaire de référence.

mod common;

use libfuzzer_sys::fuzz_target;
use liturgical_calendar_core::lits_provider::LitsProvider;

fuzz_target!(|data: &[u8]| {
    let mut input = common::Input(data);
    let (feast_id, year) = (input.u16(), input.u16());
    let buf = common::lits(&mut input, None);

    let provider = match LitsProvider::new(&buf) {
        Ok(p) => p,
        Err(e) => {
            assert!((-35..=-30).contains(&e.code()));
            return;
        }
    };

    // Requête arbitraire, puis les bornes de chaque entrée présente.
    let count = u32::from_le_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
    let mut queries = vec![(feast_id, year)];
    for entry in buf[common::LITS_HEADER..]
        .chunks_exact(common::LITS_STRIDE)
        .take(count.min(32))
    {
        let id = u16::from_le_bytes([entry[0], entry[1]]);
        let from = u16::from_le_bytes([entry[2], entry[3]]);
        let to = u16::from_le_bytes([entry[4], entry[5]]);
        for y in [from.wrapping_sub(1), from, to, to.wrapping_add(1)] {
            queries.push((id, y));
        }
    }

    for (id, y) in queries {
        let got = provider
            .get(id, y)
            .expect("erreur de lecture après validation");
        let got = got.map(|e| (e.label.as_bytes(), e.annotation.map(str::as_bytes)));
        assert_eq!(got, common::linear_lookup(&buf, id, y));
    }
});
