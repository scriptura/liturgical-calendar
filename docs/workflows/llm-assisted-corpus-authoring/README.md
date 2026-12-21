# Rédaction assistée du corpus avec un LLM

## Objectif

Ce workflow aide un rédacteur à transformer un document de calendrier propre en contributions YAML pour le corpus.

Il est volontairement simple et tolérant aux imperfections : le LLM prépare une extraction, propose une analyse, rapproche les identités et génère des fichiers candidats. Le rédacteur relit, corrige les points utiles et valide avec la Forge.

**Le pipeline n'est pas un système de validation liturgique automatique.** Il n'a pas besoin de résoudre chaque ambiguïté pour être utile. Une correction manuelle ponctuelle est normale.

Les prompts sont indépendants du fournisseur de LLM. Aucune extension, API, MCP ou automatisation particulière n'est requise : il suffit de joindre les documents et de copier les résultats d'une étape vers la suivante.

## Ordre d'application

Appliquez les prompts dans cet ordre :

| Ordre | Prompt | Entrées | Résultat |
|---:|---|---|---|
| 1 | [`01-source-extraction.md`](01-source-extraction.md) | Document source | Relevé exhaustif des célébrations, avec provenance |
| 2 | [`02-liturgical-analysis.md`](02-liturgical-analysis.md) | Résultat 1 | Analyse et propositions liturgiques |
| 3 | [`03-corpus-reconciliation.md`](03-corpus-reconciliation.md) | Résultats 1 et 2 + `feast_registry.lock` + contenus YAML ciblés | Identités existantes, nouveaux slugs candidats et différences |
| 4 | [`04-yaml-generation.md`](04-yaml-generation.md) | Résultats 1 à 3 + fichiers existants utiles + décisions humaines | Fichiers YAML candidats |

Chaque étape utilise le résultat précédent. Ne commencez pas par le prompt 4.

## 0. Préparer le travail

Effectuez les opérations depuis la racine du dépôt `liturgical-calendar`.

Ouvrez un terminal dans le dépôt. Si votre dépôt se trouve à l'emplacement utilisé dans l'exemple ci-dessous, tapez :

```bash
cd ~/Development/GitHub/liturgical-calendar
pwd
git status --short
```

La première commande vous place dans le dépôt ; `pwd` affiche le répertoire courant. Vérifiez qu'il se termine bien par `liturgical-calendar`. `git status --short` montre les modifications déjà présentes : ne les confondez pas avec celles de la contribution en cours.

Si votre dépôt se trouve ailleurs, adaptez uniquement le chemin de la commande `cd`.

### Créer un répertoire de travail

Les fichiers intermédiaires doivent rester **hors de `corpus/`** et, de préférence, hors du dépôt. Nous utilisons ici un répertoire sous `Téléchargements`.

Copiez cette commande :

```bash
mkdir -p ~/Téléchargements/liturgical-calendar-work/mon-propre
```

Remplacez `mon-propre` par un identifiant court, sans espace, par exemple `galliae` ou `africae_septentrionalis`. Gardez exactement le même nom dans les commandes suivantes. Le caractère `~` désigne votre dossier personnel ; vous n'avez rien à déclarer ni à exporter dans le terminal.

Le répertoire contiendra les fichiers suivants :

```text
~/Téléchargements/liturgical-calendar-work/mon-propre/
├── source.pdf                  # ou autre document source, si vous le copiez ici
├── 01-extraction.md
├── 02-analysis.md
├── existing-data.txt
├── 03-reconciliation.md
├── 04-yaml-generation.md
└── artifacts/                  # sortie de kal-forge
```

Dans tous les blocs de commandes ci-dessous, remplacez `mon-propre` par le même identifiant choisi. Les chemins sont écrits directement : il n'est pas nécessaire de définir une variable `WORKDIR` ou `TARGET_SOURCE`.

Avant de lancer les prompts, identifiez si possible :

