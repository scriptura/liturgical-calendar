# ADR-017 — Marqueurs DRAFT du corpus

**Statut** : Accepté
**Date** : 24 décembre 2026
**Portée** : découverte des sources, identités et dictionnaires i18n

## Décision

Une entrée nommée exactement `DRAFT`, fichier ou répertoire, retire un contenu de la production. Son contenu n'est jamais lu. Deux emplacements, et eux seuls, sont reconnus :

| Emplacement | Portée |
| --- | --- |
| `<rite>/<source>/DRAFT` | la source entière |
| `<source>/i18n/<locale>/DRAFT` | les dictionnaires de cette locale pour cette source |

Il n'y a pas de recherche récursive : ailleurs (`temporale/`, `sanctorale/`, `i18n/DRAFT`), le nom n'a aucun sens particulier.

## Source DRAFT

La source est écartée après validation de son identifiant et avant toute lecture de son contenu : `composition.yaml` n'est pas exigé, aucun YAML n'est lu, aucune locale n'est déclarée.

| Situation | Effet |
| --- | --- |
| source non atteinte, non sélectionnée | ignorée |
| cible explicitement sélectionnée | invocation refusée (code 2), aucune écriture |
| référencée par un `include`, toutes périodes confondues | `DraftInclude` (source déclarante et source incluse) ; invocation refusée, aucune écriture |
| `generale` | interdit : `DraftGenerale` |

`CompositionGraph::load` applique les mêmes règles : aucune entrée de compilation ne contourne le filtre.

## Identités

**FeastID** — l'univers courant est formé des seules sources non DRAFT ([ADR-014](ADR-014-global-identity.md)). Un slug déclaré par aucune autre source passe en tombstone à la synchronisation suivante et retrouve le même FeastID au retour de la source. Un slug également déclaré ailleurs reste actif.

**`variant_id`** — identité de cible, indépendante du cycle précédent. `--reserve-variants` ne réserve rien pour une source DRAFT. Une réservation existante est conservée, jamais retirée ni réattribuée.

## Locale DRAFT

La source reste opérationnelle. La locale reste déclarée et produite, son nom reste validé (6 octets), mais aucun dictionnaire de ce répertoire n'est lu : ni syntaxe, ni slug orphelin, ni contribution.

La résolution i18n est inchangée : les valeurs des sources moins spécifiques restent héritées, puis le repli latin s'applique. `la` n'a aucune exception : sans libellé latin effectif, `I18nNoLatinLabel`.

## Conséquences

- Publier ou dépublier une source modifie `feast_registry.lock`.
- Le contenu d'une source DRAFT n'est pas vérifié : ses erreurs apparaissent au retrait du marqueur.
- Une source publiée qui complète sans `history` un slug introduit par la seule source DRAFT provoque `IdentityWithoutIntroducer`.
- Les artefacts déjà présents dans le répertoire de sortie ne sont pas supprimés.

## Invariants

1. Aucun octet d'une source DRAFT, ni d'un dictionnaire de locale DRAFT, n'influence un artefact ni un lock, hors retrait des identités qu'elle seule portait.
2. Un identifiant émis n'est jamais réattribué à une autre clé.
3. `generale` est toujours publiée.
4. Un marqueur ne dispense jamais de l'obligation du latin.
5. Sans marqueur, la compilation est inchangée.

## Tests

`crates/forge/tests/draft_markers.rs` ; inventaire et réservations dans `feast_identity.rs` et `variant_reservations.rs`.
