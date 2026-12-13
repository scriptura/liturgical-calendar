# ADR-000 — Validation et intégrité des artefacts binaires

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : artefacts `.kald` et `.lits` — production par la Forge, contrôle par le consommateur

## Décision

La confiance repose sur des artefacts vérifiables : la Forge les valide à la production, le consommateur les valide au chargement, les lectures ne refont que les contrôles bornés en O(1).

Trois garanties distinctes existent. Aucune ne remplace les deux autres.

| Garantie | Porteur | Contrôlée par |
| --- | --- | --- |
| **Intégrité du contenu du** du `.kald` hors en-tête | SHA-256 dans l'en-tête | validation complète |
| **Compatibilité** `.lits` / `.kald` | `build_id` (8 octets) dans le `.lits` | couche consommatrice, non le Core — [§ `.lits`](#lits) ([ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>)) |
| **Déterminisme** de la compilation | mêmes sources, mêmes octets | tests de la Forge |

## Niveaux de validation du `.kald`

| Niveau | Fonction | Coût | Contrôles |
| --- | --- | --- | --- |
| Structurel | `kal_validate_header_fast` | O(1) | taille minimale, magic `KALD`, version exacte, offsets et taille du fichier, `entry_count = range × 366`, `layout_discriminant`, octets réservés nuls |
| Complet | `kal_validate_header` | O(taille) | niveau structurel, puis SHA-256 |

- Le SHA-256 couvre `Feast Registry ∥ Timeline ∥ Secondary Pool`. **L'en-tête en est exclu** : ses champs ne sont protégés que par les contrôles structurels, qui ne portent pas sur tous.
- L'égalité `entry_count = range × 366` est un contrôle de cohérence de l'en-tête, non une preuve d'intégrité. Elle est calculée sans débordement possible ; son échec retourne `KAL_ERR_FILE_SIZE`.
- La validation complète est **appelée explicitement par le consommateur**, une fois, au chargement. Aucune lecture ne la déclenche.
- Les lectures (`kal_read_entry`, `kal_read_feast`, `kal_read_secondary`, `kal_scan_flags`) refont le contrôle structurel et vérifient les bornes de leurs accès. Elles ne vérifient pas le SHA-256. Exception : `kal_read_secondary` avec `count = 0` retourne sans lire le `.kald`.
- Tout échec produit un code `KAL_ERR_*` ; aucune validation n'alloue.

## Production

La Forge produit un artefact conforme au layout de l'[ADR-006](ADR-006-binary-layout-and-vesperal-projection.md) : cardinalité de la Timeline, références dans les bornes, bits et octets réservés nuls. Ces propriétés résultent de la construction. Avant d'écrire le `.kald`, la Forge applique la validation complète au tampon, qui ne recontrôle que ce que le tableau ci-dessus énonce.

## Contrôles à la lecture

Chaque lecture ajoute au contrôle structurel les contrôles suivants :

| Fonction | Contrôles propres | Non contrôlé |
| --- | --- | --- |
| `kal_read_entry` | `doy` ≤ 365, année dans la couverture, accès dans le tampon | contenu de l'entrée, rendu tel quel |
| `kal_read_feast` | `registry_index` dans `1..=registry_count` | contenu de la `FeastEntry`, rendu tel quel |
| `kal_read_secondary` | capacité de sortie ≥ `count`, segment dans le pool | index lus dans le pool, rendus sans validation |
| `kal_scan_flags` | plage d'années dans la couverture, capacité de sortie | célébrations secondaires, non parcourues |

`kal_scan_flags` ignore une référence primaire supérieure à `registry_count` avant tout accès au registre. Ignorer une référence n'est pas la signaler : **aucun contrôle ne valide l'ensemble des références du binaire**. Un index secondaire invalide n'est refusé que s'il est ensuite passé à `kal_read_feast`.

## Propriétés non vérifiées

- **`epoch`** : une altération isolée est indétectable et décale toutes les années lues.
- **Couverture** : une modification conjointe de `range`, `entry_count` et des champs de section qui reste cohérente avec la taille du fichier passe la validation, même complète.
- **Positivité de `range`** : le contrat de format ne l'exige ni ne l'exclut, et le Core ne la vérifie pas. Comportement observé : un en-tête avec `range = 0` et `entry_count = 0` passe la validation, mais toute lecture par année échoue avec `KAL_ERR_INDEX_OOB`.
- **`variant_id`, `feast_id_base`** : aucun contrôle.
- **Contenu des sections** : aucun des deux niveaux de validation ne contrôle les références, les bits et octets réservés des entrées ni les domaines de valeurs. Le SHA-256 détecte une corruption du contenu, non sa non-conformité.

## Évolution du format

- La version est comparée strictement : aucune compatibilité ascendante implicite.
- Le `layout_discriminant` encode la taille, les offsets de champs de `TimelineEntry` et la version ; un Core et un artefact de schémas différents se rejettent.
- Les octets réservés doivent être nuls : leur donner un sens impose une nouvelle version.

## `.lits`

Le `.lits` n'a pas d'empreinte propre. Sa construction par le Core (`LitsProvider::new`) contrôle le magic, la version et la cohérence des sections, non le contenu.

Le format porte le `build_id` (8 premiers octets du SHA-256 du `.kald`) ; sa présence ne vaut pas vérification. Le Core l'expose (`build_id()`) sans le comparer. La comparaison revient à la couche qui associe les deux fichiers :

| Couche | Comparaison |
| --- | --- |
| Pont WASM | à la validation du `.lits` (`kal_wasm_commit_lits`) ; échec : `KAL_ERR_BUILD_ID_MISMATCH` |
| Package Dart `liturgical_calendar_flutter` | dans `load()` ; échec : `KalBuildIdMismatchException` |
| `kal-read` | au chargement, si un `.lits` est lu |
| Intégration directe du Core (FFI ou façade Rust) | à la charge de l'appelant |

À la production, la Forge refuse de publier un couple `.kald` / `.lits` discordant ([ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>)).

## Déterminisme

La reproductibilité est définie par l'ensemble des entrées de compilation (cible, sources, locks) et par l'environnement de build (version de la Forge, toolchain) : à entrées et environnement identiques, le SHA-256 est identique. Il en résulte que :

- les structures itérées par la Forge ont un ordre défini (`BTreeMap`, clés de tri totales) ;
- aucun résultat ne dépend de l'ordre de lecture des fichiers.

Ces propriétés sont couvertes par les tests de la Forge (double compilation de la plage complète, ordre des célébrations secondaires).

## Voir aussi

- [ADR-006](ADR-006-binary-layout-and-vesperal-projection.md) — layout du `.kald`
- [ADR-014](ADR-014-global-identity.md) — stabilité des identifiants entre compilations
