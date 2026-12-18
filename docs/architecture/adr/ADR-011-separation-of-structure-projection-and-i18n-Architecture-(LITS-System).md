# ADR-011 — Séparation structure / texte et format `.lits`

**Statut** : Accepté
**Portée** : i18n — résolution par la Forge, format `.lits` version 2, lecture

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
[ En-tête 88 o ][ Entry Table n × 14 o ][ String Pool ]
```

| En-tête | Champ |
| --- | --- |
| 0..4 | magic `LITS` |
| 4..6 | version (2) |
| 6..12 | locale : `[A-Za-z0-9_-]{1,6}`, complétée par des zéros |
| 12..16 | `entry_count` |
| 16..20 | `pool_size` |
| 20..24 | réservés, nuls |
| 24..56 | `compat_id` = `checksum` complet du `.kald` apparié (32 octets) |
| 56..88 | `content_sha256` = SHA-256 de `data[0..56]` ∥ `data[88..]` |

La Entry Table commence à l'octet 88 et le String Pool à 88 + `entry_count` × 14 : le format ne porte pas de `pool_offset`. La longueur du fichier est exactement 88 + `entry_count` × 14 + `pool_size`.

| Entrée | Champ |
| --- | --- |
| 0..2 | `feast_id` |
| 2..4 | `from` |
| 4..6 | `to` |
| 6..10 | `label_offset` (relatif au pool) |
| 10..14 | `annotation_offset` ; `0xFFFF_FFFF` = absente |

- Entrées strictement triées par (`feast_id`, `from`), avec `from ≤ to` et sans chevauchement de périodes pour un même `feast_id`.
- Chaînes UTF-8 terminées par `0x00` ; tout offset désigne le début d'une chaîne du pool.
- Recherche : dichotomie sur `feast_id`, puis parcours de ses K périodes — O(log N + K).
- Les chaînes retournées empruntent le tampon de l'appelant : ni allocation ni copie.

## Trois propriétés à ne pas confondre

| Propriété | Garantie |
| --- | --- |
| Intégrité du `.lits` | `content_sha256`, plus validation complète du contenu à l'ouverture |
| Compatibilité du `.lits` | `compat_id` égal au `checksum` du `.kald`, **contrôlé par le Core** à l'ouverture d'une paire |
| Fraîcheur des libellés | **non garantie** |

Le `compat_id` identifie le `.kald` exact, non les libellés : des libellés modifiés sans changement du `.kald` gardent le même `compat_id`. Comme le `checksum` couvre l'en-tête du `.kald`, l'appariement vaut aussi pour son rite, son `variant_id`, son `epoch` et son `range` ([ADR-000](ADR-000-binary-validation-and-integrity-strategy.md)). Comme le SHA-256, il détecte une discordance accidentelle ; il n'authentifie pas la provenance (limite posée par l'[ADR-000](ADR-000-binary-validation-and-integrity-strategy.md)).

## Ouverture et lecture

Les niveaux de validation sont posés par l'[ADR-000](ADR-000-binary-validation-and-integrity-strategy.md) ; cette section définit le contrat propre au `.lits`.

**Validation avant usage.** `LitsProvider::new` valide entièrement le tampon, une fois : magic, version 2, octets réservés nuls, locale, longueur exacte, `content_sha256`, puis les invariants du String Pool et de l'Entry Table. Le fournisseur n'existe qu'après ce succès. Les lectures ne recalculent aucune empreinte.

**Ouverture d'une paire.** `kal_open_pair` valide entièrement le `.kald`, puis le `.lits`, puis compare `compat_id` au `checksum`. Toute erreur laisse la poignée fermée. Codes : -2 à -11 pour le `.kald`, -30 à -35 pour le `.lits`, `KAL_ERR_COMPAT_MISMATCH` (-22) pour l'appariement.

**Poignée.** `KalLitsHandle` est opaque : son contenu ne fait pas partie du contrat. Seule une ouverture réussie produit une poignée ouverte ; une poignée fermée retourne `KAL_ERR_NULL_PTR` à toute lecture.

**Tampon.** La poignée désigne le tampon `.lits` sans l'emprunter. Il reste vivant au moins aussi longtemps que la poignée et immuable pendant qu'elle est lue. Le Core n'offre pas de fermeture : l'hôte invalide la poignée en la rendant fermée, ou l'abandonne, avant de libérer, remplacer ou modifier le tampon. Une poignée conservée sur un tampon libéré ou modifié viole le contrat.

**Résultat d'une lecture.** `LitsProvider::get` retourne `Result<Option<_>, LitsError>`. `Ok(None)` est une absence réelle dans un fichier valide ; `Err` est une anomalie, jamais une absence. En FFI, `kal_lits_get` retourne `KAL_ENGINE_OK` (trouvé), `KAL_LITS_ABSENT` (1, absent) ou un code négatif (erreur).

**Parcours WASM en deux commits.** Le pont suit les états `Uninit`, `KaldLoaded`, `Ready`.

1. `alloc_kald`, écriture du `.kald`, `commit_kald` : validation complète, état `KaldLoaded`.
2. `alloc_lits`, écriture du `.lits`, `commit_lits` : validation complète et comparaison de `compat_id` au `checksum` déjà validé, sans nouveau SHA-256 du `.kald` ; état `Ready`.

`alloc_kald` et `commit_kald` invalident tout l'état. `alloc_lits` et `commit_lits` n'invalident que le `.lits` : un `.kald` validé est conservé. Après un `commit_kald` réussi, un échec de `commit_lits` conserve le `.kald` validé (état `KaldLoaded`).

**Package Dart.** `load()` libère d'abord le chargement précédent, puis appelle `kal_open_pair` une fois. La poignée est libérée avant son tampon.

## Publication

La Forge compile dans un répertoire temporaire. Elle revalide chaque `.lits` écrit et refuse de publier un couple `.kald` / `.lits` dont le `compat_id` diffère du `checksum` du `.kald`. Les déplacements vers la destination (les `.lits`, puis le `.kald`) ne forment pas une opération atomique.

## Conséquences

- Ajouter une locale ou corriger un libellé ne modifie pas le `.kald`.
- Le consommateur choisit un fichier par locale ; il ne fusionne rien.