- la source cible exacte, par exemple `conferentiarum/galliae` ;
- la langue du document source ;
- l'année d'effet si elle est réellement connue ;
- les locales à produire, notamment `la` et la langue du document source lorsqu'elle est prise en charge par le projet.

Une date de publication, d'édition ou de dernière mise à jour n'est pas une année d'effet.

## 1. Extraire le document source

Joignez au LLM le document original, puis le contenu de [`01-source-extraction.md`](01-source-extraction.md). Demandez-lui d'appliquer ce prompt.

Le document peut être un PDF, une page enregistrée, un document bureautique, un tableur ou du texte. Il n'est pas nécessaire de le convertir préalablement en tableau.

Enregistrez le résultat du LLM dans le fichier `01-extraction.md` du répertoire de travail. Vous pouvez le créer avec votre éditeur de texte habituel ; il n'est pas nécessaire d'utiliser le terminal pour cela.

Vérifiez principalement que le nombre d'entrées paraît cohérent, que les dates ou les lignes de tableaux n'ont pas été décalées et que les notes de bas de page ont été intégralement relevées. Le texte original doit conserver sa casse et sa ponctuation. Ne corrigez pas encore toutes les incertitudes de fond.

## 2. Faire l'analyse liturgique

Joignez au même LLM :

- `01-extraction.md` ;
- [`02-liturgical-analysis.md`](02-liturgical-analysis.md) ;
- `docs/contracts/liturgical-scheme.md` si vous souhaitez fournir le contrat directement au modèle.

Demandez-lui d'appliquer le prompt 02 au relevé de phase 1.

Enregistrez le résultat sous `02-analysis.md` dans le répertoire de travail.

Le résultat de phase 2 est volontairement compact : un tableau principal pour les données liturgiques, un second tableau seulement pour les variantes territoriales, puis quelques notes d'arbitrage. Le relevé détaillé de phase 1 reste la référence pour retrouver le texte source.

Une mention sans degré ne devient pas automatiquement un mémorial. En revanche, une note générale de la source doit être appliquée à toutes les entrées couvertes par son libellé.

La date d'effet peut rester `INCONNU` dans cette analyse. La génération YAML appliquera ensuite le défaut du contrat lorsque aucune autre borne n'a été fournie.

## 3. Rapprocher les entrées avec le corpus

### 3.1 Fournir le registre des identités

Le dépôt contient déjà le registre global des identités du rite :

```text
corpus/romanus/feast_registry.lock
```

Ce fichier recense les slugs et leurs FeastID. Il remplace les deux inventaires complets qu'il aurait fallu produire avec `find` : **ne tapez aucune commande pour construire `feast-inventory.txt` ou `i18n-inventory.txt`**.

Joignez directement `corpus/romanus/feast_registry.lock` au LLM avec les résultats des phases 1 et 2. Le fichier est déjà dans le dépôt ; il n'est pas nécessaire de le copier dans le répertoire de travail.

Deux parties doivent être distinguées :

- `[entries]` contient les slugs enregistrés actuellement et leur FeastID numérique ;
- `[[tombstones]]` contient des slugs retirés, dont les FeastID restent réservés.

Un slug tombstoné n'est pas une identité actuellement définie dans le corpus. Il peut néanmoins être réutilisé si la célébration à introduire est bien la même identité : la Forge retrouvera alors l'identifiant réservé. Ne réutilisez jamais un tombstone pour une célébration différente.

**Limite importante :** `feast_registry.lock` permet de vérifier si un slug est déjà enregistré ou réservé, mais ne donne pas le chemin de ses YAML, leur contenu, ni les champs `category` et `class`. Pour confirmer un rapprochement et comparer les données, il faut lire les fichiers réels. Le FeastID numérique ne permet pas de déduire `category`.

Vérifiez simplement que vous joignez le fichier du même checkout que celui dans lequel vous réaliserez ensuite la contribution. Ne modifiez pas ce fichier à la main.

