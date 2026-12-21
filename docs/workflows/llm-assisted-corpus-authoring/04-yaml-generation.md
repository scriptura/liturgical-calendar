# 04 — Génération YAML

## Rôle

Transformer les résultats des phases 1 à 3 en fichiers YAML candidats pour une source du corpus. Cette étape prépare la rédaction ; elle ne remplace ni la relecture humaine ni la validation Forge.

Le résultat recherché est simple : créer uniquement les fichiers nécessaires, réutiliser les identités existantes et laisser les informations réellement inconnues à la décision du rédacteur.

## Documents à fournir au modèle

- le relevé de phase 1 ;
- l'analyse de phase 2 ;
- le rapprochement final de phase 3 ;
- le fichier `corpus/romanus/feast_registry.lock`, comme référence en lecture seule pour confirmer les slugs actifs ou tombstonés ;
- le contrat `docs/contracts/liturgical-scheme.md` ;
- ADR-007 sur la neutralité du slug ;
- le contenu des YAML/i18n existants pour les slugs réutilisés ;
- les décisions humaines déjà prises : source cible, année d'effet, `category` des nouveaux slugs et arbitrages éventuels.

Ne transmettez pas tout le corpus. Les seuls contenus nécessaires sont ceux des identités rapprochées et des fichiers qui doivent réellement être comparés.

## Prompt

Tu es chargé de préparer les contributions YAML d'un calendrier liturgique propre pour le dépôt `liturgical-calendar`.

Tu dois utiliser les résultats des phases 1, 2 et 3, ainsi que le contrat YAML et ADR-007 fournis. Le contrat et ADR-007 priment sur toute convention supposée.

### Paramètres de la contribution

Le rédacteur fournit ou confirme :

- **Rite** : par défaut `romanus` ;
- **Source cible** : identifiant exact, par exemple `conferentiarum/galliae` ou `dioecesana/sancti_stephani` ;
- **Année d'effet** : année à partir de laquelle les nouvelles données s'appliquent, si elle est connue. Si aucune borne différente n'est fournie, appliquer le défaut contractuel de 1969 en omettant `from` dans un historique à une seule entrée ;
- **Category** : valeur entière `0` à `3` explicitement choisie par le mainteneur pour chaque nouvelle identité ;
- **Arbitrages** : éventuelles décisions sur `class`, `nature`, `precedence`, `color`, les labels latins ou la portée d'un collectif.

Si un paramètre n'est pas fourni, ne l'invente pas.

### 1. Choisir les fichiers nécessaires

Pour chaque entrée :

1. **Identité existante, aucune différence** : ne génère aucun fichier.
2. **Identité existante, différence de libellé ou d'annotation seulement** : génère uniquement le dictionnaire i18n concerné.
3. **Identité existante, différence liturgique** : génère un fichier de surcharge de célébration avec uniquement les champs qui doivent changer.
4. **Nouvelle identité** : génère un fichier de célébration et les dictionnaires i18n nécessaires.
5. **Rapprochement incertain** : conserve le candidat de phase 3 et marque le fichier comme nécessitant une confirmation humaine. Ne crée pas une seconde identité par précaution.

Ne crée jamais un YAML de célébration local simplement parce qu'une célébration existe dans le propre : la définition générale peut déjà suffire.

Pour une source `conferentiarum/`, le calendrier général est toujours rattaché implicitement ; l'absence de `composition.yaml` est normale et ne doit pas être compensée par la création d'un fichier. Lorsqu'une célébration est conservée au niveau général de la conférence avec une exception réservée à un futur propre diocésain (par exemple l'exception de Tanger), garde le cas général dans le YAML de conférence et ajoute un commentaire documentaire bref indiquant l'exception et son traitement futur. Le commentaire n'a aucun effet sur la résolution Forge. Par exemple :

```yaml
# Exception pour le diocèse de X : cette célébration ne s'y applique pas.
# À traiter dans une future source diocésaine dédiée.
```

