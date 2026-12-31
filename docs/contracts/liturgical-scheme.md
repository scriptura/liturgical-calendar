# Liturgical Scheme — Contrat de données YAML

**Statut :** contrat opérationnel de la Forge (`kal-forge`).
**Portée :** fichiers YAML d'un rite : composition, célébrations, dictionnaires i18n. Le périmètre opérationnel actuel est le corpus du rite romain (`romanus`) : les règles calendaires de la Forge sont celles du calendrier romain, et un autre rite est refusé à la compilation. `<rite>` désigne ici le segment de chemin, pas un jeu de règles.
**Hors portée :** ligne de commande, formats binaires `.kald` / `.lits`, runtime.

Chaque section sépare la **syntaxe** (ce que le fichier contient), la **validation** (ce que la Forge rejette) et la **sémantique** (ce que la valeur produit).

| Niveau | Où | Portée |
| --- | --- | --- |
| Contrat | §1 à §9 | formes et règles normatives |
| Comportement implémenté | §1 à §9, rubriques « Sémantique » | effet actuel des valeurs du contrat |

Vocabulaire :

| Terme | Définition |
| --- | --- |
| Source | Un propre du corpus, identifié par son chemin sous `corpus/<rite>/`. |
| Cible | La source dont on compile le calendrier. |
| Chaîne | Liste ordonnée des sources qui contribuent à une cible pour une année, de la plus générale à la plus spécifique. |
| Époque | Intervalle maximal d'années consécutives pour lesquelles la chaîne d'une cible est identique. |
| Registre effectif | Résultat de la fusion des chaînes d'une cible sur tout le domaine temporel, indépendant de la plage compilée. |
| Slug | Identifiant d'une célébration : nom du fichier sans extension. |

Domaine temporel du corpus : années **1969 à 9999**, bornes incluses, granularité annuelle.

La **plage compilée** est choisie à la compilation (`kal-forge --from-year`, `--to-year`), de 1969 à 2399 par défaut et au plus jusqu'à 9999 ([ADR-018](../architecture/adr/ADR-018-compiled-year-range.md)). Elle ne change ni la validation du corpus, ni le registre effectif, ni les identités : seule l'intersection des périodes déclarées avec cette plage figure dans les artefacts.

## 1. Organisation du corpus

```
corpus/
└── <rite>/                          seul romanus est compilable
    ├── feast_registry.lock          slug → FeastID (maintenu par la Forge)
    ├── variant_registry.lock        <rite>/<source> → variant_id (maintenu par la Forge)
    ├── generale/                    obligatoire
    ├── conferentiarum/<source>/     catégorie facultative
    ├── dioecesana/<source>/         catégorie facultative
    └── alia/<source>/               catégorie facultative

<source>/
├── DRAFT                            facultatif : exclut la source (interdit dans generale)
├── composition.yaml                 obligatoire, sauf generale (§2)
├── temporale/**/*.yaml
├── sanctorale/**/*.yaml
└── i18n/<locale>/
    ├── DRAFT                        facultatif : exclut les dictionnaires de la locale (§8)
    └── <slug>.yaml
```

### Identifiants de source

| Forme | Exemple |
| --- | --- |
| `generale` | `generale` |
| `conferentiarum/<nom>` | `conferentiarum/galliae` |
| `dioecesana/<nom>` | `dioecesana/sancti_stephani` |
| `alia/<nom>` | `alia/praedicatorum` |

`<nom>` et les slugs respectent `[a-z][a-z0-9_]*`. Tout sous-répertoire de `conferentiarum/`, `dioecesana/` et `alia/` est une source : un nom non conforme fait échouer la compilation de n'importe quelle cible.

Les catégories de répertoire rangent les propres. Elles ne créent aucune relation entre eux : seul `composition.yaml` le fait.

Dans un répertoire de source, la Forge ne lit que `composition.yaml`, `temporale/`, `sanctorale/` et `i18n/`, et reconnaît les marqueurs `DRAFT`. Tout autre fichier ou sous-répertoire (par exemple un répertoire mal orthographié) est ignoré sans erreur ni avertissement. L'absence de `generale/` est une erreur, de même que l'absence de `composition.yaml` dans toute autre source non DRAFT.

### Marqueurs `DRAFT`

Une entrée nommée exactement `DRAFT`, fichier ou répertoire, n'a de sens qu'à deux emplacements : `<source>/DRAFT` et `<source>/i18n/<locale>/DRAFT` (§8). Son contenu n'est jamais lu ([ADR-017](../architecture/adr/ADR-017-draft-markers.md)).

