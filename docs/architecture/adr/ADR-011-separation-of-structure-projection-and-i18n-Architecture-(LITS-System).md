# ADR-011 — Séparation structure / texte et format `.lits`

**Statut** : Accepté
**Portée** : i18n — résolution par la Forge, format `.lits` version 1, lecture

## Décision

Le `.kald` porte la structure, sans aucun texte. Le `.lits` porte les textes d'**une locale**, sans aucune règle liturgique. La clé de jointure est le `FeastID` ([ADR-014](ADR-014-global-identity.md)) et l'année.

La Forge résout tout à la compilation : composition des sources, historique et repli. Le consommateur cherche une entrée ; il ne cherche jamais de traduction de remplacement.

## Résolution à la compilation

- Les sources lues sont celles de la composition qui a produit le `.kald` ([ADR-013](ADR-013-source-composition.md)).
- `label` et `annotation` sont résolus séparément, année par année : la source la plus spécifique qui fournit le champ l'emporte.
- Sans label dans la locale, **l'enregistrement latin complet** est utilisé. Avec un label local, l'annotation latine n'est jamais ajoutée.
- Un label latin est obligatoire pour toute année où la célébration existe.
- Le `.lits` couvre tout le registre effectif : un sur-ensemble des célébrations placées dans le `.kald`.

La syntaxe des dictionnaires est définie par le [contrat YAML](../../contracts/liturgical-scheme.md), §8.

## Format (little-endian)

```
[ En-tête 32 o ][ Entry Table n × 14 o ][ String Pool ]
```

| En-tête | Champ |
| --- | --- |
| 0..4 | magic `LITS` |
| 4..6 | version (1) |
| 6..12 | locale, complétée par des zéros |
| 12..20 | `build_id` = 8 premiers octets du SHA-256 du `.kald` |
| 20..24 | `entry_count` |
| 24..28 | `pool_offset` = 32 + `entry_count` × 14 |
| 28..32 | `pool_size` |

| Entrée | Champ |
| --- | --- |
| 0..2 | `feast_id` |
| 2..4 | `from` |
| 4..6 | `to` |
| 6..10 | `label_offset` (relatif au pool) |
| 10..14 | `annotation_offset` ; `0xFFFF_FFFF` = absente |

- Entrées triées par (`feast_id`, `from`).
- Chaînes UTF-8 terminées par `0x00`.
- Recherche : dichotomie sur `feast_id`, puis parcours de ses K périodes — O(log N + K).
- Les chaînes retournées empruntent le tampon de l'appelant : ni allocation ni copie.

## Trois propriétés à ne pas confondre

| Propriété | Garantie |
| --- | --- |
| Intégrité du `.kald` | SHA-256 ([ADR-000](ADR-000-binary-validation-and-integrity-strategy.md)) |
| Compatibilité du `.lits` | égalité des `build_id`, **contrôlée par le consommateur** avant tout accès conjoint |
| Fraîcheur des libellés | **non garantie** |

Le `build_id` identifie la structure : des libellés modifiés sans changement du `.kald` gardent le même `build_id`. Le `.lits` n'a pas d'empreinte propre.

## Publication

La Forge compile dans un répertoire temporaire et refuse de publier un couple `.kald` / `.lits` de `build_id` différents. Les déplacements vers la destination (les `.lits`, puis le `.kald`) ne forment pas une opération atomique.

## Conséquences

- Ajouter une locale ou corriger un libellé ne modifie pas le `.kald`.
- Le consommateur choisit un fichier par locale ; il ne fusionne rien.
