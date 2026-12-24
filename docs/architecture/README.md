# Architecture — index

Ce document sert à naviguer et à comprendre. **Il ne crée aucune règle** : les décisions sont dans les ADR liés.

## Vision

`liturgical-calendar` est un **compilateur de calendriers**. Toute la logique liturgique est évaluée à la compilation (AOT, _ahead of time_) ; l'exécution ne fait que lire des tables.

```
 corpus YAML                          Forge (compilation)                        Core (exécution)
 ───────────   ┌─────────────────────────────────────────────────────┐   ┌───────────────────────────┐
 sources  ───▶ │ normalisation → composition → fusion → dates        │   │ validation                │
 i18n          │   → conflits et transferts → matérialisation        │──▶│ lecture (année, doy)      │──▶ hôte
 locks    ◀──▶ │   → résolution des libellés                         │   │ lecture (FeastID, année)  │
               └─────────────────────────────────────────────────────┘   └───────────────────────────┘
                                                        .kald + .lits
```

## Frontière Forge / Core

| | Forge | Core |
| --- | --- | --- |
| Entrées | corpus, locks, cible désignée | octets `.kald` / `.lits` fournis par l'hôte |
| Connaît | sources, composition, règles liturgiques, historique | formats binaires |
| Produit | artefacts résolus | valeurs décodées, chaînes empruntées |
| Contraintes | `std`, déterminisme | `no_std`, aucune allocation |

Le contrat de données entre la Forge et le Core est constitué des formats `.kald` et `.lits`, et d'eux seuls.

## Invariants transverses

| Invariant | Décision |
| --- | --- |
| Aucune règle liturgique évaluée à l'exécution | [013](adr/ADR-013-source-composition.md), [009](adr/ADR-009-encoding-of-operational-liturgical-phases.md) |
| Reproductibilité : mêmes entrées de compilation (cible, sources, locks) et même environnement de build, mêmes octets | [000](adr/ADR-000-binary-validation-and-integrity-strategy.md) |
| Intégrité, compatibilité et authenticité sont distinctes : l'authenticité n'est pas garantie | [000](adr/ADR-000-binary-validation-and-integrity-strategy.md) |
| Un `.lits` n'est lu qu'après validation complète et appariement à son `.kald` (`compat_id`) ; une anomalie n'est jamais une absence | [000](adr/ADR-000-binary-validation-and-integrity-strategy.md), [011](<adr/ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>) |
| Structure et texte séparés, joints par (FeastID, année) | [011](<adr/ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>) |
| `.kald` et `.lits` issus de la même composition | [013](adr/ADR-013-source-composition.md) |
| Une célébration, un slug ; un FeastID unique dans le rite, jamais réattribué après retrait | [007](adr/ADR-007-slug-neutrality.md), [014](adr/ADR-014-global-identity.md) |
| Une célébration héritée peut être exclue explicitement d'une cible sans que son identité globale change | [013](adr/ADR-013-source-composition.md), [016](adr/ADR-016-composition-exclusions.md), [014](adr/ADR-014-global-identity.md) |
| Un contenu `DRAFT` n'entre dans aucun artefact ; un identifiant retiré de ce fait reste réservé | [017](adr/ADR-017-draft-markers.md), [014](adr/ADR-014-global-identity.md) |
| Aucune célébration perdue sans règle explicite | [002](adr/ADR-002-declarative-transfers.md) |
| Ordre total des célébrations, conservé dans l'artefact | [012](adr/ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md) |
| Donnée invalide ou insoluble = erreur de compilation | [010](adr/ADR-010-Boundary-Normalization.md), [002](adr/ADR-002-declarative-transfers.md) |
| 366 emplacements fixes par année, accès journalier en O(1) | [006](adr/ADR-006-binary-layout-and-vesperal-projection.md), [015](adr/ADR-015-temporal-reference-frame.md) |

## Parcours de lecture