Une source `DRAFT` est entièrement ignorée : ni composition, ni compilation, ni identité, ni locale. Son identifiant reste soumis à la règle de nommage ci-dessus. La sélectionner comme cible, la référencer par `include` ou marquer `generale` est une erreur.

### Fichiers de célébration

- Lus récursivement sous `temporale/` et `sanctorale/`, extensions `.yaml` ou `.yml`.
- Un fichier vide ou composé d'espaces est ignoré.
- Un slug est unique dans une source, les deux répertoires confondus.
- La répartition `temporale/` / `sanctorale/` est une convention de rangement, non vérifiée. Le caractère fixe ou mobile vient du contenu (§4).

### Règles communes à tous les fichiers YAML

- `version: 1` est obligatoire.
- Les schémas sont fermés : une clé inconnue est une erreur.

## 2. `composition.yaml`

### Syntaxe

```yaml
# corpus/romanus/dioecesana/sancti_stephani/composition.yaml
version: 1

history:
  - from: 1970
    include: conferentiarum/galliae
```

| Clé | Obligatoire | Type |
| --- | --- | --- |
| `version` | oui | `1` |
| `history` | oui, non vide | liste de périodes |
| `history[].from` | voir §3 | année |
| `history[].to` | non | année |
| `history[].include` | non | **un** identifiant de source (pas de liste) |
| `history[].exclude` | non | liste **non vide** de slugs ([ADR-016](../architecture/adr/ADR-016-composition-exclusions.md)) |

Une période peut retirer des célébrations héritées :

```yaml
version: 1

history:
  - from: 1969
    exclude:
      - cornelii_et_cypriani
```

### Présence du fichier

| Catégorie | `composition.yaml` | `include` |
| --- | --- | --- |
| `generale` | non lu | — |
| `conferentiarum/` | obligatoire | interdit |
| `dioecesana/` | obligatoire | facultatif |
| `alia/` | obligatoire | facultatif |

Deux contrôles distincts :

- **Présence** : toute source non `DRAFT` découverte sous `conferentiarum/`, `dioecesana/` et `alia/` doit posséder `composition.yaml`, qu'elle soit ou non atteinte par une cible. Une absence fait échouer `kal-forge` (compilation de n'importe quelle cible et `--reserve-variants`) avant toute écriture des locks et des artefacts.
- **Contenu** : le fichier n'est lu et validé que pour les sources atteignables depuis la cible : la cible, puis les `include` de toutes ses périodes, de proche en proche.

Une source applicable sur tout le domaine, sans `include`, s'écrit :

```yaml
version: 1

history:
  - from: 1969
```

### Validation

- `version: 1` et `history` non vide.
- Les bornes suivent le modèle du §3.
- `include` est un identifiant de source conforme au §1. Une liste est une erreur de lecture.
- `include` est rejeté sur une source `conferentiarum/`.
- `include: generale` est rejeté : le calendrier général est toujours présent.
- `exclude`, s'il est présent, est une liste non vide de slugs conformes à `[a-z][a-z0-9_]*`, sans doublon dans la liste. `[]`, `null`, une valeur scalaire ou un élément non textuel sont rejetés. Il est permis dans `conferentiarum/`, où `include` reste interdit.
- Pour chaque année où une exclusion est active : le slug doit exister dans le résultat des sources moins spécifiques, juste avant l'application (sinon : exclusion orpheline).
- Pour chaque année : une source ne peut pas exclure un slug et le déclarer avec un `history` actif.
- Toute source référencée, dans n'importe quelle période, doit exister, ne pas être `DRAFT` et être elle-même valide.
- Pour chaque année : une source active ne peut pas inclure une source non applicable cette année-là.
- Pour chaque année : les inclusions ne forment aucun cycle.

### Sémantique

Pour une cible et une année :

1. `generale` est toujours en tête de chaîne.
2. Si la cible n'a pas de période couvrant l'année, la chaîne est `[generale]`. Ce n'est pas une erreur.
3. Sinon, les `include` actifs sont suivis de proche en proche, avec la même année à chaque niveau.
4. Une période sans `include` rattache la source au seul général.
5. Le long de la chaîne, du général au spécifique, chaque source applique d'abord ses `exclude` actifs au résultat hérité, puis fusionne ses propres déclarations (§5).

`exclude` suit les bornes de sa période : il est évalué année par année. Quand il cesse, la célébration héritée redevient présente, sauf autre exclusion. Les exclusions d'une source qui n'appartient pas à la chaîne de l'année sont sans effet.

