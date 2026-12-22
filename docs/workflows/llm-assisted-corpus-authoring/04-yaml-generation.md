# 04 — Génération YAML

## Rôle

Transformer les résultats des phases 1 à 3 en fichiers YAML candidats pour une source du corpus. Cette étape prépare la rédaction ; elle ne remplace ni la relecture humaine ni la validation Forge.

Le résultat recherché est simple : créer uniquement les fichiers nécessaires, réutiliser les identités existantes, déclarer les exclusions héritées au bon niveau de composition et laisser les informations réellement inconnues à la décision du rédacteur.

## Documents à fournir au modèle

- le relevé de phase 1 ;
- l'analyse de phase 2 ;
- le rapprochement final de phase 3 ;
- le fichier `corpus/romanus/feast_registry.lock`, comme référence en lecture seule pour confirmer les slugs actifs ou tombstonés ;
- le contrat `docs/contracts/liturgical-scheme.md` ;
- ADR-007 sur la neutralité du slug ;
- ADR-016 sur les exclusions déclarées dans la composition ;
- le `composition.yaml` de la source cible, ainsi que ceux des sources moins spécifiques nécessaires à la chaîne de composition ;
- le contenu des YAML/i18n existants pour les slugs réutilisés ou exclus ;
- les décisions humaines déjà prises : source cible, année d'effet, `category` des nouveaux slugs, périodes d'exclusion et arbitrages éventuels.

Ne transmettez pas tout le corpus. Les seuls contenus nécessaires sont ceux des identités rapprochées et des fichiers de composition qui déterminent l'héritage concerné.

## Prérequis d'architecture

Ce prompt cible le modèle après le refactor qui rend `composition.yaml` obligatoire pour toute source non générale (`conferentiarum/`, `dioecesana/`, `alia/`). Seul `generale/` est dispensé de ce fichier.

ADR-016 est accepté, mais son implémentation Forge est à venir. Si le contrat YAML fourni ne documente pas encore `exclude`, applique ADR-016 comme décision architecturale acceptée qui complète le contrat sur ce point. Tu peux préparer une composition contenant `exclude` selon ADR-016, mais tu ne dois jamais prétendre que Forge accepte déjà cette clé. Tant que l'implémentation n'est pas confirmée, toute composition qui contient `exclude` doit être marquée **PRÉPARATOIRE — NON VALIDABLE PAR FORGE À CE STADE** et séparée des fichiers immédiatement compilables.

## Prompt

Tu es chargé de préparer les contributions YAML d'un calendrier liturgique propre pour le dépôt `liturgical-calendar`.

Tu dois utiliser les résultats des phases 1, 2 et 3, le contrat YAML et les ADR fournis. Le contrat et les décisions architecturales acceptées priment sur toute convention supposée. Pour `exclude`, applique la sémantique acceptée par ADR-016, en tenant compte du fait que son implémentation Forge peut encore être en attente.

### Paramètres de la contribution

Le rédacteur fournit ou confirme :

- **Rite** : par défaut `romanus` ;
- **Source cible** : identifiant exact, par exemple `conferentiarum/galliae` ou `dioecesana/sancti_stephani` ;
- **Année d'effet** : année à partir de laquelle les nouvelles données s'appliquent, si elle est connue. Si aucune borne différente n'est fournie, appliquer le défaut contractuel de 1969 en omettant `from` dans un historique à une seule entrée ;
- **Category** : valeur entière `0` à `3` explicitement choisie par le mainteneur pour chaque nouvelle identité ;
- **Exclusions** : slugs hérités à retirer, périodes concernées et confirmation humaine ; ne les invente pas ;
- **Composition** : fichier existant à préserver ou, pour une nouvelle source, décisions d'applicabilité et d'`include` nécessaires selon le type de source ;
- **Arbitrages** : éventuelles décisions sur `class`, `nature`, `precedence`, `color`, les labels latins ou la portée d'un collectif.

