# ADR-008 — Dimanches du Temps Ordinaire

**Statut** : Accepté
**Portée** : forme de temporalité `tempus_ordinarium` ; calcul de la date

## Décision

Un dimanche du Temps Ordinaire est désigné par son **rang** (`ordinal`), non par un décalage en jours.

- `ordinal` est obligatoire avec `tempus_ordinarium` et interdit avec toute autre ancre.
- `offset` est interdit avec `tempus_ordinarium`.
- Domaine `2..=34`, garanti par le type interne. Il n'y a pas de dimanche I.

`offset` a une seule unité (le jour) ; `ordinal` a un seul sens (le rang). Aucun champ ne change d'interprétation selon la valeur d'un autre.

## Deux segments, deux formules

Le Temps Ordinaire est discontinu : le rang se compte en avant depuis l'Épiphanie avant le Carême, et à rebours depuis l'Avent après la Pentecôte.

| Segment | Formule | Condition |
| --- | --- | --- |
| I | `epiphania + 7 × (ordinal − 1)` | la date précède le mercredi des Cendres |
| II | `adventus − 7 × (35 − ordinal)` | sinon |

- En année non bissextile, un résultat du segment I qui atteint le slot 59 ou le dépasse est augmenté d'un jour ([ADR-015](ADR-015-temporal-reference-frame.md)).
- Le mercredi des Cendres est recalculé depuis Pâques à l'intérieur de la fonction, qui reste pure ([ADR-001](ADR-001-doy-resolution-season-independence.md)).
- La fonction retourne toujours une date. Si ce jour est pris par une célébration de rang supérieur, la résolution des conflits en décide ([ADR-002](ADR-002-declarative-transfers.md)).

## Conséquences

- L'ordinal des célébrations (cet ADR) et le numéro de semaine porté par chaque jour du `.kald` ([ADR-009](ADR-009-encoding-of-operational-liturgical-phases.md)) sont deux calculs distincts.
- La temporalité ordinale n'est pas une ancre de transfert.