Les années consécutives de même chaîne forment une **époque**. La fusion (§5) et la résolution i18n (§8) s'évaluent sur les chaînes de la cible, époque par époque.

Exemple pour `dioecesana/sancti_stephani` :

| Années | Chaîne |
| --- | --- |
| 1969 | `generale` |
| 1970 et après | `generale` → `conferentiarum/galliae` → `dioecesana/sancti_stephani` |

## 3. Historiques : bornes `from` / `to`

Le même modèle s'applique aux trois historiques : composition, célébration, dictionnaire i18n.

| Cas | Valeur retenue |
| --- | --- |
| `from` absent, une seule entrée | 1969 |
| `from` absent, plusieurs entrées | erreur |
| `to` absent, une entrée suit | `from` suivant − 1 |
| `to` absent, dernière entrée (ou `~`) | ouverte : jusqu'à la fin de la plage compilée |
| `to` explicite | respecté |

Validation :

- `1969 ≤ from ≤ to ≤ 9999` ;
- les `from` sont strictement croissants dans l'ordre du document ;
- un `to` explicite supérieur ou égal au `from` suivant est un chevauchement, donc une erreur ;
- les lacunes entre périodes sont autorisées.

`from` est la date déclarée : une plage compilée qui commence plus tard ne le remplace pas. Une période entièrement hors de la plage compilée est valide ; elle ne produit rien.

## 4. Célébrations

Un fichier décrit ce qu'**une source** déclare pour un slug. La célébration compilée résulte de la fusion (§5).

### 4.1 Racine

```yaml
# corpus/romanus/generale/sanctorale/12/stephani.yaml
version: 1
class: sanctus
history:
  - date:
      month: 12
      day: 26
    precedence: 7
    nature: festum
    color: rubeus
```

| Clé | Obligatoire dans le fichier | Valeurs | Rôle |
| --- | --- | --- | --- |
| `version` | oui | `1` | version du schéma |
| `class` | non | `dominus`, `virgo`, `sanctus`, `proprium` | départage à préséance égale |
| `history` | non | liste non vide | données historisées |
| `memorial_coincidence_policy` | non | `ambae_ad_libitum`, `praecedentia_ordinaria` | coïncidence avec une autre mémoire obligatoire (§6) |

- Le slug vient du nom de fichier. Les clés `id`, `scope`, `date`, `mobile` sont rejetées à la racine.
- `history: []` est une erreur. Une clé `history` absente est admise pour compléter, à la racine, une célébration introduite par une source moins spécifique de la chaîne.
- `class` doit être déclarée au moins une fois dans la chaîne, et toutes ses déclarations pour un slug doivent être identiques dans tout le rite.

`memorial_coincidence_policy` se déclare à la racine, hors `history`. Elle est admise dans un delta sans `history` :

```yaml
# corpus/romanus/conferentiarum/galliae/temporale/immaculati_cordis_beatae_mariae_virginis.yaml
version: 1
memorial_coincidence_policy: praecedentia_ordinaria
```

`class` qualifie le sujet de la célébration. À `precedence` égale, le plus petit poids est prioritaire : `dominus` > `virgo` > `sanctus` > `proprium`.

| `class` | Poids | Sujet |
| --- | --- | --- |
| `dominus` | 0 | célébrations du Seigneur |
| `virgo` | 1 | célébrations de la Vierge Marie |
| `sanctus` | 2 | célébrations des saints |
| `proprium` | 3 | propres locaux (patron, titulaire, dédicace) |

La reconnaissance est exacte et sensible à la casse. Toute autre valeur est une erreur.

### 4.2 Entrée de `history`

| Clé | Type | Après fusion |
| --- | --- | --- |
| `from`, `to` | année | §3 |
| `date` **ou** `mobile` | bloc (§4.3) | obligatoire |
| `precedence` | `1`–`13` | obligatoire |
| `nature` | chaîne (§4.4) | obligatoire |
| `color` | chaîne (§4.4) | obligatoire |
| `has_vigil_mass` | booléen | défaut `false` |
| `transfers` | liste (§4.5) | défaut : liste vide |

Dans un fichier, tous ces champs hors bornes sont facultatifs : un champ absent ou `null` signifie **héritage**.

### 4.3 Temporalité

`date` et `mobile` sont exclusifs.

**Date fixe**

```yaml
date:
  month: 12
  day: 26
```

La date doit exister. Le 29 février est admis ; la célébration n'a pas d'occurrence les années non bissextiles.

**Date mobile**