1. **Modèle d'ensemble** : [013](adr/ADR-013-source-composition.md) → [016](adr/ADR-016-composition-exclusions.md) → [014](adr/ADR-014-global-identity.md) → [017](adr/ADR-017-draft-markers.md) → [015](adr/ADR-015-temporal-reference-frame.md) → [018](adr/ADR-018-compiled-year-range.md)
2. **Pipeline de la Forge** : [010](adr/ADR-010-Boundary-Normalization.md) → [001](adr/ADR-001-doy-resolution-season-independence.md) → [008](adr/ADR-008-tempus-ordinarium-sunday-resolution.md) → [012](adr/ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md) → [002](adr/ADR-002-declarative-transfers.md) → [009](adr/ADR-009-encoding-of-operational-liturgical-phases.md)
3. **Consommer les artefacts** : [015](adr/ADR-015-temporal-reference-frame.md) → [006](adr/ADR-006-binary-layout-and-vesperal-projection.md) → [000](adr/ADR-000-binary-validation-and-integrity-strategy.md) → [011](<adr/ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>)
4. **Écrire le corpus** : [contrat YAML](../contracts/liturgical-scheme.md), puis [007](adr/ADR-007-slug-neutrality.md)

## ADR actifs

La numérotation identifie une décision ; elle n'est ni continue ni réutilisée.

| ADR | Sujet | Décision principale |
| --- | --- | --- |
| [000](adr/ADR-000-binary-validation-and-integrity-strategy.md) | Validation et intégrité | intégrité, compatibilité (`compat_id`) et déterminisme sont trois garanties distinctes ; pas d'authenticité |
| [001](adr/ADR-001-doy-resolution-season-independence.md) | Résolution des dates | une date est une fonction pure, indépendante des saisons |
| [002](adr/ADR-002-declarative-transfers.md) | Transferts | `transfers` réagit à une collision ; il ne calcule pas une date |
| [006](adr/ADR-006-binary-layout-and-vesperal-projection.md) | Layout `.kald` | registre d'invariants, timeline à pas constant, signaux vespéraux précalculés |
| [007](adr/ADR-007-slug-neutrality.md) | Slug | aucune propriété liturgique mutable dans la clé |
| [008](adr/ADR-008-tempus-ordinarium-sunday-resolution.md) | Temps Ordinaire | désignation par rang, deux formules selon le segment |
| [009](adr/ADR-009-encoding-of-operational-liturgical-phases.md) | Périodes | période et semaine calculées par la Forge, décodées par le Core |
| [010](adr/ADR-010-Boundary-Normalization.md) | Normalisation | une représentation interne par concept, convertie à la lecture |
| [011](<adr/ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>) | i18n et `.lits` | textes séparés, repli latin résolu à la compilation ; `.lits` v2 validé entièrement, apparié par `compat_id` |
| [012](adr/ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md) | Préséance | préséance, classe, spécificité, slug ; ordre matérialisé |
| [013](adr/ADR-013-source-composition.md) | Composition | cible explicite, chaîne historisée, fusion par champ |
| [014](adr/ADR-014-global-identity.md) | Identité | identifiants globaux au rite, épinglés par des locks ; `variant_id` réservés explicitement |
| [015](adr/ADR-015-temporal-reference-frame.md) | Référentiel temporel | pseudo-DOY à 366 slots, arithmétique en jours civils |
| [016](adr/ADR-016-composition-exclusions.md) | Exclusions de composition | `exclude` retire localement et par période des célébrations héritées ; identité inchangée |
| [017](adr/ADR-017-draft-markers.md) | Marqueurs `DRAFT` | exclusion d'une source, ou des dictionnaires d'une locale d'une source |
| [018](adr/ADR-018-compiled-year-range.md) | Plage compilée | 1969–2399 par défaut, configurable ; année de garde ; identités indépendantes de la plage |

## Documents et autorité

| Document | Rôle |
| --- | --- |
| [ADR](adr/) | décisions d'architecture en vigueur |
| [Contrat YAML](../contracts/liturgical-scheme.md) | syntaxe, validation et sémantique du corpus |
| READMEs des crates, [guide](../guides/getting-started.md) | usage |

Le code et les tests décrivent le comportement implémenté ; les ADR exposent les invariants adoptés. Toute divergence appelle un arbitrage explicite.
