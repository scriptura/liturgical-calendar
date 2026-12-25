# liturgical-calendar-forge

Compilateur du calendrier liturgique catholique (rite romain, Novus Ordo, 1969–2399 par défaut).

La Forge lit un corpus de fichiers YAML qui décrivent le droit liturgique, résout la composition d'un propre explicitement choisi (la *cible*), calcule les années de la plage demandée et écrit deux familles d'artefacts binaires :

- **`.kald`** — structure calendaire : Feast Registry, Timeline, Secondary Pool ;
- **`.lits`** — libellés et annotations, un fichier par locale.

Le `.kald` et les `.lits` d'une cible sont produits à partir de la même composition résolue. Les artefacts sont lus par [`liturgical-calendar-core`](../core), qui ne connaît ni le corpus, ni les sources, ni leur composition.

## Rôle dans le workspace

Toute la complexité liturgique est traitée ici, une fois, à la compilation : dates mobiles, composition des propres, fusion, préséances, transferts, repli i18n, identifiants. Une modification du corpus se traduit par une recompilation, jamais par une modification du code du runtime.

La Forge dépend du Core pour les types binaires (`TimelineEntry`, `FeastEntry`) et pour valider le `.kald` qu'elle vient d'écrire.

## Binaires

Les recettes pas à pas sont dans le [guide de prise en main](../../docs/guides/getting-started.md). Cette section décrit le contrat des deux binaires ; `--help` en donne la syntaxe exacte.

### `kal-forge` — compilation et publication

| Court | Long       | Défaut        | Description                                                      |
| ----- | ---------- | ------------- | ---------------------------------------------------------------- |
| `-r`  | `--rite`   | `romanus`     | Rite à compiler : seul `romanus` est accepté                     |
| `-t`  | `--target` | `generale`    | Propre racine à compiler (`SourceId`), répétable                 |
| `-c`  | `--corpus` | `./corpus`    | Racine du corpus YAML                                            |
| `-o`  | `--out`    | `./artifacts` | Répertoire de sortie                                             |
|       | `--emit`   | `all`         | Artefacts publiés : `all`, `kald` ou `lits`                      |
|       | `--from-year` | `1969`     | Première année compilée (≥ 1969)                                 |
|       | `--to-year` | `2399`       | Dernière année compilée (≤ 9999)                                 |
|       | `--reserve-variants` | —   | Réserve les `variant_id` manquants, puis s'arrête : aucune compilation |

Un `SourceId` est le chemin relatif du propre sous `corpus/<rite>/` : `generale`, `conferentiarum/<slug>`, `dioecesana/<slug>` ou `alia/<slug>`.

Comportement :

- **Sélection exacte** : sans `--target`, `generale` ; sinon, les seules cibles indiquées. L'ordre de traitement est trié, indépendant de la ligne de commande.
- **Sélection validée avant tout effet** : une cible invalide, dupliquée ou introuvable rejette l'invocation entière, avec toutes les erreurs de sélection rapportées ensemble.
- **État global chargé une fois** : la table des FeastID du rite est synchronisée et persistée dans `feast_registry.lock`, puis partagée entre les cibles.
- **Échec isolé** : l'échec d'une cible n'interrompt pas les suivantes.
- **Réservation préalable** : la compilation exige que chaque cible demandée ait un `variant_id` réservé et n'en crée jamais ; une cible non réservée est refusée avant toute écriture. `--reserve-variants` réserve, pour toutes les sources découvertes du rite (qu'elles compilent ou non), celles qui n'ont pas de réservation, puis s'arrête.
- **Compilation complète** : `--emit` ne limite que la publication. `--emit lits` exige un `.kald` déjà présent, intact et de même `compat_id` que la compilation.
- **Cohérence avant publication** : aucun fichier n'est déplacé si la publication devait laisser un `.kald` et un `.lits` de `compat_id` différents ; rien n'est supprimé. Une collision de noms (entre cibles ou avec une autre compilation) refuse la publication de toutes les cibles. Le déplacement de plusieurs fichiers n'est pas atomique.
- **Journal sur `stderr`** : `variant_id` de la cible, nombre de célébrations effectives, `compat_id` (64 caractères hexadécimaux), avertissements i18n, fichiers publiés.
- **Codes de retour** : `0` succès ; `1` échec d'exécution, de compilation ou d'accès ; `2` invocation ou sélection invalide.

