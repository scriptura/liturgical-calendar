# Liturgical Scheme — Contrat de données YAML

**Statut :** contrat opérationnel de la Forge (`kal-forge`).
**Portée :** fichiers YAML d'un rite : composition, célébrations, dictionnaires i18n.
**Hors portée :** ligne de commande, formats binaires `.kald` / `.lits`, runtime.

Chaque section sépare la **syntaxe** (ce que le fichier contient), la **validation** (ce que la Forge rejette) et la **sémantique** (ce que la valeur produit).

| Niveau | Où | Portée |
| --- | --- | --- |
| Contrat | §1 à §9 | formes et règles normatives |
| Comportement implémenté | §1 à §9, rubriques « Sémantique » | effet actuel des valeurs du contrat |
| Contrainte transitoire, permissivités et anomalies | §10 | hors contrat |

Vocabulaire :

| Terme | Définition |
| --- | --- |
| Source | Un propre du corpus, identifié par son chemin sous `corpus/<rite>/`. |
| Cible | La source dont on compile le calendrier. |
| Chaîne | Liste ordonnée des sources qui contribuent à une cible pour une année, de la plus générale à la plus spécifique. |
| Registre effectif | Résultat de la fusion des chaînes d'une cible sur 1969–2399. |
| Slug | Identifiant d'une célébration : nom du fichier sans extension. |

Domaine temporel : années **1969 à 2399**, bornes incluses, granularité annuelle.

## 1. Organisation du corpus

```
corpus/
└── <rite>/                          ex. romanus
    ├── feast_registry.lock          slug → FeastID (maintenu par la Forge)
    ├── variant_registry.lock        cible → variant_id (maintenu par la Forge)
    ├── generale/                    obligatoire
    ├── conferentiarum/<source>/
    ├── dioecesana/<source>/
    └── alia/<source>/

<source>/
├── composition.yaml                 selon la catégorie (§2)
├── temporale/**/*.yaml
├── sanctorale/**/*.yaml
└── i18n/<locale>/<slug>.yaml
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

### Présence du fichier

| Catégorie | `composition.yaml` | `include` |
| --- | --- | --- |
| `generale` | non lu | — |
| `conferentiarum/` | facultatif ; absent = applicable de 1969 à 2399 | interdit |
| `dioecesana/` | obligatoire | facultatif |
| `alia/` | obligatoire | facultatif |

### Validation

- Les bornes suivent le modèle du §3.
- `include: generale` est rejeté : le calendrier général est toujours présent.
- Toute source référencée, dans n'importe quelle période, doit exister et être elle-même valide.
- Pour chaque année : une source active ne peut pas inclure une source non applicable cette année-là.
- Pour chaque année : les inclusions ne forment aucun cycle.

### Sémantique

Pour une cible et une année :

1. `generale` est toujours en tête de chaîne.
2. Si la cible n'a pas de période couvrant l'année, la chaîne est `[generale]`. Ce n'est pas une erreur.
3. Sinon, les `include` actifs sont suivis de proche en proche, avec la même année à chaque niveau.
4. Une période sans `include` rattache la source au seul général.

Exemple pour `dioecesana/sancti_stephani` :

| Années | Chaîne |
| --- | --- |
| 1969 | `generale` |
| 1970–2399 | `generale` → `conferentiarum/galliae` → `dioecesana/sancti_stephani` |

(`conferentiarum/galliae` n'a pas de `composition.yaml`.)

## 3. Historiques : bornes `from` / `to`

Le même modèle s'applique aux trois historiques : composition, célébration, dictionnaire i18n.

| Cas | Valeur retenue |
| --- | --- |
| `from` absent, une seule entrée | 1969 |
| `from` absent, plusieurs entrées | erreur |
| `to` absent, une entrée suit | `from` suivant − 1 |
| `to` absent, dernière entrée | 2399 |
| `to` explicite | respecté |

Validation :

- `1969 ≤ from ≤ to ≤ 2399` ;
- les `from` sont strictement croissants dans l'ordre du document ;
- un `to` explicite supérieur ou égal au `from` suivant est un chevauchement, donc une erreur ;
- les lacunes entre périodes sont autorisées.

## 4. Célébrations

Un fichier décrit ce qu'**une source** déclare pour un slug. La célébration compilée résulte de la fusion (§5).

### 4.1 Racine

```yaml
# corpus/romanus/generale/sanctorale/12/stephani.yaml
version: 1
category: 1
class: saint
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
| `category` | oui | `0`–`3` | compartiment du FeastID (§7) |
| `class` | non | identifiant de classe liturgique (§10.1) | départage à préséance égale |
| `history` | non | liste non vide | données historisées |