```yaml
# corpus/romanus/generale/temporale/sanctissimi_corporis_et_sanguinis_christi.yaml (extrait)
mobile:
  anchor: pascha
  offset: 60
```

| `anchor` | Point de référence |
| --- | --- |
| `pascha` | dimanche de Pâques |
| `pentecostes` | équivaut à `pascha` + 49 |
| `adventus` | premier dimanche de l'Avent (dimanche le plus proche du 30 novembre) |
| `nativitas` | dimanche suivant le 25 décembre ; le 30 décembre si le 25 est un dimanche |
| `epiphania` | premier dimanche strictement après le 6 janvier |
| `epiphania_dominica` | dimanche compris entre le 2 et le 8 janvier |
| `tempus_ordinarium` | dimanche du Temps Ordinaire désigné par `ordinal` |

Cette liste est fermée et sensible à la casse. Toute autre valeur est une erreur de lecture, y compris `tempus_ordinarium_post_epiphaniam`, point de référence interne à la Forge. `tempus_ordinarium` n'est pas un point de référence : il sélectionne la forme « dimanche du Temps Ordinaire » ci-dessous. Les cibles de transfert ont leur propre liste (§4.5).

- `offset` : entier en jours, de −365 à +365 ; absent = 0. La borne porte sur la valeur écrite, avant conversion de `pentecostes`.
- Les offsets comptent des jours civils : en année non bissextile, le 29 février n'est ni compté ni atteint.
- Une date calculée hors de l'année civile ne produit aucune occurrence cette année-là, sans erreur ni report sur l'année voisine.

**Dimanche du Temps Ordinaire**

```yaml
# corpus/romanus/generale/temporale/dominica_x_per_annum.yaml
version: 1
class: dominus
history:
  - mobile:
      anchor: tempus_ordinarium
      ordinal: 10
    precedence: 6
    nature: dominica
    color: viridis
```

- `ordinal` est obligatoire avec `tempus_ordinarium` et interdit avec toute autre ancre.
- `offset` est interdit avec `tempus_ordinarium`.
- Domaine : `2`–`34`, contrôlé à la lecture. Il n'y a pas de dimanche I : le Baptême du Seigneur occupe cette place.
- Date : `epiphania` + 7 × (`ordinal` − 1) si elle précède le mercredi des Cendres ; sinon, 7 × (35 − `ordinal`) jours avant `adventus`.

### 4.4 Valeurs admises

**`precedence`** (table des jours liturgiques ; plus petit = prioritaire)

| Valeur | Niveau |
| --- | --- |
| 1 | Triduum pascal |
| 2 | Nativité, Épiphanie, Ascension, Pentecôte ; dimanches de l'Avent, du Carême et de Pâques ; mercredi des Cendres ; Semaine sainte ; octave de Pâques |
| 3 | Solennités du Seigneur, de la Vierge et des saints du calendrier général ; commémoration des fidèles défunts |
| 4 | Solennités propres |
| 5 | Fêtes du Seigneur du calendrier général |
| 6 | Dimanches du temps de Noël et du Temps Ordinaire |
| 7 | Fêtes de la Vierge et des saints du calendrier général |
| 8 | Fêtes propres |
| 9 | Féries de l'Avent du 17 au 24 décembre ; octave de Noël ; féries de Carême |
| 10 | Mémoires obligatoires du calendrier général |
| 11 | Mémoires obligatoires propres |
| 12 | Mémoires facultatives |
| 13 | Autres féries |

La valeur binaire est la valeur YAML − 1.

**`nature`** : `sollemnitas`, `festum`, `dominica`, `memoria`, `commemoratio`, `feria`.

**`color`** : `albus`, `rubeus`, `viridis`, `violaceus`, `rosaceus`, `niger`.

Domaine fermé : toute autre valeur est une erreur, sans alias ni conversion implicite. Sont notamment rejetés `aureus`, `gold` et les noms anglais (`white`, `red`, `green`, `purple`, `violet`, `rose`, `black`). La comparaison est exacte : minuscules, sans espace.

**Période liturgique** : elle n'est pas déclarable. La période écrite dans le `.kald` pour chaque jour est calculée par la Forge à partir de la date. Une clé `period` dans une entrée de `history` est une clé inconnue et provoque une erreur (§1, règles communes).

**Combinaisons contrôlées** (dans une entrée, puis après fusion)

- `nature: memoria` impose `precedence` 10, 11 ou 12.
- `has_vigil_mass: true` impose `nature: sollemnitas`.