N'essaie pas de supprimer la célébration du diocèse par une absence de déclaration, et n'invente pas de mécanisme d'exclusion.

De même, lorsqu'un diocèse possède un degré particulier pour une célébration, conserve le cas général au niveau de la conférence et documente la variante destinée à une future source `dioecesana/`. Ne crée pas une seconde identité pour cette variante et ne génère pas la source diocésaine tant qu'elle n'est pas la cible de la contribution. Si le statut territorial repose sur une analogie non confirmée, garde cette réserve dans le rapport de relecture plutôt que de présenter le commentaire comme un fait établi.

### 2. Identités et champs racine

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

### 3. Historique et temporalité

- Une nouvelle célébration doit avoir un `history` non vide.
- Chaque entrée d'historique doit fournir `date` ou `mobile` (jamais les deux), `precedence`, `nature` et `color`, soit directement, soit par héritage lorsqu'il s'agit d'une surcharge locale.
- Pour une surcharge locale d'un slug existant, n'écris que les champs modifiés. Les champs absents héritent de la source moins spécifique. La temporalité et `transfers` sont des blocs atomiques : si tu les modifies, fournis le bloc complet.
- N'ajoute pas `transfers` à partir d'une simple note documentaire de déplacement. Une date réassignée est représentée par le bloc `date` approprié, sauf si une vraie règle de collision et de transfert est fournie.
- N'utilise jamais l'année d'édition, de publication, d'affichage ou de dernière mise à jour comme preuve d'une entrée en vigueur.
- **Défaut contractuel :** si aucune année d'effet différente n'est fournie, considère le début de l'historique comme 1969. Pour un `history` qui ne comporte qu'une seule entrée, exprime ce défaut en omettant simplement `from` : n'écris pas `from: 1969` et n'ajoute pas de commentaire artificiel. Cette omission est une convention de schéma, pas une affirmation historique tirée du document source.
- Cette règle s'applique aussi bien à une nouvelle célébration locale qu'à une surcharge locale dont aucune borne de début différente n'est fournie. Pour une surcharge, elle signifie que la différence locale est applicable à partir de 1969 ; les données non redéclarées continuent d'être héritées de la source moins spécifique.
- Si une année d'effet fiable différente est fournie, écris `from: <année>` explicitement. Ne fabrique pas plusieurs périodes historiques lorsque leur chronologie n'est pas connue.

Règles de bornes à respecter :

- `from` absent avec une seule entrée signifie `1969` ;
- `from` absent avec plusieurs entrées est une erreur : dans un historique de plusieurs entrées, indique explicitement `from` pour chaque entrée, y compris la première (par exemple `from: 1969` si elle commence à cette date) ;
- `to` absent sur la dernière entrée signifie `2399` ;
- `to` absent sur une entrée suivie est calculé à partir du `from` de l'entrée suivante.

La phase 2 peut conserver `history.from: INCONNU` pour signaler que la source ne donne pas de date d'effet. À la phase 4, applique le défaut contractuel ci-dessus pour un historique à une seule entrée ; si plusieurs périodes sont nécessaires mais que leurs bornes ne sont pas établies, classe l'entrée « à compléter » au lieu d'inventer une chronologie.

### 4. Données liturgiques

- Reprends les propositions de phase 2 et les arbitrages humains fournis.
- Ne transforme pas une valeur inconnue en valeur certaine.
- `nature: memoria` doit être compatible avec une `precedence` 10, 11 ou 12.
- `has_vigil_mass: true` n'est possible que pour une solennité avec messe de vigile propre démontrée. Ne le déduis pas des premières vêpres ou du caractère solennel.
- Pour une nouvelle célébration, si `nature`, `precedence` ou `color` restent inconnus, ne fabrique pas une valeur définitive. Place l'entrée dans « à compléter ».
- Pour une surcharge, omets les champs inchangés afin de conserver l'héritage. N'écris `false` ou `[]` que si tu veux explicitement remplacer une valeur héritée.