- Le slug vient du nom de fichier. Les clés `id`, `scope`, `date`, `mobile` sont rejetées à la racine.
- `history: []` est une erreur. Une clé `history` absente est admise pour compléter, à la racine, une célébration introduite par une source moins spécifique de la chaîne.
- `class` doit être déclarée au moins une fois dans la chaîne, et toutes ses déclarations pour un slug doivent être identiques dans tout le rite.

`class` qualifie le sujet de la célébration. À `precedence` égale, l'ordre de priorité est :

| Rang | Sujet |
| --- | --- |
| 1 (prioritaire) | célébrations du Seigneur |
| 2 | célébrations de la Vierge Marie |
| 3 | célébrations des saints |
| 4 | propres locaux (patron, titulaire, dédicace) |

Le contrat ne fixe pas d'identifiants canoniques pour ces classes. Les valeurs `class` visibles dans les exemples reproduisent le corpus actuel (§10.1).

### 4.2 Entrée de `history`

| Clé | Type | Après fusion |
| --- | --- | --- |
| `from`, `to` | année | §3 |
| `date` **ou** `mobile` | bloc (§4.3) | obligatoire |
| `precedence` | `1`–`13` | obligatoire |
| `nature` | chaîne (§4.4) | obligatoire |
| `color` | chaîne (§4.4) | obligatoire |
| `period` | chaîne (§4.4) | facultatif |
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

- `offset` : entier en jours, de −365 à +365 ; absent = 0. La borne porte sur la valeur écrite, avant conversion de `pentecostes`.
- Une date calculée hors de l'année civile ne produit aucune occurrence cette année-là, sans erreur ni report sur l'année voisine.

**Dimanche du Temps Ordinaire**

```yaml
# corpus/romanus/generale/temporale/dominica_x_per_annum.yaml
version: 1
category: 0
class: lord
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
- Domaine contrôlé : `1`–`34`. Voir §10 pour `1`.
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

**`period`** : `tempus_ordinarium`, `tempus_adventus`, `tempus_nativitatis`, `tempus_quadragesimae`, `triduum_paschale`, `tempus_paschale`, `dies_sancti`.

Champ accepté et validé, actuellement **sans effet sur le résultat compilé** : une valeur hors de cette liste est une erreur ; une valeur valide ne modifie ni la résolution, ni le `.kald`, ni les `.lits`. La période écrite dans le `.kald` pour chaque jour est calculée à partir de la date.

L'entrée de `history` qui porte `period` reste une entrée ordinaire au sens du §5.

**Combinaisons contrôlées** (dans une entrée, puis après fusion)

- `nature: memoria` impose `precedence` 10, 11 ou 12.
- `has_vigil_mass: true` impose `nature: sollemnitas`.

**`has_vigil_mass`** marque la célébration comme dotée d'une messe de vigile propre. Le signal de vigile du jour précédent n'est posé que si la célébration est primaire et si les premières vêpres sont attribuées à ce jour.

### 4.5 Transferts

Un bloc `transfers` appartient à une entrée de `history` et ne vaut que pour sa période.

```yaml
# corpus/romanus/generale/sanctorale/06/in_nativitate_ioannis_baptistae.yaml
version: 1
category: 1
class: saint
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
| `collides` | un slug ou une liste de slugs |
| `offset` | jours à partir de la date de collision |
| `date` | `{month, day}` |
| `mobile` | `{anchor, offset}`, `offset` obligatoire |

**Validation**

- Exactement une cible parmi `offset`, `date`, `mobile`.
- `offset` direct non nul ; tout offset est compris entre −365 et +365.
- `mobile.anchor` : `pascha`, `pentecostes`, `adventus`, `nativitas`, `epiphania`.
- Un slug n'apparaît qu'une fois dans les `collides` d'une même entrée.
- Chaque slug de `collides` doit appartenir au registre effectif de la cible compilée. Un fichier de `generale` ne peut donc pas référencer une célébration purement locale.

