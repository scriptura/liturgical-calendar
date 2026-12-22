# 03 — Rapprochement avec le corpus

## Rôle

Rapprocher les entrées extraites et analysées avec les identités déjà présentes dans le corpus. Produire des slugs existants à réutiliser ou des propositions de nouveaux slugs, comparer les données locales et repérer les exclusions de célébrations héritées qui pourraient être nécessaires dans `composition.yaml`.

Cette étape vise un premier rapprochement pratique. Elle ne doit pas se transformer en audit exhaustif de toutes les compositions et de toutes les périodes du rite.

## Documents à fournir au modèle

- l'extraction de phase 1 ;
- l'analyse de phase 2 ;
- le fichier complet `corpus/romanus/feast_registry.lock` ;
- le contenu des fichiers YAML de célébration et i18n nécessaires aux correspondances candidates ;
- le `composition.yaml` de la source cible ;
- les `composition.yaml` des sources moins spécifiques qui participent à la chaîne de composition de la cible, lorsque cette chaîne les utilise ;
- le contrat `docs/contracts/liturgical-scheme.md` et les ADR pertinents, notamment ADR-007, ADR-013, ADR-014 et ADR-016.

Le fichier `corpus/romanus/feast_registry.lock` est le registre global des identités du rite. Il remplace l'inventaire manuel des slugs : ne demande pas au rédacteur de construire un inventaire de fichiers avec `find`.

## État architectural attendu

Ce workflow cible le modèle après le refactor rendant `composition.yaml` obligatoire pour toute source non générale : `conferentiarum/`, `dioecesana/` et `alia/`. Seul `generale/` est dispensé de ce fichier.

- Une source `conferentiarum/<slug>/` doit donc posséder son propre `composition.yaml`. Le calendrier général reste présent implicitement ; `include` demeure interdit dans une source de conférence.
- Les règles d'`include` de `dioecesana/` et `alia/` restent celles du contrat.
- Si le checkout fourni au rédacteur précède encore ce refactor et qu'un `composition.yaml` manque dans une source déjà présente, ne présente pas cette absence comme normale. Signale que le prérequis architectural n'est pas encore appliqué et demande le fichier après régularisation. N'invente pas silencieusement une composition.
- Si la source cible est une nouvelle source qui n'existe pas encore dans le dépôt, son `composition.yaml` sera préparé en phase 4 ; indique les décisions d'applicabilité et d'`include` encore nécessaires.

ADR-016 est accepté, mais son implémentation Forge est à venir. Si le contrat YAML fourni ne documente pas encore `exclude`, ADR-016 constitue la décision architecturale acceptée qui complète le contrat sur ce point. Les règles ci-dessous décrivent le modèle cible. Une exclusion peut être préparée dans le rapport, mais ne doit pas être présentée comme déjà validable par Forge tant que l'implémentation n'est pas confirmée.

## Prompt

Tu es chargé du rapprochement entre un calendrier liturgique propre et un corpus YAML existant.

Utilise uniquement les éléments fournis. N'effectue aucune recherche externe.

### 1. Rapprocher les identités

Pour chaque entrée `E###` :

- recherche d'abord les slugs correspondants dans l'intégralité de `[entries]` et de `[[tombstones]]` du registre fourni, sans limiter la recherche à `generale/` ;
- distingue une correspondance avec une entrée active de `[entries]`, une correspondance avec un slug réservé dans `[[tombstones]]`, plusieurs candidats ou aucune correspondance identifiée ;
- ne propose un nouveau slug que si aucun slug actif ou tombstoné ne correspond à la même identité ;
- ne réutilise pas un slug simplement parce que le nom ressemble : une célébration collective et une célébration individuelle sont deux identités différentes ;
- conserve chaque célébration collective comme une seule identité ;
- ne confonds pas deux personnes portant un nom semblable ;
- indique le chemin exact du fichier lorsqu'il est connu. Le registre ne donnant pas les chemins, ne fabrique pas un chemin conventionnel. Si le chemin manque, fournis le slug exact à rechercher et demande les fichiers précis nécessaires lorsque leur contenu n'a pas été fourni.

Dans `[entries]`, chaque clé est un slug enregistré et sa valeur est le FeastID numérique. Dans `[[tombstones]]`, le slug correspond à une identité retirée dont le FeastID reste réservé. Une entrée de `entries` confirme que l'identité est enregistrée ; un tombstone ne constitue pas une définition actuellement active, mais peut permettre de réintroduire la même identité avec le même slug et le même FeastID si son identité sémantique est confirmée.

Le registre ne fournit ni les chemins des YAML, ni leur contenu, ni `category` ou `class`. N'infère jamais ces champs à partir du nombre FeastID, du slug ou du chemin. Une correspondance dans le registre ne prouve pas qu'un fichier existant est complet ou exploitable.

Un fichier peut être un squelette, un placeholder ou un travail inachevé. Lis son contenu avant de le considérer comme une définition de référence ou de conclure qu'aucune contribution n'est nécessaire. Si le fichier est incomplet, signale-le sans prendre ses champs provisoires pour des données validées.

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
- exclusion d'une identité héritée à prévoir dans `composition.yaml` ;
- rapprochement ou donnée à vérifier.

Ne crée pas de YAML de célébration pour une célébration générale qui ne nécessite aucune surcharge locale. Une différence de libellé seule relève d'i18n, pas d'un fichier de célébration.

### 4. Repérer les exclusions nécessaires selon ADR-016

Une exclusion est une déclaration dans le `composition.yaml` de la source qui retire, pour une période donnée, un slug présent dans le résultat des sources moins spécifiques. Ce n'est ni une suppression globale, ni un tombstone, ni un renommage. Elle ne modifie pas les fichiers de célébration ou i18n de la source d'origine.

