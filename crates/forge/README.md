# liturgical-calendar-forge

Compilateur du calendrier liturgique catholique (Novus Ordo, 1969–2399).

Ingère un corpus de fichiers YAML décrivant le droit liturgique (fêtes, préséances, transferts), calcule l'intégralité du calendrier sur 431 années, et produit deux artefacts binaires statiques consommés par [`liturgical-calendar-core`](https://crates.io/crates/liturgical-calendar-core) :

- **`.kald`** — topologie calendaire : Feast Registry + Timeline + Secondary Pool
- **`.lits`** — labels i18n indexés par FeastID et plage d'années, un fichier par langue

## Philosophie

Toute la complexité liturgique — calcul de Pâques, résolution des préséances, transferts de fêtes, fallback latin — est traitée **une fois pour toutes** à la compilation. L'Engine runtime ne connaît que des lectures d'offset. Une modification du corpus YAML (canonisation, nouvelle règle) se traduit par une recompilation Forge — jamais par une modification du code applicatif.

## CLI

### Installation

```bash
cargo install --path ./crates/forge
# ou depuis crates.io :
cargo install liturgical-calendar-forge
```

### `kal-forge` — Compilation

```bash
# Calendrier général du rite romain
kal-forge --target generale

# Plusieurs propres en une invocation (--target est répétable)
kal-forge --target conferentiarum/galliae --target dioecesana/sancti_stephani
```

| Court | Long       | Défaut        | Description                                  |
| ----- | ---------- | ------------- | -------------------------------------------- |
| `-r`  | `--rite`   | `romanus`     | Rite à compiler                              |
| `-t`  | `--target` | _(requis)_    | Propre racine à compiler (`SourceId`), répétable |
| `-c`  | `--corpus` | `./corpus`    | Racine du corpus YAML                        |
| `-o`  | `--out`    | `./artifacts` | Répertoire de sortie                         |

Un `SourceId` vaut `generale`, `conferentiarum/<slug>`, `dioecesana/<slug>` ou `alia/<slug>`. Aucune cible n'est déduite : seules les cibles listées sont compilées. La sélection est validée en entier avant tout effet de bord ; ensuite, l'échec d'une cible n'interrompt pas les autres et le code de retour est non nul.

Chaque cible produit son `.kald` et un `.lits` par locale présente dans sa composition.

### `kal-read` — Inspection

```bash
cargo run -q -p liturgical-calendar-forge --bin kal-read -- \
    --kald ./artifacts/romanus_generale.kald \
    --lits ./artifacts/romanus_generale_la.lits \
    --year 2026 --doy 354
```

```
year=2026  doy=354
  registry_index : 244
  feast_id       : 0x3005
  flags          : 0x1031
  precedence     : SollemnitatesMaiores (1)
  color          : Violaceus (3)
  period         : TempusAdventus (1)
  nature         : Dominica (2)
  has_vigil_mass : false
  liturgical_week: 4
  secondary      : 0 entrée(s) (offset=0)
  vesperae_i     : false
  vigilia        : false
  label          : Dominica IV Adventus
  annotation     : *Rorate cæli*
```

Avec fêtes secondaires :

```
  Célébrations secondaires :

    [0] registry_index=115
    feast_id       : 0x1006
    flags          : 0x1809
    precedence     : MemoriaeObligatoriaGenerales (9)
    color          : Albus (0)
    period         : TempusOrdinarium (0)
    nature         : Memoria (3)
    has_vigil_mass : false
    label          : S. Aloisii Gonzaga, religiosi
```

## Pipeline de compilation

```
corpus/<rite>/
  ↓ Identité      scan global de toutes les sources → table des FeastID (feast_registry.lock)
  ↓ Composition   graphe temporel de la cible (composition.yaml) → époques
  ↓ Registre      fusion des sources par célébration, puis par champ → registre effectif
  ↓ i18n          dictionnaires des mêmes époques, fallback latin résolu à la compilation
  ↓ Étapes 3–5a   Canonicalization → Resolution (toutes les années, 431×)
  ↓ Étape 5b      Pass 1 AOT — Feast Registry (invariants, déduplication globale)
  ↓ Étape 5c      Pass 2 AOT — Timeline + Secondary Pool, puis vêpres (occurrence_flags)
  ↓ Étape 6       Binary Packing — .kald + .lits par locale
```

