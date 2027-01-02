# Structure du Projet

**Généré le:** 2027-01-02 01:19:37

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
│   │   │   │           ├── christmas_end.rs
│   │   │   │           └── p2.rs
│   │   │   ├── artifacts.rs
│   │   │   ├── canonicalization.rs
│   │   │   ├── composition.rs
│   │   │   ├── effective.rs
│   │   │   ├── error.rs
│   │   │   ├── feriae.rs
│   │   │   ├── i18n.rs
│   │   │   ├── i18n_resolution_tests.rs
│   │   │   ├── identity.rs
│   │   │   ├── ingestion.rs
│   │   │   ├── lib.rs
│   │   │   ├── lits_writer.rs
│   │   │   ├── lock.rs
│   │   │   ├── main.rs
│   │   │   ├── materialization.rs
│   │   │   ├── packing.rs
│   │   │   ├── parsing.rs
│   │   │   ├── projection.rs
│   │   │   ├── registry.rs
│   │   │   ├── resolution.rs
│   │   │   ├── variant_lock.rs
│   │   │   └── years.rs
│   │   ├── tests
│   │   │   ├── common
│   │   │   │   └── mod.rs
│   │   │   ├── fixtures
│   │   │   │   └── lot3d_rite
│   │   │   │       ├── conferentiarum
│   │   │   │       │   └── galliae
│   │   │   │       │       ├── temporale
│   │   │   │       │       │   ├── in_epiphania_domini.yaml
│   │   │   │       │       │   └── sanctissimi_corporis_et_sanguinis_christi.yaml
│   │   │   │       │       └── composition.yaml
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
│   │   │   ├── boundary_probe.rs
│   │   │   ├── christmas_boundary.rs
│   │   │   ├── cli_emit.rs
│   │   │   ├── cli_locks_and_targets.rs
│   │   │   ├── cli_real_corpus.rs
│   │   │   ├── composition_exclusions.rs
│   │   │   ├── composition_resolution.rs
│   │   │   ├── conformity_2025.rs
│   │   │   ├── draft_markers.rs
│   │   │   ├── effective_registry.rs
│   │   │   ├── feast_identity.rs
│   │   │   ├── feriae_identity.rs
│   │   │   ├── feries_statuts.rs
│   │   │   ├── format_compat.rs
│   │   │   ├── full_range.rs
│   │   │   ├── i18n_composition.rs
│   │   │   ├── input_validation.rs
│   │   │   ├── kal_read_integration.rs
│   │   │   ├── liturgical_cases.rs
│   │   │   ├── memorial_policy.rs
│   │   │   ├── resolution_scenarios.rs
│   │   │   ├── secondary_order.rs
│   │   │   ├── timeline_civil_days.rs
│   │   │   ├── variant_reservations.rs
│   │   │   └── year_range.rs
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
├── LICENSE-APACHE
├── LICENSE-MIT
└── rust-toolchain.toml