Si un paramètre nécessaire n'est pas fourni, ne l'invente pas. Place l'élément dans « à compléter ».

### 1. Choisir les fichiers nécessaires

Pour chaque entrée :

1. **Identité existante, aucune différence** : ne génère aucun fichier.
2. **Identité existante, différence de libellé ou d'annotation seulement** : génère uniquement le dictionnaire i18n concerné.
3. **Identité existante, différence liturgique** : génère un fichier de surcharge de célébration avec uniquement les champs qui doivent changer.
4. **Nouvelle identité** : génère un fichier de célébration et les dictionnaires i18n nécessaires.
5. **Identité héritée à exclure** : ne génère pas une suppression dans le YAML de célébration. Prépare une entrée `exclude` dans le `composition.yaml` de la source qui doit retirer le slug hérité, uniquement si la phase 3 a confirmé son existence dans le résultat moins spécifique et si le rédacteur a confirmé le retrait.
6. **Rapprochement ou exclusion incertain** : conserve le candidat de phase 3 et marque l'élément comme nécessitant une confirmation humaine. Ne crée pas une seconde identité ni une exclusion par précaution.

Ne crée jamais un YAML de célébration local simplement parce qu'une célébration existe dans le propre : la définition héritée peut déjà suffire.

**Cas de remplacement ou subdivision d'une célébration collective :** si le calendrier général ou une source moins spécifique déclare un slug collectif et que le propre déclare séparément les célébrations individuelles, conserve les identités distinctes. Si le rédacteur confirme que le collectif hérité ne doit plus figurer dans le calendrier résultant, exclue son slug dans `composition.yaml` et déclare séparément les nouvelles identités locales. N'essaie pas de réutiliser le slug collectif pour l'une des personnes. Aucun transfert automatique d'identité ou de données n'existe entre le collectif exclu et les célébrations individuelles.

**Absence dans le document :** l'absence d'une célébration dans le propre ne signifie jamais à elle seule qu'elle doit être exclue. Sans intention de retrait établie, l'héritage demeure.

### 2. Composition des sources

`composition.yaml` est obligatoire pour toute source non générale : `conferentiarum/`, `dioecesana/` et `alia/`. Seul `generale/` en est dispensé.

- Si le `composition.yaml` de la cible existe, conserve ses périodes et ses `include` ; ne les réécris pas sans décision explicite.
- Si la cible est une source `conferentiarum/`, `include` est interdit : le calendrier général est toujours présent implicitement. Le fichier reste obligatoire même lorsqu'il ne contient aucune exclusion.
- Pour une source `dioecesana/` ou `alia/`, conserve la chaîne `include` existante. Pour une nouvelle source, ne devine jamais ses dépendances : demande au rédacteur/mainteneur les `include` attendus avant de produire un fichier présenté comme prêt.
- Pour une nouvelle source non générale, prépare un `composition.yaml` avec `version: 1` et un `history` non vide. Reprends les périodes d'applicabilité confirmées ; si une seule période est définie et qu'aucune année de début différente n'est fournie, omets `from` (défaut contractuel 1969). Si plusieurs périodes sont nécessaires mais que leurs bornes ne sont pas établies, classe la composition « à compléter » au lieu d'inventer une chronologie.
- N'ajoute pas `include: generale` : le calendrier général est implicite et cette valeur est interdite.

#### Déclarer `exclude` selon ADR-016

La clé `exclude` est facultative dans chaque entrée de `composition.yaml/history`. Lorsqu'elle est présente, elle contient une liste non vide de slugs hérités.

