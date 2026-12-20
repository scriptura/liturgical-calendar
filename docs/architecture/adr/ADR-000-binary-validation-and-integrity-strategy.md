# ADR-000 — Validation et intégrité des artefacts binaires

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : artefacts `.kald` et `.lits` — production par la Forge, contrôle par le consommateur

## Décision

La confiance repose sur des artefacts vérifiables : la Forge les valide à la production, le consommateur les valide au chargement, les lectures ne refont que les contrôles bornés en O(1).

Trois garanties distinctes existent. Aucune ne remplace les deux autres.

| Garantie | Porteur | Contrôlée par |
| --- | --- | --- |
| **Intégrité** d'un artefact | `checksum` du `.kald` (SHA-256 du fichier hors de son emplacement) ; `content_sha256` du `.lits` | validation complète de chaque fichier |
| **Compatibilité** `.lits` / `.kald` | `compat_id` (32 octets) dans le `.lits` = `checksum` du `.kald` | le Core, à l'ouverture d'une paire — [§ `.lits`](#lits) |
| **Déterminisme** de la compilation | mêmes sources, mêmes octets | tests de la Forge |

### Limite : intégrité n'est pas authenticité

Le SHA-256 détecte une altération accidentelle. Il ne garantit ni l'authenticité ni la provenance d'un artefact : un acteur capable de modifier un fichier peut recalculer son empreinte. Le projet ne fournit ni signature cryptographique ni MAC.

## Niveaux de validation du `.kald`

| Niveau | Fonction | Coût | Contrôles |
| --- | --- | --- | --- |
| Structurel | `kal_validate_header_fast` | O(1) | taille minimale, magic `KALD`, version exacte, offsets et taille du fichier, `entry_count = range × 366`, `layout_discriminant`, octets réservés nuls, syntaxe du champ `rite` (`KAL_ERR_RITE`) |
| Complet | `kal_validate_header` | O(taille) | niveau structurel, puis SHA-256 |

- Le `checksum` couvre tout le fichier sauf son propre emplacement : `data[0..64] ∥ data[96..]`, soit l'en-tête (hors `checksum`), le Feast Registry, la Timeline et le Secondary Pool. Une altération de l'en-tête n'est détectée en général que par le niveau complet : le niveau structurel ne contrôle pas tous ses champs.
- L'égalité `entry_count = range × 366` est un contrôle de cohérence de l'en-tête, non une preuve d'intégrité. Elle est calculée sans débordement possible ; son échec retourne `KAL_ERR_FILE_SIZE`.
- La validation complète est **appelée explicitement par le consommateur**, une fois, au chargement. Aucune lecture ne la déclenche.
- Les lectures (`kal_read_entry`, `kal_read_feast`, `kal_read_secondary`, `kal_scan_flags`) refont le contrôle structurel et vérifient les bornes de leurs accès. Elles ne vérifient pas le SHA-256. Exception : `kal_read_secondary` avec `count = 0` retourne sans lire le `.kald`.
- Tout échec produit un code `KAL_ERR_*` ; aucune validation n'alloue.

## Production

La Forge produit un artefact conforme au layout de l'[ADR-006](ADR-006-binary-layout-and-vesperal-projection.md) : cardinalité de la Timeline, références dans les bornes, bits et octets réservés nuls. Ces propriétés résultent de la construction. Avant d'écrire le `.kald`, la Forge applique la validation complète au tampon, qui ne recontrôle que ce que le tableau ci-dessus énonce. Après écriture, elle revalide chaque `.lits` et vérifie que son `compat_id` égale le `checksum` du `.kald` produit (`ArtifactCompatIdMismatch` sinon).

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

- **`epoch`** : une altération isolée est indétectable au niveau structurel et décale toutes les années lues ; le niveau complet la détecte, le `checksum` couvrant l'en-tête.
- **Couverture** : une modification conjointe de `range`, `entry_count` et des champs de section qui reste cohérente avec la taille du fichier passe le niveau structurel ; le niveau complet la détecte, sauf recalcul du `checksum` (voir *intégrité n'est pas authenticité*).
- **Positivité de `range`** : le contrat de format ne l'exige ni ne l'exclut, et le Core ne la vérifie pas. Comportement observé : un en-tête avec `range = 0` et `entry_count = 0` passe la validation, mais toute lecture par année échoue avec `KAL_ERR_INDEX_OOB`.
- **`variant_id`, `feast_id_base`** : aucun contrôle sémantique ; le niveau complet ne les protège que contre une altération.
- **`rite`** : validé syntaxiquement par la Forge et le Core, et couvert par le `checksum`, il participe à l'identité de l'artefact. Aucune validation ne le recoupe avec une source extérieure : aucune garantie de cohérence supplémentaire n'est donnée. Il identifie le corpus et l'artefact ; il ne sélectionne aucune règle calendaire, et la Forge ne compile que `romanus` (`ForgeError::UnsupportedRite` sinon).
- **Contenu des sections** : aucun des deux niveaux de validation ne contrôle les références, les bits et octets réservés des entrées ni les domaines de valeurs. Le SHA-256 détecte une altération du contenu, non sa non-conformité.

## Évolution du format

- La version est comparée strictement : aucune compatibilité ascendante implicite.
- Le `layout_discriminant` encode la taille, les offsets de champs de `TimelineEntry` et la version ; un Core et un artefact de schémas différents se rejettent.
- Les octets réservés doivent être nuls : leur donner un sens impose une nouvelle version.

## `.lits`

Le `.lits` porte sa propre empreinte (`content_sha256`) et est validé entièrement, contenu compris, avant toute lecture. Le Core ne construit un fournisseur de libellés qu'après cette validation. Le format, l'appariement et le protocole de lecture (poignée, durée de vie du tampon, absence ou anomalie) sont définis par l'[ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>).

Le `compat_id` du `.lits` est le `checksum` complet du `.kald` auquel il est apparié. Le Core compare les deux à l'ouverture d'une paire (`kal_open_pair`, `LitsProvider::matches`) ; échec : `KAL_ERR_COMPAT_MISMATCH` (-22).

| Couche | Comparaison |
| --- | --- |
| Core, FFI | `kal_open_pair` valide le `.kald`, puis le `.lits`, puis compare ; échec : `KAL_ERR_COMPAT_MISMATCH` |
| Core, façade Rust | l'appelant compare avec `LitsProvider::matches` |
| Pont WASM | `kal_wasm_commit_lits` valide le `.lits` et compare avec le `checksum` du `.kald` déjà validé ; échec : `KAL_ERR_COMPAT_MISMATCH` |
| Package Dart `liturgical_calendar_flutter` | `load()` appelle `kal_open_pair` ; le code -22 est exposé sous le nom hérité `KalBuildIdMismatchException` (constante `kalErrBuildIdMismatch`) |
| `kal-read` | à l'ouverture du `.lits` : validation complète, puis `compat_id` |

La référence sémantique est `KAL_ERR_COMPAT_MISMATCH` (-22). Les noms Dart sont ceux, actuels, de l'adaptateur, hérités de l'ancien `build_id` ; ils ne font pas partie du contrat architectural.

À la production, la Forge refuse de publier un couple `.kald` / `.lits` discordant ([ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>)).

## Déterminisme

La reproductibilité est définie par l'ensemble des entrées de compilation (cible, sources, locks) et par l'environnement de build (version de la Forge, toolchain) : à entrées et environnement identiques, le SHA-256 est identique. Il en résulte que :

- les structures itérées par la Forge ont un ordre défini (`BTreeMap`, clés de tri totales) ;
- aucun résultat ne dépend de l'ordre de lecture des fichiers.

Ces propriétés sont couvertes par les tests de la Forge (double compilation de la plage complète, ordre des célébrations secondaires).

## Voir aussi

- [ADR-006](ADR-006-binary-layout-and-vesperal-projection.md) — layout du `.kald`
- [ADR-011](<ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>) — format `.lits`, appariement, protocole de lecture
- [ADR-014](ADR-014-global-identity.md) — stabilité des identifiants entre compilations
