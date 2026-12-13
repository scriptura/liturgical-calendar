# ADR-013 — Composition des sources liturgiques

**Statut** : Accepté
**Portée** : sélection, composition et fusion des propres ; frontière Forge / Core

## Décision

La Forge compile **une cible explicitement désignée** en composant des sources selon leurs déclarations. Le Core lit le résultat ; il ne connaît ni les sources ni leur composition.

```
cible → chaîne de sources par année → fusion → registre effectif → résolution → .kald + .lits
```

## Sources

- Taxonomie plate sous `corpus/<rite>/` : `generale`, `conferentiarum/<nom>`, `dioecesana/<nom>`, `alia/<nom>`.
- Les répertoires rangent les propres. **Aucune relation** n'est déduite d'un répertoire, d'un nom ou d'une géographie.
- Plusieurs variantes régionales sont des sources et des artefacts distincts, choisis à la compilation. Les artefacts ne portent aucun drapeau de région à filtrer à la lecture.

## Chaîne

- `generale` est toujours présent, en tête.
- `conferentiarum/` s'appuie directement sur le général et ne déclare pas d'`include`.
- `dioecesana/` et `alia/` déclarent leur `composition.yaml` : au plus **un** `include` par période. Les inclusions transitives forment une chaîne.
- La composition est **historisée** : toute la chaîne est évaluée pour la même année. Une source non applicable une année ne contribue pas.
- La granularité est annuelle.
- Cycle, source inconnue, ou `include` actif vers une source non applicable : erreur de compilation.

## Fusion

Par célébration (slug), puis par champ, année par année.

| Règle | Effet |
| --- | --- |
| La source la plus spécifique qui fournit un champ l'emporte | surcharge partielle |
| Un champ absent | héritage, jamais suppression |
| Aucun tombstone | une composition ne retire pas une célébration |
| Temporalité et `transfers` | blocs remplacés en entier |
| `class` | propriété de la célébration, non historisée ; déclarations identiques exigées |

La **spécificité** d'une tranche est la position, dans la chaîne, de la source active la plus spécifique.

Composition, fusion et préséance sont trois notions distinctes : l'ordre de la chaîne décide qui surcharge un champ ; il ne remplace pas la préséance entre deux célébrations ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)).

## Registre effectif

Résultat dense de la fusion pour une cible. Chaque période active possède temporalité, `precedence`, `nature`, `color` ; chaque célébration possède une `class`. Les références de transfert et les combinaisons de champs y sont vérifiées à nouveau. C'est la seule entrée de la résolution.

## Cohérence des artefacts

Le `.kald` et les `.lits` d'une cible consomment **la même** composition. L'i18n n'a pas de sélection de sources propre ([ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>)).

La syntaxe est définie par le [contrat YAML](../../contracts/liturgical-scheme.md), §1 à §5.

## Conséquences

- Ajouter un propre ne modifie ni les formats binaires ni le Core.
- La composition a un coût nul à l'exécution.
- Une même célébration peut différer d'une cible à l'autre ; son identité reste commune ([ADR-014](ADR-014-global-identity.md)).
