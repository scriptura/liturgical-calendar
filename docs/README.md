<img src="./.github/assets/banner.svg" alt="Le Livre de Kells, folio 291v" width="1500" height="700" style="width: 100%">

# Liturgical Calendar

![Architecture: ECS / DOD](https://img.shields.io/badge/Architecture-ECS_%2F_DOD-blue?style=for-the-badge)
![Pipeline: AOT](https://img.shields.io/badge/Pipeline-AOT-success?style=for-the-badge)
![Memory: no__std](https://img.shields.io/badge/Memory-no__std-orange?style=for-the-badge)
![Allocation: zero--alloc](https://img.shields.io/badge/Allocation-zero--alloc-red?style=for-the-badge)

Moteur de référence pour le calendrier liturgique catholique (rite romain, Novus Ordo, 1969–2399). Un compilateur résout les règles liturgiques à la compilation, un runtime minimal lit le résultat en temps constant. Ce projet repose sur un changement de paradigme :

> La donnée liturgique n'est pas modélisée comme un algorithme perpétuel, mais comme une vue matérialisée d'un état du droit à un instant T.

<mark>**[Démo en ligne](https://scriptura.github.io/app/liturgical-calendar/2027)**</mark>

## Principe : Data over Logic

Calculer le calendrier à l'exécution (date de Pâques, préséances, transferts de fêtes) multiplie la complexité et les risques d'incohérence entre plateformes. Ce projet traite le calendrier comme une **vue matérialisée** : les règles sont déclarées en YAML, résolues à la compilation (AOT), puis figées dans des artefacts binaires. Le runtime ne contient aucune règle liturgique.

```
corpus YAML ──► Forge (compilation AOT) ──► .kald + .lits ──► Core (lecture O(1))
 (règles)        résout, fusionne,            (artefacts          (no_std, no_alloc,
                 valide, sérialise             statiques)          FFI C)
```

- **La Forge** choisit explicitement un propre à compiler (la *cible*), résout sa composition historique, fusionne les célébrations, calcule les dates mobiles, résout les préséances et les transferts, puis écrit les artefacts.
- **Le Core** ne connaît ni le corpus, ni les sources, ni leur composition. Il valide un `.kald` et lit une journée par calcul d'offset.

## Garanties

- **Pas de résolution liturgique à l'exécution** : le Core accède à `(année, doy)` par offset dans un tableau contigu ; aucune règle de calendrier n'est évaluée à la lecture.
- **Artefacts autosuffisants** : une modification de règle se traduit par une édition YAML et une recompilation par la Forge ; le Core lit le nouvel artefact sans changement de code.
- **`no_std`, sans allocation** : le Core fonctionne sans bibliothèque standard ni allocation dynamique.
- **FFI C-ABI** : le Core expose une interface C embarquable (serveurs, mobile, systèmes embarqués). Les environnements WebAssembly et Flutter/Dart disposent également de bindings spécifiques.
- **Validation à la compilation** : une erreur de corpus (composition invalide, source absente, latin manquant, identité non résolue…) est fatale pour la cible concernée ; elle n'atteint pas le runtime. À l'exécution, le consommateur valide explicitement le `.kald` au chargement (`kal_validate_header`, SHA-256 compris), puis effectue ses lectures ; celles-ci ne recalculent pas le SHA-256.
- **Identifiants stables** : `feast_registry.lock` et `variant_registry.lock`, versionnés, fixent les identifiants numériques entre compilations.

## Organisation du workspace

| Chemin | Rôle |
|---|---|
| [`crates/core`](crates/core) — `liturgical-calendar-core` | Runtime : lecture `.kald` / `.lits`, API FFI C. |
| [`crates/forge`](crates/forge) — `liturgical-calendar-forge` | Compilateur corpus → artefacts. Binaires `kal-forge` (compilation) et `kal-read` (consultation). |
| [`crates/liturgical-calendar`](crates/liturgical-calendar) — `liturgical-calendar` | Façade Rust : réexporte la surface du Core pour les intégrateurs. |
| [`bindings/wasm`](bindings/wasm), [`bindings/flutter`](bindings/flutter) | Ponts WebAssembly et Flutter/Dart au-dessus du Core. |
| [`corpus/`](corpus) | Source de vérité liturgique (YAML), par rite. |
| [`docs/`](docs) | Contrats, ADR, spécifications, notes. |

## Le corpus

```
corpus/<rite>/
├── feast_registry.lock       identifiants de célébrations (versionné)
├── variant_registry.lock     identifiants de cibles (versionné)
├── generale/                 calendrier général du rite (toujours présent implicitement)
├── conferentiarum/<slug>/    propres de conférence
├── dioecesana/<slug>/        propres diocésains
└── alia/<slug>/              propres particuliers et traditions distinctes
```

- Le chemin relatif sous `corpus/<rite>/` identifie une source (`SourceId`), par exemple `dioecesana/sancti_stephani`.
- Ces répertoires classent des propres ; ils n'expriment aucune hiérarchie canonique ni géographique.
- Un propre diocésain ou `alia/` déclare sa composition dans `composition.yaml` : une `history` de périodes, chacune pouvant inclure au plus un propre intermédiaire (`include`). La Forge évalue la chaîne pour chaque année de compilation ; la source la plus spécifique surcharge la plus générale, par célébration puis par champ.
- Une célébration est un fichier YAML dont le nom (sans extension) est le slug. Les libellés sont externalisés dans `i18n/` ; le latin est obligatoire, les autres langues se rabattent sur le latin à la compilation.

Le contrat de format est décrit dans [`docs/contracts/liturgical-scheme.md`](docs/contracts/liturgical-scheme.md). Les entrées actuelles de `alia/` sont des placeholders et des exemples fictifs ; elles ne représentent pas des calendriers complets.

## Les artefacts

Chaque cible produit un `.kald` (structure) et un `.lits` par langue (libellés), couplés par un `build_id` (8 premiers octets du SHA-256 du `.kald`).

```
.kald  Header 80 octets (magic, version, SHA-256, layout_discriminant, registry_count…)
       Feast Registry   FeastEntry × registry_count   (4 octets chacune — invariants d'une fête)
       Timeline         TimelineEntry × 157 746       (8 octets chacune — une journée)
       Secondary Pool   registry_index (u16) des célébrations secondaires

.lits  Entry Table + String Pool UTF-8 (libellés et annotations)
```

La Timeline couvre 431 années × 366 emplacements ; `doy` est l'indice 0-based dans ces 366 emplacements (en année non bissextile, `doy = 59` est un emplacement de remplissage). Le format est défini par le code de [`crates/core`](crates/core).

## Démarrage

Le [guide de prise en main](docs/guides/getting-started.md) détaille l'installation, la compilation et la consultation, recette par recette.

### Prérequis

- Une toolchain Rust installée via `rustup` ; la version requise est épinglée par `rust-toolchain.toml` et installée automatiquement.
- Les prérequis détaillés relèvent de la documentation de développement de chaque crate.

### Compiler un propre

```bash
# Calendrier général du rite romain (cible par défaut)
cargo run -p liturgical-calendar-forge --bin kal-forge

# Plusieurs cibles en une invocation (-t / --target est répétable)
cargo run -p liturgical-calendar-forge --bin kal-forge -- \
    -t generale -t conferentiarum/galliae -t dioecesana/sancti_stephani
```

Sans `-t`, seule `generale` est compilée ; sinon, exactement les cibles indiquées.

Sortie dans `./artifacts/` (ignorée par Git), nommée `<rite>_<cible aplatie>` :

```
romanus_generale.kald
romanus_generale_la.lits   romanus_generale_fr_FR.lits   romanus_generale_en_EN.lits
romanus_conferentiarum_galliae.kald          (+ un .lits par langue)
romanus_dioecesana_sancti_stephani.kald      (+ un .lits par langue)
```

### Consulter le calendrier

```bash
cargo run -q -p liturgical-calendar-forge --bin kal-read -- day 2026-12-20
```

```
2026-12-20 · TempusAdventus · semaine 4

principale
  libellé    : Dominica IV Adventus
  annotation : *Rorate cæli*
  nature     : Dominica
  rang       : SollemnitatesMaiores
  couleur    : Violaceus
```

`kal-read list 2026` liste les célébrations d'une année.

### Intégrer le runtime

Depuis Rust, voir la façade [`crates/liturgical-calendar`](crates/liturgical-calendar). Depuis un langage tiers, l'API C du Core ; `kald_data` et `kald_len` désignent le contenu du `.kald`, préalablement chargé en mémoire :

```c
#include "kal_engine.h"

// Validation explicite au chargement (SHA-256 compris) — une seule fois
int rc = kal_validate_header(kald_data, kald_len, NULL);

// Occurrence journalière — O(1)
struct TimelineEntry entry;
rc = kal_read_entry(kald_data, kald_len, 2026, 354, &entry);

// Invariants de la fête principale — O(1)
struct FeastEntry feast;
rc = kal_read_feast(kald_data, kald_len, entry.primary_index, &feast);
```

`kal_engine.h` n'est pas versionné dans le dépôt : il doit être généré manuellement avec `cbindgen`. La procédure et les détails de l'API sont dans [`crates/core`](crates/core).

## Documentation

- [`docs/guides/getting-started.md`](./docs/guides/getting-started.md) — prise en main de la ligne de commande.
- [`docs/contracts/liturgical-scheme.md`](./docs/contracts/liturgical-scheme.md) — contrat de données YAML de la Forge (composition, célébrations, i18n).
- [`docs/architecture`](./docs/architecture/README.md) — index architectural et décisions en vigueur (ADR).
- [`docs/specifications`](./docs/specifications) — spécifications et notes de conception.

Pour la syntaxe exacte de la ligne de commande, `kal-forge --help` et `kal-read --help` font foi.

## Couverture temporelle

1969 (réforme du calendrier romain) → 2399 : 431 années, 157 746 emplacements, layout fixe.
