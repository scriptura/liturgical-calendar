# ADR-007 — Neutralité du slug

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : nommage des célébrations du corpus

## Décision

Le slug désigne la personne ou l'événement célébré. **Il n'encode aucune propriété liturgique mutable ou calculable** : rang, préséance, nature, classe, couleur, temporalité, provenance.

Les éléments lexicaux du nom conventionnel sont admis (`sanctae_…`, `hadriani_martyris`) : ils servent à désigner, et la Forge n'en déduit rien.

Le slug est **stable et opaque** :

- syntaxe `[a-z][a-z0-9_]*`, tirée du nom de fichier ;
- aucune signification n'est extraite de son contenu ; son ordre lexicographique ne sert qu'à établir des ordres déterministes ([ADR-012](ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md), [ADR-002](ADR-002-declarative-transfers.md), [ADR-014](ADR-014-global-identity.md)) ;
- le renommer crée une autre identité ([ADR-014](ADR-014-global-identity.md)).

> **INV-CORPUS-1** : un changement de statut, de rang ou de source d'une célébration ne change pas son slug.

## Les propriétés variables vivent dans les données

- Propriétés liturgiques : dans la célébration et son `history`.
- Libellés, dont le titre de sainteté : dans les dictionnaires i18n, historisés.

```yaml
# i18n/la/<slug>.yaml
version: 1
history:
  - from: 1970
    label: "B. Marcellini Champagnat, presbyteri"
  - from: 1999 # Canonisation par Jean-Paul II le 18 avril 1999
    label: "S. Marcellini Champagnat, presbyteri"
```

## Justification

Encoder un statut dans la clé transforme une évolution liturgique ordinaire en changement d'identité : nouveau FeastID, références externes orphelines.

## Conséquences

- Le slug ne renseigne pas sur le statut courant.
- La neutralité est sémantique : la Forge contrôle la syntaxe, la revue du corpus contrôle le sens.