**`has_vigil_mass`** marque la célébration comme dotée d'une messe de vigile propre. Le signal de vigile du jour précédent n'est posé que si la célébration est primaire et si les premières vêpres sont attribuées à ce jour.

### 4.5 Transferts

Un bloc `transfers` appartient à une entrée de `history` et ne vaut que pour sa période.

```yaml
# corpus/romanus/generale/sanctorale/06/in_nativitate_ioannis_baptistae.yaml
version: 1
class: sanctus
history:
  - date:
      month: 6
      day: 24
    precedence: 3
    nature: sollemnitas
    color: albus
    transfers:
      - collides:
          - sacratissimi_cordis_iesu
        offset: -1
```

Cible mobile (entrée à partir de 2008) :

```yaml
# corpus/romanus/generale/sanctorale/03/ioseph_sponsi_beatae_mariae_virginis.yaml (extrait)
transfers:
  - collides:
      - dominica_in_palmis_de_passione_domini
      - feria_ii_hebdomadae_sanctae
      - feria_iii_hebdomadae_sanctae
      - feria_iv_hebdomadae_sanctae
      - feria_v_hebdomadae_sanctae
      - feria_vi_hebdomadae_sanctae
      - sabbato_sancto
      - dominica_resurrectionis
    mobile:
      anchor: pascha
      offset: -8
```

**Syntaxe**

| Clé | Valeurs |
| --- | --- |
| `collides` | obligatoire : un slug ou une liste d'au moins un slug |
| `offset` | jours civils à partir de la date de collision |
| `date` | `{month, day}` |
| `mobile` | `{anchor, offset}`, `offset` obligatoire |

**Validation**

- Exactement une cible parmi `offset`, `date`, `mobile`.
- `offset` direct non nul ; tout offset est compris entre −365 et +365.
- `mobile.anchor` : `pascha`, `pentecostes`, `adventus`, `nativitas`, `epiphania`. Ni `epiphania_dominica` ni `tempus_ordinarium` n'y sont admises.
- `collides` est présent et contient au moins un slug : une liste vide est une erreur.
- Un slug n'apparaît qu'une fois dans les `collides` d'une même entrée.
- Chaque slug de `collides` doit appartenir au registre effectif de la cible compilée. Un fichier de `generale` ne peut donc pas référencer une célébration purement locale.
- Seul un segment effectif de `precedence` 1 à 6, hors natures `dominica` et `feria`, porte une liste `transfers` non vide. Sur tout autre segment, après fusion, c'est une erreur de compilation.
- `transfers: []` est valide sur tout segment et neutralise une liste héritée. Une surcharge qui rend un segment non transférable doit donc la déclarer si une règle est héritée.

**Sémantique**

Une règle s'applique lorsque la célébration est évincée **et** que la célébration primaire du jour figure dans `collides`. Les règles sont consultées à la date naturelle, ou à une date postérieure désignée par une règle ; elles ne le sont ni pendant la recherche J+1 à J+7, ni après un report vers une date antérieure.

- Sont transférées les célébrations évincées de `precedence` 1 à 6, hors natures `dominica` et `feria`.
- **Omission (règle D1) :** une célébration de `nature` `dominica` ou `feria` évincée lors d'une élection est omise, à toute `precedence`. Elle n'est ni transférée ni conservée en secondaire.
- Les autres célébrations évincées de `precedence` 7 à 13 restent le même jour, en secondaires.
- Avec une règle, la célébration est reportée à la cible, avant ou après la date de collision, et y entre de nouveau en concurrence.
- Une cible `offset` ou `mobile` située hors de l'année civile est une erreur de compilation lorsque la règle s'applique. Il n'y a pas de report sur l'année voisine.
- Une cible `date` fixée au 29 février est une erreur de compilation lorsque la règle s'applique une année non bissextile. Il n'y a de report ni au 28 février ni au 1er mars. Une règle qui ne s'applique pas ne produit aucune erreur.
- Sans règle applicable, elle prend la première date, parmi les sept jours civils suivants de la même année, libre ou dont la célébration primaire est de rang inférieur. À défaut, la compilation échoue.

## 5. Fusion et héritage

La fusion porte sur chaque slug, année par année, le long de la chaîne.

