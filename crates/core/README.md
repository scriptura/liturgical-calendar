# liturgical-calendar-core

Lecteur runtime des artefacts liturgiques précompilés `.kald` (structure) et `.lits` (libellés), produits par la [Forge](../forge/README.md).

Le Core consomme des données déjà résolues. Il ne connaît ni le corpus YAML, ni les propres, ni leur composition.

## Rôle

| Le Core fait | Le Core ne fait pas |
|---|---|
| Valider un `.kald` (structure, intégrité) | Lire le corpus YAML |
| Valider un `.lits` (structure, contenu, intégrité) et son appariement avec un `.kald` | Sélectionner ou composer des propres |
| Lire l'occurrence d'un jour : `(année, doy)` → `TimelineEntry` | Recalculer des règles liturgiques (préséance, translations, temps liturgiques) |
| Lire les invariants d'une célébration : `FeastEntry` | Rechercher une traduction ou un fallback i18n |
| Lire les célébrations secondaires d'un jour | Charger des fichiers (l'hôte fournit les octets) |
| Filtrer, sur une plage d'années, les jours dont la célébration principale vérifie un masque de flags | Authentifier un artefact (voir [Garanties et limites](#garanties-et-limites)) |
| Résoudre un libellé depuis un `.lits` validé (API Rust, C-ABI) | |

La résolution liturgique (composition, fusion, préséance, fallback i18n) est faite en amont par la Forge. Le Core ne fait que lire son résultat.

## Propriétés

