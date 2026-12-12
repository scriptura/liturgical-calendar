# liturgical-calendar-core

Lecteur runtime des artefacts liturgiques précompilés `.kald` (structure) et `.lits` (libellés), produits par la [Forge](../forge/README.md).

Le Core consomme des données déjà résolues. Il ne connaît ni le corpus YAML, ni les propres, ni leur composition.

## Rôle

| Le Core fait | Le Core ne fait pas |
|---|---|
| Valider un `.kald` (structure, intégrité) | Lire le corpus YAML |
| Lire l'occurrence d'un jour : `(année, doy)` → `TimelineEntry` | Sélectionner ou composer des propres |
| Lire les invariants d'une célébration : `FeastEntry` | Recalculer des règles liturgiques (préséance, translations, temps liturgiques) |
| Lire les célébrations secondaires d'un jour | Rechercher une traduction ou un fallback i18n |
| Filtrer, sur une plage d'années, les jours dont la célébration principale vérifie un masque de flags | Charger des fichiers (l'hôte fournit les octets) |
| Résoudre un libellé depuis un `.lits` (API Rust) | |

La résolution liturgique (composition, fusion, préséance, fallback i18n) est faite en amont par la Forge. Le Core ne fait que lire son résultat.

## Propriétés

- **`no_std`** hors tests ; **aucune allocation dynamique** : toutes les lectures opèrent sur le buffer fourni par l'appelant et écrivent dans des structures fournies par l'appelant.
- **Données précompilées** : aucune règle n'est évaluée à l'exécution.
- **Séparation** résolution liturgique (Forge, compilation) / lecture (Core, exécution).
- **Coût de lecture** : une lecture d'occurrence ou de célébration est un accès par offset, O(1), précédé d'un contrôle structurel O(1) de l'en-tête (sans SHA-256).
- **Coût de validation** : la validation complète inclut le SHA-256 du contenu ; son coût est proportionnel à la taille du `.kald` (de l'ordre de 1,3 Mo pour le calendrier général). Elle se fait une fois, au chargement.
- **Libellés `.lits`** : recherche indexée, puis accès aux chaînes empruntées au buffer, sans copie.

## Cycle d'intégration

1. La Forge produit un `.kald` et un `.lits` par locale (voir le [README de la Forge](../forge/README.md)).
2. L'hôte charge les octets (fichier, ressource embarquée, réseau).
3. Le consommateur **valide explicitement** le `.kald` au chargement (`kal_validate_header`).
4. Il lit ensuite les occurrences journalières, les invariants des célébrations et les célébrations secondaires.
5. Les libellés sont lus via le `.lits`, selon le mécanisme exposé par le chemin d'intégration choisi (voir ci-dessous). Le `.lits` doit appartenir au même `.kald` : le client compare `LitsProvider::build_id()` à `header.checksum[..8]`.

Les lectures (`kal_read_*`, `kal_scan_flags`) ne refont qu'un contrôle structurel de l'en-tête : elles ne remplacent pas la validation complète du chargement.

## Chemins d'intégration

| Chemin | Statut | Point d'entrée |
|---|---|---|
| Rust | Utilisable | Façade [`liturgical-calendar`](../liturgical-calendar/) (voie recommandée) ; Core direct possible |
| C | Possible via un crate enveloppe ; aucune bibliothèque native C autonome n'est actuellement distribuée | C-ABI du Core ; en-tête `kal_engine.h` généré manuellement |
| WebAssembly | Opérationnel | [`bindings/wasm`](../../bindings/wasm/README.md) |
| Flutter / Dart | **En cours de développement, non prêt** | [`bindings/flutter`](../../bindings/flutter/) |
| Inspection en ligne de commande | Outil de la Forge | `kal-read`, voir le [README de la Forge](../forge/README.md) |

### Rust

La voie recommandée est la façade `liturgical-calendar`, qui ré-exporte l'API du Core. Les noms sont identiques (`liturgical_calendar::kal_read_entry`, etc.).

La façade ne ré-exporte pas `kal_scan_flags` ni `kal_validate_header_fast` : pour les utiliser, dépendre directement de `liturgical-calendar-core`.

Les fonctions `kal_*` sont des fonctions `unsafe extern "C"` : le contrat de pointeurs est celui de la C-ABI, y compris depuis Rust.

```rust
use core::mem::MaybeUninit;
use liturgical_calendar_core::lits_provider::LitsProvider;
use liturgical_calendar_core::{
    FeastEntry, Header, KAL_ENGINE_OK, TimelineEntry, kal_read_entry, kal_read_feast,
    kal_read_secondary, kal_validate_header,
};

// `kald` et `lits` : octets chargés par l'hôte.
fn lire(kald: &[u8], lits: &[u8]) {
    // 1. Validation complète (SHA-256 compris), une seule fois au chargement.
    let mut header = MaybeUninit::<Header>::uninit();
    let rc = unsafe { kal_validate_header(kald.as_ptr(), kald.len(), header.as_mut_ptr()) };
    assert_eq!(rc, KAL_ENGINE_OK);
    let header = unsafe { header.assume_init() };

    // 2. Occurrence d'un jour : doy est 0-based sur 366 emplacements.
    let mut entry = TimelineEntry::zeroed();
    let rc = unsafe { kal_read_entry(kald.as_ptr(), kald.len(), 2025, 160, &mut entry) };
    assert_eq!(rc, KAL_ENGINE_OK);
    let period = entry.liturgical_period(); // renseigné même sans célébration propre
    let week = entry.liturgical_week;       // 0 = non applicable

    if !entry.is_padding() {
        // 3. Invariants de la célébration principale (registry_index 1-based).
        let mut feast = FeastEntry::zeroed();
        let rc = unsafe {
            kal_read_feast(kald.as_ptr(), kald.len(), entry.primary_index, &mut feast)
        };
        assert_eq!(rc, KAL_ENGINE_OK);
        let (precedence, nature, color) = (feast.precedence(), feast.nature(), feast.color());

        // 4. Célébrations secondaires : indices de registre, dans un buffer de l'appelant.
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

        // 5. Libellé : vérifier l'appariement .kald/.lits, puis lire.
        let provider = LitsProvider::new(lits).unwrap();
        assert_eq!(provider.build_id(), &header.checksum[..8]);
        if let Some(l) = provider.get(feast.feast_id, 2025) {
            println!("{} {:?}", l.label, l.annotation);
        }
        let _ = (period, week, precedence, nature, color);
    }
}
```

Cet exemple a été compilé et exécuté contre des artefacts produits par la Forge, avec le Core puis avec la façade (seul le chemin d'import change).

### C

Trois éléments sont à distinguer :

- **La C-ABI du Core** : six fonctions exportées (`kal_*`, voir plus bas) et les structures `Header`, `TimelineEntry`, `FeastEntry`.
- **L'en-tête `kal_engine.h`** : il déclare cette ABI en C (prototypes, structures, constantes `KAL_*`). Il ne fournit pas la bibliothèque à lier.
- **La bibliothèque native** : le Core est publié comme bibliothèque Rust (`rlib`) et ne produit pas à lui seul de bibliothèque statique ou dynamique. Il faut un crate enveloppe qui dépend du Core, déclare `crate-type = ["cdylib"]` ou `["staticlib"]` et exporte effectivement les symboles. **Aucune bibliothèque native C de ce type n'est actuellement distribuée par le projet.**

Les bindings existants ne sont pas des solutions C prêtes à l'emploi : [`bindings/wasm`](../../bindings/wasm/README.md) produit une interface destinée à WebAssembly, et [`bindings/flutter`](../../bindings/flutter/) est en cours de développement. Le second montre seulement qu'un enveloppement du Core en `cdylib` fonctionne.

**Génération de `kal_engine.h`.** L'en-tête n'est **pas versionné** dans le dépôt : il se génère manuellement avec `cbindgen`, depuis `crates/core` :

```sh
cargo install cbindgen
cbindgen --config cbindgen.toml --crate liturgical-calendar-core --output kal_engine.h
```

Les structures sont déclarées via `typedef struct` ; les noms de types ne sont pas préfixés. Les longueurs de buffer sont de type `uintptr_t`.

```c
#include "kal_engine.h"

/* kald_data / kald_len : octets du .kald, déjà chargés par l'hôte. */
int lire(const uint8_t *kald_data, uintptr_t kald_len)
{
    struct TimelineEntry entry;
    struct FeastEntry feast;
    uint16_t secondary[8];

    /* Validation complète au chargement (header de sortie facultatif : NULL accepté). */
    int rc = kal_validate_header(kald_data, kald_len, NULL);
    if (rc != KAL_ENGINE_OK) return rc;

    /* Occurrence : 2025, doy 160 (0-based). */
    rc = kal_read_entry(kald_data, kald_len, 2025, 160, &entry);
    if (rc != KAL_ENGINE_OK) return rc;
    if (entry.primary_index == 0) return 0; /* pas de célébration propre */

    rc = kal_read_feast(kald_data, kald_len, entry.primary_index, &feast);
    if (rc != KAL_ENGINE_OK) return rc;
    unsigned precedence = feast.flags & 0x000F;

    rc = kal_read_secondary(kald_data, kald_len, entry.secondary_offset,
                            entry.secondary_count, secondary, 8);
    (void)precedence;
    return rc;
}
```

Cet exemple a été compilé (`gcc -std=c99 -Wall -Wextra -pedantic`) et exécuté, lié, à titre de vérification de la liaison uniquement, à la bibliothèque partagée du binding Flutter, qui exporte ces symboles.

La C-ABI du Core n'expose **aucune fonction pour le `.lits`** : les libellés sont lus par l'API Rust (`LitsProvider`) ou par les fonctions ajoutées par les bindings.

### WebAssembly

[`bindings/wasm`](../../bindings/wasm/README.md) est opérationnel. Il encapsule le Core dans un module `no_std` à buffers statiques et expose ses **propres** exports `kal_wasm_*` (chargement `.kald` / `.lits`, lecture d'un jour, d'une célébration, des secondaires, des libellés), qui ne sont pas les fonctions `kal_*` de la C-ABI du Core. Le détail des exports, des codes d'erreur et de la construction est dans le README du binding.

### Flutter / Dart

[`bindings/flutter`](../../bindings/flutter/) et son paquet Dart sont **en cours de développement et ne sont pas prêts** pour un usage de production. Ne pas s'appuyer sur leur surface actuelle.

### Inspection en ligne de commande

`kal-read` fait partie de la Forge, pas du Core : voir le [README de la Forge](../forge/README.md).

## Modèle de lecture

**Adressage.** Le `.kald` contient 366 emplacements par année : `doy` est 0-based, l'emplacement 59 correspond au 29 février (entrée de remplissage les années non bissextiles), le 1er mars est `doy = 60`. Une année hors de `[epoch, epoch + range)` ou un `doy > 365` retourne `KAL_ERR_INDEX_OOB`.

**`TimelineEntry`** (8 octets) :

| Champ | Type | Sens |
|---|---|---|
| `primary_index` | `u16` | Index de registre 1-based de la célébration principale ; `0` = entrée de remplissage (pas de célébration propre) |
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
| 10–8 | Réservés |
| 13–11 | `Nature`, 0–5 |
| 14 | Messe de vigile |
| 15 | Réservé |

Accesseurs : `precedence()`, `color()`, `nature()`, `has_vigil_mass()`. Ils retournent une erreur de domaine si la valeur est hors énumération. L'allocation des bits de `feast_id` est décrite au §7 du [contrat des données](../../docs/contracts/liturgical-scheme.md) ; le runtime n'y attache aucune sémantique.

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

Toutes retournent un `i32` : `0` en cas de succès, un code négatif sinon.

Les six octets réservés de l'en-tête (`header[34..36]` et `header[76..80]`) doivent être nuls dans un `.kald` v6 valide. `kal_validate_header_fast` et `kal_validate_header` rejettent toute valeur non nulle avec `KAL_ERR_RESERVED` (−9), ainsi que les lectures qui refont le contrôle structurel. Ces octets sont hors du SHA-256 ; une évolution qui leur donnerait un sens passerait par une nouvelle version du format.

| Code | Valeur | Cause |
|---|---|---|
| `KAL_ENGINE_OK` | 0 | Succès |
| `KAL_ERR_NULL_PTR` | −1 | Pointeur obligatoire nul |
| `KAL_ERR_BUF_TOO_SMALL` | −2 | Buffer trop petit (entrée ou sortie) |
| `KAL_ERR_MAGIC` | −3 | Magic invalide |
| `KAL_ERR_VERSION` | −4 | Version non supportée |
| `KAL_ERR_CHECKSUM` | −5 | SHA-256 invalide |
| `KAL_ERR_FILE_SIZE` | −6 | Taille incohérente avec l'en-tête |
| `KAL_ERR_INDEX_OOB` | −7 | Année, `doy` ou index hors bornes |
| `KAL_ERR_POOL_OOB` | −8 | Référence hors du pool des secondaires |
| `KAL_ERR_RESERVED` | −9 | Octet réservé de l'en-tête non nul (`header[34..36]` ou `header[76..80]`) ; émis par `kal_validate_header_fast`, `kal_validate_header` et les lectures |
| `KAL_ERR_SCHEMA` | −10 | Discriminant de layout incompatible |

## Libellés (`.lits`)

Le `.lits` est lu par `lits_provider::LitsProvider` (Rust) :

- `LitsProvider::new(&[u8])` valide la structure (magic, version, cohérence du pool). Il ne vérifie ni le SHA-256 ni l'appariement avec le `.kald`.
- `build_id()` retourne l'identifiant de build du `.lits` ; le client le compare à `header.checksum[..8]` du `.kald` correspondant.
- `get(feast_id, year)` retourne `Option<LitsEntry>` ; les champs `label` (`&str`) et `annotation` (`Option<&str>`) sont empruntés au buffer du `.lits`, sans copie.

Le fallback i18n est résolu à la compilation par la Forge : le runtime ne recherche pas de traduction. Pour les environnements sans API Rust, les bindings ajoutent leurs propres fonctions (`kal_wasm_get_label*` pour WebAssembly ; `kal_lits_get_label` pour le binding Flutter, en cours de développement).

## Tests

```sh
cargo test -p liturgical-calendar-core
```

Des micro-benchmarks Divan existent (`benches/core_bench.rs`, `cargo bench -p liturgical-calendar-core`) ; aucune mesure n'est publiée ici.