Examine particulièrement les cas où le propre présente plusieurs célébrations individuelles alors que le calendrier général ou une source moins spécifique déclare une célébration collective, ou l'inverse. Les identités restent distinctes : ne réutilise jamais le slug collectif pour l'une des personnes, et n'invente aucune filiation entre les slugs.

Pour chaque exclusion candidate :

1. identifie le slug exact à exclure dans `feast_registry.lock` ;
2. lis le YAML de célébration qui le déclare dans une source moins spécifique ;
3. vérifie, à partir des `composition.yaml` fournis, que cette source appartient réellement à la chaîne de composition de la cible pour les années concernées ;
4. vérifie que le slug est effectivement actif dans le résultat hérité pendant toute la période où l'exclusion serait déclarée ; la seule présence du slug dans le registre ou dans le calendrier général ne prouve pas son activité pendant toutes les années ;
5. vérifie que la source cible ne déclare pas elle-même le même slug avec un `history` actif pendant la même période ; exclure et déclarer le même slug dans la même source pour une même période est contradictoire ;
6. précise les bornes temporelles proposées, sans les déduire d'une date de publication ou d'une simple absence dans le document.

Une exclusion est appliquée avant les déclarations de la source qui la porte. Elle ne peut viser qu'une célébration héritée des sources moins spécifiques. Une source plus spécifique peut ensuite réintroduire le slug exclu par une déclaration propre avec un `history` actif ; un fichier local sans `history` ne suffit pas à le réintroduire.

**Ne déduis jamais une exclusion de la seule absence d'une célébration dans le document du propre.** L'absence signifie normalement que l'héritage reste applicable. Une exclusion doit correspondre à une intention de retrait établie par le rédacteur ou explicitement déduite d'un remplacement/subdivision que le rédacteur confirme. Si le document liste des célébrations individuelles là où une célébration collective existe au niveau général, signale l'exclusion comme candidate et demande confirmation lorsque l'intention de remplacement n'est pas explicite.

Les dictionnaires i18n d'une célébration exclue restent valides dans les sources héritées : ils peuvent être nécessaires à d'autres cibles. Ne recommande pas de les supprimer. Après application des exclusions, la résolution i18n porte sur les seules célébrations effectives de la cible ; un dictionnaire hérité dont le slug est exclu ne constitue pas une erreur. Un dictionnaire dont le slug est inconnu du corpus reste une erreur.

Une exception territoriale réservée à un futur propre diocésain (par exemple Tanger) doit être préparée dans la composition de la future source diocésaine : cette source pourra exclure la célébration héritée de la conférence. Ne retire pas prématurément la célébration du propre de conférence si elle s'applique au cas général. Un commentaire documentaire peut rappeler l'exception future, mais ne remplace pas l'exclusion effective dans la composition diocésaine.

### 5. Règles de prudence

- La présence d'un slug dans `generale/` établit une identité générale, mais ne prouve pas à elle seule son activité pour chaque année.
- Une date affichée différente dans le propre est une candidate à une date locale réassignée ; n'invente pas un bloc `transfers` Forge sans collision et règle technique établies.
- Ne déduis jamais `category` pour une nouvelle identité. C'est un compartiment technique choisi par le mainteneur, sans signification liturgique. Ne propose pas une valeur uniforme pour toutes les nouvelles identités par simple commodité.
- Pour une identité existante, réutilise exactement les valeurs lues dans son YAML ; si le contenu manque, note simplement « valeur à reprendre du fichier existant ».
- Ne crée ni `feast_registry.lock`, ni `variant_registry.lock`. Ne modifie pas ces fichiers.
- Toute source non générale doit disposer d'un `composition.yaml` après le refactor préalable. Pour une source `conferentiarum/`, le fichier est obligatoire même si aucun `include` n'est permis ; le calendrier général reste implicite. Ne signale jamais son absence comme un comportement normal.
- Ne modifie pas toi-même la composition à cette phase : propose les exclusions et les périodes dans le rapport, sans générer de YAML.
- N'allonge pas le rapport par un audit exhaustif des années. Vérifie uniquement les périodes nécessaires aux différences identifiées et signale les limites des éléments fournis.

### Format de sortie

Produis une matrice compacte, une ligne par entrée, avec :

| ID | Identité | Slug/fichier | Statut du rapprochement | Différence locale | Contribution proposée | Réserve |
|---|---|---|---|---|---|---|

Puis fournis :

1. la liste des slugs correspondants dans `[entries]` ;
2. la liste des slugs correspondants dans `[[tombstones]]`, avec la recommandation de réutilisation ou l'arbitrage nécessaire ;
3. la liste des nouveaux slugs proposés, absents des deux sections du registre ;
4. les chemins exacts des fichiers de célébration et i18n à lire ou à fournir ;
5. les fichiers `composition.yaml` nécessaires pour comprendre la chaîne de la cible ;
6. un tableau séparé des exclusions candidates : source qui exclut, slug, source d'origine héritée, période, preuve de présence héritée, raison du retrait, statut de confirmation humaine et état de l'implémentation ADR-016 ;
7. un court relevé des décisions humaines indispensables (`category`, `class`, identité tombstonée, année d'effet, exclusion à confirmer, etc.).

Dans la colonne « Statut du rapprochement », précise explicitement `entries`, `tombstone`, `ambigu` ou `absent du registre` lorsque le registre est fourni. Ne présente pas un chemin supposé comme vérifié. Ne produis aucun YAML à cette phase.

Reste orienté vers la préparation de la rédaction. Un rapprochement probable est acceptable s'il est clairement marqué comme tel.