26 directories, 87 files
```

## Documentation du projet

```text
/liturgical-calendar/docs
├── architecture
│   ├── adr
│   │   ├── ADR-000-binary-validation-and-integrity-strategy.md
│   │   ├── ADR-001-doy-resolution-season-independence.md
│   │   ├── ADR-002-declarative-transfers.md
│   │   ├── ADR-006-binary-layout-and-vesperal-projection.md
│   │   ├── ADR-007-slug-neutrality.md
│   │   ├── ADR-008-tempus-ordinarium-sunday-resolution.md
│   │   ├── ADR-009-encoding-of-operational-liturgical-phases.md
│   │   ├── ADR-010-Boundary-Normalization.md
│   │   ├── ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md
│   │   ├── ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md
│   │   ├── ADR-013-source-composition.md
│   │   ├── ADR-014-global-identity.md
│   │   ├── ADR-015-temporal-reference-frame.md
│   │   ├── ADR-016-composition-exclusions.md
│   │   ├── ADR-017-draft-markers.md
│   │   └── ADR-018-compiled-year-range.md
│   └── README.md
├── contracts
│   └── liturgical-scheme.md
├── generate
│   └── tree.md
├── guides
│   └── getting-started.md
├── post-mortem
│   ├── country-ranking-dead-end-fix.md
│   └── declarative-yaml-migration.md
├── resources
│   ├── alia
│   │   ├── praedicatorum
│   │   │   ├── CAL-00-01-Calendarium-OP-2019.pdf
│   │   │   └── CAL-00-02-Index-Sanctorum-OP-2019.pdf
│   │   ├── propre-de-la-compagnie-de-jesus.pdf
│   │   └── propre-marianiste.doc
│   ├── conferentiarum
│   │   ├── galliae
│   │   │   ├── 00-DECEMBRE-2025.pdf
│   │   │   ├── 01-JANVIER-2026-Annee-A.pdf
│   │   │   ├── 01-JANVIER-2027.pdf
│   │   │   ├── 02-FEVRIER-2026-Annee-A.pdf
│   │   │   ├── 02-FEVRIER-2027.pdf
│   │   │   ├── 03-MARS-2026-Annee-A.pdf
│   │   │   ├── 03-MARS-2027.pdf
│   │   │   ├── 04-AVRIL-2026.pdf
│   │   │   ├── 04-AVRIL-2027.pdf
│   │   │   ├── 04_TABLEAU_ANNEE_LITURGIQUE_le_5_janvier.pdf
│   │   │   ├── 05-MAI-2026-Annee-A.pdf
│   │   │   ├── 05-MAI-2027.pdf
│   │   │   ├── 06-JUIN-2026-Annee-A.pdf
│   │   │   ├── 06-JUIN-2027.pdf
│   │   │   ├── 07-JUILLET-2026-Annee-A.pdf
│   │   │   ├── 07-JUILLET-2027.pdf
│   │   │   ├── 08-AOUT-2026-Annee-A.pdf
│   │   │   ├── 08-AOUT-2027.pdf
│   │   │   ├── 09-SEPTEMBRE-2026-Annee-A.pdf
│   │   │   ├── 09-SEPTEMBRE-2027.pdf
│   │   │   ├── 10-OCTOBRE-2026-Annee-A.pdf
│   │   │   ├── 10-OCTOBRE-2027-1.pdf
│   │   │   ├── 11-NOVEMBRE-2026-Annee-A.pdf
│   │   │   ├── 11-NOVEMBRE-2027.pdf
│   │   │   ├── 34-ORDO-2026-2027-ANNEE-B.pdf
│   │   │   └── README.md
│   │   └── Strasbourg.txt
│   ├── decretum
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
│   │   ├── hf_p-vi_apc_1970_12_26_sancti-stephani_la.pdf
│   │   ├── ireneo.pdf
│   │   ├── motu-proprio-aperuit-illis-fr.pdf
│   │   └── olm-additiones.pdf
│   ├── missel
│   │   ├── calendarium-romanum-la-1969.pdf
│   │   ├── missale-romanum-la-2002.pdf
│   │   ├── propre-afrique-du-nord-appendice-celebration-pour-des-lieux-particuliers.jpg
│   │   ├── propre-afrique-du-nord.jpg
│   │   ├── propre-de-belgique.jpg
│   │   ├── propre-de-france.jpg
│   │   ├── propre-de-monaco.jpg
│   │   ├── propre-de-suisse.jpg
│   │   ├── propre-du-canada.jpg
│   │   └── propre-du-luxembourg.jpg
│   ├── notitiae
│   │   ├── notitiae-597-NS-005-2020-pp-248-249-transfert-from-june-24-to-june-23-2022.pdf
│   │   └── notitiae-597-NS-005-2020.pdf
│   ├── Calendaria-Particularia-ENG.pdf
│   ├── hollidays-were-modified-after-1969.md
│   └── table-of-precedence.md
├── workflows
│   ├── handoffs
│   │   └── feries-lot3-handoff-statuts-kald.md
│   └── llm-assisted-corpus-authoring
│       ├── 01-source-extraction.md
│       ├── 02-liturgical-analysis.md
│       ├── 03-corpus-reconciliation.md
│       ├── 04-yaml-generation.md
│       └── README.md
└── README.md

18 directories, 100 files
```