Nommage : `<rite>/<SourceId>` aplati avec `_` ; une locale s'ajoute en suffixe du `.lits`. Hors plage par défaut, les deux bornes précèdent l'extension : `romanus_generale_1990_2030.kald`, `romanus_generale_fr_FR_1990_2030.lits` ([ADR-018](../../docs/architecture/adr/ADR-018-compiled-year-range.md)).

| Cible                            | `.kald`                               | `.lits` (une par locale)                            |
| -------------------------------- | ------------------------------------- | --------------------------------------------------- |
| `romanus/generale`               | `romanus_generale.kald`               | `romanus_generale_la.lits`, `…_fr_FR.lits`, …       |
| `romanus/conferentiarum/galliae` | `romanus_conferentiarum_galliae.kald` | `romanus_conferentiarum_galliae_la.lits`, …         |

Les `.lits` d'une cible portent le `compat_id` de son `.kald` : les 32 octets de son `checksum` SHA-256. Chaque `.lits` porte en outre sa propre empreinte (`content_sha256`). Le `compat_id` atteste la compatibilité de la paire, ni l'actualité des libellés vis-à-vis du corpus ni l'authenticité des fichiers.

### `kal-read` — consultation et inspection

```text
kal-read day  <AAAA-MM-JJ>
kal-read day  --year <ANNÉE> --doy <0..365>
kal-read list <ANNÉE>
kal-read list --from <AAAA-MM-JJ> --to <AAAA-MM-JJ>
```

- **Sources** : par convention (`--rite`, `--target`, `--artifacts`, `--lang`, `--no-labels`, `--from-year`, `--to-year`) ou par fichiers explicites (`--kald`, `--lits`) ; les deux modes sont exclusifs. `--from-year` / `--to-year` (défauts 1969 et 2399) désignent les artefacts à ouvrir ; l'en-tête du `.kald` doit couvrir exactement cette plage.
- **Affichage** : `--role all|primary|secondary`, `--format text|tsv|labels` ; `--raw` sur `day`.
- **`doy`** : position 0-based dans les 366 emplacements de l'année ; en année non bissextile, `59` est un remplissage.
- **Contrôles** : validation complète du `.kald` (SHA-256 compris), puis du `.lits` (structure, contenu, `content_sha256`), puis égalité du `compat_id` du `.lits` avec le `checksum` du `.kald`, avant toute lecture. Une erreur du `.lits` ou un `compat_id` discordant est une erreur d'exécution (code `1`), jamais une traduction absente.
- **Couverture** : lue dans l'en-tête du `.kald` ; une demande partiellement hors plage est refusée en entier.
- **Codes de retour** : `0` succès ; `1` artefact absent, illisible ou incohérent ; `2` demande invalide.

## Pipeline de compilation

```
corpus/<rite>/
  ↓ Identités          inventaire des sources non DRAFT → table globale des FeastID      identity, lock
  ↓ Composition        graphe de la cible (composition.yaml) → époques de chaîne          composition
  ↓ Registre effectif  fusion des sources par célébration, puis par champ                 effective
  ↓ i18n               dictionnaires des mêmes époques ; latin obligatoire, repli résolu  i18n
  ↓ Canonicalisation   calendrier de chaque année de la plage (Pâques, bornes, ancres)      canonicalization
  ↓ Résolution         préséances, collisions et transferts, année par année             resolution
  ↓ Matérialisation    Feast Registry, puis Timeline, Secondary Pool et vêpres           materialization
  ↓ Packing            .kald, puis un .lits par locale                                   packing, lits_writer
```

- **Identité.** Les FeastID sont communes à toutes les cibles d'un rite : elles sont établies à partir de toutes les sources non `DRAFT` de `corpus/<rite>/` ([ADR-017](../../docs/architecture/adr/ADR-017-draft-markers.md)), indépendamment de la cible et de l'année.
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
| `conferentiarum/` | obligatoire                                         | interdit   |
| `dioecesana/`     | obligatoire                                         | facultatif |
| `alia/`           | obligatoire                                         | facultatif |

Toute source non `DRAFT` hors `generale` doit posséder ce fichier, même si aucune cible ne l'atteint. Un propre de conférence est fondé directement et implicitement sur le général ; son `composition.yaml` ne fait que borner son applicabilité. Une période de `dioecesana/` ou `alia/` inclut au plus un propre intermédiaire :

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