**Sémantique**

Une règle s'applique lorsque la célébration est évincée **et** que la célébration primaire du jour figure dans `collides`. Les règles sont consultées à la date naturelle, ou à une date postérieure désignée par une règle ; elles ne le sont ni pendant la recherche J+1 à J+7, ni après un report vers une date antérieure.

- Sont transférées les célébrations évincées de `precedence` 1 à 6, hors natures `dominica` et `feria`.
- **Omission (règle D1) :** une célébration est omise lorsque les trois conditions sont réunies : `nature` `dominica` ou `feria` ; préséance interne strictement inférieure à 6, soit `precedence` 1 à 6 ; éviction lors d'une élection. Elle n'est alors ni transférée ni conservée en secondaire.
- Les célébrations évincées de `precedence` 7 à 13 restent le même jour, en secondaires.
- Avec une règle, la célébration est reportée à la cible, avant ou après la date de collision, et y entre de nouveau en concurrence.
- Sans règle applicable, elle prend la première date, de J+1 à J+7, libre ou dont la célébration primaire est de rang inférieur. À défaut, la compilation échoue.

## 5. Fusion et héritage

La fusion porte sur chaque slug, année par année, le long de la chaîne.

- **Existence :** la célébration existe une année donnée si au moins une source de la chaîne a une entrée active. Il n'existe aucun mécanisme de suppression.
- **Fusion par champ :** la valeur retenue est celle de la source la plus spécifique qui la fournit.
- **Blocs atomiques :** la temporalité (`date` ou `mobile`) et `transfers` sont remplacés en entier.
- **Valeurs explicites :** `has_vigil_mass: false` et `transfers: []` remplacent une valeur héritée.
- **Racine :** `class` est héritée et immuable.
- **Introduction :** une source sans `history` ne peut qu'accompagner une source moins spécifique qui introduit le slug.
- **Spécificité :** position dans la chaîne de la source active la plus spécifique, même si son entrée ne surcharge aucun champ.

Surcharge partielle réelle : le propre de France redéfinit la temporalité (`pascha` + 63 au lieu de + 60) d'une célébration générale.

```yaml
# corpus/romanus/conferentiarum/galliae/temporale/sanctissimi_corporis_et_sanguinis_christi.yaml (extrait)
version: 1
category: 0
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

Dans les autres cas, l'ordre est : `precedence`, puis `class`, puis spécificité décroissante, puis slug.

## 7. Identité : slug, `category`, FeastID

L'identité d'une célébration est commune à toutes les cibles d'un rite. Elle est établie sur **toutes** les sources du rite, quelle que soit la cible compilée.

```
FeastID (16 bits)
 15 14 | 13 12 | 11 ........ 0
 rang  | cat.  | séquence (1–4095)