La séparation en deux passes AOT est structurelle : le Feast Registry doit être complet avant que la Timeline puisse être générée (chaque `TimelineEntry` référence un `registry_index`). Les invariants d'une fête (couleur, nature, préséance) ne sont sérialisés qu'une fois quelle que soit la durée de sa présence dans le corpus.

Toute violation de validation est **fatale** pour la cible concernée : ses artefacts sont construits dans un répertoire de travail isolé et ne sont publiés qu'après une compilation réussie.

## Corpus

```
corpus/<rite>/
  generale/                 calendrier général, toujours présent
  conferentiarum/<slug>/    propres de conférence
  dioecesana/<slug>/        propres diocésains
  alia/<slug>/              autres propres
```

Chaque source contient `temporale/`, `sanctorale/` et `i18n/<locale>/`. Le slug d'une célébration est le nom de son fichier. Les propres `dioecesana/` et `alia/` déclarent un `composition.yaml`, qui peut inclure un propre par période.

```yaml
# corpus/romanus/generale/sanctorale/06/petri_et_pauli.yaml
version: 1
category: 1
class: sanctus
history:
  - date:
      month: 6
      day: 29
    precedence: 3
    nature: sollemnitas
    color: rubeus
```

```yaml
# corpus/romanus/generale/i18n/la/petri_et_pauli.yaml
version: 1
history:
  - from: 1969
    label: "Ss. Petri et Pauli, apostolorum"
```

Schéma YAML : [`liturgical-scheme.md`](../../docs/contracts/liturgical-scheme.md).

## Stabilité des Identifiants

Deux fichiers lock versionnés garantissent la stabilité des FeastIDs et variant_ids entre compilations :

```
corpus/{rite}/feast_registry.lock     — FeastID par slug, unique pour tout le rite
corpus/{rite}/variant_registry.lock   — variant_id par cible (<rite>/<SourceId>)
```

Un slug retiré de toutes les sources est **tombstoné** — son ID ne sera jamais réalloué à un autre slug ; il le récupère s'il réapparaît.

## Artefacts Produits

Nommage : `<rite>/<SourceId>` aplati avec `_` comme séparateur.

| Cible                            | `.kald`                               | `.lits`                                       |
| -------------------------------- | ------------------------------------- | --------------------------------------------- |
| `romanus/generale`               | `romanus_generale.kald`               | `romanus_generale_la.lits`                    |
| `romanus/conferentiarum/galliae` | `romanus_conferentiarum_galliae.kald` | `romanus_conferentiarum_galliae_fr_FR.lits`   |

## Utilisation Programmatique

```rust
use std::path::Path;

use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    ForgeError, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

fn main() -> Result<(), ForgeError> {
    let rite_root = Path::new("corpus/romanus");
    let out = Path::new("artifacts");
    std::fs::create_dir_all(out)?;
    let target = SourceId::generale();

    // FeastID : table globale du rite (lit et met à jour le lock).
    let table = sync_feast_registry_lock(rite_root, &rite_root.join("feast_registry.lock"))?;
    let registry = build_effective_registry(rite_root, &target)?;
    let feast_ids = table.ids_for(&registry)?;

    // Écrit le .kald et un {locale}.lits par locale dans `out`.
    // L'attribution persistante du variant_id relève de l'appelant.
    let variant_id = 1;
    let checksum = compile_effective_with_i18n(
        rite_root,
        &target,
        &feast_ids,
        &out.join("generale.kald"),
        variant_id,
        out,
    )?;

    // Les 8 premiers octets du SHA-256 sont le build_id — inscrit dans chaque .lits.
    let build_id = u64::from_le_bytes(checksum[..8].try_into().unwrap());
    println!("build_id = {build_id:#018x}");
    Ok(())
}
```

## Dépendances

- [`liturgical-calendar-core`](https://crates.io/crates/liturgical-calendar-core) — types `TimelineEntry`, `FeastEntry`, validation header
- `serde` + `serde_yml` — désérialisation YAML
- `sha2` — SHA-256 du payload `.kald`
- `toml` — lecture/écriture des fichiers lock
- `clap` — interface CLI
