# ADR-007 — Neutralité du slug

**Statut** : Accepté  
**Date d'adoption** : 13 décembre 2026  
**Dernière révision** : 20 décembre 2026  
**Portée** : nommage des célébrations du corpus

## Décision

Le slug désigne la personne, l'événement, la célébration, la dévotion ou le lieu auquel se rapporte une entrée du corpus.

**Il n'encode aucune propriété liturgique mutable ou calculable** : rang, préséance, nature, classe, couleur, temporalité ou provenance.

Le slug est **stable et opaque pour la Forge** : son contenu lexical peut être significatif pour le lecteur, mais aucune propriété liturgique n'en est déduite.

### Neutralité des noms de personnes

Lorsqu'un slug désigne une personne, il est construit à partir de son nom, sans préfixe ni suffixe ajoutant une qualification personnelle.

Sont notamment exclus les éléments exprimant :

- le statut de saint ou de bienheureux (`sancti_`, `sanctae_`, `beati_`, `beatae_`, etc.) ;
- le martyre (`martyris`, `martyrum`, etc.) ;
- la virginité ou tout autre état personnel ;
- l'état clérical ou religieux (`presbyteri`, `religiosi`, etc.) ;
- une fonction ou un titre ecclésiastique (`episcopi`, `doctoris_ecclesiae`, etc.).

Cette exclusion s'applique même lorsque la qualification correspond au statut actuel de la personne. Elle peut évoluer sans que son identité change.

Exemples :

| Forme retenue | Forme à exclure |
|---|---|
| `claudii_la_colombiere` | `sancti_claudii_la_colombiere` |
| `iacobi_berthieu` | `sancti_iacobi_berthieu` |
| `marcellini_champagnat` | `beati_marcellini_champagnat` |

### Éléments lexicaux du nom conventionnel

La neutralité du slug n'impose pas de supprimer les éléments lexicaux qui appartiennent au nom conventionnel d'une célébration, d'une dévotion ou d'un lieu.

Ces éléments sont admis lorsqu'ils participent à la désignation elle-même et ne constituent pas une qualification personnelle ajoutée au nom d'un individu.

Exemples de désignations conventionnelles admises :

- `beatae_mariae_virginis_a_rosario`
- `beatae_mariae_virginis_de_lourdes`
- `sanctae_familiae_iesu_mariae_et_ioseph`
- `sanctissimi_corporis_et_sanguinis_christi`
- `sanctissimi_nominis_iesu`

De même, les éléments lexicaux appartenant au nom conventionnel d'une cathédrale, d'une église ou d'un sanctuaire sont conservés, y compris lorsqu'ils comportent `sancti_`.

La distinction repose sur le référent désigné :

- une qualification personnelle mutable est exclue ;
- un élément constitutif du nom conventionnel de la célébration, de la dévotion ou du lieu est admis.

La Forge ne déduit aucune propriété liturgique de ces éléments lexicaux.

### Stabilité et opacité

Le slug est stable et opaque :

- syntaxe `[a-z][a-z0-9_]*`, tirée du nom de fichier ;
- aucune signification liturgique n'est extraite de son contenu ;
- son ordre lexicographique ne sert qu'à établir des ordres déterministes ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md), [ADR-002](ADR-002-declarative-transfers.md), [ADR-014](ADR-014-global-identity.md)) ;
- le renommer crée une autre identité ([ADR-014](ADR-014-global-identity.md)).

> **INV-CORPUS-1** : un changement de statut, de rang ou de source d'une célébration ne change pas son slug.

## Les propriétés variables vivent dans les données

Les propriétés susceptibles d'évoluer sont portées par les données correspondantes :

- Propriétés liturgiques : dans la célébration et son `history`.
- Libellés, dont le titre de sainteté : dans les dictionnaires i18n, historisés.

Exemple : le statut de Marcellin Champagnat évolue sans changement de son identité.

```yaml
# i18n/la/<slug>.yaml
version: 1
history:
  - from: 1970
    label: "B. Marcellini Champagnat, presbyteri"
  - from: 1999 # Canonisation par Jean-Paul II le 18 avril 1999
    label: "S. Marcellini Champagnat, presbyteri"
```

Le slug reste `marcellini_champagnat` sur les deux périodes.

## Justification

Encoder un statut ou une autre propriété personnelle mutable dans la clé transforme une évolution liturgique ordinaire en changement d'identité : nouveau FeastID, références externes orphelines.

De même, encoder une propriété liturgique calculable ou une provenance dans le slug ferait dépendre l'identité de données qui appartiennent à d'autres dimensions du modèle.

La neutralité permet de conserver une identité stable indépendamment de l'évolution du statut d'une personne, du rang d'une célébration ou de la source qui la déclare.

## Conséquences

- Le slug ne renseigne pas sur le statut courant d'une personne ni sur les propriétés liturgiques de la célébration.
- Les qualifications personnelles sont portées par les données appropriées, notamment les dictionnaires i18n historisés.
- Les éléments lexicaux constitutifs d'un nom conventionnel restent admis : leur présence ne constitue pas un encodage de propriété liturgique.
- La neutralité est sémantique : la Forge contrôle la syntaxe, la revue du corpus contrôle le sens.
- Renommer un slug crée une nouvelle identité.