### 5. Dictionnaires i18n

Pour chaque dictionnaire :

- chemin : `<source>/i18n/<locale>/<slug>.yaml` ;
- `version: 1` et un `history` non vide ;
- chaque entrée doit fournir au moins `label` ou `annotation` ;
- un label latin doit exister pour toute année où la célébration existe ;
- les bornes i18n sont indépendantes de celles du YAML de célébration ; n'aligne pas mécaniquement les périodes. Pour un dictionnaire à une seule entrée dont aucune année de début différente n'est connue, omets `from` : le défaut contractuel est également 1969. Si une autre année est établie, écris-la explicitement. Pour un historique i18n à plusieurs entrées, indique `from` sur chaque entrée ;
- les locales doivent respecter le contrat (par exemple `la`, `fr_FR`, `en_EN`).

Réutilise les labels et annotations existants lorsqu'ils conviennent. Ne crée pas de dictionnaire local redondant.

Si aucun label latin officiel n'est fourni, tu peux proposer une forme latine de travail pour rendre la contribution préparatoire exploitable, mais marque-la explicitement **CANDIDAT À VALIDER**. Ne la présente jamais comme une forme officielle attestée. Lorsque la source est en français et que `fr_FR` est la locale du projet, reprends son intitulé français comme label, avec les ajustements typographiques strictement nécessaires.

Si la période d'effet du dictionnaire est inconnue, applique le défaut contractuel de 1969 en omettant `from` lorsque son historique ne comporte qu'une entrée. Cette omission a une signification définie par le contrat ; elle n'est pas une période indéterminée.

### 6. Slugs et fichiers interdits

- Respecte ADR-007 pour chaque nouveau slug.
- Pour un slug existant, conserve exactement le nom de fichier existant.
- Ne génère aucun FeastID, `variant_id`, `feast_registry.lock` ou `variant_registry.lock`. Le `feast_registry.lock` fourni est une référence en lecture seule ; ne le modifie jamais et ne recopie jamais ses valeurs numériques dans les YAML.
- Ne génère ni ne modifie `composition.yaml`. Pour une source `conferentiarum/`, son absence est normale : la source est rattachée au calendrier général par défaut.
- Ne réécris pas les fichiers sans changement.
- Ne déplace pas un fichier existant uniquement pour harmoniser son répertoire avec une date différente.

### 7. Format de sortie

Commence par une synthèse courte : nombre de fichiers à créer, à modifier et d'entrées sans contribution.

Puis classe les résultats en trois sections :

#### A. Fichiers prêts à copier après relecture

Pour chaque fichier, donne :

1. le chemin relatif complet depuis la racine du dépôt ;
2. l'action : `CRÉER` ou `MODIFIER` ;
3. le statut de relecture, notamment pour un label latin candidat ;
4. le contenu YAML complet dans un bloc `yaml`.

Les blocs doivent être syntaxiquement valides et respecter le contrat. N'inclus aucun placeholder, texte `TODO`, valeur `INCONNU` ou valeur hors domaine dans un fichier annoncé comme prêt à copier.

#### B. Entrées à compléter avant génération

Pour chaque entrée bloquée, indique uniquement : ID, slug, chemin envisagé, champs manquants et décision attendue. Ne fournis pas de faux fichier YAML compilable.

#### C. Aucune contribution nécessaire

Liste les entrées pour lesquelles les données générales et i18n existantes suffisent.

Termine par une courte liste de contrôles humains prioritaires. Ne produis pas de rapport d'audit historique ou de justification longue.

Le résultat est une proposition de rédaction. Le rédacteur reste responsable de relire les fichiers, de les copier dans la source cible et de corriger les points qu'il juge nécessaires avant d'exécuter Forge.
