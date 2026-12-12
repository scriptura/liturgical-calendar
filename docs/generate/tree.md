# Structure du Projet

**Généré le:** 2026-12-12 20:03:01

## Racine du Workspace

```text
/liturgical-calendar
├── crates
│   ├── core
│   │   ├── benches
│   │   │   └── core_bench.rs
│   │   ├── src
│   │   │   ├── entry.rs
│   │   │   ├── ffi.rs
│   │   │   ├── header.rs
│   │   │   ├── lib.rs
│   │   │   ├── lits_provider.rs
│   │   │   └── types.rs
│   │   ├── Cargo.toml
│   │   ├── README.md
│   │   └── cbindgen.toml
│   ├── forge
│   │   ├── src
│   │   │   ├── bin
│   │   │   │   └── kal_read.rs
│   │   │   ├── resolution
│   │   │   │   └── tests
│   │   │   │       └── lot3d
│   │   │   │           └── p2.rs
│   │   │   ├── artifacts.rs
│   │   │   ├── canonicalization.rs
│   │   │   ├── composition.rs
│   │   │   ├── effective.rs
│   │   │   ├── error.rs
│   │   │   ├── i18n.rs
│   │   │   ├── i18n_lot4_tests.rs
│   │   │   ├── identity.rs
│   │   │   ├── ingestion.rs
│   │   │   ├── lib.rs
│   │   │   ├── lits_writer.rs
│   │   │   ├── lock.rs
│   │   │   ├── main.rs
│   │   │   ├── materialization.rs
│   │   │   ├── packing.rs
│   │   │   ├── parsing.rs
│   │   │   ├── registry.rs
│   │   │   ├── resolution.rs
│   │   │   └── variant_lock.rs
│   │   ├── tests
│   │   │   ├── fixtures
│   │   │   │   └── lot3d_rite
│   │   │   │       ├── conferentiarum
│   │   │   │       │   └── galliae
│   │   │   │       │       └── temporale
│   │   │   │       │           ├── in_epiphania_domini.yaml
│   │   │   │       │           └── sanctissimi_corporis_et_sanguinis_christi.yaml
│   │   │   │       └── generale
│   │   │   │           ├── sanctorale
│   │   │   │           │   ├── 01
│   │   │   │           │   │   ├── ioannis_bosco.yaml
│   │   │   │           │   │   └── sanctissimi_nominis_iesu.yaml
│   │   │   │           │   └── 06
│   │   │   │           │       └── in_nativitate_ioannis_baptistae.yaml
│   │   │   │           └── temporale
│   │   │   │               ├── dominica_ii_post_nativitatem.yaml
│   │   │   │               ├── dominica_iv_per_annum.yaml
│   │   │   │               ├── in_epiphania_domini.yaml
│   │   │   │               ├── sacratissimi_cordis_iesu.yaml
│   │   │   │               └── sanctissimi_corporis_et_sanguinis_christi.yaml
│   │   │   ├── cli_emit.rs
│   │   │   ├── cli_lot0.rs
│   │   │   ├── cli_lot5.rs
│   │   │   ├── composition_lot1.rs
│   │   │   ├── conformity_2025.rs
│   │   │   ├── effective_lot2.rs
│   │   │   ├── full_range.rs
│   │   │   ├── i18n_lot4.rs
│   │   │   ├── identity_lot3.rs
│   │   │   ├── input_validation.rs
│   │   │   ├── kal_read_integration.rs
│   │   │   ├── resolution_lot3.rs
│   │   │   ├── secondary_order.rs
│   │   │   └── timeline_civil_days.rs
│   │   ├── Cargo.toml
│   │   └── README.md
│   └── liturgical-calendar
│       ├── src
│       │   └── lib.rs
│       ├── Cargo.toml
│       └── README.md
├── scripts
│   ├── apply_translations.py
│   ├── extract_labels_for_translation.py
│   ├── generate_lits_skeletons.py
│   ├── refine_latin_labels.py
│   └── tree.sh
├── Cargo.lock
├── Cargo.toml
├── README.md
└── rust-toolchain.toml

25 directories, 69 files
```

