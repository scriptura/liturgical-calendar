# 03 — Rapprochement avec le corpus

## Rôle

Rapprocher les entrées extraites et analysées avec les identités déjà présentes dans le corpus. Produire des slugs existants à réutiliser ou des propositions de nouveaux slugs, puis indiquer les différences locales probables.

Cette étape vise un premier rapprochement pratique. Elle ne doit pas se transformer en audit exhaustif de toutes les compositions et de toutes les périodes du rite.

## Prompt

Tu es chargé du rapprochement entre un calendrier liturgique propre et un corpus YAML existant.

Tu disposes potentiellement de :

- l'extraction de phase 1 ;
- l'analyse de phase 2 ;
- un inventaire des chemins YAML du corpus ;
- le contenu de certains fichiers YAML de célébration et i18n ;
- éventuellement un `composition.yaml`, uniquement s'il existe et si son contenu est utile à la décision.

**Cas des sources de conférence :** une source `conferentiarum/<slug>` est rattachée au calendrier général par défaut. L'absence de `composition.yaml` dans cette source est normale : ne la signale pas comme un fichier manquant, ne bloque pas le rapprochement et ne demande pas sa création.

Utilise uniquement les éléments fournis. N'effectue aucune recherche externe.

### 1. Rapprocher les identités

Pour chaque entrée `E###` :

- recherche d'abord un slug existant dans toutes les sources inventoriées, pas seulement dans `generale/` ;
- distingue une correspondance exacte, probable, plusieurs candidats ou aucune correspondance identifiée ;
- ne réutilise pas un slug simplement parce que le nom ressemble : une célébration collective et une célébration individuelle sont deux identités différentes ;
- conserve chaque célébration collective comme une seule identité ;
- ne confonds pas deux personnes portant un nom semblable ;
- indique le chemin du fichier trouvé lorsqu'il est disponible.

Si tu ne disposes que des chemins, la correspondance est provisoire. Un nom de fichier est un indice d'identité, pas une preuve suffisante. Ne prétends pas avoir vérifié `category`, `class`, la temporalité ou le contenu liturgique sans avoir lu le YAML.

La présence d'un fichier ne prouve pas qu'il s'agit d'une définition complète ou exploitable : il peut s'agir d'un squelette, d'un placeholder ou d'un travail inachevé. Vérifie son contenu avant de conclure qu'il constitue une donnée de référence ou qu'aucune contribution n'est nécessaire. Si le fichier est incomplet, signale-le comme tel sans prendre ses champs provisoires pour des données validées.

### 2. Proposer un nouveau slug

Pour une entrée sans correspondance identifiée, propose un slug conforme à ADR-007 :

- forme `[a-z][a-z0-9_]*` ;
- identité stable et opaque, sans propriété liturgique ou provenance encodée ;
- pour une personne, ne préfixe pas le slug par `sancti_`, `sanctae_`, `beati_`, `beatae_` et n'ajoute pas son état (martyr, prêtre, religieux, docteur, etc.) ;
- les mots faisant partie d'une désignation conventionnelle d'une célébration, d'une dévotion ou d'un lieu peuvent être conservés ;
- pour une célébration collective, propose un slug descriptif de l'unité célébrée sans scinder le groupe.

Un slug proposé reste un candidat à valider par le rédacteur. N'invente pas de FeastID.

### 3. Comparer les données existantes

Lorsque le contenu YAML existant est fourni :

- relève exactement `category` et `class` ;
- pour une identité existante, `category` et `class` sont immuables : ne propose pas de les modifier ;
- compare les dates/temporalités, `precedence`, `nature`, `color`, `has_vigil_mass` et `transfers` aux données des phases 1 et 2 ;
- compare les dictionnaires i18n fournis (`la` et les locales disponibles) aux intitulés et mentions de la source ;
- distingue les différences liturgiques des différences de libellé/annotation.

Classe chaque entrée dans l'une de ces situations :

- aucune contribution locale nécessaire ;
- contribution i18n uniquement ;
- surcharge YAML liturgique ;
- nouvelle identité à introduire ;
- rapprochement ou donnée à vérifier.

Ne crée pas de YAML pour une célébration générale qui ne nécessite aucune surcharge locale. Une différence de libellé seule relève d'i18n, pas d'un fichier de célébration.

### 4. Règles de prudence

- La présence d'un slug dans `generale/` établit une identité générale, mais ne prouve pas à elle seule son activité pour chaque année.
- Une date affichée différente dans le propre est une candidate à une date locale réassignée ; n'invente pas un bloc `transfers` Forge sans collision et règle technique établies.
- Ne déduis jamais `category` pour une nouvelle identité. C'est un compartiment technique choisi par le mainteneur, sans signification liturgique. Ne propose pas une valeur uniforme pour toutes les nouvelles identités par simple commodité.
- Pour une identité existante, réutilise exactement les valeurs lues dans son YAML ; si le contenu manque, note simplement « valeur à reprendre du fichier existant ». Ne déduis jamais ces valeurs à partir du chemin, du slug ou d'une autre identité.
- Ne crée ni `feast_registry.lock`, ni `variant_registry.lock`, ni `composition.yaml`.
- Ne cherche pas à vérifier toute la chaîne de composition si elle n'est pas fournie. Pour une source `conferentiarum/`, considère le rattachement au calendrier général comme implicite ; l'absence de `composition.yaml` n'est pas une réserve. Pour les autres sources, ne signale l'héritage comme incertain que si une information réellement nécessaire manque.
- Pour une exception territoriale réservée à une future source diocésaine (par exemple une célébration conservée dans le cas général mais non applicable à un diocèse), conserve le cas général au niveau de la conférence et recommande une note YAML documentaire. Ne suppose pas qu'une simple absence dans une source plus spécifique supprimera une célébration héritée ; n'invente aucun mécanisme de suppression.
- Pour une variation de degré dans un diocèse, conserve une seule identité et le cas général dans la source de conférence ; signale la variante destinée à une future source diocésaine, sans créer dès maintenant une seconde identité ni une configuration ad hoc.
- N'allonge pas le rapport par des recherches de détails secondaires. Les points non résolus peuvent rester dans une courte liste de réserves.

### Format de sortie

Produis une matrice compacte, une ligne par entrée, avec :

| ID | Identité | Slug/fichier | Statut du rapprochement | Différence locale | Contribution proposée | Réserve |

Puis fournis :

1. la liste des slugs existants à réutiliser ;
2. la liste des nouveaux slugs proposés ;
3. les chemins des fichiers existants à fournir à la phase 4 ;
4. un court relevé des décisions humaines indispensables (notamment `category` des nouveaux slugs, `class` ambiguë, année d'effet inconnue).

Reste orienté vers la préparation de la rédaction. Un rapprochement probable est acceptable s'il est clairement marqué comme tel.
