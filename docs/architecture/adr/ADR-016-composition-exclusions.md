# ADR-016 — Exclusion explicite des célébrations dans la composition

**Statut** : Accepté\
**Date** : 22 décembre 2026  
**Portée** : composition des sources et présence effective des célébrations dans une cible

## Contexte

La composition d'une cible assemble une chaîne ordonnée de sources, du calendrier général vers les propres plus spécifiques.

Le modèle actuel permet à une source spécifique de compléter ou de surcharger les données d'une célébration héritée. Il ne permet pas de déclarer qu'une célébration héritée ne fait pas partie du calendrier résultant.

L'absence d'une déclaration locale signifie héritage. Elle ne peut donc pas exprimer un retrait.

Cette limite apparaît notamment lorsqu'une célébration collective du calendrier général est remplacée, dans un propre, par plusieurs célébrations distinctes.

Exemple :

- le calendrier général célèbre Corneille et Cyprien ensemble ;
- le propre d'Afrique septentrionale célèbre Corneille et Cyprien séparément ;
- le propre ne doit pas conserver en plus la célébration commune héritée.

Détourner le slug collectif pour le réattribuer à l'une des personnes confondrait deux identités différentes. Renommer ou supprimer la célébration générale serait également incorrect, puisqu'elle reste applicable aux autres cibles.

## Décision

Une source peut déclarer, dans son `composition.yaml`, l'exclusion explicite d'une ou plusieurs célébrations héritées.

L'exclusion est :

- locale à la composition de la cible ;
- limitée à la période de l'entrée `history` qui la porte ;
- appliquée uniquement aux célébrations héritées des sources moins spécifiques ;
- sans effet sur les déclarations des autres cibles ;
- sans effet sur l'identité globale du slug.

Elle ne constitue ni une suppression dans le corpus, ni un tombstone d'identité, ni un renommage.

### Syntaxe retenue

Une entrée de `composition.yaml` peut porter une clé facultative `exclude`, contenant une liste non vide de slugs.

```yaml
version: 1

history:
  - from: 1969
    exclude:
      - cornelii_et_cypriani
```

L'absence de `exclude` signifie qu'aucune célébration héritée n'est exclue par cette entrée.

La clé suit les mêmes bornes temporelles que les autres propriétés de `history`. Une modification de l'exclusion s'exprime donc par une nouvelle entrée temporelle, et non par une mutation rétroactive des déclarations du calendrier général.

## Sémantique

### Application dans la chaîne de composition

Pour une cible et une année données, les sources sont traitées dans leur ordre de composition, de la moins spécifique à la plus spécifique.

Lorsqu'une source est appliquée :

1. ses exclusions actives sont appliquées aux célébrations déjà présentes dans le résultat des sources moins spécifiques ;
2. ses propres déclarations de célébrations sont ensuite intégrées selon les règles normales de fusion.

Une exclusion ne peut donc concerner qu'une célébration héritée à ce niveau de la chaîne. Elle ne peut pas retirer une célébration qui n'existe que dans une source plus spécifique.

Une exclusion active retire le slug de l'ensemble effectif de la cible pour l'année considérée. Elle ne modifie aucun fichier de célébration des sources précédentes.

Lorsque la période de l'exclusion prend fin, la célébration héritée redevient présente, sauf si une autre règle active l'exclut.

### Réintroduction par une source plus spécifique

Une source plus spécifique peut réintroduire explicitement un slug exclu par une source intermédiaire, en le déclarant elle-même avec un `history` actif.

Cette réintroduction est une déclaration propre de cette source. Elle ne restaure pas automatiquement les données de l'entrée exclue et ne transforme pas l'exclusion précédente.

Un fichier local sans `history` ne réintroduit pas une célébration exclue : il ne peut que compléter une célébration déjà présente dans le résultat hérité.

### Indépendance de l'identité globale

L'exclusion ne modifie pas l'univers global des slugs.

Une célébration exclue d'une cible :

- reste déclarée dans sa source d'origine ;
- conserve son identité et son FeastID ;
- reste disponible pour toute autre cible dont la chaîne de composition ne l'exclut pas ;
- n'est pas transformée en tombstone.

Une nouvelle célébration déclarée localement possède sa propre identité. La Forge n'infère aucune relation d'équivalence, de filiation ou de partage d'identité entre une célébration collective exclue et les célébrations individuelles qui lui sont substituées.

### Dictionnaires i18n