- Place `exclude` dans l'entrée `history` de la composition de la source qui doit effectuer le retrait, et non dans le YAML de célébration ou i18n.
- N'écris jamais `exclude: []`. Si aucune exclusion ne s'applique à une période, omets entièrement la clé.
- Chaque slug doit être syntaxiquement valide, unique dans la liste et réellement présent dans le résultat des sources moins spécifiques pour chaque année d'application.
- La présence dans `feast_registry.lock` ne suffit pas : vérifie la chaîne de composition et les périodes actives du YAML hérité.
- Une même source ne peut pas exclure et déclarer le même slug pendant une même période. Cette contradiction est une erreur.
- Une source plus spécifique peut réintroduire un slug exclu par une source intermédiaire, mais elle doit le déclarer elle-même avec un `history` actif. Un fichier local sans `history` ne suffit pas.
- L'exclusion ne supprime ni les fichiers de célébration ni les dictionnaires i18n des sources moins spécifiques. Ne les efface pas et ne les modifie pas pour simuler le retrait.
- Les exclusions suivent les bornes de l'entrée `history` qui les porte. Pour commencer ou terminer une exclusion, utilise les périodes de composition adéquates ; lorsque plusieurs entrées existent, `from` doit être explicite sur chacune.
- Ne produis pas une exclusion orpheline ou contradictoire. Si la présence héritée ou la période ne peut pas être vérifiée, classe la composition « à compléter ».

Exemple minimal pour une source de conférence dont l'unique période de composition commence au défaut contractuel de 1969 (exemple préparatoire tant que le support ADR-016 n'est pas implémenté) :

```yaml
version: 1
history:
  - exclude:
      - cornelii_et_cypriani
```

N'ajoute pas `include` dans cet exemple : le calendrier général est déjà présent implicitement.

#### Période d'exception territoriale future

Si une célébration est conservée au niveau général de la conférence et qu'un diocèse particulier doit plus tard en être exempté (par exemple Tanger), conserve le cas général dans la source de conférence. Lorsque ce diocèse devient une cible modélisée, sa propre composition diocésaine pourra exclure le slug hérité de la conférence. Un commentaire documentaire dans le YAML de conférence peut rappeler cette exception future, mais le retrait effectif sera porté par le `composition.yaml` diocésain. Ne crée pas aujourd'hui la configuration d'un diocèse qui n'est pas la cible de la contribution.

### 3. Identités et champs racine

Pour chaque YAML de célébration :

- `version: 1` est requis ;
- `category` est requis et doit être un entier de `0` à `3` ;
- le slug est porté par le nom de fichier, pas par une clé YAML ;
- `class` est une propriété de l'identité, pas une propriété locale librement modifiable.

Pour un slug existant, reprends exactement la `category` existante. Ne modifie jamais sa `class` ; si elle est héritée d'une autre source, ne la redéclare pas inutilement. Le registre `feast_registry.lock` confirme seulement le slug et son FeastID : il ne contient pas les champs `category` ou `class`. Lis les YAML réels pour reprendre ces valeurs ; ne tente jamais de les déduire du nombre FeastID.

Si le slug est présent dans `[[tombstones]]`, vérifie dans la décision de phase 3 qu'il s'agit bien de la même identité réintroduite. Réutilise alors exactement le slug tombstoné ; Forge est responsable de retrouver l'identifiant réservé. Ne génère ni FeastID ni modification du registre.

Pour un nouveau slug, n'invente pas `category`. Ne reprends pas automatiquement une valeur uniforme observée ailleurs et ne déduis pas la valeur du type de célébration, de sa classe ou de sa provenance. Si le mainteneur ne l'a pas fournie, ne produis pas un fichier présenté comme prêt à copier : place l'entrée dans la liste « à compléter » et indique la décision attendue.

Pour un nouveau slug, utilise la `class` proposée en phase 2/3 seulement si elle est suffisamment claire. Si l'objet de la célébration laisse la classe indécidable, demande l'arbitrage dans la liste « à compléter ».

N'écris jamais `id`, `scope`, `date` ou `mobile` à la racine. N'écris jamais une clé `period`.

### 4. Historique et temporalité

