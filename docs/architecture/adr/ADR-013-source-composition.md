# ADR-013 — Composition des sources liturgiques

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : sélection, composition et fusion des propres ; frontière Forge / Core

## Décision

La Forge compile **une cible, sélectionnée explicitement ou par défaut** (`generale`), en composant des sources selon leurs déclarations. Le Core lit le résultat ; il ne connaît ni les sources ni leur composition.

```
                    cible + année
                          │
                 composition des sources
                          │
                  chaîne historisée
                     ┌────┴────┐
                     │         │
                structure    i18n
                     │         │
                fusion des  fusion des
                célébrations libellés
                     │         │
               registre    projection
               effectif    linguistique
                     │         │
                 résolution    │
                     │         │
                    .kald     .lits
```

## Sources

- Taxonomie plate sous `corpus/<rite>/` : `generale`, `conferentiarum/<nom>`, `dioecesana/<nom>`, `alia/<nom>`.
- Les catégories identifient les sources ; elles ne permettent pas d'en déduire arbitrairement les relations de composition.
- Seules deux relations sont implicites : le général est toujours présent, et un propre de `conferentiarum/` lui est directement rattaché. Toute autre relation amont est déclarée par `include`.
- Aucune relation géographique ou institutionnelle n'est reconstruite.
- Plusieurs variantes régionales sont des sources et des artefacts distincts, choisis à la compilation. Les artefacts ne portent aucun drapeau de région à filtrer à la lecture.

## Chaîne

- `generale` est toujours présent, en tête.
- `conferentiarum/`, `dioecesana/` et `alia/` déclarent leur `composition.yaml`.
- `conferentiarum/` s'appuie directement sur le général et ne déclare pas d'`include`.
- `dioecesana/` et `alia/` déclarent au plus **un** `include` par période. Les inclusions transitives forment une chaîne.
- La composition est **historisée** : toute la chaîne est évaluée pour la même année.
- Cible non applicable une année : elle ne contribue pas et le calendrier général reste applicable.
- `include` actif désignant une source non applicable la même année : composition invalide, la compilation échoue.
- La granularité est annuelle.
- Cycle ou source inconnue : erreur de compilation.

## Fusion

Par célébration (slug), puis par champ, année par année.

| Règle | Effet |
| --- | --- |
| La source la plus spécifique qui fournit un champ l'emporte | surcharge partielle |
| Un champ absent | héritage, jamais suppression |
| Exclusion explicite | seule façon de retirer localement une célébration héritée ([ADR-016](ADR-016-composition-exclusions.md)) ; l'identité et la déclaration d'origine sont conservées, sans tombstone |
| Temporalité et `transfers` | blocs remplacés en entier |
| `class` | non historisée ; facultative dans une source ; toutes les déclarations d'un slug identiques à l'échelle du rite ; valeur obligatoire dans le registre effectif, sans défaut |

La **spécificité** d'une tranche effective d'une célébration est déterminée par la position, dans la chaîne, de la source active la plus spécifique qui possède une entrée pour ce slug, même si cette entrée ne surcharge aucun champ.

Composition, fusion et préséance sont trois notions distinctes : l'ordre de la chaîne décide qui surcharge un champ ; il ne remplace pas la préséance entre deux célébrations ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)).

## Fondement canonique

Le modèle de composition s'appuie sur les textes suivants :

- **Instruction *Calendaria particularia* du 24 juin 1970, nn. 13 à 16** : un calendrier particulier résulte de l'insertion de célébrations propres dans le calendrier général (n. 13). Le calendrier diocésain est préparé à partir du calendrier général en y insérant d'abord les célébrations propres de la nation, de la région ou d'un territoire plus étendu, puis celles du diocèse (n. 15 b). Le calendrier d'une famille religieuse est préparé à partir du calendrier général et des célébrations propres de cette famille (n. 16 a-c).
- ***Normae universales de anno liturgico et de calendario*, n. 52 c** : le calendrier d'une église particulière reprend les célébrations propres du diocèse ou de la famille religieuse dont elle relève, puis ajoute les siennes.
- **Canon 368** : les Églises particulières sont d'abord les diocèses ; leur sont assimilés, sauf indication contraire, les prélatures et abbayes territoriales, les vicariats et préfectures apostoliques et les administrations apostoliques érigées de façon stable.
- **Décret du 22 octobre 2021 (canon 838)** : disposent d'un calendrier particulier les diocèses, les instituts de vie consacrée, les sociétés de vie apostolique et les autres ayants droit (*alii ius peculiare habentes*) ; le calendrier diocésain tient compte des calendriers nationaux et régionaux.

Principes retenus :

- Un calendrier diocésain intègre les propres nationaux, régionaux ou plus étendus avant les propres diocésains.
- Le calendrier d'une famille religieuse est une composition distincte : il ne reçoit pas automatiquement le calendrier diocésain des lieux où résident ses membres.
- Une inclusion exprime la contribution complète du propre amont visé, non une sélection de ses célébrations. Un retrait se déclare séparément ([ADR-016](ADR-016-composition-exclusions.md)).
- La catégorie `dioecesana/` n'est pas limitée aux diocèses au sens étroit ; `alia/` reçoit les propres qui ne relèvent d'aucune des autres catégories. Ces dossiers classent des sources ; ils ne reproduisent pas le droit canonique.

Ces textes fondent le principe de composition. Les contraintes de modélisation — un seul `include` par période, chaîne transitive, granularité annuelle — sont des choix du projet, non des prescriptions canoniques.

## Registre effectif

Résultat entièrement résolu de la fusion pour une cible et son horizon temporel. Chaque période active possède temporalité, `precedence`, `nature`, `color` ; chaque célébration possède une `class`. Les références de transfert et les combinaisons de champs y sont vérifiées à nouveau. C'est la seule entrée de la résolution.

## Cohérence des artefacts

Le `.kald` et les `.lits` d'une cible consomment **la même** composition. L'i18n n'a pas de sélection de sources propre ([ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>)).

La syntaxe est définie par le [contrat YAML](../../contracts/liturgical-scheme.md), §1 à §5.

## Conséquences

- Ajouter un propre conforme au modèle de données et aux règles de composition existants ne nécessite aucune modification des formats binaires ni du Core.
- La composition a un coût nul à l'exécution.
- Une même célébration peut différer d'une cible à l'autre ; son identité reste commune ([ADR-014](ADR-014-global-identity.md)).