- **Existence :** la célébration existe une année donnée si au moins une source de la chaîne a une entrée active qu'aucune exclusion plus spécifique n'a retirée.
- **Absence et exclusion :** un champ absent signifie toujours héritage. Seul `exclude`, dans `composition.yaml` (§2), retire une célébration héritée.
- **Exclusion :** elle modifie l'ensemble hérité avant la fusion des déclarations de la source qui la porte. Elle agit sur la composition de la cible, non sur l'identité : la déclaration d'origine, le slug, le FeastID et les autres cibles sont inchangés (§7). Ce n'est pas un tombstone.
- **Réintroduction :** une source plus spécifique que la source excluante rétablit le slug en le déclarant avec un `history` actif. Cette déclaration ne restaure aucun champ de `history` retiré : elle doit fournir elle-même les champs requis. `class`, propriété du slug, reste héritée. Une déclaration sans `history` ne réintroduit rien.
- **Contradiction locale :** exclure et déclarer avec un `history` actif, la même année, dans la même source est une erreur. Des périodes disjointes sont valides ; une déclaration sans `history` n'annule pas l'exclusion.
- **Fusion par champ :** la valeur retenue est celle de la source la plus spécifique qui la fournit.
- **Blocs atomiques :** la temporalité (`date` ou `mobile`) et `transfers` sont remplacés en entier.
- **Valeurs explicites :** `has_vigil_mass: false` et `transfers: []` remplacent une valeur héritée.
- **Racine :** `class` est héritée et immuable.
- **`memorial_coincidence_policy` :** l'absence signifie héritage ; toute valeur déclarée remplace l'héritée, `praecedentia_ordinaria` comprise. La dernière source de la chaîne qui la déclare gagne, qu'elle porte ou non un `history`. Absente de toute la chaîne, la résolution est ordinaire. Une exclusion l'efface ; une source qui réintroduit le slug peut la redéclarer. Exclure un slug et déclarer sa politique, la même année, dans la même source est une erreur, avec ou sans `history`.
- **Introduction :** une source sans `history` ne peut qu'accompagner une source moins spécifique qui introduit le slug. Le contrôle porte sur chaque époque de la cible : dans la chaîne de l'époque, une source qui déclare un `history` pour ce slug doit précéder la source sans `history`, quelle que soit l'activité de ses entrées.
- **Spécificité :** position dans la chaîne de la source active la plus spécifique, même si son entrée ne surcharge aucun champ.
- **Segmentation :** la période d'une célébration est découpée à chaque borne d'époque, à chaque borne d'entrée des sources de la chaîne et à chaque borne d'une exclusion qui la vise. Deux intervalles adjacents ne forment un même segment que si les mêmes entrées sont actives et si la spécificité et la politique de coïncidence effective sont identiques ; l'égalité des valeurs fusionnées ne suffit pas.
- **Absence d'occurrence :** une célébration sans entrée active non exclue, sur tout le domaine, pour la cible n'appartient pas à son registre effectif. Ce n'est pas une erreur.

Surcharge partielle réelle : le propre de France redéfinit la temporalité (`pascha` + 63 au lieu de + 60) d'une célébration générale.

```yaml
# corpus/romanus/conferentiarum/galliae/temporale/sanctissimi_corporis_et_sanguinis_christi.yaml (extrait)
version: 1
history:
  - mobile:
      anchor: pascha
      offset: 63
```

Après fusion, chaque période active doit avoir : temporalité, `precedence`, `nature`, `color`, ainsi que `class` pour la célébration.

## 6. Collisions rejetées à la compilation

Les données peuvent être valides fichier par fichier et produire un conflit à la même date :

| Situation | Résultat |
| --- | --- |
| deux célébrations de `precedence` 1 ou 2 | erreur |
| deux célébrations de même `precedence` 3 ou 4, de même `class` et de même spécificité | erreur |
| transfert sans date disponible | erreur |

| trois mémoires obligatoires ou plus, dont une en `ambae_ad_libitum` | erreur |

Dans les autres cas, l'ordre est : `precedence`, puis `class`, puis spécificité décroissante, puis slug.

**Coïncidence de deux mémoires obligatoires** (`precedence` 10 ou 11), appliquée avant l'élection (Notification Prot. 2671/98/L, 8 décembre 1998) :

- si l'une au moins est en `ambae_ad_libitum`, les deux deviennent facultatives (`precedence` 12) ;
- aucune politique n'agit lorsqu'une célébration de `precedence` 1 à 9 est présente ;
- les priorités entre mémoires mariales et autres mémoires, sans politique, résultent de `class` ; une mémoire générale (10) l'emporte sur une mémoire propre (11) quelles que soient les classes.

La politique n'est jamais sérialisée dans le `.kald`, qui porte la préséance effective et la disposition ([ADR-006](../architecture/adr/ADR-006-binary-layout-and-vesperal-projection.md)).

