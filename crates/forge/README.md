# liturgical-calendar-forge

Compilateur du calendrier liturgique catholique (rite romain, Novus Ordo, 1969–2399).

La Forge lit un corpus de fichiers YAML qui décrivent le droit liturgique, résout la composition d'un propre explicitement choisi (la *cible*), calcule les 431 années et écrit deux familles d'artefacts binaires :

- **`.kald`** — structure calendaire : Feast Registry, Timeline, Secondary Pool ;
- **`.lits`** — libellés et annotations, un fichier par locale.

Le `.kald` et les `.lits` d'une cible sont produits à partir de la même composition résolue. Les artefacts sont lus par [`liturgical-calendar-core`](../core), qui ne connaît ni le corpus, ni les sources, ni leur composition.

## Rôle dans le workspace

Toute la complexité liturgique est traitée ici, une fois, à la compilation : dates mobiles, composition des propres, fusion, préséances, transferts, repli i18n, identifiants. Une modification du corpus se traduit par une recompilation, jamais par une modification du code du runtime.

La Forge dépend du Core pour les types binaires (`TimelineEntry`, `FeastEntry`) et pour valider le `.kald` qu'elle vient d'écrire.

## Binaires

### `kal-forge` — compilation

```bash
# Calendrier général du rite romain
cargo run -p liturgical-calendar-forge --bin kal-forge -- --target generale

# Plusieurs propres en une invocation (--target est répétable)
cargo run -p liturgical-calendar-forge --bin kal-forge -- \
    --target conferentiarum/galliae --target dioecesana/sancti_stephani
```

| Court | Long       | Défaut        | Description                                      |
| ----- | ---------- | ------------- | ------------------------------------------------ |
| `-r`  | `--rite`   | `romanus`     | Rite à compiler                                  |
| `-t`  | `--target` | _(requis)_    | Propre racine à compiler (`SourceId`), répétable |
| `-c`  | `--corpus` | `./corpus`    | Racine du corpus YAML                            |
| `-o`  | `--out`    | `./artifacts` | Répertoire de sortie                             |

Un `SourceId` est le chemin relatif du propre sous `corpus/<rite>/` : `generale`, `conferentiarum/<slug>`, `dioecesana/<slug>` ou `alia/<slug>`.

Comportement :

- **Aucune cible n'est déduite** : seules les cibles listées sont compilées. L'ordre de traitement est trié, indépendant de la ligne de commande.
- **Sélection validée avant tout effet** : une cible invalide, dupliquée ou introuvable rejette l'invocation entière, avec toutes les erreurs de sélection rapportées ensemble.
- **État global chargé une fois** : la table des FeastID du rite est synchronisée et persistée dans `feast_registry.lock`, puis partagée entre les cibles.
- **Échec isolé** : l'échec d'une cible n'interrompt pas les suivantes ; les cibles en échec sont listées et le code de retour est `1`.
- **Publication après réussite** : chaque cible est construite dans un répertoire de travail propre sous `--out`, supprimé ensuite ; les `.lits`, puis le `.kald`, ne sont déplacés vers `--out` qu'une fois la compilation réussie.
- **Journal sur `stderr`** : `variant_id` de la cible, nombre de célébrations effectives, `build_id`, avertissements i18n, fichiers publiés.

Nommage : `<rite>/<SourceId>` aplati avec `_` ; une locale s'ajoute en suffixe du `.lits`.

| Cible                            | `.kald`                               | `.lits` (une par locale)                            |
| -------------------------------- | ------------------------------------- | --------------------------------------------------- |
| `romanus/generale`               | `romanus_generale.kald`               | `romanus_generale_la.lits`, `…_fr_FR.lits`, …       |
| `romanus/conferentiarum/galliae` | `romanus_conferentiarum_galliae.kald` | `romanus_conferentiarum_galliae_la.lits`, …         |

Les `.lits` d'une cible portent le `build_id` de son `.kald` (les 8 premiers octets du SHA-256) ; la Forge le vérifie après écriture.

### `kal-read` — inspection

Lit une journée dans un `.kald` (et ses libellés dans un `.lits` facultatif) pour contrôler un artefact.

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

`doy` est l'indice 0-based dans les 366 emplacements de l'année ; en année non bissextile, `doy = 59` est un emplacement de remplissage. Quand la journée porte des célébrations secondaires, elles sont listées à la suite :

```bash
… --year 2025 --doy 160
```

```
  …
  secondary      : 1 entrée(s) (offset=106)
  …
  label          : Beatæ Mariæ Virginis Ecclesiæ Matris

  Célébrations secondaires :

    [0] registry_index=108
    feast_id       : 0x1044
    …
    label          : S. Ephræm, diaconi et Ecclesiæ doctoris
```

