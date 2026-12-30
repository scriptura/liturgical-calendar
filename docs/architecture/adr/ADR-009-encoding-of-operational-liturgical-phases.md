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
| 2 | `TempusNativitatis` | 25 au 31 décembre ; 1er janvier au jour du Baptême du Seigneur inclus |
| 0 | `TempusOrdinarium` | tous les autres jours |

La valeur 7 est réservée et rejetée au décodage.

La borne de janvier du Temps de Noël est la **date effective du Baptême du Seigneur** (slug `in_baptismate_domini`) dans le calendrier résolu de la cible, après composition et transferts. Elle dépend donc de la cible et de l'année : sans déplacement elle coïncide avec l'ancre `epiphania` (premier dimanche après le 6 janvier) ; si l'Épiphanie de la cible occupe l'ancre, le Baptême est transféré et la borne le suit (ex. `galliae`, 2024 : Épiphanie le 7, Baptême et fin de Noël le 8). La Forge repère le Baptême par son slug : une absence, une multiplicité ou une position hors de janvier est une erreur de compilation, sans repli sur l'ancre. Ce tableau n'établit pas les dates des célébrations, qui relèvent de la résolution ([ADR-001](ADR-001-doy-resolution-season-independence.md)).

## Semaine

| Période | `liturgical_week` |
| --- | --- |
| Temps Ordinaire avant le Carême | comptée en avant depuis l'ancre `epiphania`, dimanche générique, et non depuis la borne de Noël |
| Temps Ordinaire après la Pentecôte | comptée à rebours depuis l'Avent, dernière semaine = 34 |
| Avent, Temps pascal | comptée depuis le début de la période |
| Carême | comptée depuis le premier dimanche (Cendres + 4 jours), de 1 à 5 ; 0 du mercredi des Cendres au samedi suivant |
| Temps de Noël | 1 |
| `DiesSancti` | 6 |
| Triduum | 0 (sans objet) |

La valeur 0 signifie qu'aucun ordinal de semaine ne s'applique.

Les intervalles se comptent en jours civils.

## Jours privilégiés

Le Carême, les jours saints, le Triduum, le 17 au 24 décembre et l'octave de Noël (25 au 31 décembre) sont les jours où la férie l'emporte sur une mémoire. La Forge les définit en un seul prédicat (`is_privileged_day`), à partir de la période et du jour. Les féries de ces jours ont la préséance interne 8 ; les autres, 12. La projection des féries reprend la même segmentation ; la frontière avant/après l'Épiphanie suit la date effective de `in_epiphania_domini`, et l'ordinal de semaine garde l'ancre dominicale générique.

## Encodage

- Période : `occurrence_flags` bits 4:2. Semaine : octet `liturgical_week` ([ADR-006](ADR-006-binary-layout-and-vesperal-projection.md)).
- Le slot 59 d'une année non bissextile est entièrement nul : ses champs ne désignent aucun jour.

## Justification

- Une règle de segmentation unique, évaluée à la compilation.
- Lecture par un décalage et un masque, sans branchement calendaire à l'exécution.

## Conséquences

- La résolution des conflits consomme la période (déclassement saisonnier, [ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)) ; le calcul des dates ne la consomme pas ([ADR-001](ADR-001-doy-resolution-season-independence.md)).
- La borne de Noël n'est connue qu'après la résolution. Le déclassement saisonnier ne distingue pas `TempusNativitatis` de `TempusOrdinarium` : la résolution n'en dépend pas, et seule la matérialisation applique la borne effective.