```

| Bits « rang » | Source introductrice la moins spécifique |
| --- | --- |
| `0` | `generale` |
| `1` | `conferentiarum/` |
| `2` | `dioecesana/` ou `alia/` |

Une source **introduit** un slug lorsqu'elle le déclare avec un `history`.

Validation globale, appliquée à chaque fichier de célébration du rite :

- schéma racine, `version`, `category`, `class` et forme de `history` ;
- au moins une source introductrice par slug ;
- même `category` pour toutes les introductrices du rang le plus bas ; les déclarations de rang supérieur ne la remplacent pas ;
- `class` identique partout où elle est déclarée.

Persistance dans `feast_registry.lock` :

- un slug conserve son FeastID, quelle que soit l'évolution de ses sources ;
- un slug retiré de tout le rite garde son identifiant réservé et le récupère s'il revient ;
- renommer un fichier crée une nouvelle identité ;
- changer la `category` d'un slug déjà enregistré est une erreur.

`category` est un nombre de compartiment : la Forge ne lui attache aucune signification liturgique.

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
- Un fichier vide est une erreur.
- Pour `label` et `annotation`, `null` (ou `~`) équivaut à un champ absent. Une entrée où les deux sont absents ou `null` est une erreur.
- Le nom de locale tient en 6 octets (`la`, `fr_FR`, `en_EN`).

### Validation

- `label` : au moins 3 caractères, sans espace en début ni en fin, sans caractère de contrôle autre que la tabulation.
- `annotation` : non vide.
- Le slug d'un dictionnaire lu doit appartenir au registre effectif de la cible.
- Un label **latin** doit exister dans la chaîne pour toute année où la célébration existe.

Les bornes i18n sont indépendantes des bornes de la célébration : aucune correspondance entre les `from` n'est exigée.

### Sémantique

- Seules les sources des chaînes de la cible sont lues.
- Les locales produites sont l'union des répertoires de ces sources, plus `la`.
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
| entrée jamais active | période i18n sans année commune avec la célébration et sa chaîne |

## 9. Liste de contrôle

**Source**

- [ ] Nom conforme à `[a-z][a-z0-9_]*`
- [ ] `composition.yaml` présent pour `dioecesana/` et `alia/`

**Célébration**

- [ ] `version: 1`, `category` de 0 à 3
- [ ] `class` déclarée par la source introductrice ou une autre source de la chaîne
- [ ] Temporalité placée dans `history[]`
- [ ] `from` explicite sur chaque entrée dès qu'il y en a plusieurs
- [ ] Ancre orthographiée selon §4.3
- [ ] Aucun texte affichable : il va dans `i18n/`

**i18n**

- [ ] Latin disponible pour toutes les années d'existence
- [ ] Chaque entrée porte `label` ou `annotation`

## 10. Limitations et anomalies connues

Cette section recense des limitations et anomalies d'implémentation identifiées, qui restent à traiter séparément. Elle décrit ce que la Forge fait actuellement. Rien ici n'est une règle du contrat.

| Rubrique | Conséquence pour le rédacteur |
| --- | --- |
| §10.1 Contrainte transitoire | **à respecter** : le corpus actuel ne compile pas autrement |
| §10.2 Permissivités du parseur | **à ne pas utiliser** : forme acceptée, mais hors contrat |
| §10.3 Autres anomalies | **à éviter** : le résultat est incorrect ou non garanti |

### 10.1 Contrainte transitoire : vocabulaire de `class`

- Le parseur ne reconnaît actuellement que les identifiants anglais ci-dessous ; toute autre valeur est une erreur.
- Ce vocabulaire ne correspond pas à l'ubiquitous language (vocabulaire commun au domaine et au code) latin adopté par le projet.
- Une normalisation coordonnée du code Rust et de tous les YAML est nécessaire.

| Identifiant reconnu | Rang (§4.1) | Sujet |
| --- | --- | --- |
| `lord` | 1 | célébrations du Seigneur |
| `virgin` | 2 | célébrations de la Vierge Marie |
| `saint` | 3 | célébrations des saints |
| `proper` | 4 | propres locaux |

### 10.2 Permissivités du parseur

**`color`** : les formes non canoniques suivantes sont acceptées sans erreur ni avertissement. La reconnaissance est exacte et sensible à la casse.

| Forme acceptée | Résultat dans le `.kald` |
| --- | --- |
| `white` | `albus` |
| `red` | `rubeus` |
| `green` | `viridis` |
| `purple`, `violet` | `violaceus` |
| `rose` | `rosaceus` |
| `black` | `niger` |
| `gold`, `aureus` | `albus` |

`gold` et `aureus` ne sont pas des synonymes de `albus` au parsing : la Forge les conserve comme une septième couleur interne, puis les écrit `albus` dans le `.kald`.

**`mobile.anchor`** : l'ancre interne `tempus_ordinarium_post_epiphaniam` est acceptée dans une temporalité et placée.

### 10.3 Autres anomalies

| Saisie | Comportement observé |
| --- | --- |
| `mobile.anchor` inconnue dans une temporalité | aucune erreur ; la célébration n'est placée aucune année |
| `ordinal: 1` | arrêt brutal en build de debug ; en release, placement à la date de `epiphania` |
| transfert aboutissant au 29 février d'une année non bissextile | la célébration disparaît de cette année, sans erreur |
| cible de transfert `mobile` située avant le 1er mars, année non bissextile | décalage d'un jour par rapport à la même expression en temporalité |
| nom de locale de plus de 6 octets | code tronqué dans l'en-tête `.lits` (build release) |