## 7. Identité : slug et FeastID

L'identité d'une célébration est commune à toutes les cibles d'un rite. Elle est établie sur toutes les sources **non `DRAFT`** du rite, quelle que soit la cible compilée.

Le FeastID est un entier de 16 bits, global au rite et opaque : `1..=65535`. Sa valeur ne porte aucune signification.

Une source **introduit** un slug lorsqu'elle le déclare avec un `history`. L'inventaire porte sur toutes les sources non `DRAFT` du rite, y compris celles qu'aucune composition n'atteint.

Validation globale, appliquée à chaque fichier de célébration des sources non `DRAFT` :

- schéma racine, `version`, `class` et forme de `history` ;
- au moins une source introductrice par slug ;
- `class` identique partout où elle est déclarée.

Persistance dans `feast_registry.lock` :

- un slug conserve son FeastID, quelle que soit l'évolution de ses sources ;
- un slug qui n'est plus déclaré par aucune source non `DRAFT` garde son identifiant réservé (`[[tombstones]]`, avec `id` et `slug`) et le récupère s'il revient, notamment au retrait d'un marqueur `DRAFT` ;
- renommer un fichier crée une nouvelle identité.

Un nouveau slug reçoit `max(FeastID actifs ∪ retirés) + 1`, les nouveaux slugs étant traités en ordre lexicographique : un identifiant déjà émis n'est jamais réémis.

### `variant_registry.lock`

Il associe à chaque cible un `variant_id` stable, inscrit dans l'en-tête du `.kald`.

```toml
[entries]
"romanus/generale" = 70
"romanus/dioecesana/sancti_stephani" = 69

[tombstones]
"romanus/universale" = 1
```

- La clé est `<rite>/<identifiant de source>` (§1).
- Un `variant_id` est un entier non nul, unique dans `entries` et `tombstones` réunis. Un lock qui viole ces règles est rejeté sans être corrigé.
- Une cible sans entrée est refusée avant toute écriture : la compilation ne réserve rien.
- `--reserve-variants` réserve un `variant_id` à chaque source non `DRAFT` du rite qui n'en a pas, qu'elle compile ou non : le plus petit entier absent de `entries` et de `tombstones`, dans l'ordre trié des clés. Les entrées et tombstones existantes ne changent pas : une source devenue `DRAFT` conserve sa réservation et la retrouve.

## 8. Dictionnaires i18n

### Syntaxe

```yaml
# corpus/romanus/generale/i18n/la/dominica_ii_paschae.yaml
version: 1
history:
  - from: 1969
    label: "Dominica II Paschæ"
    annotation: "*In albis*"
    to: 2000
  - from: 2001
    label: "Dominica II Paschæ"
    annotation: "Seu de divina Misericordia, *In albis*"
```

| Clé | Obligatoire | Règle |
| --- | --- | --- |
| `version` | oui | `1` |
| `history` | oui, non vide | bornes selon §3 |
| `history[].label` | au moins `label` ou `annotation` | texte |
| `history[].annotation` | idem | texte, transmis tel quel |

- Chemin : `<source>/i18n/<locale>/<slug>.yaml`. Seuls les fichiers `.yaml` placés directement dans le répertoire de locale sont lus.
- Un fichier vide est une erreur, de même qu'une `version` différente de `1` ou un `history` vide.
- Pour `label` et `annotation`, `null` (ou `~`) équivaut à un champ absent. Une entrée où les deux sont absents ou `null` est une erreur.
- Le nom de locale tient en 6 octets UTF-8 (`la`, `fr_FR`, `en_EN`). Les octets sont comptés, pas les caractères. Un nom plus long dans une source de la chaîne est une erreur : aucun artefact de la cible n'est produit, le nom n'est jamais tronqué.

### Locale `DRAFT`

`<source>/i18n/<locale>/DRAFT` exclut les dictionnaires de cette locale pour cette seule source :

- la locale reste déclarée et produite, et son nom reste limité à 6 octets ;
- aucun fichier du répertoire n'est lu : ni syntaxe, ni slug orphelin, ni contribution ;
- les valeurs des sources moins spécifiques restent héritées, puis le repli latin s'applique ;
- `la` ne fait pas exception : un libellé latin effectif reste obligatoire.

### Validation

- `label` : au moins 3 caractères, sans espace en début ni en fin, sans caractère de contrôle autre que la tabulation.
- `annotation` : non vide après suppression des espaces, sans caractère U+0000.
- Le slug d'un dictionnaire lu doit appartenir au registre effectif de la cible, établi après exclusions, ou avoir été retiré de cette cible par `exclude`. Un slug inconnu reste une erreur.
- Un label **latin** doit exister dans la chaîne pour toute année où la célébration existe.