Dans un fichier de célébration, `version` est obligatoire. `class` (`dominus`, `virgo`, `sanctus`, `proprium`) est facultative dans un fichier, mais doit être déclarée au moins une fois dans la chaîne, de façon identique partout ; elle est obligatoire dans le registre effectif et sert de départage à préséance égale. Un champ absent d'une entrée de `history` signifie héritage.

Le contrat complet (syntaxe, valeurs admises, historiques, transferts, fusion, collisions, i18n) est dans [`docs/contracts/liturgical-scheme.md`](../../docs/contracts/liturgical-scheme.md).

## Identifiants stables

L'identité d'une célébration est commune à toutes les cibles d'un rite ; son allocation est décrite au §7 du [contrat](../../docs/contracts/liturgical-scheme.md). Deux fichiers versionnés fixent les identifiants entre compilations :

```
corpus/<rite>/feast_registry.lock     FeastID par slug, unique pour tout le rite
corpus/<rite>/variant_registry.lock   variant_id par cible (<rite>/<SourceId>)
```

- Un slug retiré de toutes les sources non `DRAFT` est tombstoné (`[[tombstones]]`) : son ID n'est jamais réalloué à un autre slug, et il le retrouve s'il réapparaît.
- Un `variant_id` est réservé par `kal-forge --reserve-variants`, pour toutes les sources non `DRAFT` du rite. La compilation lit le lock sans le modifier et refuse une cible non réservée. Une clé historique reste une réservation.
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
    ForgeError, VariantRegistryLock, YearRange, build_effective_registry,
    compile_effective_with_i18n, sync_feast_registry_lock,
};

fn main() -> Result<(), ForgeError> {
    let rite = "romanus";
    let rite_root = Path::new("corpus").join(rite);
    let out = Path::new("artifacts");
    std::fs::create_dir_all(out)?;
    let target = SourceId::generale();

    // FeastID : table globale du rite (lit et met à jour le lock).
    let table = sync_feast_registry_lock(&rite_root, &rite_root.join("feast_registry.lock"))?;
    let registry = build_effective_registry(&rite_root, &target)?;
    let feast_ids = table.ids_for(&registry)?;

    // variant_id : identité persistante de la cible (clé `<rite>/<SourceId>`),
    // réservée au préalable par `kal-forge --reserve-variants`.
    let variants = VariantRegistryLock::load(&rite_root.join("variant_registry.lock"))?;
    let variant_id = variants
        .get(&format!("{rite}/{}", target.as_str()))
        .expect("variant_id non réservé");

    // Écrit le .kald, puis un `{locale}.lits` par locale dans `out`.
    let checksum = compile_effective_with_i18n(
        &rite_root,
        rite,
        &target,
        &feast_ids,
        &out.join("generale.kald"),
        variant_id,
        out,
        YearRange::DEFAULT,
    )?;

    // Le SHA-256 du .kald (32 octets) est le compat_id inscrit dans chaque .lits.
    let compat_id: String = checksum.iter().map(|b| format!("{b:02x}")).collect();
    println!("compat_id = {compat_id}");
    Ok(())
}
```

Cet exemple a été compilé et exécuté sur une copie du corpus. Il n'applique pas la publication de la CLI (répertoire temporaire, cohérence de la paire, noms `<rite>_<cible>`) : les fichiers sont écrits directement sous `generale.kald` et `<locale>.lits`. Le `.kald` produit est identique à celui de `kal-forge`.

## Tests

```bash
cargo test -p liturgical-calendar-forge
```

Les suites couvrent notamment : le CLI (`cli_locks_and_targets`, `cli_real_corpus`, `cli_emit`), la composition (`composition_resolution`), le registre effectif (`effective_registry`), l'identité (`feast_identity`), les réservations de `variant_id` (`variant_reservations`), la résolution (`resolution_scenarios`), l'i18n (`i18n_composition`), la compatibilité des formats (`format_compat`), la plage par défaut (`full_range`), les plages personnalisées (`year_range`), la conformité 2025 (`conformity_2025`) et `kal-read` (`kal_read_integration`).

## Dépendances

Principales dépendances directes (`Cargo.toml` fait foi ; les dépendances transitives ne sont pas listées) :

- [`liturgical-calendar-core`](../core) — types binaires et validation du `.kald`
- `serde`, `serde_yml` — lecture du YAML
- `toml` — fichiers lock
- `sha2` — SHA-256 du payload `.kald`
- `clap` — interface en ligne de commande
