# ADR-009 — Périodes liturgiques opérationnelles

**Statut** : Accepté
**Portée** : période et semaine de chaque jour — calcul par la Forge, encodage, lecture

## Décision

La Forge calcule la période (`LiturgicalPeriod`) et la semaine (`liturgical_week`) de chaque jour et les écrit dans `TimelineEntry`. Le Core les décode ; il ne les recalcule pas.

`LiturgicalPeriod` est un **état opérationnel**, mutuellement exclusif, et non la liste des temps du Missel : `DiesSancti` subdivise le Carême parce que le traitement de ces jours diffère.

La période appartient au jour, non à la célébration. Elle n'est pas déclarable dans le corpus et elle est présente même les jours sans célébration.

## Valeurs et bornes implémentées

| Valeur | Variante | Jours |
| --- | --- | --- |
| 4 | `TriduumPaschale` | Pâques − 3 à Pâques − 1 |
| 6 | `DiesSancti` | dimanche des Rameaux à Pâques − 4 |
| 5 | `TempusPaschale` | Pâques à la Pentecôte |
| 3 | `TempusQuadragesimae` | mercredi des Cendres à la veille des Rameaux |
| 1 | `TempusAdventus` | premier dimanche de l'Avent au 24 décembre |
| 2 | `TempusNativitatis` | 25 au 31 décembre ; 1er janvier à l'ancre `epiphania` incluse |
| 0 | `TempusOrdinarium` | tous les autres jours |

La valeur 7 est réservée et rejetée au décodage.

La borne de janvier du Temps de Noël est l'ancre `epiphania` (premier dimanche après le 6 janvier), indépendamment des célébrations de la cible. Ce tableau décrit le mécanisme ; il n'établit pas la borne liturgique des propres qui déplacent l'Épiphanie ou le Baptême du Seigneur.

## Semaine

| Période | `liturgical_week` |
| --- | --- |
| Temps Ordinaire avant le Carême | comptée en avant depuis l'ancre `epiphania` |
| Temps Ordinaire après la Pentecôte | comptée à rebours depuis l'Avent, dernière semaine = 34 |
| Avent, Carême, Temps pascal | comptée depuis le début de la période (Carême : depuis les Cendres) |
| Temps de Noël | 1 |
| `DiesSancti` | 6 |
| Triduum | 0 (sans objet) |

Les intervalles se comptent en jours civils.

## Encodage

- Période : `occurrence_flags` bits 4:2. Semaine : octet `liturgical_week` ([ADR-006](ADR-006-binary-layout-and-vesperal-projection.md)).
- Le slot 59 d'une année non bissextile est entièrement nul : ses champs ne désignent aucun jour.

## Justification

- Une règle de segmentation unique, évaluée à la compilation.
- Lecture par un décalage et un masque, sans branchement calendaire à l'exécution.

## Conséquences

- La résolution des conflits consomme la période (déclassement saisonnier, [ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)) ; le calcul des dates ne la consomme pas ([ADR-001](ADR-001-doy-resolution-season-independence.md)).
