# Prise en main : compiler et consulter le calendrier

Ce guide permet de produire un calendrier liturgique à partir du corpus, puis de le consulter en ligne de commande. Aucune connaissance préalable du projet n'est nécessaire.

Deux programmes sont utilisés :

| Programme | Rôle |
|---|---|
| `kal-forge` | compile le corpus YAML en fichiers binaires |
| `kal-read` | lit ces fichiers |

Quatre termes suffisent pour la suite :

| Terme | Définition |
|---|---|
| Cible | Le calendrier à compiler : `generale` (calendrier général) ou un propre, par exemple `conferentiarum/galliae`. |
| `.kald` | Fichier contenant le calendrier : quelles célébrations, quel jour. |
| `.lits` | Fichier contenant les libellés d'une langue. Il accompagne un `.kald`. |
| `compat_id` | Empreinte SHA-256 du `.kald` (32 octets), reprise dans les `.lits` correspondants. Elle permet de contrôler la compatibilité de la paire, sans garantir la fraîcheur des libellés ni l'authenticité des fichiers. |

## A. Préparer et compiler

### Prérequis

- `git`.
- Rust, installé avec [`rustup`](https://rustup.rs). La version requise est fixée par le fichier `rust-toolchain.toml` du dépôt et s'installe automatiquement à la première compilation.
- Un éditeur de liens système (sous Debian ou Ubuntu : paquet `build-essential`).

Les commandes sont écrites pour un terminal Linux ou macOS.

### Installer

**Objectif :** récupérer le projet et construire les deux programmes.

```bash
git clone https://github.com/scriptura/liturgical-calendar
cd liturgical-calendar
cargo build --release -p liturgical-calendar-forge
```

**Résultat attendu :** la compilation se termine par `Finished`, et les programmes `kal-forge` et `kal-read` se trouvent dans `target/release/`.

**Toutes les commandes suivantes s'exécutent depuis la racine du dépôt** (le dossier `liturgical-calendar`). Les chemins relatifs partent du dossier courant :

| Chemin | Contenu |
|---|---|
| `./corpus` | les sources YAML, lues par `kal-forge` |
| `./artifacts` | les fichiers produits, lus par `kal-read` ; ignorés par Git |

### Compiler le calendrier général

**Objectif :** produire le calendrier général du rite romain.

```bash
./target/release/kal-forge
```

**Résultat attendu :**

```text
[kal-forge] cible=romanus/generale  variant_id=0x0046
[kal-forge] 295 célébrations effectives
[kal-forge]    compat_id = b69f3784dddef1ecb76be52599dec6862f10961438beaa9398455b8218485e13
[kal-forge] ✓  ./artifacts/romanus_generale_en_EN.lits
[kal-forge] ✓  ./artifacts/romanus_generale_fr_FR.lits
[kal-forge] ✓  ./artifacts/romanus_generale_la.lits
[kal-forge] ✓  ./artifacts/romanus_generale.kald
```

Les nombres et le `compat_id` changent quand le corpus évolue.

**Valeurs par défaut :**

| Option | Défaut | Rôle |
|---|---|---|
| `-r`, `--rite` | `romanus` | rite à compiler : seul `romanus` est accepté |
| `-t`, `--target` | `generale` | cible à compiler, répétable |
| `-c`, `--corpus` | `./corpus` | dossier du corpus |
| `-o`, `--out` | `./artifacts` | dossier de sortie, créé au besoin |
| `--emit` | `all` | fichiers à publier |
| `--from-year` | `1969` | première année compilée, au moins 1969 |
| `--to-year` | `2399` | dernière année compilée, au plus 9999 |
| `--reserve-variants` | — | réserve les identifiants de cibles manquants, sans compiler (voir plus bas) |

### Choisir la plage d'années

```bash
./target/release/kal-forge --from-year 1990 --to-year 2030
```

**Résultat attendu :** `romanus_generale_1990_2030.kald` et ses `.lits` (`romanus_generale_la_1990_2030.lits`, …). Les deux options sont indépendantes. Une plage de 1969 à 2399, saisie ou non, garde les noms sans années.

Pour lire ces fichiers, donnez à `kal-read` les mêmes options :

```bash
./target/release/kal-read day 2026-12-25 --from-year 1990 --to-year 2030
```

### Compiler un propre de conférence

**Objectif :** produire le calendrier d'une conférence épiscopale, ici la France.

```bash
./target/release/kal-forge --target conferentiarum/galliae
```

**Résultat attendu :** `romanus_conferentiarum_galliae.kald` et ses `.lits` dans `./artifacts`. Ce calendrier contient le calendrier général, complété et surchargé par le propre.

Les noms de fichiers suivent la forme `<rite>_<cible>`, où `/` devient `_`.

### Compiler un propre diocésain

**Objectif :** produire le calendrier d'un diocèse, ici Saint-Étienne.

```bash
./target/release/kal-forge --target dioecesana/sancti_stephani
```

**Résultat attendu :** `romanus_dioecesana_sancti_stephani.kald` et ses `.lits`. Les propres dont dépend le diocèse sont pris en compte automatiquement.

Pour voir les autres dossiers de propres :

```bash
ls corpus/romanus/conferentiarum corpus/romanus/dioecesana corpus/romanus/alia
```

La présence d'un dossier ne garantit pas qu'il soit complet ni qu'il compile. Les trois cibles utilisées dans ce guide compilent.

### Compiler plusieurs cibles

**Objectif :** tout produire en une seule commande.

```bash
./target/release/kal-forge \
    --target generale \
    --target conferentiarum/galliae \
    --target dioecesana/sancti_stephani
```

**Résultat attendu :** un `.kald` et ses `.lits` pour chacune des trois cibles.

**Règle de `--target` :**

- sans `--target`, seule `generale` est compilée ;
- dès qu'un `--target` est donné, **seules** les cibles indiquées sont compilées ; ajoutez `--target generale` si vous la voulez aussi ;
- une cible écrite deux fois est refusée.

Si une cible échoue, les autres sont tout de même compilées, et la commande se termine avec le code `1`.

### Choisir les fichiers publiés : `--emit`

`kal-forge` **compile toujours intégralement**. `--emit` choisit seulement les fichiers qui sont ensuite écrits dans le dossier de sortie.

| Valeur | Fichiers publiés |
|---|---|
| `all` (défaut) | le `.kald` et tous les `.lits` |
| `kald` | le `.kald` seul |
| `lits` | les `.lits` seuls |

#### Publier tous les fichiers

**Objectif :** produire un ensemble cohérent. C'est le choix recommandé.

```bash
./target/release/kal-forge --emit all
```

**Résultat attendu :** identique à la compilation sans option.

#### Publier uniquement le `.kald`

**Objectif :** obtenir le calendrier sans libellés.

```bash
./target/release/kal-forge --emit kald --out ./artifacts/structure
```

**Résultat attendu :** seul `./artifacts/structure/romanus_generale.kald` est écrit. Il se consulte avec `--no-labels` :

```bash
./target/release/kal-read day 2026-12-25 --artifacts ./artifacts/structure --no-labels
```

#### Publier uniquement les `.lits`

**Objectif :** mettre à jour les libellés à côté d'un `.kald` déjà présent, par exemple après correction d'une traduction.

```bash
./target/release/kal-forge --emit lits
```

**Résultat attendu :** les trois `.lits` de `generale` sont réécrits ; le `.kald` n'est pas modifié.

#### Précautions

`kal-forge` refuse toute publication qui laisserait côte à côte un `.kald` et un `.lits` incompatibles :

- `--emit lits` exige un `.kald` déjà présent, intact, et de même `compat_id` que la compilation ;
- `--emit kald` et `--emit all` sont refusés si un `.lits` qui resterait en place ne convient pas au nouveau `.kald`.

En cas de refus, aucun artefact de la cible concernée n'est modifié ni supprimé. Les autres cibles de la même invocation peuvent néanmoins être publiées, sauf collision de noms, qui refuse toute la publication. `feast_registry.lock` peut également avoir été mis à jour pendant la compilation.

Le message nomme la cible et le fichier en cause. Sa mention « aucun fichier modifié » ne porte que sur cette cible :

```text
[kal-forge] erreur sur romanus/generale : publication refusée, aucun fichier modifié
```

La solution habituelle est de tout republier avec `--emit all`. S'il s'agit d'un `.lits` d'une langue qui n'est plus produite, déplacez ou supprimez ce fichier vous-même.

### Fichiers modifiés dans le corpus

En plus des fichiers de sortie, la compilation écrit dans le corpus `corpus/<rite>/feast_registry.lock` (identifiants des célébrations). Compiler après ajout de célébrations modifie ce fichier suivi par Git, **même si la publication est ensuite refusée**.

Les identifiants des cibles sont dans `corpus/<rite>/variant_registry.lock`. La compilation le lit sans le modifier : une cible sans identifiant est refusée avant toute écriture. Après l'ajout d'un propre, réservez-le :

```bash
./target/release/kal-forge --reserve-variants
```

La commande réserve un identifiant à chaque source du rite qui n'en a pas encore, hors sources `DRAFT` ([ADR-017](../architecture/adr/ADR-017-draft-markers.md)), et ne compile rien. La compilation, elle, n'alloue jamais d'identifiant. Pour une cible non réservée, elle s'arrête avant toute écriture :

```text
[kal-forge] erreur : variant_id non réservé : romanus/alia/essai
  réservez avec : kal-forge --reserve-variants --rite romanus --corpus ./corpus
```

Commitez le fichier modifié.

Vérifiez l'état du corpus avec :

```bash
git status --short corpus
```

Pour essayer sans toucher au corpus du dépôt, travaillez sur une copie :

```bash
essai=$(mktemp -d)
cp -R corpus "$essai/corpus"

./target/release/kal-forge \
    --corpus "$essai/corpus" \
    --out "$essai/artifacts"
```

**Résultat attendu :** les artefacts de `generale` sont écrits dans `$essai/artifacts`, et seuls les fichiers lock de la copie sont mis à jour. `mktemp -d` crée un nouveau dossier temporaire à chaque fois : rien d'existant n'est effacé.

## B. Consulter le calendrier

Les recettes suivantes supposent que `generale` et `dioecesana/sancti_stephani` ont été compilés.

`kal-read` trouve les fichiers dans `./artifacts` à partir de ces options :

| Option | Défaut | Rôle |
|---|---|---|
| `-r`, `--rite` | `romanus` | rite |
| `-t`, `--target` | `generale` | calendrier consulté |
| `--artifacts` | `./artifacts` | dossier des fichiers |
| `--lang` | `la` | langue des libellés |
| `--from-year` | `1969` | première année des fichiers à ouvrir |
| `--to-year` | `2399` | dernière année des fichiers à ouvrir |

`--from-year` et `--to-year` désignent les fichiers, ils ne filtrent pas la consultation. L'en-tête du `.kald` trouvé doit couvrir exactement cette plage.

Les artefacts compilés sans `--from-year` ni `--to-year` couvrent les années 1969 à 2399. Cette couverture n'est pas une constante de `kal-read` : il lit les bornes dans l'en-tête du `.kald` consulté.

### Lire une journée

**Objectif :** connaître la célébration d'une date.

```bash
./target/release/kal-read day 2026-12-25
```

**Résultat attendu :**

```text
2026-12-25 · TempusNativitatis · semaine 1

principale
  libellé    : In Nativitate Domini
  statut     : Celebranda
  nature     : Sollemnitas
  rang       : SollemnitatesMaiores
  couleur    : Albus
```

La première ligne donne la date, le temps liturgique et la semaine. La date s'écrit toujours `AAAA-MM-JJ`.

Une journée peut porter des célébrations **secondaires** :

```bash
./target/release/kal-read day 2026-03-08
```

```text
2026-03-08 · TempusQuadragesimae · semaine 3

principale
  libellé    : Dominica III Quadragesimæ
  annotation : *Oculi*
  statut     : Celebranda
  nature     : Dominica
  rang       : SollemnitatesMaiores
  couleur    : Violaceus

secondaire
  libellé    : S. Ioannis a Deo, religiosi
  statut     : Omissa
  nature     : Memoria
  rang       : MemoriaeAdLibitum
  couleur    : Albus
```

La ligne `statut` indique ce que la célébration devient ce jour-là :

| Statut | Sens |
|---|---|
| `Celebranda` | célébration à observer |
| `Alternativa` | célébration au choix parmi plusieurs |
| `Commemorabilis` | peut seulement être commémorée |
| `Omissa` | omise cette année |

Selon le jour, d'autres lignes peuvent apparaître :

- `annotation` : précision ou titre complémentaire. `*italique*` est un marquage textuel de type Markdown : le terminal affiche les astérisques tels quels, sans mise en italique ;
- `soir : premières vêpres du lendemain` : le soir de cette date relève déjà du lendemain.

Le format prévoit aussi le signalement d'une messe propre de la veille. Aucune célébration du corpus actuel n'en déclare.

### Choisir un propre et une langue

**Objectif :** lire une date dans le calendrier diocésain, en français.

```bash
./target/release/kal-read day 2026-12-26 \
    --target dioecesana/sancti_stephani --lang fr_FR
```

**Résultat attendu :**

```text
2026-12-26 · TempusNativitatis · semaine 1

principale
  libellé    : Saint Étienne, premier martyr, patron principal du diocèse
  annotation : Solennité à Saint-Étienne, fête hors de la ville
  statut     : Celebranda
  nature     : Festum
  rang       : FestaPropria
  couleur    : Rubeus

soir : premières vêpres du lendemain
```

Les langues disponibles sont celles des fichiers `.lits` présents : ici `la`, `fr_FR` et `en_EN`. Une traduction manquante est remplacée par le latin lors de la compilation.

### Jour sans fête propre : la férie

Toute date civile porte une célébration principale. Sans fête ni mémoire retenue, c'est la férie :

```bash
./target/release/kal-read day 2026-02-09
```

```text
2026-02-09 · TempusOrdinarium · semaine 5

principale
  libellé    : Feria II Hebdomadæ V per annum
  statut     : Celebranda
  nature     : Feria
  rang       : FeriaePerAnnum
  couleur    : Viridis
```

### Inspecter une position : `--year` et `--doy`

**Objectif :** examiner un emplacement précis du fichier, pour une vérification technique.

Chaque année occupe 366 positions, numérotées **de 0 à 365** : c'est le pseudo-DOY. Ce **n'est pas** le numéro du jour dans l'année civile, qui commence à 1 et dépend de la bissextilité.

| Date | Pseudo-DOY (`--doy`) | Numéro civil du jour |
|---|---|---|
| 2026-01-01 | 0 | 1 |
| 2026-02-28 | 58 | 59 |
| 2024-02-29 | 59 | 60 |
| 2026-03-01 | 60 | 60 |
| 2024-12-25 | 359 | 360 |
| 2026-12-25 | 359 | 359 |

Une même date du calendrier a toujours le même pseudo-DOY. La position 59 est réservée au 29 février. Les années non bissextiles, c'est un emplacement de remplissage (**padding**), sans date :

```bash
./target/release/kal-read day --year 2026 --doy 59
```

```text
year=2026 doy=59 · padding : pas de 29 février en 2026, aucune date civile
```

La même position en année bissextile est une vraie date :

```bash
./target/release/kal-read day --year 2024 --doy 59
```

```text
2024-02-29 · TempusQuadragesimae · semaine 2

principale
  libellé    : Feria V Hebdomadæ II Quadragesimæ
  statut     : Celebranda
  nature     : Feria
  rang       : FeriaePrivilegiatae
  couleur    : Violaceus
```

`--year` et `--doy` vont toujours ensemble, et remplacent la date.

### Lister une année

**Objectif :** voir toutes les célébrations d'une année.

```bash
./target/release/kal-read list 2026
```

**Résultat attendu :** une ligne par célébration. Début de la sortie :

```text
2026-01-01  principale  Sollemnitas Sanctæ Dei Genetricis Mariæ  (Sollemnitas, Albus, Celebranda)
2026-01-02  principale  Ss. Basilii et Gregorii Nazianzeni, episcoporum et Ecclesiæ doctorum  (Memoria, Albus, Celebranda)
2026-01-03  principale  Sanctissimi Nominis Iesu  (Memoria, Albus, Alternativa)
2026-01-04  principale  Dominica II post Nativitatem  (Dominica, Albus, Celebranda)
2026-01-05  principale  Feria II temporis Nativitatis  (Feria, Albus, Celebranda)
```

Chaque date civile a au moins sa ligne `principale`. `list` **omet le padding**. La parenthèse donne la nature, la couleur et le statut. Les annotations ne figurent pas dans ce format ; utilisez `day` ou `--format tsv`.

### Lister une période

**Objectif :** limiter la liste à un intervalle.

```bash
./target/release/kal-read list --from 2026-12-24 --to 2026-12-31
```

**Résultat attendu :**

```text
2026-12-24  principale  Feria V Hebdomadæ IV Adventus  (Feria, Violaceus, Celebranda)
2026-12-25  principale  In Nativitate Domini  (Sollemnitas, Albus, Celebranda)
2026-12-26  principale  S. Stephani, protomartyris  (Festum, Rubeus, Celebranda)
2026-12-27  principale  Sanctæ Familiæ Iesu, Mariæ et Ioseph  (Festum, Albus, Celebranda)
2026-12-27  secondaire  S. Ioannis, apostoli et evangelistæ  (Festum, Albus, Omissa)
2026-12-28  principale  Ss. Innocentium, Martyrum  (Festum, Rubeus, Celebranda)
2026-12-29  principale  De V die infra octavam Nativitatis  (Feria, Albus, Celebranda)
2026-12-29  secondaire  S. Thomæ Becket, episcopi et martyris  (Memoria, Rubeus, Commemorabilis)
2026-12-30  principale  De VI die infra octavam Nativitatis  (Feria, Albus, Celebranda)
2026-12-31  principale  De VII die infra octavam Nativitatis  (Feria, Albus, Celebranda)
2026-12-31  secondaire  S. Silvestri I, papæ  (Memoria, Albus, Commemorabilis)
```

`--from` et `--to` vont ensemble, et les deux dates sont incluses. Une période qui dépasse les années disponibles est refusée en entier.

### Filtrer par rôle

**Objectif :** ne garder que les célébrations principales, ou que les secondaires.

```bash
./target/release/kal-read list --from 2026-03-01 --to 2026-03-31 --role secondary
```

**Résultat attendu :**

```text
2026-03-04  secondaire  S. Casimiri  (Memoria, Albus, Commemorabilis)
2026-03-07  secondaire  Ss. Perpetuæ et Felicitatis, martyrum  (Memoria, Rubeus, Commemorabilis)
2026-03-08  secondaire  S. Ioannis a Deo, religiosi  (Memoria, Albus, Omissa)
2026-03-09  secondaire  S. Franciscæ Romanæ, religiosæ  (Memoria, Albus, Commemorabilis)
2026-03-17  secondaire  S. Patricii, episcopi  (Memoria, Albus, Commemorabilis)
2026-03-18  secondaire  S. Cyrilli Hierosolymitani, episcopi et Ecclesiæ doctoris  (Memoria, Albus, Commemorabilis)
2026-03-23  secondaire  S. Turibii de Mogrovejo, episcopi  (Memoria, Albus, Commemorabilis)
```

`--role` accepte `all` (défaut), `primary` et `secondary`. L'option s'applique aussi à `day`.

### Obtenir seulement les libellés

**Objectif :** produire un texte sans autre information.

```bash
./target/release/kal-read list --from 2026-12-24 --to 2026-12-31 \
    --role primary --format labels
```

**Résultat attendu :**

```text
Feria V Hebdomadæ IV Adventus
In Nativitate Domini
S. Stephani, protomartyris
Sanctæ Familiæ Iesu, Mariæ et Ioseph
Ss. Innocentium, Martyrum
De V die infra octavam Nativitatis
De VI die infra octavam Nativitatis
De VII die infra octavam Nativitatis
```

### Exporter pour un tableur ou un script

**Objectif :** obtenir des colonnes séparées par des tabulations (TSV).

```bash
./target/release/kal-read list 2026 --format tsv > /tmp/calendrier-2026.tsv
```

**Résultat attendu :** le fichier `/tmp/calendrier-2026.tsv`, avec une ligne d'en-tête puis une ligne par célébration :

```text
date	role	label	annotation	precedence	nature	color	period	week	disposition
2026-01-01	primary	Sollemnitas Sanctæ Dei Genetricis Mariæ		SollemnitatesMaiores	Sollemnitas	Albus	TempusNativitatis	1	Celebranda
```

`--format` accepte `text` (défaut), `tsv` et `labels`, avec `day` comme avec `list`.

### Lire sans libellés

**Objectif :** consulter le calendrier sans ouvrir de `.lits`.

```bash
./target/release/kal-read list --from 2026-12-24 --to 2026-12-26 --no-labels
```

**Résultat attendu :** l'identifiant de la célébration remplace son libellé.

```text
2026-12-24  principale  [0x013b]  (Feria, Violaceus, Celebranda)
2026-12-25  principale  [0x01c2]  (Sollemnitas, Albus, Celebranda)
2026-12-26  principale  [0x026f]  (Festum, Rubeus, Celebranda)
```

`--no-labels` ne se combine ni avec `--lang` ni avec `--format labels`.

### Inspecter les champs internes : `--raw`

**Objectif :** diagnostiquer le contenu d'une position.

```bash
./target/release/kal-read day 2026-03-08 --raw
```

**Résultat attendu :** l'affichage habituel, suivi d'un bloc :

```text
brut
  compat_id=9a42d8fcdbee22602e6b10ded5b6aeb7412cc4dc81e8023e2565bf7eec891896
  year=2026 doy=67
  primary_index=76 secondary_offset=59 secondary_count=1 occurrence_flags=0x0c liturgical_week=3
  registry_index=76 feast_id=0x005c flags=0x1031
  registry_index=437 feast_id=0x01cf flags=0x1b0b
```

`--raw` est réservé à `day`, au format `text`.

### Désigner les fichiers directement : `--kald` et `--lits`

**Objectif :** lire des fichiers renommés ou déplacés.

```bash
mkdir -p artifacts/essai
cp artifacts/romanus_generale.kald artifacts/essai/calendrier.kald
cp artifacts/romanus_generale_la.lits artifacts/essai/libelles.lits
./target/release/kal-read day 2026-12-25 \
    --kald artifacts/essai/calendrier.kald --lits artifacts/essai/libelles.lits
```

**Résultat attendu :** la même sortie que `day 2026-12-25`.

- `--lits` exige `--kald`.
- Avec `--kald` seul, la lecture se fait sans libellés : aucun `.lits` voisin n'est recherché.
- `--kald` ne se combine pas avec `--rite`, `--target`, `--artifacts`, `--lang`, `--no-labels`, `--from-year` ni `--to-year`.

## C. Comprendre les résultats et les erreurs

### Codes de retour

| Code | Signification |
|---|---|
| `0` | succès, y compris si le résultat est vide |
| `1` | l'exécution a échoué : compilation, fichier absent, illisible, corrompu ou incompatible |
| `2` | la demande est invalide : option, date, année ou cible |

Pour afficher le code de la dernière commande :

```bash
echo $?
```

L'aide détaillée est disponible à tout moment :

```bash
./target/release/kal-forge --help
./target/release/kal-read day --help
./target/release/kal-read list --help
```

Les erreurs de syntaxe (option inconnue, valeur invalide, options incompatibles) sont affichées en anglais.

### Erreurs courantes

| Message (extrait) | Code | Cause et solution |
|---|---|---|
| `artefact introuvable : …` | 1 | La cible n'a pas été compilée, ou `--artifacts` désigne un autre dossier. Le message propose les options de `kal-forge` à utiliser. |
| `couvre …, et non la plage demandée …` (`kal-read`) | 1 | Le fichier portant ce nom vient d'une autre compilation (collision de noms ou renommage) : désignez-le avec `--kald`, ou recompilez dans un autre dossier. |
| `collision de noms : …` (`kal-forge`) | 1 | Deux cibles visent le même fichier, ou une autre compilation l'occupe : aucune cible n'est publiée. Utilisez des `--out` distincts. |
| `langue indisponible : … (langues disponibles : …)` | 1 | Choisissez une des langues listées avec `--lang`. |
| `invalid value '2026-02-29' … date inexistante` | 2 | La date n'existe pas, ou n'est pas écrite `AAAA-MM-JJ`. |
| `année 2400 hors de la couverture de l'artefact (1969–2399)` | 2 | Demandez une année comprise entre les bornes indiquées entre parenthèses : ce sont celles du `.kald` consulté. |
| `cible introuvable : …` (`kal-forge`) | 2 | Vérifiez le nom du dossier sous `corpus/<rite>/`. |
| `rite non pris en charge : …` (`kal-forge`) | 2 | Seul `romanus` est compilable, y compris pour `--reserve-variants`. Le nom du rite identifie le corpus et les artefacts ; il ne sélectionne pas de règles calendaires. |
| `SHA-256 incorrect, fichier corrompu` | 1 | Le `.kald` est abîmé : recompilez la cible. |
| `compat_id mismatch — .kald=… .lits=…` (`kal-read`) | 1 | Le `.lits` ne correspond pas au `.kald` : utilisez deux fichiers issus de la même compilation, ou recompilez avec `--emit all`. |
| `fichier .lits invalide (Checksum)` (`kal-read`) | 1 | Le `.lits` est abîmé ou tronqué (le texte entre parenthèses nomme le défaut : `BufferTooShort`, `UnsupportedVersion`, `CorruptLayout`…) : recompilez. Une corruption est toujours une erreur, jamais une traduction absente. |
| `variant_id non réservé` (`kal-forge`) | 1 | Réservez la cible avec `kal-forge --reserve-variants`. |
| `publication refusée` (`kal-forge`) | 1 | Voir [Précautions](#précautions). |

### Ce que le `compat_id` ne vérifie pas

Le `compat_id` garantit qu'un `.lits` est **compatible** avec un `.kald`. Il ne garantit pas que ses libellés sont **à jour** par rapport au corpus : une correction de traduction ne change pas le `compat_id`. Après une modification des libellés, recompilez.

Ni le `compat_id` ni les empreintes SHA-256 n'attestent l'**authenticité** : elles détectent une altération accidentelle, pas une falsification.

## Pour aller plus loin

- [README du workspace](../README.md) : vue d'ensemble et intégration du runtime.
- [README de la Forge](../../crates/forge/README.md) : fonctionnement de la compilation.
- [Contrat de données YAML](../contracts/liturgical-scheme.md) : écrire ou modifier le corpus.
