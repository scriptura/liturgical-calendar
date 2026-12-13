# ADR-001 — Indépendance de la résolution des dates vis-à-vis des saisons

**Statut** : Accepté
**Portée** : Forge — passage d'une temporalité déclarée à un jour de l'année

## Décision

La date naturelle d'une célébration est une **fonction pure** de l'année et de la temporalité de sa tranche historique active. Elle ne consulte ni les périodes liturgiques (`SeasonBoundaries`), ni les jours déjà attribués à d'autres célébrations.

L'arbitrage entre célébrations d'un même jour appartient exclusivement à l'étape de résolution des conflits.

> **INV-FORGE-4** : aucune résolution de date ne dépend d'une saison ni d'une autre célébration.

## Issues de la résolution d'une date

Pour chaque célébration et chaque année, exactement une issue :

| Issue | Condition |
| --- | --- |
| inactive | aucune tranche historique ne couvre l'année |
| hors de l'année civile | date mobile calculée avant le 1er janvier ou après le 31 décembre |
| 29 février absent | date fixe du 29 février, année non bissextile |
| candidate | un jour de l'année est attribué |

Les trois premières sont les seules exclusions à ce stade. Toute donnée inexploitable (temporalité manquante, ancre non résolue) est une erreur, jamais une absence silencieuse.

Toutes les candidates entrent dans la résolution des conflits, quel que soit leur sort ultérieur : élection, transfert, secondaire ou omission ([ADR-002](ADR-002-declarative-transfers.md), [ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)). Par exemple, un dimanche du Temps Ordinaire reçoit une date même lorsqu'une célébration de rang supérieur l'occupera.

## Justification

- La date d'une célébration est calculable et testable isolément, sur toute la plage.
- L'ensemble des candidates est complet avant le premier arbitrage : la conservation des célébrations devient vérifiable.
- « Absente » et « évincée » restent deux états distincts.

## Conséquences

- La résolution des conflits reçoit des candidates qui n'apparaîtront pas comme célébration primaire.
- La seule frontière calendaire lue pendant le calcul d'une date est le mercredi des Cendres, recalculé localement depuis Pâques pour les dimanches du Temps Ordinaire ([ADR-008](ADR-008-tempus-ordinarium-sunday-resolution.md)).

## Voir aussi

- [ADR-015](ADR-015-temporal-reference-frame.md) — référentiel temporel
