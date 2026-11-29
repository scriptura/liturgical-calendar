# Structure du Projet

**Généré le:** 2026-11-30 00:04:33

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
│   │   ├── build.rs
│   │   └── cbindgen.toml
│   ├── forge
│   │   ├── src
│   │   │   ├── bin
│   │   │   │   └── kal_read.rs
│   │   │   ├── canonicalization.rs
│   │   │   ├── error.rs
│   │   │   ├── i18n.rs
│   │   │   ├── id_alloc.rs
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
│   │   │   ├── conformity_2025.rs
│   │   │   ├── full_range.rs
│   │   │   └── kal_read_integration.rs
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
├── calendar_md.sh
└── rust-toolchain.toml

12 directories, 45 files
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
├── generate
│   └── tree.md
├── guides
│   ├── cmd-memento.md
│   ├── kal-forge-guide.md
│   └── liturgical-scheme.md
├── notes
│   ├── Epiphany-failed-YAML-contract+++.md
│   ├── i18n-yaml.md
│   ├── lits-layout-mutation.md
│   ├── note-arch-001-corpus-temporal-scope.md
│   ├── note-ops-001-feast-registry-lock-rename-risk.md
│   └── pivot-v1-v2.md
├── outputs
│   ├── calendar_1973.md
│   ├── calendar_1974.md
│   ├── calendar_1976.md
│   ├── calendar_1984.md
│   ├── calendar_1999.md
│   ├── calendar_2000.md
│   ├── calendar_2008.md
│   ├── calendar_2009.md
│   ├── calendar_2010.md
│   ├── calendar_2020.md
│   ├── calendar_2021.md
│   ├── calendar_2022.md
│   ├── calendar_2023.md
│   ├── calendar_2024.md
│   ├── calendar_2025.md
│   ├── calendar_2026.md
│   ├── calendar_2027.md
│   └── calendar_2057.md
├── post-mortem
│   ├── country-ranking-dead-end-fix.md
│   └── declarative-yaml-migration.md
├── resources
│   ├── DECRETUM
│   │   ├── PROPRES
│   │   │   ├── Beatae Mariae Virginis de Guadalupe.pdf
│   │   │   └── Cyprian-Michael-Iwene-Tansi-beatification.pdf
│   │   ├── BEATÆ MARIÆ VIRGINIS ECCLESIÆ MATRIS.pdf
│   │   ├── Beatæ Mariæ Virginis de Loreto.pdf
│   │   ├── Domnicae III per anum, parole de Dieu.pdf
│   │   ├── Faustinæ-Kowalska.pdf
│   │   ├── Gregorii-Narecensis-Ioannis-De-Avila-et-Hildegardis-Bingensis.pdf
│   │   ├── Guadalupe.pdf
│   │   ├── Ioannes XXIII et Ioannes Paulus II.pdf
│   │   ├── Jean XXIII et Jean-Paul II.pdf
│   │   ├── Loreto.pdf
│   │   ├── MEMORIAE OBLIGATORIAE IMMACULATI CORDIS BEATAE MARIAE VIRGINIS.pdf
│   │   ├── Mariam-Magdalenam-comment.pdf
│   │   ├── Mariam-Magdalenam.pdf
│   │   ├── Marthæ-Mariae-et-Lazari.pdf
│   │   ├── Newman-comment.pdf
│   │   ├── Newman.pdf
│   │   ├── Pauli VI.pdf
│   │   ├── Presentazione del nuovo Messale Romano 2002.pdf
│   │   ├── Teresa di Calcutta.pdf
│   │   ├── ireneo.pdf
│   │   ├── motu-proprio-aperuit-illis-fr.pdf
│   │   ├── olidays-were-modified-after-1969.md
│   │   └── olm-additiones.pdf
│   ├── Calendarium Romanum (1969).pdf
│   ├── Notitiae-597-NS-005-2020-pp-248-249-transfert-from-june-24-to-june-23-2022.pdf
│   ├── Notitiae-597-NS-005-2020.pdf
│   ├── Table-des-preseances-des-jours-liturgiques.md
│   ├── latin_missal2002.pdf
│   └── olidays-were-modified-after-1969.md
└── specifications
    ├── architecture-document-liturgical-compilation-pipeline-(AOT).md
    ├── segments-separation-kald.md
    ├── specification.md
    ├── wrapper-flutter-specification.md
    └── wrapper-wasm-secification.md

12 directories, 78 files
```

