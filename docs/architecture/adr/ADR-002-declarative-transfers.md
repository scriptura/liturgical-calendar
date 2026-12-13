# ADR-002 — Transferts : règles déclaratives de collision

**Statut** : Accepté
**Portée** : Forge — résolution des conflits

## Décision

Deux mécanismes, deux responsabilités :

| Besoin | Mécanisme | Étape |
| --- | --- | --- |
| Calculer la date d'une célébration (jour de semaine, cycle pascal, relation à une date fixe) | temporalité (`date`, `mobile`, ancres) | résolution des dates |
| Réagir à une collision avec une célébration identifiée | `transfers` | résolution des conflits |

**Le bloc `transfers` est interdit pour exprimer un calcul structurel de date.** Sa seule condition de déclenchement est un ensemble de slugs (`collides`). Un nouveau calcul structurel passe par une ancre ou une forme de temporalité, jamais par `transfers`.

> **INV-FORGE-5** : tout slug de `collides` appartient au registre effectif de la cible.

## Règles déclarées

- Une règle appartient à une tranche de `history` et ne vaut que pour sa période.
- Cible exclusive : `offset` (jours civils depuis la collision, non nul), `date`, ou `mobile` (ancre primitive et offset). Les offsets sont bornés à ±365.
- La cible peut précéder ou suivre la date de collision.
- Les cibles `mobile` sont **pré-résolues** pour l'année avant l'élection, depuis la tranche active.
- Seul un segment **transférable** — `precedence` 1 à 6, nature autre que `dominica` et `feria` — peut porter une règle. Une liste `transfers` non vide sur tout autre segment effectif, après fusion des sources, est une erreur de compilation.
- `transfers: []` reste valide sur tout segment : la liste vide neutralise une règle héritée.
- Une règle s'applique lorsque la célébration est évincée **et** que la célébration primaire du jour figure dans `collides`.
- Les règles sont consultées à la date naturelle, ou à une date postérieure désignée par une règle. Elles ne le sont ni pendant la recherche automatique, ni après un report vers une date antérieure.
- Après un report, la célébration entre de nouveau en concurrence sur le jour cible. Sur une date postérieure, un perdant transférable suit sa règle applicable ou rejoint la file générique ; sur une date antérieure, il rejoint la file générique.

La syntaxe est définie par le [contrat YAML](../../contracts/liturgical-scheme.md), §4.5.

## Sort d'une célébration évincée

| Célébration évincée | Sort |
| --- | --- |
| `precedence` 1 à 6, nature `dominica` ou `feria` | **omise** (règle D1) : ni transférée, ni secondaire |
| `precedence` 1 à 6, autres natures | **transférée** |
| `precedence` 7 à 13 | **secondaire** du même jour |

## File générique

Sans règle applicable, la célébration évincée attend dans une file ordonnée par date courante, puis slug.

- Recherche parmi les sept jours civils suivants, sans dépasser le 31 décembre.
- Un jour est disponible s'il est libre ou si sa célébration primaire a une préséance strictement moins prioritaire.
- La chaîne de déplacements est bornée (profondeur maximale 7).

## Erreurs et conservation

Sont des erreurs de compilation typées : aucune date disponible ; cible hors de l'année civile ; cible `date` au 29 février en année non bissextile. Les deux dernières ne se produisent que si la règle s'applique. Aucun report implicite n'est effectué.

Après résolution d'une année, chaque candidate a **exactement une** issue : un placement (primaire ou secondaire) ou une omission D1. Toute perte ou duplication est une erreur (`CelebrationCardinalityViolation`).

## Justification

- `transfers` garde un sens unique et auditable.
- La résolution des conflits opère sur des jours déjà calculés ; elle n'a pas de logique calendaire propre hors des cibles déclarées.
- Aucune célébration ne disparaît sans règle explicite.

## Conséquences

- Tout est résolu à la compilation : le Core ne connaît ni les règles ni les dates d'origine.

## Voir aussi

- [ADR-001](ADR-001-doy-resolution-season-independence.md) — calcul des dates
- [ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md) — ordre d'élection
