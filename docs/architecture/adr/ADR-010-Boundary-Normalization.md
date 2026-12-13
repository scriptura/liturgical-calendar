# ADR-010 — Normalisation à la frontière

**Statut** : Accepté
**Portée** : lecture des sources par la Forge

## Décision

Le corpus s'exprime dans le vocabulaire du rédacteur ; le modèle interne n'a qu'**une représentation par concept**. La conversion a lieu une seule fois, à la lecture, avec validation du domaine. Aucune étape ultérieure et aucun consommateur ne reconvertit.

| Entrée YAML | Représentation interne |
| --- | --- |
| `precedence` `1..=13` | préséance `0..=12` (valeur − 1) |
| ancre `pentecostes` (+ offset) | `pascha` (+ offset + 49) |
| `ordinal` | type borné `SundayOrdinal` |
| `nature`, `color`, `class`, ancres | énumérations fermées, comparaison exacte |
| bornes `from` / `to` omises | bornes explicites |

La préséance suit la table des jours liturgiques (rangs I à XIII) dans le corpus ; la forme 0-based permet l'encodage sur 4 bits.

## Invariants

- Une valeur hors domaine est une **erreur typée** de la Forge : ni assertion, ni valeur de repli, ni troncature.
- Les schémas sont fermés : une clé inconnue est une erreur.
- La validation d'un offset porte sur la valeur écrite, avant toute réécriture.
- Les valeurs par défaut des champs hérités sont appliquées **après** la fusion des sources : avant, l'absence signifie héritage ([ADR-013](ADR-013-source-composition.md)).
- Les règles qui croisent des champs (mémoire et préséance, vigile et nature) sont contrôlées à la lecture puis sur le résultat fusionné.

Les domaines et la syntaxe sont définis par le [contrat YAML](../../contracts/liturgical-scheme.md).

## Conséquences

- Le code interne et les formats binaires ne manipulent que la préséance 0-based.
- Toute documentation ou tout outil qui affiche une préséance doit dire lequel des deux domaines il utilise.