Les bornes i18n sont indépendantes des bornes de la célébration : aucune correspondance entre les `from` n'est exigée.

### Sémantique

- Seules les sources des chaînes de la cible sont lues ; les dictionnaires d'une locale `DRAFT` ne le sont pas.
- La résolution porte sur le registre effectif après exclusions. Les dictionnaires hérités d'un slug exclu restent valides (et leur syntaxe reste vérifiée) : ils ne produisent aucun enregistrement pour les années exclues, et aucun libellé latin n'est exigé pour ces années.
- Les locales produites sont l'union des répertoires de locale de ces sources, plus `la`. Une locale dont le répertoire existe sans dictionnaire est produite. Dans `i18n/`, les entrées qui ne sont pas des répertoires de locale, et dans une locale les fichiers sans extension `.yaml` (donc `.yml`), sont ignorés.
- `label` et `annotation` sont résolus séparément, année par année : la source la plus spécifique qui fournit le champ l'emporte.
- Un champ absent ou `null` n'est ni une suppression ni un tombstone (marque de retrait) : il peut être hérité d'une **source** moins spécifique de la chaîne.
- Aucune valeur n'est reprise d'une période précédente du même dictionnaire.
- Sans label dans la locale, l'enregistrement latin complet est utilisé (`label` et `annotation`).
- Avec un label dans la locale, l'annotation latine n'est jamais ajoutée.

Le repli est résolu à la compilation. Trois avertissements, non bloquants :

| Avertissement | Cause |
| --- | --- |
| repli sur le latin | aucun label dans la locale |
| annotation ignorée | annotation dans la locale sans label dans la locale |
| entrée jamais active | période i18n sans année commune avec la célébration et sa chaîne ; non émis lorsque seul un `exclude` en est la cause |

## 9. Liste de contrôle

**Source**

- [ ] Nom conforme à `[a-z][a-z0-9_]*`
- [ ] `composition.yaml` présent (toute source non `DRAFT` hors `generale`)
- [ ] Chaque slug d'`exclude` est hérité pendant toute la période, et n'est pas déclaré par la même source sur ces années
- [ ] Répertoires nommés exactement `temporale/`, `sanctorale/`, `i18n/` (un autre nom est ignoré)
- [ ] Aucun marqueur `DRAFT` resté sur une source ou une locale à publier ; jamais sur `generale`

**Célébration**

- [ ] `version: 1`
- [ ] `class` déclarée par la source introductrice ou une autre source de la chaîne
- [ ] Temporalité placée dans `history[]`
- [ ] `from` explicite sur chaque entrée dès qu'il y en a plusieurs
- [ ] Ancre orthographiée selon §4.3
- [ ] Aucun texte affichable : il va dans `i18n/`

**i18n**

- [ ] Latin disponible pour toutes les années d'existence
- [ ] Chaque entrée porte `label` ou `annotation`

## 10. Limites actuelles et sujets futurs

Chaque ligne indique son statut : **limite** (comportement implémenté, assumé), **absent** (fonction envisagée, non implémentée).

| Statut | Sujet | État |
| --- | --- | --- |
| limite | Granularité temporelle | Annuelle. Un acte prenant effet en cours d'année n'est pas représentable ; aucune granularité journalière n'est définie. |
| limite | Retrait d'une célébration | `exclude` retire une célébration héritée d'une composition (§2, §5). La suppression globale et le tombstone d'identité déclaratif ne sont pas pris en charge. |
| limite | Composition | Un seul `include` par période, jamais une liste. `generale` n'est pas incluable explicitement. |
| limite | Sélection de la cible | Explicite. Aucune relation géographique, canonique ou alphabétique n'est déduite des répertoires. |
| limite | Rattachement avant la première période | Une cible sans période pour l'année retombe sur `generale`. Aucun ancien rattachement n'est reconstruit. |
| limite | `class` | Une valeur par slug pour tout le rite, immuable. |
| limite | Bornes i18n | Indépendantes de celles des célébrations (§8). |
| limite | `DRAFT` | Deux emplacements seulement, sans bornes temporelles. Aucun marqueur par célébration ni par période. |
| absent | Vigiles au-delà de `has_vigil_mass` | `has_vigil_mass` est accepté et implémenté (§4.2, §4.4). Aucun autre modèle de vigile n'est défini. |
