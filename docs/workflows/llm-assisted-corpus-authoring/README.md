# Rédaction assistée du corpus avec un LLM

## Objectif

Ce workflow aide un rédacteur à transformer un document de calendrier propre en contributions YAML pour le corpus.

Il est volontairement simple et tolérant aux imperfections : le LLM prépare une première extraction, propose une analyse, rapproche les identités et génère des fichiers candidats. Le rédacteur relit, corrige les points utiles et valide avec la Forge.

**Le pipeline n'est pas un système de validation liturgique automatique.** Il n'a pas besoin de résoudre chaque ambiguïté pour être utile. Une correction manuelle ponctuelle est normale.

Les prompts sont indépendants du fournisseur de LLM. Aucune extension, API, MCP ou automatisation particulière n'est requise : il suffit de joindre les documents et de copier les résultats d'une étape vers la suivante.

## Ordre d'application

Appliquez les prompts dans cet ordre :

| Ordre | Prompt | Entrées | Résultat |
|---:|---|---|---|
| 1 | [`01-source-extraction.md`](01-source-extraction.md) | Document source | Relevé exhaustif des célébrations, avec provenance |
| 2 | [`02-liturgical-analysis.md`](02-liturgical-analysis.md) | Résultat 1 | Analyse et propositions liturgiques |
| 3 | [`03-corpus-reconciliation.md`](03-corpus-reconciliation.md) | Résultats 1 et 2 + inventaire du corpus | Slugs existants, nouveaux slugs candidats et différences |
| 4 | [`04-yaml-generation.md`](04-yaml-generation.md) | Résultats 1 à 3 + fichiers existants utiles + décisions humaines | Fichiers YAML candidats |

Chaque étape utilise le résultat précédent. Ne commencez pas par le prompt 4.

## 0. Préparer le travail

Effectuez les opérations depuis la racine du dépôt `liturgical-calendar`.

Vérifiez que vous êtes au bon endroit et que votre arbre de travail ne contient pas de modifications que vous pourriez confondre avec celles de cette contribution :

```bash
pwd
git status --short
```

Choisissez ensuite un identifiant simple pour le propre et créez un répertoire de travail **hors du corpus**. Remplacez `mon-propre` par un nom court :

```bash
WORKDIR="$HOME/liturgical-calendar-work/mon-propre"
mkdir -p "$WORKDIR"
printf 'Répertoire de travail : %s\n' "$WORKDIR"
```

Conservez dans ce répertoire les résultats intermédiaires :

```text
$WORKDIR/
├── source.pdf                  # ou autre document source, si vous le copiez ici
├── 01-extraction.md
├── 02-analysis.md
├── feast-inventory.txt
├── i18n-inventory.txt
├── existing-slugs.txt
├── existing-data.txt
├── 03-reconciliation.md
├── 04-yaml-generation.md
└── artifacts/                  # sortie de kal-forge
```

Les noms de fichiers sont des suggestions pratiques ; vous pouvez les adapter.

Avant de lancer les prompts, identifiez si possible :

- la source cible exacte, par exemple `conferentiarum/galliae` ;
- la langue du document source ;
- l'année à partir de laquelle le propre ou sa révision s'applique, si elle est connue ;
- les locales à produire, si d'autres langues que le latin et la langue source sont nécessaires.

Une date de publication ou de dernière mise à jour n'est pas une année d'effet.

## 1. Extraire le document source

Joignez le document original au LLM, puis joignez ou copiez le contenu de [`01-source-extraction.md`](01-source-extraction.md) et demandez-lui d'appliquer ce prompt.

Le document peut être un PDF, une page enregistrée, un document bureautique, un tableur ou du texte. Il n'est pas nécessaire de le convertir préalablement en tableau.

Enregistrez le résultat du LLM sous :

```text
$WORKDIR/01-extraction.md
```

Vérifiez principalement que le nombre d'entrées paraît cohérent et que les dates ou les lignes de tableaux n'ont pas été décalées. Ne corrigez pas encore toutes les incertitudes de fond.