La résolution i18n intervient sur l'ensemble effectif des célébrations de la cible, après application des exclusions.

Les dictionnaires d'une célébration exclue ne sont pas produits dans les artefacts de cette cible. Leur présence dans une source héritée reste néanmoins valide : ces mêmes dictionnaires sont nécessaires aux autres cibles qui conservent cette célébration.

Une exclusion ne doit donc pas provoquer une erreur simplement parce qu'un dictionnaire i18n de la célébration demeure présent dans une source de la chaîne.

Un dictionnaire dont le slug est inconnu du corpus reste une erreur selon les règles ordinaires.

## Validation

Les règles suivantes sont normatives :

- `exclude` est facultatif ; lorsqu'il est présent, sa valeur est une liste non vide de slugs conformes à la syntaxe du corpus.
- Un même slug ne peut apparaître qu'une fois dans une liste `exclude`.
- Pour chaque année où une exclusion est active, le slug doit être présent dans le résultat des sources moins spécifiques avant application de l'exclusion. À défaut, l'exclusion est orpheline et la compilation échoue.
- Une source ne peut pas exclure et déclarer simultanément le même slug pour une même période. Cette contradiction est une erreur. Déclarer `memorial_coincidence_policy`, même sans `history`, compte comme une déclaration ; l'exclusion efface la politique héritée.
- Une exclusion ne retire jamais un slug de l'univers global d'identité.
- Une exclusion ne modifie pas les données des sources précédentes.
- Les bornes des entrées `history` suivent les règles temporelles générales du contrat YAML.

Une exclusion orpheline ou contradictoire ne doit être ni ignorée, ni interprétée comme une opération sans effet.

## Exemple : propre d'Afrique septentrionale

Le calendrier général conserve la célébration commune :

```text
generale/
└── sanctorale/
    └── 09/
        └── cornelii_et_cypriani.yaml
```

La composition du propre exclut cette célébration héritée :

```yaml
version: 1

history:
  - from: 1969
    exclude:
      - cornelii_et_cypriani
```

Le propre déclare séparément les deux célébrations :

```text
africae_septentrionalis/
├── composition.yaml
├── sanctorale/
│   ├── cornelii.yaml
│   └── cypriani_carthaginensis.yaml
└── i18n/
    └── la/
        ├── cornelii.yaml
        └── cypriani_carthaginensis.yaml
```

Résultat attendu :

| Cible | Célébrations effectives |
|---|---|
| `generale` | Corneille et Cyprien ensemble |
| `conferentiarum/africae_septentrionalis` | Corneille et Cyprien séparément |

La célébration collective demeure intégralement disponible dans le calendrier général. Elle est simplement absente du calendrier d'Afrique septentrionale.

Aucun transfert automatique de données ou d'identité n'est effectué entre la célébration collective et les célébrations individuelles.

## Justification

La composition doit déterminer l'ensemble des célébrations présentes dans une cible, et pas seulement les valeurs qui remplacent celles d'une source moins spécifique.

L'exclusion explicite complète cette responsabilité sans introduire de suppression globale, de renommage artificiel ou de mécanisme de migration d'identité.

Le choix de `composition.yaml` maintient la séparation des responsabilités :

- les fichiers de célébration décrivent les célébrations ;
- les dictionnaires i18n décrivent leurs libellés ;
- la composition détermine quelles déclarations contribuent au calendrier effectif.

L'opération est déclarative, historisée et vérifiable. Elle conserve les données d'origine et permet de reconstituer le résultat d'une cible à partir de sa chaîne de composition.

## Conséquences

- Une cible peut exclure explicitement une célébration héritée sans modifier les autres cibles.
- Une même célébration globale peut être absente d'un propre tout en conservant son identité et sa disponibilité dans le calendrier général.
- Les substitutions entre célébrations collectives et individuelles sont exprimées par l'exclusion de l'entrée héritée et la déclaration des identités distinctes.
- L'ensemble effectif des célébrations doit être établi avant la résolution i18n et la production des artefacts.
- La Forge doit valider les exclusions contre le résultat hérité, année par année.
- Le [contrat YAML](../../contracts/liturgical-scheme.md) documente la syntaxe, les validations et la sémantique de `exclude`.

## Voir aussi

- [ADR-007 — Neutralité du slug](ADR-007-slug-neutrality.md)
- [ADR-013 — Composition des sources](ADR-013-source-composition.md)
- [ADR-014 — Identité globale](ADR-014-global-identity.md)