**Important pour les sources de conférence :** l'absence de `composition.yaml` dans `conferentiarum/<slug>/` est normale. Les propres de conférence sont rattachés au calendrier général par défaut. Ne créez pas de `composition.yaml` et ne demandez pas au LLM de résoudre un fichier prétendument manquant.

### 3.2 Premier rapprochement

Joignez au LLM :

- `01-extraction.md` ;
- `02-analysis.md` ;
- `corpus/romanus/feast_registry.lock` ;
- [`03-corpus-reconciliation.md`](03-corpus-reconciliation.md) ;
- `docs/contracts/liturgical-scheme.md` et ADR-007 du dépôt, si disponibles.

Demandez-lui d'appliquer le prompt 03.

Le rapport doit distinguer les correspondances dans `[entries]`, les correspondances dans `[[tombstones]]`, les correspondances ambiguës et les identités absentes du registre. Une correspondance fondée uniquement sur le slug reste provisoire. Le LLM doit également indiquer les fichiers dont le contenu est nécessaire pour conclure.

**Un fichier existant peut être un placeholder.** La présence d'un slug dans `[entries]` ne prouve ni que son fichier YAML est complet, ni que sa temporalité ou ses champs liturgiques sont valides. Il faut lire le contenu avant de le prendre comme référence ou de conclure qu'aucune contribution n'est nécessaire.

### 3.3 Fournir le contenu des fichiers existants

Cette étape évite d'envoyer tout le corpus au LLM : fournissez uniquement les fichiers cités comme nécessaires dans le rapport de rapprochement.

Pour retrouver un fichier à partir de son slug, copiez cette commande dans le terminal. Remplacez `SLUG_A_RECHERCHER` par le slug exact indiqué dans le rapport de phase 3 :

```bash
find corpus/romanus \
    -type f \
    \( -path '*/temporale/*' -o -path '*/sanctorale/*' -o -path '*/i18n/*' \) \
    \( -name 'SLUG_A_RECHERCHER.yaml' -o -name 'SLUG_A_RECHERCHER.yml' \) \
    -print
```

Cette recherche ne construit pas un nouvel inventaire : elle retrouve uniquement les fichiers portant ce slug, dans toutes les sources et locales. Répétez-la pour chaque slug à vérifier. Vous pouvez aussi ouvrir directement ces fichiers depuis votre explorateur de fichiers ou votre éditeur, sans utiliser le terminal.

Une fois les chemins exacts connus, fournissez leur contenu au LLM. Pour un petit nombre de fichiers, la méthode la plus simple consiste à copier leurs chemins depuis le rapport de phase 3 et à les insérer dans le bloc suivant. Remplacez les deux chemins d'exemple par les chemins réels. Ajoutez une paire `printf` / `cat` pour chaque fichier à transmettre :

```bash
{
    printf '\n===== corpus/romanus/conferentiarum/galliae/sanctorale/exemple.yaml =====\n'
    cat corpus/romanus/conferentiarum/galliae/sanctorale/exemple.yaml

    printf '\n===== corpus/romanus/generale/sanctorale/05/exemple.yaml =====\n'
    cat corpus/romanus/generale/sanctorale/05/exemple.yaml
} > ~/Téléchargements/liturgical-calendar-work/mon-propre/existing-data.txt
```

Les chemins des exemples ne sont pas des fichiers à rechercher : remplacez-les par les chemins exacts obtenus avec la recherche ciblée ci-dessus ou repérés dans votre éditeur. Vous pouvez inclure des YAML de célébration et des dictionnaires i18n. Les en-têtes `===== ... =====` permettent de retrouver le chemin de chaque contenu.

Vérifiez le fichier produit :

```bash
sed -n '1,240p' ~/Téléchargements/liturgical-calendar-work/mon-propre/existing-data.txt
```

Joignez `existing-data.txt` au LLM et demandez-lui de compléter le rapprochement avec le même prompt 03. Le registre reste la référence pour distinguer les slugs actifs des tombstones ; les YAML apportent les informations sémantiques et liturgiques absentes du registre. Enregistrez le résultat final sous `03-reconciliation.md`.