## 2. Faire l'analyse liturgique

Joignez au même LLM :

- `01-extraction.md` ;
- [`02-liturgical-analysis.md`](02-liturgical-analysis.md) ;
- `docs/contracts/liturgical-scheme.md` si vous souhaitez fournir le contrat directement au modèle.

Demandez-lui d'appliquer le prompt 02 au relevé de phase 1.

Enregistrez le résultat sous :

```text
$WORKDIR/02-analysis.md
```

À ce stade, acceptez les propositions raisonnables. Retenez surtout les champs manifestement incorrects ou les inconnues qui empêchent la génération. Une entrée sans qualificatif explicite ne devient pas automatiquement un mémorial.

## 3. Rapprocher les entrées avec le corpus

### 3.1 Produire les inventaires

Les commandes suivantes produisent des listes de chemins, pas le contenu du corpus. Elles permettent au LLM de voir les noms de fichiers disponibles dans toutes les sources du rite :

```bash
find corpus/romanus \
    -type f \
    \( -path '*/temporale/*' -o -path '*/sanctorale/*' \) \
    \( -name '*.yaml' -o -name '*.yml' \) \
    -printf '%P\n' |
    sort > "$WORKDIR/feast-inventory.txt"

find corpus/romanus \
    -type f \
    -path '*/i18n/*/*.yaml' \
    -printf '%P\n' |
    sort > "$WORKDIR/i18n-inventory.txt"
```

Vérifiez rapidement les fichiers produits :

```bash
wc -l "$WORKDIR/feast-inventory.txt" "$WORKDIR/i18n-inventory.txt"
```

### 3.2 Premier rapprochement

Joignez au LLM :

- `01-extraction.md` ;
- `02-analysis.md` ;
- `feast-inventory.txt` ;
- `i18n-inventory.txt` ;
- [`03-corpus-reconciliation.md`](03-corpus-reconciliation.md) ;
- `docs/contracts/liturgical-scheme.md` et l'ADR-007 du dépôt, si disponibles.

Demandez-lui d'appliquer le prompt 03.

Il doit fournir une liste des slugs existants à réutiliser et une liste des nouveaux slugs proposés. Les correspondances basées uniquement sur un nom de fichier restent provisoires ; c'est acceptable à ce stade.

### 3.3 Fournir le contenu des identités existantes

Cette sous-étape est utile lorsqu'une ou plusieurs correspondances existantes ont été trouvées. Elle évite d'envoyer tout le corpus au LLM.

Créez `existing-slugs.txt` et copiez-y uniquement les slugs existants identifiés par la phase 3, un par ligne. Exemple :

```text
sanctissimi_nominis_iesu
pauli_miki_et_sociorum
aloisii_gonzaga
```

Puis exécutez :

```bash
while IFS= read -r slug; do
    [ -n "$slug" ] || continue
    find corpus/romanus \
        -type f \
        \( -path '*/temporale/*' -o -path '*/sanctorale/*' -o -path '*/i18n/*' \) \
        \( -name "$slug.yaml" -o -name "$slug.yml" \) \
        -exec sh -c 'for f do printf "\n===== %s =====\n" "$f"; cat "$f"; done' sh {} +
done < "$WORKDIR/existing-slugs.txt" > "$WORKDIR/existing-data.txt"
```

Le fichier rassemble les YAML de célébration et les dictionnaires i18n trouvés pour ces slugs, dans toutes les sources. Si aucun slug existant n'a été identifié, cette sous-étape peut être ignorée.

Joignez `existing-data.txt` au LLM et demandez-lui de compléter le rapprochement avec le même prompt 03. Enregistrez son résultat final sous :

```text
$WORKDIR/03-reconciliation.md
```

Il n'est pas nécessaire d'auditer toutes les compositions ou toutes les périodes du rite. Si le `composition.yaml` de la source cible est disponible et que l'héritage effectif est utile à la décision, vous pouvez également le joindre.

## 4. Générer les fichiers YAML candidats