## Pipeline de compilation

```
corpus/<rite>/
  ↓ Identités          inventaire de toutes les sources → table globale des FeastID      identity, lock
  ↓ Composition        graphe de la cible (composition.yaml) → époques de chaîne          composition
  ↓ Registre effectif  fusion des sources par célébration, puis par champ                 effective
  ↓ i18n               dictionnaires des mêmes époques ; latin obligatoire, repli résolu  i18n
  ↓ Canonicalisation   calendrier de chacune des 431 années (Pâques, bornes, ancres)      canonicalization
  ↓ Résolution         préséances, collisions et transferts, année par année             resolution
  ↓ Matérialisation    Feast Registry, puis Timeline, Secondary Pool et vêpres           materialization
  ↓ Packing            .kald, puis un .lits par locale                                   packing, lits_writer
```

- **Identité.** Les FeastID sont communes à toutes les cibles d'un rite : elles sont établies à partir de toutes les sources de `corpus/<rite>/`, indépendamment de la cible et de l'année.
- **Composition.** Pour une cible et une année, la chaîne va du général au plus spécifique. Une *époque* est un intervalle maximal d'années à chaîne identique.
- **Un seul chemin pour `.kald` et `.lits`.** Les époques qui construisent le registre effectif sélectionnent aussi les sources i18n. Il n'existe pas de découverte de sources propre aux libellés.
- **Matérialisation en deux passes.** Le Feast Registry doit être complet, sur toutes les années, avant la génération de la Timeline : chaque `TimelineEntry` référence un `registry_index`. Les invariants d'une fête (couleur, nature, préséance) ne sont sérialisés qu'une fois.
- **Fatal par cible.** Toute violation de validation interrompt la compilation de la cible concernée ; ses artefacts ne sont publiés qu'après une compilation réussie.

### Trois notions distinctes

| Notion                | Question                                       | Où                                           |
| --------------------- | ---------------------------------------------- | -------------------------------------------- |
| Ordre de composition  | quelles sources contribuent, dans quel ordre ? | `composition`                                |
| Fusion                | quelle valeur retenir pour un champ ?          | `effective` : source la plus spécifique, par célébration puis par champ ; l'absence d'un champ signifie héritage |
| Préséance liturgique  | quelle célébration l'emporte un jour donné ?   | `resolution` : `precedence`, puis `class`, puis spécificité, puis slug |

## Corpus et composition

```
corpus/<rite>/
  generale/                 calendrier général, toujours présent implicitement
  conferentiarum/<slug>/    propres de conférence
  dioecesana/<slug>/        propres diocésains
  alia/<slug>/              propres particuliers
```

Une source peut contenir `temporale/`, `sanctorale/` et `i18n/<locale>/`. La répartition entre `temporale/` et `sanctorale/` est une convention de rangement non vérifiée : le caractère fixe ou mobile d'une célébration vient de son contenu. Le slug d'une célébration est le nom de son fichier.

`composition.yaml`, à la racine du propre, déclare quand la source s'applique et ce qu'elle inclut :

| Catégorie         | `composition.yaml`                                  | `include`  |
| ----------------- | --------------------------------------------------- | ---------- |
| `generale`        | non lu : toujours présent, en tête de chaîne        | —          |
| `conferentiarum/` | facultatif ; absent = applicable de 1969 à 2399     | interdit   |
| `dioecesana/`     | obligatoire                                         | facultatif |
| `alia/`           | obligatoire                                         | facultatif |

Un propre de conférence est donc fondé directement et implicitement sur le général ; son `composition.yaml`, s'il existe, ne fait que borner son applicabilité. Une période de `dioecesana/` ou `alia/` inclut au plus un propre intermédiaire :

```yaml
# corpus/romanus/dioecesana/sancti_stephani/composition.yaml
version: 1

history:
  - from: 1970
    include: conferentiarum/galliae
```

Toute la chaîne est évaluée pour une même année de compilation ; une source non encore applicable ne contribue pas (ici, avant 1970, la cible retombe sur le général).

Exemple de célébration et de son libellé latin :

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

Dans un fichier de célébration, `version` et `category` sont obligatoires. `category` (0–3) est un compartiment du FeastID sans signification liturgique. `class` (`dominus`, `virgo`, `sanctus`, `proprium`) est facultative dans un fichier, mais doit être déclarée au moins une fois dans la chaîne, de façon identique partout ; elle est obligatoire dans le registre effectif et sert de départage à préséance égale. Un champ absent d'une entrée de `history` signifie héritage.

Le contrat complet (syntaxe, valeurs admises, historiques, transferts, fusion, collisions, i18n) est dans [`docs/contracts/liturgical-scheme.md`](../../docs/contracts/liturgical-scheme.md).