Il n'est pas nécessaire d'auditer toute la chaîne de composition ou toutes les périodes du rite. Pour une source de conférence, l'absence de `composition.yaml` est attendue. Pour une autre source, joignez un fichier de composition uniquement s'il existe et si son contenu est réellement utile à la décision.

## 4. Générer les fichiers YAML candidats

Avant cette étape, le rédacteur ou le mainteneur doit fournir les décisions qui ne peuvent pas être déduites :

- la source cible exacte ;
- la `category` (0 à 3) de chaque nouvelle identité ;
- une année d'effet différente de 1969, si elle est connue ;
- les arbitrages indispensables sur la classe ou les données liturgiques lorsque les phases précédentes les ont laissés ouverts.

La `category` est un compartiment technique du FeastID, pas une classification liturgique. Le LLM ne doit ni la deviner, ni appliquer une même valeur à toutes les nouvelles identités par commodité. Si le mainteneur ne l'a pas fournie, les fichiers concernés restent « à compléter ».

Joignez au LLM :

- `01-extraction.md` ;
- `02-analysis.md` ;
- `03-reconciliation.md` ;
- `existing-data.txt` s'il existe ;
- `corpus/romanus/feast_registry.lock` pour vérifier une dernière fois les slugs actifs ou tombstonés ;
- `docs/contracts/liturgical-scheme.md` ;
- ADR-007 ;
- les décisions humaines prises.

Demandez-lui d'appliquer [`04-yaml-generation.md`](04-yaml-generation.md).

Enregistrez le résultat sous `04-yaml-generation.md` dans le répertoire de travail. Le résultat doit distinguer les fichiers prêts à copier après relecture, les entrées à compléter et les entrées sans contribution nécessaire.

### Règle de date par défaut

Le contrat du corpus donne **1969 par défaut** lorsque l'historique ne comporte qu'une seule entrée et que `from` est absent. Le YAML doit donc généralement omettre `from` dans ce cas :

```yaml
history:
  - date:
      month: 3
      day: 14
    precedence: 12
    nature: memoria
    color: albus
```

N'écrivez pas `from: 1969` pour ce cas simple. L'absence de `from` signifie déjà 1969 selon le contrat. Ce défaut est une convention technique du corpus ; il ne prétend pas prouver la date historique d'entrée en vigueur de la célébration.

Si une autre année d'effet est connue, écrivez-la explicitement. Si l'historique comporte plusieurs entrées, `from` doit être explicite sur chacune d'elles, y compris la première. N'utilisez jamais l'année d'édition ou de publication du document comme année d'effet par déduction.

La même règle de bornes s'applique aux dictionnaires i18n, dont l'historique reste indépendant de celui de la célébration. Ne créez pas de dictionnaire local redondant si le libellé nécessaire est déjà hérité et correct.

## 5. Appliquer et valider

Créez ou modifiez uniquement les fichiers complets et relus indiqués par le prompt 04.

Les chemins possibles sont notamment :

```text
corpus/romanus/<source>/sanctorale/<slug>.yaml
corpus/romanus/<source>/sanctorale/<mois>/<slug>.yaml
corpus/romanus/<source>/i18n/la/<slug>.yaml
corpus/romanus/<source>/i18n/fr_FR/<slug>.yaml
```

Respectez l'organisation réellement utilisée par la source. Certaines sources rangent le `sanctorale` par mois ; d'autres propres utilisent un répertoire `sanctorale/` plat. Ne déplacez pas un fichier uniquement pour harmoniser son chemin avec le mois.

Pour une source de conférence, conservez le cas général dans le fichier de conférence. Si une exception territoriale est réservée à un futur propre diocésain, ajoutez un commentaire YAML bref qui documente cette exception et son traitement futur. Ce commentaire est documentaire : il n'est pas interprété par la Forge et ne retire pas la célébration du calendrier d'un territoire.