- **`no_std`** hors tests ; **aucune allocation dynamique** : toutes les lectures opèrent sur le buffer fourni par l'appelant et écrivent dans des structures fournies par l'appelant.
- **Données précompilées** : aucune règle n'est évaluée à l'exécution.
- **Séparation** résolution liturgique (Forge, compilation) / lecture (Core, exécution).
- **Coût de lecture** : une lecture d'occurrence ou de célébration est un accès par offset, O(1), précédé d'un contrôle structurel O(1) de l'en-tête (sans SHA-256).
- **Coût de validation** : la validation complète inclut le SHA-256 du contenu ; son coût est proportionnel à la taille du fichier (de l'ordre de 1,3 Mo pour le `.kald` du calendrier général, une quinzaine de Ko pour un `.lits`). Elle se fait une fois, au chargement.
- **Libellés `.lits`** : recherche indexée, puis accès aux chaînes empruntées au buffer, sans copie ni recalcul d'empreinte.

## Cycle d'intégration

1. La Forge produit un `.kald` et un `.lits` par locale (voir le [README de la Forge](../forge/README.md)).
2. L'hôte charge les octets (fichier, ressource embarquée, réseau).
3. Le consommateur **valide explicitement** le `.kald` au chargement (`kal_validate_header`).
4. Il valide de même le `.lits` : `LitsProvider::new` (Rust) valide entièrement le fichier ; il n'existe de fournisseur de libellés qu'après ce succès.
5. Il vérifie que le `.lits` appartient au `.kald` : `LitsProvider::matches` (Rust). En C-ABI, `kal_open_pair` enchaîne ces trois contrôles (`.kald`, `.lits`, appariement) en un appel.
6. Il lit ensuite les occurrences journalières, les invariants des célébrations, les célébrations secondaires et les libellés.

Les lectures (`kal_read_*`, `kal_scan_flags`) ne refont qu'un contrôle structurel de l'en-tête : elles ne remplacent pas la validation complète du chargement. Les lectures de libellés (`LitsProvider::get`, `kal_lits_get`) ne recalculent aucune empreinte.

## Garanties et limites

Trois propriétés sont distinctes ; aucune ne remplace les autres ([ADR-000](../../docs/architecture/adr/ADR-000-binary-validation-and-integrity-strategy.md)).

| Propriété | Porteur | Contrôle |
|---|---|---|
| **Intégrité** de chaque fichier | `checksum` du `.kald` ; `content_sha256` du `.lits` | validation complète de chaque fichier |
| **Compatibilité** de la paire | `compat_id` du `.lits` = `checksum` du `.kald` (32 octets) | `LitsProvider::matches`, `kal_open_pair` ; échec : `KAL_ERR_COMPAT_MISMATCH` |
| **Authenticité** et provenance | — | **aucune garantie** |

Le SHA-256 détecte une altération accidentelle. Il n'authentifie rien : qui peut modifier un fichier peut recalculer son empreinte. Le `compat_id` identifie le `.kald` exact, non les libellés : il ne garantit pas leur fraîcheur.

**Absence et anomalie.** La lecture d'un libellé distingue trois issues : une entrée trouvée, une **absence réelle** dans un fichier valide, une **anomalie** (erreur). Une erreur n'est jamais présentée comme une absence de traduction.

## Chemins d'intégration

| Chemin | Statut | Point d'entrée |
|---|---|---|
| Rust | Utilisable | Façade [`liturgical-calendar`](../liturgical-calendar/) (voie recommandée) ; Core direct possible |
| C | Possible via un crate enveloppe ; aucune bibliothèque native C autonome n'est actuellement distribuée | C-ABI du Core ; en-tête `kal_engine.h` généré manuellement |
| WebAssembly | Opérationnel | [`bindings/wasm`](../../bindings/wasm/README.md) |
| Flutter / Dart | **En cours de développement, non prêt** | [`bindings/flutter`](../../bindings/flutter/README.md) |
| Inspection en ligne de commande | Outil de la Forge | `kal-read`, voir le [README de la Forge](../forge/README.md) |

### Rust

La voie recommandée est la façade `liturgical-calendar`, qui ré-exporte l'API du Core. Les noms sont identiques (`liturgical_calendar::kal_read_entry`, etc.).

La façade ne ré-exporte ni `kal_scan_flags`, ni `kal_validate_header_fast`, ni `kal_open_pair`, ni `kal_lits_get` : pour les utiliser, dépendre directement de `liturgical-calendar-core`. Les libellés restent accessibles par la façade via `liturgical_calendar::lits_provider` (`LitsProvider`, `LitsEntry`, `LitsError`).

Les fonctions `kal_*` sont des fonctions `unsafe extern "C"` : le contrat de pointeurs est celui de la C-ABI, y compris depuis Rust. `LitsProvider` est une API Rust sûre.

```rust
use core::mem::MaybeUninit;
use liturgical_calendar_core::lits_provider::{LitsError, LitsProvider};
use liturgical_calendar_core::{
    FeastEntry, Header, KAL_ENGINE_OK, TimelineEntry, kal_read_entry, kal_read_feast,
    kal_read_secondary, kal_validate_header,
};

// `kald` et `lits` : octets chargés par l'hôte.
fn lire(kald: &[u8], lits: &[u8]) -> Result<(), LitsError> {
    // 1. Validation complète du .kald (SHA-256 compris), une seule fois au chargement.
    let mut header = MaybeUninit::<Header>::uninit();
    let rc = unsafe { kal_validate_header(kald.as_ptr(), kald.len(), header.as_mut_ptr()) };
    assert_eq!(rc, KAL_ENGINE_OK);
    let header = unsafe { header.assume_init() };

    // 2. Validation complète du .lits (une seule fois), puis appariement.
    //    Sans ce contrôle, rien n'atteste que le .lits provient du même .kald.
    let provider = LitsProvider::new(lits)?;
    assert!(provider.matches(&header), "le .lits n'appartient pas à ce .kald");
    assert_eq!(provider.compat_id(), header.checksum); // 32 octets chacun

    // 3. Occurrence d'un jour : doy est 0-based sur 366 emplacements.
    let mut entry = TimelineEntry::zeroed();
    let rc = unsafe { kal_read_entry(kald.as_ptr(), kald.len(), 2025, 160, &mut entry) };
    assert_eq!(rc, KAL_ENGINE_OK);
    let period = entry.liturgical_period(); // renseigné même si primary_index == 0
    let week = entry.liturgical_week; // 0 = non applicable

    if !entry.is_padding() {
        // 4. Invariants de la célébration principale (registry_index 1-based).
        let mut feast = FeastEntry::zeroed();
        let rc = unsafe {
            kal_read_feast(kald.as_ptr(), kald.len(), entry.primary_index, &mut feast)
        };
        assert_eq!(rc, KAL_ENGINE_OK);
        let (precedence, nature, color) = (feast.precedence(), feast.nature(), feast.color());

        // 5. Célébrations secondaires : indices de registre, dans un buffer de l'appelant.
        let mut secondary = [0u16; 32];
        let rc = unsafe {
            kal_read_secondary(
                kald.as_ptr(),
                kald.len(),
                entry.secondary_offset,
                entry.secondary_count,
                secondary.as_mut_ptr(),
                secondary.len() as u8,
            )
        };
        assert_eq!(rc, KAL_ENGINE_OK);

        // 6. Libellé : aucune empreinte recalculée. `Ok(None)` est une absence
        //    réelle ; une anomalie de lecture est une `Err`, jamais une absence.
        match provider.get(feast.feast_id, 2025)? {
            Some(l) => println!("{} {:?}", l.label, l.annotation),
            None => println!("aucun libellé pour cette célébration et cette année"),
        }
        let _ = (period, week, precedence, nature, color);
    }
    Ok(())
}
```

Cet exemple a été compilé et exécuté contre des artefacts produits par la Forge (`romanus_generale.kald` et `romanus_generale_la.lits`), avec le Core ; le même flux, avec le chemin d'import de la façade, est celui du [README de la façade](../liturgical-calendar/README.md).

### C

Trois éléments sont à distinguer :

- **La C-ABI du Core** : huit fonctions exportées (`kal_*`, voir plus bas) et les structures `Header`, `TimelineEntry`, `FeastEntry`, `KalLitsHandle`.
- **L'en-tête `kal_engine.h`** : il déclare cette ABI en C (prototypes, structures, constantes `KAL_*`). Il ne fournit pas la bibliothèque à lier.
- **La bibliothèque native** : le Core est publié comme bibliothèque Rust (`rlib`) et ne produit pas à lui seul de bibliothèque statique ou dynamique. Il faut un crate enveloppe qui dépend du Core, déclare `crate-type = ["cdylib"]` ou `["staticlib"]` et exporte effectivement les symboles. **Aucune bibliothèque native C de ce type n'est actuellement distribuée par le projet.**

Les bindings existants ne sont pas des solutions C prêtes à l'emploi : [`bindings/wasm`](../../bindings/wasm/README.md) produit une interface destinée à WebAssembly, et [`bindings/flutter`](../../bindings/flutter/README.md) est en cours de développement. Le second est un enveloppement du Core en `cdylib` (`libkal_flutter.so` sous Linux) qui exporte les huit fonctions de la C-ABI ; il n'est pas pour autant distribué comme bibliothèque C.

**Génération de `kal_engine.h`.** L'en-tête n'est **pas versionné** dans le dépôt : il se génère manuellement avec `cbindgen`, depuis `crates/core` :

```sh
cargo install cbindgen
cbindgen --config cbindgen.toml --crate liturgical-calendar-core --output kal_engine.h
```

Les structures sont déclarées via `typedef struct` ; les noms de types ne sont pas préfixés. Les longueurs de buffer sont de type `uintptr_t`.

```c
#include "kal_engine.h"

/* kald_data, lits_data : octets des deux fichiers, déjà chargés par l'hôte. */
int lire(const uint8_t *kald_data, uintptr_t kald_len,
         const uint8_t *lits_data, uintptr_t lits_len)
{
    struct Header header;
    struct KalLitsHandle handle;
    struct TimelineEntry entry;
    struct FeastEntry feast;
    uint16_t secondary[8];

    /* Validation complète du .kald, du .lits et de leur appariement (compat_id),
       une seule fois au chargement. En cas d'erreur, `handle` est fermée.
       `out_header` est facultatif : NULL accepté. */
    int rc = kal_open_pair(kald_data, kald_len, lits_data, lits_len, &header, &handle);
    if (rc != KAL_ENGINE_OK) return rc;

    /* Occurrence : 2025, doy 160 (0-based). */
    rc = kal_read_entry(kald_data, kald_len, 2025, 160, &entry);
    if (rc != KAL_ENGINE_OK) return rc;
    if (entry.primary_index == 0) return 0; /* aucun principal */

    rc = kal_read_feast(kald_data, kald_len, entry.primary_index, &feast);
    if (rc != KAL_ENGINE_OK) return rc;
    unsigned precedence = feast.flags & 0x000F;

    rc = kal_read_secondary(kald_data, kald_len, entry.secondary_offset,
                            entry.secondary_count, secondary, 8);
    if (rc != KAL_ENGINE_OK) return rc;

    /* Libellé : sorties empruntées au tampon .lits, sans 0x00 final. */
    const uint8_t *label, *annotation;
    uintptr_t label_len, annotation_len;
    rc = kal_lits_get(&handle, feast.feast_id, 2025,
                      &label, &label_len, &annotation, &annotation_len);
    if (rc == KAL_LITS_ABSENT) return 0; /* absence réelle : pas une erreur */
    if (rc != KAL_ENGINE_OK) return rc;  /* anomalie : jamais une absence */
    /* `annotation` est NULL si la célébration n'en a pas. */

    (void)precedence;
    return 0;
}
```

Cet exemple a été compilé (`gcc -std=c99 -Wall -Wextra -pedantic`, avec un `kal_engine.h` généré par `cbindgen`) et exécuté, lié, à titre de vérification de la liaison, à la bibliothèque partagée du binding Flutter, qui exporte ces symboles.

**Durée de vie.** `kal_open_pair` ne copie rien : la poignée désigne le tampon `.lits` sans l'emprunter. L'hôte garde ce tampon vivant et immuable tant que la poignée est lue. Le Core n'offre **aucune fonction de fermeture** : l'hôte cesse de lire la poignée avant de libérer, remplacer ou modifier le tampon (en Rust, il peut l'écraser par `KalLitsHandle::CLOSED`). Une poignée conservée sur un tampon libéré ou modifié viole le contrat ; le contenu de `KalLitsHandle` est opaque et ne fait pas partie de l'ABI documentée. Une poignée fermée retourne `KAL_ERR_NULL_PTR` à toute lecture.

Les libellés sont lus par l'API Rust (`LitsProvider`) ou, en C, par `kal_open_pair` et `kal_lits_get`. `LitsProvider` n'est pas exposé en C.

### WebAssembly

[`bindings/wasm`](../../bindings/wasm/README.md) est opérationnel. Il encapsule le Core dans un module `no_std` à buffers statiques et expose ses **propres** exports `kal_wasm_*` (allocation puis validation du `.kald` et du `.lits`, lecture d'un jour, d'une célébration, des secondaires, des libellés), qui ne sont pas les fonctions `kal_*` de la C-ABI du Core. Le détail des exports, des codes d'erreur et de la construction est dans le README du binding.

### Flutter / Dart

[`bindings/flutter`](../../bindings/flutter/README.md) et son paquet Dart [`liturgical_calendar_flutter`](../../packages/liturgical_calendar_flutter/README.md) sont **en cours de développement et ne sont pas prêts** pour un usage de production. Ne pas s'appuyer sur leur surface actuelle. La bibliothèque native exporte la C-ABI du Core ; le paquet ouvre la paire `.kald` / `.lits` par `kal_open_pair`.

### Inspection en ligne de commande

`kal-read` fait partie de la Forge, pas du Core : voir le [README de la Forge](../forge/README.md).

## Formats binaires

Tous les entiers sont little-endian. Les contrats complets sont dans l'[ADR-006](../../docs/architecture/adr/ADR-006-binary-layout-and-vesperal-projection.md) (`.kald`) et l'[ADR-011](<../../docs/architecture/adr/ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>) (`.lits`).

### `.kald` v8

Fichier : en-tête (96 octets), Feast Registry (`registry_count` × 4 octets), Timeline (`entry_count` × 8 octets), Secondary Pool (`pool_size` octets).

| Octets | Champ | Contenu |
|---|---|---|
| `0..4` | `magic` | `KALD` |
| `4..6` | `version` | `8` |
| `6..8` | `variant_id` | identifiant de la cible, non interprété par le Core |
| `8..10` | `epoch` | première année couverte |
| `10..12` | `range` | nombre d'années couvertes |
| `12..16` | `entry_count` | `range × 366` |
| `16..20` | `pool_offset` | offset absolu du Secondary Pool |
| `20..24` | `pool_size` | taille du Secondary Pool |
| `24..28` | `registry_offset` | `96` |
| `28..32` | `registry_count` | nombre de `FeastEntry` |
| `32..34` | `feast_id_base` | métadonnée diagnostique |
| `34..36` | réservés | nuls |
| `36..52` | `rite` | ASCII `[a-z][a-z0-9_]*`, 1 à 16 octets, complété par des zéros |
| `52..60` | `layout_discriminant` | version et layout de `TimelineEntry` |
| `60..64` | réservés | nuls |
| `64..96` | `checksum` | SHA-256(`data[0..64]` ∥ `data[96..]`) |

Le `checksum` couvre le fichier entier, à l'exception de son propre emplacement. C'est aussi le `compat_id` des `.lits` appariés.

### `.lits` v2

Fichier : en-tête (88 octets), Entry Table (`entry_count` × 14 octets), String Pool (`pool_size` octets). Un `.lits` porte les libellés d'**une** locale.

| Octets | Champ | Contenu |
|---|---|---|
| `0..4` | `magic` | `LITS` |
| `4..6` | `version` | `2` |
| `6..12` | `locale` | `[A-Za-z0-9_-]{1,6}`, complétée par des zéros |
| `12..16` | `entry_count` | nombre d'entrées de l'Entry Table |
| `16..20` | `pool_size` | taille du String Pool |
| `20..24` | réservés | nuls |
| `24..56` | `compat_id` | les 32 octets du `checksum` du `.kald` apparié |
| `56..88` | `content_sha256` | SHA-256(`data[0..56]` ∥ `data[88..]`) |

Aucun `pool_offset` n'est sérialisé : le String Pool commence à `88 + 14 × entry_count`, et la longueur du fichier est exactement `88 + 14 × entry_count + pool_size`.

## Modèle de lecture

**Adressage.** Le `.kald` contient 366 emplacements par année : `doy` est 0-based, l'emplacement 59 correspond au 29 février (entrée de remplissage les années non bissextiles), le 1er mars est `doy = 60`. Une année hors de `[epoch, epoch + range)` ou un `doy > 365` retourne `KAL_ERR_INDEX_OOB`.

**`TimelineEntry`** (8 octets) :

| Champ | Type | Sens |
|---|---|---|
| `primary_index` | `u16` | Index de registre 1-based de la célébration principale ; `0` = aucun principal (en pratique le remplissage : toute date civile a au moins sa férie) |
| `secondary_offset` | `u16` | Offset dans le pool des secondaires |
| `occurrence_flags` | `u8` | bit 0 : premières vêpres ; bit 1 : vigile ; bits 4–2 : `LiturgicalPeriod` ; bits 7–5 : réservés |
| `secondary_count` | `u8` | Nombre de célébrations secondaires |
| `liturgical_week` | `u8` | `0` = non applicable, sinon 1–34 |
| `_reserved` | `u8` | Réservé |

Les entrées de remplissage portent quand même période et semaine liturgiques (sauf le 29 février des années non bissextiles, entièrement à zéro). Accesseurs : `is_padding()`, `has_vesperae_i()`, `has_vigilia()`, `liturgical_period()`.

**`FeastEntry`** (4 octets) : `feast_id: u16`, `flags: u16`.

| Bits de `flags` | Contenu |
|---|---|
| 3–0 | `Precedence`, 0–12 ; **0 est la priorité la plus haute** |
| 7–4 | `Color`, 0–5 |
| 9–8 | `Disposition` : `Celebranda` 0, `Alternativa` 1, `Commemorabilis` 2, `Omissa` 3 |
| 10 | Réservé |
| 13–11 | `Nature`, 0–5 |
| 14 | Messe de vigile |
| 15 | Réservé |

Accesseurs : `precedence()`, `color()`, `nature()`, `disposition()`, `has_vigil_mass()`. Les trois premiers retournent une erreur de domaine si la valeur est hors énumération ; `disposition()` est totale. `kal_validate_header` refuse les bits 10 et 15 non nuls (`KAL_ERR_RESERVED`). `kal_scan_flags` ne lit que la célébration principale. L'allocation des bits de `feast_id` est décrite au §7 du [contrat des données](../../docs/contracts/liturgical-scheme.md) ; le runtime n'y attache aucune sémantique.

**Domaines des énumérations.**

- `Precedence` : `TriduumSacrum` 0, `SollemnitatesMaiores` 1, `SollemnitatesGenerales` 2, `SollemnitatesPropria` 3, `FestaDomini` 4, `DominicaePerAnnum` 5, `FestaBMVEtSanctorumGenerales` 6, `FestaPropria` 7, `FeriaePrivilegiatae` 8, `MemoriaeObligatoriaGenerales` 9, `MemoriaeObligatoriaePropria` 10, `MemoriaeAdLibitum` 11, `FeriaePerAnnum` 12.
- `Nature` : `Sollemnitas` 0, `Festum` 1, `Dominica` 2, `Memoria` 3, `Commemoratio` 4, `Feria` 5.
- `Color` : `Albus` 0, `Rubeus` 1, `Viridis` 2, `Violaceus` 3, `Rosaceus` 4, `Niger` 5.
- `LiturgicalPeriod` : `TempusOrdinarium` 0, `TempusAdventus` 1, `TempusNativitatis` 2, `TempusQuadragesimae` 3, `TriduumPaschale` 4, `TempusPaschale` 5, `DiesSancti` 6.

## API C-ABI

| Fonction | Rôle | Coût |
|---|---|---|
| `kal_validate_header(buf, len, out_header)` | Validation complète, SHA-256 compris. `out_header` facultatif (`NULL` accepté) | O(taille du `.kald`) |
| `kal_validate_header_fast(buf, len, out_header)` | Validation structurelle sans SHA-256 (y compris la nullité des octets réservés) | O(1) |
| `kal_read_entry(buf, len, year, doy, out)` | Occurrence d'un jour | O(1) |
| `kal_read_feast(buf, len, registry_index, out)` | Invariants d'une célébration ; `registry_index` 1-based (`0` → `KAL_ERR_INDEX_OOB`) | O(1) |
| `kal_read_secondary(buf, len, secondary_offset, count, out_indices, capacity)` | Indices de registre des secondaires ; `count = 0` → OK ; `capacity < count` → `KAL_ERR_BUF_TOO_SMALL` | O(count) |
| `kal_scan_flags(buf, len, year_from, year_to, flag_mask, flag_value, out_indices, out_capacity, out_count)` | Indices d'emplacements `(année − epoch) × 366 + doy` dont la célébration **principale** vérifie `flags & mask == value`. Les célébrations secondaires ne sont pas examinées | O(plage) |
| `kal_open_pair(kald, kald_len, lits, lits_len, out_header, out_handle)` | Valide entièrement le `.kald`, puis le `.lits`, puis compare `compat_id` au `checksum`, et ouvre une `KalLitsHandle`. `out_header` facultatif (`NULL` accepté) ; `out_handle` obligatoire. Toute erreur laisse la poignée fermée et `out_header` non écrit | O(taille des deux fichiers) |
| `kal_lits_get(handle, feast_id, year, out_label_ptr, out_label_len, out_annotation_ptr, out_annotation_len)` | Libellé de `(feast_id, year)` par la poignée, sans recalcul d'empreinte. Sorties empruntées au tampon `.lits`, sans `0x00` final ; nulles après tout retour autre que `KAL_ENGINE_OK` ; `out_annotation_*` facultatifs et nuls sans annotation | O(log N) |

Toutes retournent un `i32` : `0` en cas de succès, un code négatif sinon. `kal_lits_get` retourne en outre `KAL_LITS_ABSENT` (`1`) pour une absence réelle, qui n'est pas une erreur ; une poignée fermée y retourne `KAL_ERR_NULL_PTR`.

Les six octets réservés de l'en-tête `.kald` (`header[34..36]` et `header[60..64]`) doivent être nuls. `kal_validate_header_fast` et `kal_validate_header` rejettent toute valeur non nulle avec `KAL_ERR_RESERVED` (−9), ainsi que les lectures qui refont le contrôle structurel. Ces octets sont couverts par le `checksum` ; leur donner un sens impose une nouvelle version du format.

| Code | Valeur | Cause |
|---|---|---|
| `KAL_ENGINE_OK` | 0 | Succès |
| `KAL_LITS_ABSENT` | 1 | `kal_lits_get` : aucun libellé pour ce `(feast_id, year)` — absence réelle, pas une erreur |
| `KAL_ERR_NULL_PTR` | −1 | Pointeur obligatoire nul, ou poignée fermée |
| `KAL_ERR_BUF_TOO_SMALL` | −2 | Buffer trop petit (`.kald` < 96 octets, ou sortie) |
| `KAL_ERR_MAGIC` | −3 | Magic invalide |
| `KAL_ERR_VERSION` | −4 | Version non supportée |
| `KAL_ERR_CHECKSUM` | −5 | SHA-256 invalide |
| `KAL_ERR_FILE_SIZE` | −6 | Taille ou offsets incohérents avec l'en-tête, ou `entry_count ≠ range × 366` |
| `KAL_ERR_INDEX_OOB` | −7 | Année, `doy` ou index hors bornes |
| `KAL_ERR_POOL_OOB` | −8 | Référence hors du pool des secondaires |
| `KAL_ERR_RESERVED` | −9 | Octet réservé de l'en-tête non nul (`header[34..36]` ou `header[60..64]`) ; émis par `kal_validate_header_fast`, `kal_validate_header` et les lectures |
| `KAL_ERR_SCHEMA` | −10 | Discriminant de layout incompatible |
| `KAL_ERR_RITE` | −11 | Champ `rite` de l'en-tête mal formé |
| `KAL_ERR_COMPAT_MISMATCH` | −22 | `compat_id` du `.lits` différent du `checksum` du `.kald` |
| `KAL_ERR_LITS_BUF_TOO_SMALL` | −30 | `.lits` trop court (< 88 octets) |
| `KAL_ERR_LITS_MAGIC` | −31 | Magic `.lits` invalide |
| `KAL_ERR_LITS_VERSION` | −32 | Version `.lits` non supportée |
| `KAL_ERR_LITS_LAYOUT` | −33 | Longueur, octets réservés ou locale incohérents |
| `KAL_ERR_LITS_CHECKSUM` | −34 | `content_sha256` invalide |
| `KAL_ERR_LITS_CONTENT` | −35 | Entry Table ou String Pool invalide (ordre, intervalles, offsets, UTF-8) |

Les codes −2 à −11 désignent le `.kald` (ou l'appel), −30 à −35 le `.lits`, −22 l'appariement. Les codes −20 et −21 appartiennent au pont WebAssembly.

## Libellés (`.lits`)

Le `.lits` est lu par `lits_provider::LitsProvider` (Rust) ou par `kal_open_pair` / `kal_lits_get` (C-ABI) :

- `LitsProvider::new(&[u8]) -> Result<LitsProvider, LitsError>` valide **entièrement** le tampon, une fois : magic, version 2, octets réservés nuls, locale, longueur exacte, `content_sha256`, puis les invariants de l'Entry Table (ordre strict par `(feast_id, from)`, intervalles, absence de chevauchement) et du String Pool (UTF-8, offsets). Le fournisseur n'existe qu'après ce succès. Il ne vérifie pas l'appariement avec un `.kald`.
- `matches(&Header) -> bool` vrai si `compat_id` égale le `checksum` de l'en-tête ; celui-ci doit provenir d'une validation complète. `compat_id() -> &[u8]` retourne les 32 octets du `.lits`.
- `get(feast_id: u16, year: u16) -> Result<Option<LitsEntry>, LitsError>` : `Ok(Some(_))` entrée trouvée, `Ok(None)` absence réelle, `Err(_)` anomalie. Les champs `label` (`&str`) et `annotation` (`Option<&str>`) sont empruntés au buffer du `.lits`, sans copie ni recalcul d'empreinte.
- `handle() -> KalLitsHandle` produit la poignée C-ABI lue par `kal_lits_get`. Elle n'emporte aucune durée de vie : le tampon reste vivant et immuable tant qu'elle est lue.
- `LitsError::code()` donne le code `KAL_ERR_LITS_*` correspondant.

Le fallback i18n est résolu à la compilation par la Forge : le runtime ne recherche pas de traduction. Le Core n'offre pas de fermeture de poignée : l'hôte invalide ou abandonne la poignée avant de libérer le tampon. Pour les environnements sans API Rust ni appel direct à la C-ABI, les bindings ajoutent leurs propres fonctions (`kal_wasm_get_label*` pour WebAssembly) ; le binding Flutter, en cours de développement, utilise `kal_open_pair` et `kal_lits_get`.

## Tests

```sh
cargo test -p liturgical-calendar-core
```

Des micro-benchmarks Divan existent (`benches/core_bench.rs`, `cargo bench -p liturgical-calendar-core`) ; aucune mesure n'est publiée ici.
