# ADR-014 — Identité globale : slugs, FeastID, `variant_id`

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : identifiants stables d'un rite

## Décision

Le **slug** est la seule identité d'une célébration ou d'une férie dans le corpus. Aucun fichier ne déclare d'identifiant numérique. La Forge attribue les identifiants et les épingle dans deux registres persistants (*locks*) par rite, versionnés avec le corpus :

| Registre | Identifie | Clé | Politique |
| --- | --- | --- | --- |
| `feast_registry.lock` | une célébration | slug | séquence monotone globale |
| `variant_registry.lock` | la cible d'un `.kald` | `<rite>/<source>` | réservation explicite, plus petit identifiant libre |

Les deux mécanismes sont indépendants : les règles de l'un ne s'appliquent pas à l'autre.

## Univers d'identité

L'identité d'une célébration est **globale au rite**. Une célébration a le même FeastID dans tous les artefacts.

- **Sources examinées** : toutes les sources non `DRAFT` du rite, indépendamment de la cible demandée, de la composition et de l'année. Le filtrage est défini par [ADR-017](ADR-017-draft-markers.md).
- **Fichiers examinés** : les `.yaml` et `.yml` de `temporale/` et `sanctorale/`, récursivement. Un fichier vide ne déclare rien.
- **Introductrice** d'un slug : source dont le fichier porte un `history` non vide. L'applicabilité temporelle des entrées n'est pas une condition. Un `history: []` est une erreur.
- **Présence** : tout slug déclaré a au moins une introductrice, sinon `IdentityWithoutIntroducer`. Un fichier sans `history` n'introduit rien, mais maintient le slug présent.
- **`class`** : les déclarations explicites d'un même slug sont identiques dans toutes les sources, sinon `ClassConflict`.

Un défaut d'identité dans une source quelconque, incluse ou non dans la cible, fait échouer toute l'invocation.

## Identités fériales

Les féries ordinaires ne sont pas déclarées une par une. Une configuration unique, `generale/feriae/feriae.yaml`, les introduit par le produit de dimensions déclarées, famille par famille. Elle est placée hors de `temporale/`, réservé aux fichiers de célébration.

| Famille | Dimensions | Domaine |
| --- | --- | --- |
| `per_annum` | semaine, jour | 1–34, lundi–samedi |
| `adventus` | semaine, jour | 1–3 |
| `adventus_17_24` | semaine, jour | 3–4 |
| `nativitas_octava` | jour de l'octave | 5–7 |
| `ante_epiphaniam` | jour | lundi–samedi |
| `post_epiphaniam` | jour | lundi–samedi |
| `post_cineres` | jour | jeudi–samedi |
| `quadragesima` | semaine, jour | 1–5 |
| `paschale` | semaine, jour | 2–7 |

`adventus` et `adventus_17_24` partagent leur désignation mais restent deux identités : leur préséance diffère. `ante_epiphaniam` et `post_epiphaniam` couvrent les féries du 2 janvier au samedi avant le Baptême ; elles partagent leur désignation et se distinguent par l'annotation.

La Semaine sainte et l'octave de Pâques ne sont pas des familles : elles restent des célébrations. La configuration ne porte aucune borne de saison. La combinaison « samedi de la 3e semaine de l'Avent » n'a jamais lieu : elle doit figurer dans `except`.

- **Slug** : modèle déclaré par famille. `{weekday}` prend le jeton de `weekday_slugs` ; `{week}` et `{day}` s'écrivent en chiffres romains minuscules. Modifier un modèle renomme des identités.
- **Réservation** : les slugs développés rejoignent l'univers d'identité comme introduits par `generale`, puis suivent le cycle de vie ci-dessous. Ils n'ont ni `class` ni `history`. Un fichier de célébration portant l'un d'eux est une erreur, comme une déclaration fériale hors de `generale`.
- **Libellés** : `generale/i18n/{lang}/feriae/feriae.yaml` déclare les jours, une table d'ordinaux, un modèle par famille et, au besoin, une annotation par famille. La Forge les développe en entrées i18n ordinaires : repli latin, latin obligatoire, marqueur `DRAFT` de la locale. Les `.lits` contiennent les libellés complets, permanents sur la plage compilée.
- **Calendrier** : la Forge projette la férie du jour dans le `.kald` lorsqu'elle est principale ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)) ; évincée, elle n'y figure pas. Préséance, nature et couleur sont fixées par famille dans la Forge, sans clé YAML.

## FeastID (u16)

Entier global et **opaque**, dans `1..=65535` ; `0` n'est jamais un FeastID. Sa valeur n'encode ni source, ni propriété liturgique, ni priorité : elle ne sert qu'à identifier. Aucun consommateur ne doit l'interpréter.

## Cycle de vie dans `feast_registry.lock`

| Situation | Effet |
| --- | --- |
| nouveau slug | plus grand FeastID connu + 1, actifs et retirés confondus |
| slug enregistré, sources modifiées | FeastID conservé |
| introductrice retirée, une autre subsiste | FeastID conservé |
| plus aucune introductrice, slug encore présent | `IdentityWithoutIntroducer`, pas de retrait |
| slug absent de toutes les sources non `DRAFT` | identifiant réservé (*tombstone*) |
| slug réintroduit | récupère son FeastID |
| identifiant `65535` atteint | `FeastIDExhausted` |

L'allocation suit l'ordre lexicographique des nouveaux slugs. Les identifiants libres sous le maximum ne sont pas réutilisés.

La synchronisation est transactionnelle : en cas d'erreur, le registre n'est pas modifié. Il est rejeté au chargement si un identifiant est mal formé (valeur nulle), en double, ou si un slug y figure plus d'une fois.

À corpus et registre initial identiques, le fichier produit est identique. Il est écrit dès que la synchronisation réussit, avant et indépendamment des compilations.

> **INV-FORGE-3** : tant que le registre faisant autorité est conservé, un slug n'a qu'un FeastID au cours de sa vie et un FeastID n'est jamais réattribué à un autre slug.

## `variant_registry.lock`

Le `variant_id` est unique **au sein d'un rite**, pas entre rites. Le Core ne l'interprète pas.

| Situation | Effet |
| --- | --- |
| `kal-forge --reserve-variants` | chaque source non `DRAFT` du rite sans réservation reçoit le plus petit entier positif absent des `entries` et des `tombstones` |
| compilation d'une cible réservée | lecture seule du registre |
| compilation d'une cible non réservée | erreur avant toute écriture |
| cible disparue du corpus | entrée conservée ; la Forge ne crée pas de *tombstone* |
| cible réintroduite sous la même clé | récupère son identifiant |

**Postcondition de `--reserve-variants`** : une exécution réussie réserve toutes les sources découvertes pour le rite (`generale`, `conferentiarum/*`, `dioecesana/*`, `alia/*`, hors sources `DRAFT`), qu'elles compilent ou non. La découverte est celle de l'univers d'identité.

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
- Le registre est borné à 65535 identifiants sur toute sa vie.
