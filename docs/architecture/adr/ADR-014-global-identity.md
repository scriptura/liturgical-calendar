# ADR-014 — Identité globale : slugs, FeastID, `variant_id`

**Statut** : Accepté
**Portée** : identifiants stables d'un rite

## Décision

Le **slug** est la seule identité d'une célébration dans le corpus. Aucun fichier ne déclare d'identifiant numérique. La Forge attribue les identifiants et les épingle dans des registres persistants (*locks*) versionnés avec le corpus.

L'identité est **globale au rite** : elle est établie sur toutes ses sources, indépendamment de la cible, de la chaîne et de l'année. Une célébration a le même FeastID dans tous les artefacts.

## FeastID (u16)

```
 15 14 | 13 12    | 11 ......... 0
 rang  | category | séquence 1..=4095
```

- **Introductrice** : source qui déclare le slug avec un `history`. Tout slug en a au moins une.
- **Rang** : le plus bas des introductrices — `generale` 0, `conferentiarum/` 1, `dioecesana/` et `alia/` 2.
- **`category`** : celle des introductrices de ce rang, identique entre elles. C'est un compartiment d'allocation, sans sens liturgique.
- Le rang ne donne aucune priorité de résolution.
- `0` n'est jamais un FeastID.

## `feast_registry.lock`

| Situation | Règle |
| --- | --- |
| slug enregistré | son FeastID fait autorité, même si ses sources changent |
| nouveau slug | plus grande séquence connue du compartiment + 1, actifs et retirés confondus |
| slug retiré de tout le rite | identifiant réservé (*tombstone*) |
| slug réintroduit | récupère son FeastID |
| `category` différente de celle encodée | erreur, aucune réallocation |

> **INV-FORGE-3** : un slug n'a qu'un FeastID au cours de sa vie ; un FeastID n'est jamais réattribué à un autre slug.

L'allocation suit l'ordre lexicographique des slugs. Le fichier est déterministe. Il est écrit dès que la synchronisation des identités réussit, avant et indépendamment des compilations.

## `variant_registry.lock`

Le `variant_id` identifie la **cible** d'un `.kald` (clé `<rite>/<source>`). La première compilation lui attribue le plus petit identifiant libre et le réserve aussitôt : la réservation subsiste si la compilation échoue. Un identifiant réservé n'est jamais réattribué. Le Core ne l'interprète pas.

## Frontière

Les slugs ne sont pas présents dans les artefacts. Les consommateurs voient le FeastID, clé de jointure avec le `.lits`.

## Conséquences

- Perdre ou régénérer un lock peut changer des identifiants : les locks font partie des sources.
- Renommer un fichier crée une nouvelle identité ([ADR-007](ADR-007-slug-neutrality.md)).
- Chaque compartiment est borné à 4095 identifiants sur toute la vie du corpus.