Avant cette étape, le rédacteur ou le mainteneur doit fournir les décisions qui ne peuvent pas être déduites :

- la source cible exacte ;
- la `category` (0 à 3) de chaque nouvelle identité ;
- l'année d'effet si elle est connue ;
- les arbitrages indispensables sur la classe ou les données liturgiques lorsque les phases précédentes les ont laissés ouverts.

La `category` est un compartiment technique du FeastID, pas une classification liturgique. Le LLM ne doit pas la deviner.

Joignez au LLM :

- `01-extraction.md` ;
- `02-analysis.md` ;
- `03-reconciliation.md` ;
- `existing-data.txt` s'il existe ;
- `docs/contracts/liturgical-scheme.md` ;
- ADR-007 ;
- les décisions humaines prises.

Demandez-lui d'appliquer [`04-yaml-generation.md`](04-yaml-generation.md).

Enregistrez le résultat sous :

```text
$WORKDIR/04-yaml-generation.md
```

Le résultat est divisé entre fichiers prêts à copier après relecture, entrées à compléter et entrées sans contribution nécessaire. Ne copiez dans le corpus que les fichiers complets et relus.

**Ne laissez pas le champ `from` absent pour masquer une année d'effet inconnue : avec une seule entrée d'historique, son absence signifie 1969.** Une année d'effet inconnue doit rester une décision visible.

## 5. Appliquer et valider

Créez ou modifiez les fichiers indiqués par le prompt 04, dans la source cible exacte. Les chemins attendus sont généralement :

```text
corpus/romanus/<source>/sanctorale/<mois>/<slug>.yaml
corpus/romanus/<source>/i18n/la/<slug>.yaml
corpus/romanus/<source>/i18n/fr_FR/<slug>.yaml
```

Adaptez les chemins aux répertoires réellement utilisés par le corpus. Le dossier mensuel est une organisation documentaire ; la date effective est déclarée dans `history`.

Ne modifiez pas manuellement `feast_registry.lock` ou `variant_registry.lock`. Ne créez pas de `composition.yaml` à partir d'une supposition. Les identifiants sont gérés par Forge.

Avant compilation :

```bash
git diff --check
git status --short
```

Puis compilez la cible concernée. Remplacez la valeur de `TARGET_SOURCE` par l'identifiant exact de la cible :

```bash
TARGET_SOURCE='conferentiarum/galliae' # À adapter
mkdir -p "$WORKDIR/artifacts"

cargo run -p liturgical-calendar-forge --bin kal-forge -- \
    -r romanus \
    -t "$TARGET_SOURCE" \
    -c ./corpus \
    -o "$WORKDIR/artifacts" \
    --emit all
```

Si la compilation échoue, corrigez les fichiers concernés puis relancez-la. Examinez ensuite les modifications, notamment celles des fichiers `.lock` :

```bash
git status --short
git diff --stat
git diff -- corpus/romanus
```

La réussite de Forge valide la cohérence structurelle et les contraintes couvertes par la compilation. Elle ne remplace pas la relecture liturgique et linguistique.

## 6. Gérer les imperfections sans alourdir le pipeline

Le bon usage n'est pas de recommencer toutes les phases pour chaque détail.

- **Erreur isolée dans une entrée** : corrigez-la directement ou demandez au LLM de corriger uniquement l'entrée concernée.
- **Petit doute de traduction ou de translittération** : conservez une proposition marquée à relire et faites-la vérifier par le rédacteur compétent.
- **Correspondance probable** : réutilisez-la provisoirement si elle est convaincante, en conservant la réserve dans le compte rendu.
- **Erreur de structure, entrée oubliée ou décalage de dates** : revenez à la phase qui a produit le relevé concerné.
- **Décision liturgique inconnue** : laissez-la visible. N'inventez pas une valeur uniquement pour obtenir un YAML complet.

Le but est d'obtenir une première contribution exploitable avec un minimum de manipulations. Les investigations approfondies et les corrections de fond peuvent être traitées ensuite, selon les points de friction réellement importants.