## Documentation du projet

```text
/liturgical-calendar/docs
├── architecture
│   └── adr
│       ├── ADR-000-binary-validation-and-integrity-strategy.md
│       ├── ADR-001-doy-resolution-season-independence.md
│       ├── ADR-002-transfers-structural-prohibition.md
│       ├── ADR-003-ordinal-field-separation.md
│       ├── ADR-004-support-for-retrograde-transfers-and-extension-of-canonicalization.md
│       ├── ADR-005-scopes-versus-flags-for-regional-variants.md
│       ├── ADR-006-binary-layout-and-vesperal-projection.md
│       ├── ADR-007-slug-neutrality.md
│       ├── ADR-008-tempus-ordinarium-segment-i-resolution.md
│       ├── ADR-009-encoding-of-operational-liturgical-phases.md
│       ├── ADR-010-Boundary-Normalization.md
│       ├── ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md
│       └── ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md
├── contracts
│   └── liturgical-scheme.md
├── generate
│   └── tree.md
├── guides
│   └── getting-started.md
├── notes
│   ├── i18n-yaml.md
│   ├── lits-layout-mutation.md
│   ├── note-arch-001-corpus-temporal-scope.md
│   ├── note-ops-001-feast-registry-lock-rename-risk.md
│   └── pivot-v1-v2.md
├── post-mortem
│   ├── country-ranking-dead-end-fix.md
│   └── declarative-yaml-migration.md
├── resources
│   ├── DECRETUM
│   │   ├── Beatæ Mariæ Virginis Ecclesiæ Matris.pdf
│   │   ├── Beatæ Mariæ Virginis de Guadalupe.pdf
│   │   ├── Beatæ Mariæ Virginis de Loreto.pdf
│   │   ├── Cyprian-Michael-Iwene-Tansi-beatification.pdf
│   │   ├── Domnicae III per anum, parole de Dieu.pdf
│   │   ├── Faustinæ-Kowalska.pdf
│   │   ├── Gregorii-Narecensis-Ioannis-De-Avila-et-Hildegardis-Bingensis.pdf
│   │   ├── Guadalupe.pdf
│   │   ├── Ioannes XXIII et Ioannes Paulus II.pdf
│   │   ├── Jean XXIII et Jean-Paul II.pdf
│   │   ├── Loreto.pdf
│   │   ├── Marcellin Champagnat.pdf
│   │   ├── Mariam-Magdalenam-comment.pdf
│   │   ├── Mariam-Magdalenam.pdf
│   │   ├── Marthæ-Mariae-et-Lazari.pdf
│   │   ├── Memoriæ Obligatoriæ Immaculati Cordis Beatæ Mariæ Virginis.pdf
│   │   ├── Newman-comment.pdf
│   │   ├── Newman.pdf
│   │   ├── Pauli VI.pdf
│   │   ├── Presentazione del nuovo Messale Romano 2002.pdf
│   │   ├── Teresa di Calcutta.pdf
│   │   ├── ireneo.pdf
│   │   ├── motu-proprio-aperuit-illis-fr.pdf
│   │   └── olm-additiones.pdf
│   ├── Calendarium Romanum (1969).pdf
│   ├── Notitiae-597-NS-005-2020-pp-248-249-transfert-from-june-24-to-june-23-2022.pdf
│   ├── Notitiae-597-NS-005-2020.pdf
│   ├── Table-des-preseances-des-jours-liturgiques.md
│   ├── hollidays-were-modified-after-1969.md
│   └── latin_missal2002.pdf
└── specifications
    ├── architecture-document-liturgical-compilation-pipeline-(AOT).md
    ├── domain-model-arbitrations-v0.7.md
    ├── forge-roadmap-v0.1.md
    ├── segments-separation-kald.md
    ├── specification.md
    ├── wrapper-flutter-specification.md
    └── wrapper-wasm-secification.md

11 directories, 60 files
```