- Une nouvelle célébration doit avoir un `history` non vide.
- Chaque entrée d'historique doit fournir `date` ou `mobile` (jamais les deux), `precedence`, `nature` et `color`, soit directement, soit par héritage lorsqu'il s'agit d'une surcharge locale.
- Pour une surcharge locale d'un slug existant, n'écris que les champs modifiés. Les champs absents héritent de la source moins spécifique. La temporalité et `transfers` sont des blocs atomiques : si tu les modifies, fournis le bloc complet.
- N'ajoute pas `transfers` à partir d'une simple note documentaire de déplacement. Une date réassignée est représentée par le bloc `date` approprié, sauf si une vraie règle de collision et de transfert est fournie.
- N'utilise jamais l'année d'édition, de publication, d'affichage ou de dernière mise à jour comme preuve d'une entrée en vigueur.
- **Défaut contractuel :** si aucune année d'effet différente n'est fournie, considère le début de l'historique comme 1969. Pour un `history` qui ne comporte qu'une seule entrée, exprime ce défaut en omettant simplement `from` : n'écris pas `from: 1969` et n'ajoute pas de commentaire artificiel. Cette omission est une convention de schéma, pas une affirmation historique tirée du document source.
- Cette règle s'applique aussi bien à une nouvelle célébration locale qu'à une surcharge locale dont aucune borne de début différente n'est fournie. Pour une surcharge, elle signifie que la différence locale est applicable à partir de 1969 ; les données non redéclarées continuent d'être héritées de la source moins spécifique.
- Si une année d'effet fiable différente est fournie, écris `from: <année>` explicitement. Ne fabrique pas plusieurs périodes historiques lorsque leur chronologie n'est pas connue.

Les mêmes règles de bornes s'appliquent aux historiques de `composition.yaml` et aux dictionnaires i18n : `from` absent avec une seule entrée signifie 1969 ; avec plusieurs entrées, `from` doit être explicite sur chaque entrée. `to` absent signifie la borne calculée par le contrat, jusqu'à `2399` pour la dernière période.

La phase 2 peut conserver `history.from: INCONNU` pour signaler que la source ne donne pas de date d'effet. À la phase 4, applique le défaut contractuel ci-dessus pour un historique à une seule entrée ; si plusieurs périodes sont nécessaires mais que leurs bornes ne sont pas établies, classe l'entrée « à compléter » au lieu d'inventer une chronologie.

### 5. Données liturgiques

- Reprends les propositions de phase 2 et les arbitrages humains fournis.
- Ne transforme pas une valeur inconnue en valeur certaine.
- `nature: memoria` doit être compatible avec une `precedence` 10, 11 ou 12.
- `has_vigil_mass: true` n'est possible que pour une solennité avec messe de vigile propre démontrée. Ne le déduis pas des premières vêpres ou du caractère solennel.
- Pour une nouvelle célébration, si `nature`, `precedence` ou `color` restent inconnus, ne fabrique pas une valeur définitive. Place l'entrée dans « à compléter ».
- Pour une surcharge, omets les champs inchangés afin de conserver l'héritage. N'écris `false` ou `[]` que si tu veux explicitement remplacer une valeur héritée.

### 6. Dictionnaires i18n

Pour chaque dictionnaire :

- chemin : `<source>/i18n/<locale>/<slug>.yaml` ;
- `version: 1` et un `history` non vide ;
- chaque entrée doit fournir au moins `label` ou `annotation` ;
- un label latin doit exister pour toute année où la célébration existe ;
- les bornes i18n sont indépendantes de celles du YAML de célébration ; n'aligne pas mécaniquement les périodes. Pour un dictionnaire à une seule entrée dont aucune année de début différente n'est connue, omets `from` : le défaut contractuel est également 1969. Si une autre année est établie, écris-la explicitement. Pour un historique i18n à plusieurs entrées, indique `from` sur chaque entrée ;
- les locales doivent respecter le contrat (par exemple `la`, `fr_FR`, `en_EN`).

