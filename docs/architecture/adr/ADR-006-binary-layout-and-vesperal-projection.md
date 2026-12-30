# ADR-006 — Layout binaire `.kald` et projection vespérale

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : format `.kald` version 8 ; signaux de la veille au soir

## Décision

Le `.kald` sépare les **invariants d'une célébration** (Feast Registry) de ses **occurrences** (Timeline). La Timeline a un pas constant : une lecture journalière est un accès par offset, sans recherche ni allocation. Tous les entiers sont little-endian.

```
[ En-tête 96 o ][ Feast Registry n × 4 o ][ Timeline m × 8 o ][ Secondary Pool k × 2 o ]
```

## En-tête (96 octets)

| Octets | Champ | Type |
| --- | --- | --- |
| 0..4 | magic `KALD` | 4 octets |
| 4..6 | version (8) | u16 |
| 6..8 | `variant_id` | u16 |
| 8..10 | `epoch` — première année | u16 |
| 10..12 | `range` — nombre d'années | u16 |
| 12..16 | `entry_count` = `range` × 366 | u32 |
| 16..20 | `pool_offset` | u32 |
| 20..24 | `pool_size` (octets) | u32 |
| 24..28 | `registry_offset` (= 96) | u32 |
| 28..32 | `registry_count` | u32 |
| 32..34 | `feast_id_base` (diagnostic) | u16 |
| 34..36 | réservés, nuls | 2 octets |
| 36..52 | `rite` : ASCII `[a-z][a-z0-9_]*`, complété par des zéros | 16 octets |
| 52..60 | `layout_discriminant` | 8 octets |
| 60..64 | réservés, nuls | 4 octets |
| 64..96 | `checksum` : SHA-256 de `data[0..64]` ∥ `data[96..]` | 32 octets |

Le `checksum` couvre tout le fichier sauf son propre emplacement : en-tête compris, il est donc lié au `rite`, au `variant_id`, à `epoch` et à `range`. Les garanties et leurs limites sont posées par l'[ADR-000](ADR-000-binary-validation-and-integrity-strategy.md).

La Forge garantit les valeurs et égalités de ce layout, dont `entry_count = range × 366`. Les contrôles exercés par le Core, qui incluent cette égalité, sont définis par l'[ADR-000](ADR-000-binary-validation-and-integrity-strategy.md).

## `FeastEntry` (4 octets)

`feast_id: u16`, puis `flags: u16` :

| Bits | Champ |
| --- | --- |
| 3:0 | préséance interne (0–12) |
| 7:4 | couleur |
| 9:8 | disposition |
| 10 | réservé, nul |
| 13:11 | nature |
| 14 | `has_vigil_mass` |
| 15 | réservé, nul |

La **disposition** est le statut calendaire de l'occurrence, résolu par la Forge. Elle est indépendante de la position (principale ou secondaire) et ne décrit pas les modalités propres à la Messe ou à la Liturgie des Heures.

| Valeur | Disposition | Sens |
| --- | --- | --- |
| 0 | `Celebranda` | à observer telle quelle |
| 1 | `Alternativa` | peut être célébrée ou laissée au profit de la férie ou d'une autre alternative |
| 2 | `Commemorabilis` | non célébrée en tant que telle ; commémoraison permise |
| 3 | `Omissa` | ni célébrée ni commémorée ; trace documentaire |

Elle dépend de la préséance effective P de la principale ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)). Toute combinaison hors table est une erreur de compilation.

| P | Principale | Secondaires |
| --- | --- | --- |
| 0–7 | `Celebranda` | `Omissa` |
| 8 | `Celebranda` | mémoires : `Commemorabilis` |
| 9–10 | `Celebranda` | `Omissa` |
| 11 | `Alternativa` | mémoires à 11 : `Alternativa` |
| 12 | `Celebranda` | aucune |

La principale est donc toujours `Celebranda` ou `Alternativa`. `kal_scan_flags` ne lit que la principale.

Il y a une entrée par **couple distinct** (`feast_id`, `flags`) : une célébration dont les invariants varient selon les années ou les jours a plusieurs entrées.

## `TimelineEntry` (8 octets)

| Octets | Champ | Sens |
| --- | --- | --- |
| 0..2 | `primary_index` | index 1-based dans le registre ; `0` = aucune célébration |
| 2..4 | `secondary_offset` | position dans le pool, en u16 |
| 4 | `occurrence_flags` | bit 0 : Premières Vêpres ; bit 1 : vigile ; bits 4:2 : période ([ADR-009](ADR-009-encoding-of-operational-liturgical-phases.md)) ; bits 7:5 nuls |
| 5 | `secondary_count` | nombre de secondaires |
| 6 | `liturgical_week` | [ADR-009](ADR-009-encoding-of-operational-liturgical-phases.md) |
| 7 | réservé, nul | |

Index d'une occurrence dans la Timeline : `(année − epoch) × 366 + doy` ([ADR-015](ADR-015-temporal-reference-frame.md)).

### Padding et jours sans célébration

| Cas | `primary_index` | Période et semaine | Autres champs |
| --- | --- | --- | --- |
| `doy` 59 d'une année non bissextile ([ADR-015](ADR-015-temporal-reference-frame.md)) | 0 | nulles | les huit octets sont nuls |
| jour civil sans célébration (rite sans déclaration fériale) | 0 | conservées | signaux de la veille possibles |

`primary_index = 0` (`is_padding()`) ne distingue donc pas ces deux cas. Le padding s'identifie par (`année`, `doy`).

## Secondary Pool

Suite d'index du registre (u16). Le segment d'un jour restitue les secondaires dans l'ordre d'élection ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)). Seules des séquences identiques, ordre compris, partagent un segment.

Les capacités sont bornées par les types (index et offsets u16, compte u8) : un dépassement est une erreur de compilation, jamais une troncature.

## Projection vespérale

La Forge calcule les signaux de la veille au soir par une passe linéaire sur la Timeline, après placement de toutes les célébrations. Ils sont portés par le jour civil **courant** et concernent le lendemain civil.

- **Bit 0 — Premières Vêpres** : posé si la célébration primaire du lendemain est de `precedence` 1 à 4 ou 6, sauf si celle du jour est de préséance strictement plus prioritaire. Le Triduum (`precedence` 1) du jour ne bloque pas.
- **Bit 1 — Vigile** : posé seulement avec le bit 0, lorsque la célébration primaire du lendemain a `has_vigil_mass`.

`has_vigil_mass` n'est admis que pour la nature `sollemnitas`.

Les données du lendemain ne sont pas dupliquées dans le jour courant. Le consommateur lit le slot du **lendemain civil** : le suivant, sauf en année non bissextile après le slot 58 (lire 60), et au 31 décembre (slot 0 de l'année suivante).

Au **31 décembre de la dernière année couverte**, le lendemain n'appartient pas à l'artefact, mais les bits 0 et 1 sont calculés comme les autres jours, d'après les propriétés effectives du 1er janvier suivant ([ADR-018](ADR-018-compiled-year-range.md)). Ils sont indépendants : les premières Vêpres peuvent être présentes sans vigile, qui exige `has_vigil_mass`.

## Conséquences

- Le Core décode des champs ; il n'évalue aucune règle d'anticipation.
- Toute modification de ce layout impose une nouvelle version de format ([ADR-000](ADR-000-binary-validation-and-integrity-strategy.md)).