Ne modifiez pas manuellement `feast_registry.lock` ou `variant_registry.lock`. Le premier sert de référence en lecture seule pour le rapprochement des slugs ; la Forge gère les FeastID lors de la validation. Ne créez pas de `composition.yaml` pour une source de conférence. Les identifiants sont gérés par la Forge.

Avant la compilation, exécutez séparément :

```bash
git diff --check
```

Puis :

```bash
git status --short
```

Créez le répertoire de sortie :

```bash
mkdir -p ~/Téléchargements/liturgical-calendar-work/mon-propre/artifacts
```

Compilez ensuite la cible concernée. Dans la commande suivante, remplacez `conferentiarum/galliae` par l'identifiant exact de votre cible. N'ajoutez pas le préfixe `corpus/romanus/` : l'option `-t` attend le chemin relatif à la racine du corpus du rite.

```bash
cargo run -p liturgical-calendar-forge --bin kal-forge -- \
    -r romanus \
    -t conferentiarum/galliae \
    -c ./corpus \
    -o ~/Téléchargements/liturgical-calendar-work/mon-propre/artifacts \
    --emit all
```

Si plusieurs cibles doivent être compilées ensemble, l'option `-t` peut être répétée avec chaque identifiant exact.

Si la compilation échoue, lisez le premier message d'erreur, corrigez la donnée concernée puis relancez la commande. Une erreur sur un ancien placeholder ou sur une autre célébration ne prouve pas automatiquement que le nouveau fichier est fautif ; vérifiez le chemin et le fichier indiqués par la Forge.

Examinez ensuite les modifications :

```bash
git status --short
git diff --stat
git diff -- corpus/romanus
```

La réussite de la Forge valide la cohérence structurelle et les contraintes couvertes par la compilation. Elle ne remplace pas la relecture liturgique et linguistique.

### Deux erreurs de terminal fréquentes

- Les anciens inventaires globaux `feast-inventory.txt` et `i18n-inventory.txt` ne sont plus nécessaires : `corpus/romanus/feast_registry.lock` fournit déjà le registre complet des slugs. N'utilisez `find` que pour retrouver les fichiers réels d'un slug précis.
- `Permission non accordée` avec un chemin tel que `/feast-inventory.txt` signifie généralement que le chemin de sortie a été développé comme un chemin absolu à la racine. Cela arrive notamment lorsqu'une variable de répertoire vide a été utilisée. Les commandes de ce guide utilisent des chemins directs pour éviter ce problème.
- Une erreur de commande mentionnant des arguments inattendus peut indiquer que deux commandes ont été collées bout à bout. Copiez un bloc de commande à la fois et attendez le retour de l'invite du terminal avant de passer au bloc suivant.

## 6. Gérer les imperfections sans alourdir le pipeline

Le bon usage n'est pas de recommencer toutes les phases pour chaque détail.

- **Erreur isolée dans une entrée** : corrigez-la directement ou demandez au LLM de corriger uniquement l'entrée concernée.
- **Petit doute de traduction ou de translittération** : conservez une proposition marquée à relire et faites-la vérifier par le rédacteur compétent.
- **Correspondance probable** : réutilisez-la provisoirement si elle est convaincante, mais vérifiez le contenu YAML avant de conclure qu'aucune modification n'est nécessaire.
- **Fichier existant incomplet** : traitez-le comme un placeholder, pas comme une preuve de temporalité ou de données liturgiques validées.
- **Erreur de structure, entrée oubliée ou décalage de dates** : revenez à la phase qui a produit le relevé concerné.
- **Décision liturgique inconnue** : laissez-la visible. N'inventez pas une valeur uniquement pour obtenir un YAML complet.

Le but est d'obtenir une première contribution exploitable avec un minimum de manipulations. Les investigations approfondies et les corrections de fond peuvent être traitées ensuite, selon les points de friction réellement importants.