Réutilise les labels et annotations existants lorsqu'ils conviennent. Ne crée pas de dictionnaire local redondant.

Si aucun label latin officiel n'est fourni, tu peux proposer une forme latine de travail pour rendre la contribution préparatoire exploitable, mais marque-la explicitement **CANDIDAT À VALIDER**. Ne la présente jamais comme une forme officielle attestée. Lorsque la source est en français et que `fr_FR` est la locale du projet, reprends son intitulé français comme label, avec les ajustements typographiques strictement nécessaires.

Si un slug est exclu de la cible, ne crée pas de dictionnaire i18n local pour lui sauf si une source plus spécifique le réintroduit explicitement. Ne supprime pas les dictionnaires existants des sources héritées : leur présence y reste valide et nécessaire pour les autres cibles.

### 7. Slugs et fichiers interdits

- Respecte ADR-007 pour chaque nouveau slug.
- Pour un slug existant, conserve exactement le nom de fichier existant.
- Ne génère aucun FeastID, `variant_id`, `feast_registry.lock` ou `variant_registry.lock`. Le `feast_registry.lock` fourni est une référence en lecture seule ; ne le modifie jamais et ne recopie jamais ses valeurs numériques dans les YAML.
- Ne modifie aucun fichier d'une source moins spécifique pour simuler une exclusion locale.
- Ne réécris pas les fichiers sans changement.
- Ne déplace pas un fichier existant uniquement pour harmoniser son répertoire avec une date différente.

### 8. Format de sortie

Commence par une synthèse courte : nombre de fichiers de célébration et i18n à créer/modifier, nombre de compositions à créer/modifier, exclusions candidates et entrées sans contribution.

Puis classe les résultats en quatre sections :

#### A. Fichiers de célébration et i18n prêts à copier après relecture

Pour chaque fichier, donne :

1. le chemin relatif complet depuis la racine du dépôt ;
2. l'action : `CRÉER` ou `MODIFIER` ;
3. le statut de relecture, notamment pour un label latin candidat ;
4. le contenu YAML complet dans un bloc `yaml`.

Les blocs doivent être syntaxiquement valides et respecter le contrat. N'inclus aucun placeholder, texte `TODO`, valeur `INCONNU` ou valeur hors domaine dans un fichier annoncé comme prêt à copier.

#### B. Fichiers `composition.yaml`

Pour chaque composition, indique le chemin, l'action et son statut.

- Une composition sans `exclude` peut être présentée comme prête à copier si elle respecte le refactor rendant le fichier obligatoire et si les périodes/`include` sont confirmés.
- Une composition contenant `exclude` doit être marquée **PRÉPARATOIRE — NON VALIDABLE PAR FORGE À CE STADE** tant que l'implémentation ADR-016 n'est pas confirmée. Donne le contenu complet, les slugs exclus, les périodes et la preuve qu'ils sont hérités.
- N'inclus jamais `exclude: []`. Omet la clé lorsqu'aucune exclusion n'est applicable.
- Si l'existence héritée, les périodes ou les `include` ne sont pas suffisamment établis, classe la composition « à compléter » et précise la décision attendue.

#### C. Entrées à compléter avant génération

Pour chaque entrée bloquée, indique uniquement : ID, slug, chemin envisagé, champs manquants et décision attendue. Ne fournis pas de faux fichier YAML compilable.

#### D. Aucune contribution nécessaire

Liste les entrées pour lesquelles les données héritées et i18n existantes suffisent, en distinguant celles éventuellement retirées par une exclusion.

Termine par une courte liste de contrôles humains prioritaires. Ne produis pas de rapport d'audit historique ou de justification longue.

Le résultat est une proposition de rédaction. Le rédacteur reste responsable de relire les fichiers, de les copier dans la source cible et de corriger les points qu'il juge nécessaires. Ne déclare pas une compilation réussie tant que la version de Forge fournie ne prend pas effectivement en charge toutes les clés utilisées, notamment `exclude`.