## Identifiants stables

L'identité d'une célébration est commune à toutes les cibles d'un rite ; sa structure (compartiments d'allocation du FeastID) est décrite au §7 du [contrat](../../docs/contracts/liturgical-scheme.md). Deux fichiers versionnés fixent les identifiants entre compilations :

```
corpus/<rite>/feast_registry.lock     FeastID par slug, unique pour tout le rite
corpus/<rite>/variant_registry.lock   variant_id par cible (<rite>/<SourceId>)
```

- Un slug retiré de toutes les sources est tombstoné (`[[tombstones]]`) : son ID n'est jamais réalloué à un autre slug, et il le retrouve s'il réapparaît.
- Un `variant_id` est alloué à la première compilation d'une cible puis persisté ; une clé historique reste une réservation.
- `feast_registry.lock` n'est écrit qu'en cas de succès de la synchronisation.

## i18n

- Le latin est obligatoire pour toute période structurelle ; son absence est une erreur.
- Les autres locales se rabattent sur le latin à la compilation ; le runtime ne recherche aucune traduction.
- Le repli latin, l'annotation ignorée et l'entrée inactive sont signalés par des avertissements sur `stderr`, dans un ordre déterministe.
- Les locales produites sont l'union des répertoires `i18n/<locale>/` des sources de la composition, plus `la`.
- Le `.lits` d'une locale couvre tout le registre effectif de la cible.

## Organisation du code

| Module                     | Responsabilité                                                                       |
| -------------------------- | ------------------------------------------------------------------------------------ |
| `composition`              | `SourceId`, `composition.yaml`, chaîne de sources par année, époques                 |
| `ingestion`, `parsing`     | chargement d'une source, contrat YAML                                                 |
| `effective`                | registre effectif : fusion par célébration puis par champ, spécificité par segment   |
| `identity`, `lock`         | inventaire global, FeastID, `feast_registry.lock`                                    |
| `variant_lock`             | `variant_registry.lock`                                                              |
| `i18n`, `lits_writer`      | résolution des libellés (repli latin) ; sérialisation `.lits` (interne au crate)     |
| `canonicalization`         | calendrier d'une année : Pâques, bornes des temps, ancres                            |
| `resolution`               | résolution des conflits en cinq passes, transferts                                   |
| `materialization`          | Feast Registry, Timeline, Secondary Pool, vêpres                                     |
| `packing`                  | sérialisation `.kald`, validation par le Core après écriture                         |
| `registry`, `error`        | types du registre ; erreurs                                                          |

## Utilisation programmatique

`compile_effective_with_i18n` est le seul point d'entrée de compilation de la bibliothèque ; les autres modules publics (`materialization`, `resolution`, `packing`…) exposent les étapes internes. Cette fonction ne lit ni n'écrit aucun lock : la table des FeastID et le `variant_id` viennent de l'appelant, qui les obtient des mécanismes de réservation (`sync_feast_registry_lock`, `VariantRegistryLock`).

La surface API programmatique de la bibliothèque est évolutive et n'est pas stabilisée à ce stade. Les signatures et contrats peuvent évoluer.

```rust
use std::path::Path;

use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    ForgeError, VariantRegistryLock, build_effective_registry, compile_effective_with_i18n,
    sync_feast_registry_lock,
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

    // variant_id : identité persistante de la cible, réservée dans variant_registry.lock
    // (clé `<rite>/<SourceId>`). `allocate` est idempotent.
    let variant_path = rite_root.join("variant_registry.lock");
    let mut variants = VariantRegistryLock::load(&variant_path)?;
    let variant_id = variants.allocate(&format!("romanus/{}", target.as_str()))?;
    variants.save(&variant_path)?;

    // Écrit le .kald et un {locale}.lits par locale dans `out`.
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

## Tests

```bash
cargo test -p liturgical-calendar-forge
```

Les suites couvrent notamment : le CLI (`cli_lot0`, `cli_lot5`), la composition (`composition_lot1`), le registre effectif (`effective_lot2`), l'identité (`identity_lot3`), la résolution (`resolution_lot3`), l'i18n (`i18n_lot4`), la plage complète 1969–2399 (`full_range`), la conformité 2025 (`conformity_2025`) et `kal-read` (`kal_read_integration`).

## Dépendances

Principales dépendances directes (`Cargo.toml` fait foi ; les dépendances transitives ne sont pas listées) :

- [`liturgical-calendar-core`](../core) — types binaires et validation du `.kald`
- `serde`, `serde_yml` — lecture du YAML
- `toml` — fichiers lock
- `sha2` — SHA-256 du payload `.kald`
- `clap` — interface en ligne de commande
