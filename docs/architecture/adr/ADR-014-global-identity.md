# ADR-014 — Identité globale : slugs, FeastID, `variant_id`

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : identifiants stables d'un rite

## Décision

Le **slug** est la seule identité d'une célébration dans le corpus. Aucun fichier ne déclare d'identifiant numérique. La Forge attribue les identifiants et les épingle dans deux registres persistants (*locks*) par rite, versionnés avec le corpus :

| Registre | Identifie | Clé | Politique |
| --- | --- | --- | --- |
| `feast_registry.lock` | une célébration | slug | séquence monotone par compartiment |
| `variant_registry.lock` | la cible d'un `.kald` | `<rite>/<source>` | réservation explicite, plus petit identifiant libre |

Les deux mécanismes sont indépendants : les règles de l'un ne s'appliquent pas à l'autre.

## Univers d'identité

L'identité d'une célébration est **globale au rite**. Une célébration a le même FeastID dans tous les artefacts.

- **Sources examinées** : toutes celles du rite, sources `DRAFT` comprises, indépendamment de la cible demandée, de la composition et de l'année.
- **Fichiers examinés** : les `.yaml` et `.yml` de `temporale/` et `sanctorale/`, récursivement. Un fichier vide ne déclare rien.
- **Introductrice** d'un slug : source dont le fichier porte un `history` non vide. L'applicabilité temporelle des entrées n'est pas une condition. Un `history: []` est une erreur.
- **Présence** : tout slug déclaré a au moins une introductrice, sinon `IdentityWithoutIntroducer`. Un fichier sans `history` n'introduit rien, mais maintient le slug présent.
- **`class`** : les déclarations explicites d'un même slug sont identiques dans toutes les sources, sinon `ClassConflict`.

Un défaut d'identité dans une source quelconque, incluse ou non dans la cible, fait échouer toute l'invocation.

## FeastID (u16)

```
 15 14 | 13 12    | 11 ......... 0
 rang  | category | séquence 1..=4095
```

`0` n'est jamais un FeastID. Le rang de source et `category` forment le **compartiment d'allocation**. Ni l'un ni l'autre ne porte de sens liturgique ni ne donne de priorité de résolution.

Ils n'ont pas le même statut après l'allocation :

| Champ | À la première allocation | Ensuite |
| --- | --- | --- |
| rang | plus bas rang de source des introductrices : `generale` 0, `conferentiarum/` 1, `dioecesana/` et `alia/` 2 | ni recalculé, ni comparé |
| `category` | celle des introductrices de ce rang de source | vérifiée à chaque synchronisation |

Le rang de source encodé est donc celui de la première allocation, pas une propriété des sources actuelles.

**Cohérence de `category`** :

- les introductrices du rang de source minimal **actuel** déclarent la même valeur, sinon `CategoryConflict` ;
- les déclarations des introductrices de rang de source supérieur ne la déterminent pas ;
- cette valeur égale celle encodée dans le FeastID, sinon `FeastIdCategoryMismatch`, sans réallocation.

Ajouter ou retirer une introductrice de rang de source minimal peut donc provoquer l'erreur, si la valeur qui fait foi change.

## Cycle de vie dans `feast_registry.lock`

| Situation | Effet |
| --- | --- |
| nouveau slug | plus grande séquence connue du compartiment + 1, actifs et retirés confondus |
| slug enregistré, sources modifiées | FeastID conservé, sous réserve de la cohérence de `category` |
| introductrice de rang de source minimal retirée, une autre subsiste | FeastID conservé, rang de source encodé compris |
| plus aucune introductrice, slug encore présent | `IdentityWithoutIntroducer`, pas de retrait |
| slug absent de toutes les sources | identifiant réservé (*tombstone*) |
| slug réintroduit | récupère son FeastID, sous réserve de la cohérence de `category` |
| compartiment saturé | `FeastIDExhausted` |

L'allocation suit l'ordre lexicographique des nouveaux slugs. Les séquences libres sous le maximum d'un compartiment ne sont pas réutilisées.

La synchronisation est transactionnelle : en cas d'erreur, le registre n'est pas modifié. Il est rejeté au chargement si un identifiant est mal formé (séquence nulle, rang de source `11`), en double, ou si un slug y figure plus d'une fois.

À corpus et registre initial identiques, le fichier produit est identique. Il est écrit dès que la synchronisation réussit, avant et indépendamment des compilations.

> **INV-FORGE-3** : tant que le registre faisant autorité est conservé, un slug n'a qu'un FeastID au cours de sa vie et un FeastID n'est jamais réattribué à un autre slug.

## `variant_registry.lock`

Le `variant_id` est unique **au sein d'un rite**, pas entre rites. Le Core ne l'interprète pas.

| Situation | Effet |
| --- | --- |
| `kal-forge --reserve-variants` | chaque source du rite sans réservation reçoit le plus petit entier positif absent des `entries` et des `tombstones` |
| compilation d'une cible réservée | lecture seule du registre |
| compilation d'une cible non réservée | erreur avant toute écriture |
| cible disparue du corpus | entrée conservée ; la Forge ne crée pas de *tombstone* |
| cible réintroduite sous la même clé | récupère son identifiant |

**Postcondition de `--reserve-variants`** : une exécution réussie réserve toutes les sources découvertes pour le rite (`generale`, `conferentiarum/*`, `dioecesana/*`, `alia/*`), qu'elles compilent ou non. La découverte est celle de l'univers d'identité.

La compilation exige la réservation des cibles demandées. Elle ne crée aucune réservation et ne modifie pas le registre. Une source ajoutée ensuite au corpus doit être réservée avant d'être compilée : le registre n'est pas exhaustif en permanence.

L'allocation suit l'ordre trié des clés : à corpus et registre initial identiques, le registre produit est identique, quels que soient la machine et les cibles compilées.

Les *tombstones* présents dans le registre restent des réservations.

Au chargement, un identifiant nul ou un doublon, entre `entries`, entre `tombstones` ou de l'un à l'autre, est une erreur. Aucune cible n'est alors compilée et le registre fautif n'est pas réécrit. Deux branches ayant réservé le même identifiant sont rejetées par ce contrôle.

Tant que le registre faisant autorité est conservé, un `variant_id` réservé n'est jamais attribué à une autre cible.

## Ordre des effets de bord

Une compilation procède dans cet ordre :

1. chargement et validation de `variant_registry.lock` ;
2. contrôle des réservations de toutes les cibles demandées ; une seule absence rejette l'invocation entière ;
3. synchronisation et écriture de `feast_registry.lock` ;
4. compilation de chaque cible.

Un échec aux étapes 1 ou 2 n'écrit rien.

`--reserve-variants` ne compile pas et n'écrit que `variant_registry.lock`.

## Frontière

Les slugs ne sont pas présents dans les artefacts. Les consommateurs voient le FeastID, clé de jointure avec le `.lits`.

## Conséquences

- Les locks font partie des sources.
- Les réservations perdues ne sont pas reconstituables :
  - un `feast_registry.lock` absent est traité comme une initialisation : les FeastID réalloués peuvent différer, et un identifiant retiré peut être réattribué ;
  - un `variant_registry.lock` absent bloque la compilation ; une nouvelle réservation peut attribuer d'autres identifiants.
- Renommer un fichier de célébration crée une nouvelle identité ([ADR-007](ADR-007-slug-neutrality.md)). Renommer le répertoire d'une cible crée une nouvelle clé.
- Chaque compartiment est borné à 4095 identifiants sur toute la vie du registre.
