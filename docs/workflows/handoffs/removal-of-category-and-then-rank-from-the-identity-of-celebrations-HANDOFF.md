# Handoff — Suppression de `category` puis de `Rank` dans l'identité des célébrations

## Contexte et objectif

Dépôt : `scriptura/liturgical-calendar`.

Nous poursuivons la simplification du mécanisme d'identité globale des célébrations (`FeastID`).

Deux éléments artificiels doivent disparaître complètement :

1. Le champ YAML `category`, qui sert actuellement à partitionner l'allocation des `FeastID`.
2. Le mécanisme `Rank`, qui constitue la seconde partition artificielle de ces identifiants.

Le travail sera conduit en **deux passes distinctes**, avec audit et validation entre les deux :

- **Passe 1 :** supprimer intégralement `category`, tout en conservant provisoirement `Rank`.
- **Passe 2 :** supprimer intégralement `Rank`, pour aboutir à un `FeastID` global, opaque et sans signification autre que l'identification.

Il s'agit d'une opération de simplification en phase R&D. **Aucune compatibilité avec les versions précédentes n'est requise.** Il n'est pas nécessaire de préserver les anciennes valeurs numériques des `FeastID`, ni les anciennes associations `slug → FeastID` du fichier `feast_registry.lock`.

### Invariant fondamental : comportement liturgique, pas identité numérique

La seule préservation recherchée concerne le comportement liturgique du moteur.

Les valeurs numériques des `FeastID` peuvent changer librement. Le `feast_registry.lock` doit être reconstruit selon le nouvel allocateur ; il ne faut pas concevoir les transformations pour préserver les anciennes associations numériques.

Les fichiers `.kald` et `.lits` seront donc régénérés. Leurs contenus binaires peuvent naturellement changer, notamment parce que les références numériques aux célébrations changeront.

**Aucune comparaison octet pour octet des anciens et nouveaux artefacts n'est attendue ou recherchée.**

Pour vérifier la préservation du comportement, les résultats devront être comparés au niveau sémantique : célébrations identifiées par leur `slug`, propriétés liturgiques, résolution des conflits et résultats calendaires. Les comparaisons ne devront pas supposer que deux exécutions attribuent le même nombre à une célébration.

---

## Contraintes impératives

- Ne pas introduire de compatibilité avec les anciennes versions.
- Ne pas conserver les anciens `FeastID` dans le but de stabiliser les artefacts binaires.
- Ne pas conserver les anciennes associations numériques du `feast_registry.lock` par principe.
- Reconstruire le registre selon la stratégie d'allocation correspondant à chaque étape.
- Ne pas chercher à obtenir des fichiers `.kald` ou `.lits` identiques aux anciens.
- Ne pas modifier `class`.
- Ne pas modifier `precedence`.
- Ne pas modifier la logique de spécificité des sources ou de résolution liturgique, sauf nécessité démontrée par les suppressions demandées.
- Ne pas modifier `variant_registry.lock` ni son mécanisme.
- Ne pas confondre le champ YAML `category` avec la taxonomie des sources du corpus (`generale`, `conferentiarum`, `dioecesana`, `alia`).
- Ne pas introduire de nouvelle abstraction générique ou de mécanisme de compatibilité.
- Ne pas entreprendre de refactorisation hors périmètre.

Le dépôt et les contrats actuellement présents sont la source de vérité. Ne pas réintroduire d'anciens modèles ou de décisions abandonnées.

## Phase 0 — Audit préalable obligatoire (aucune modification)

Commencer par identifier précisément l'état du dépôt :

- branche et commit `HEAD` ;
- état du working tree ;
- version effective de Rust ;
- présence et état des artefacts et des fichiers de lock concernés.

Ne modifier aucun fichier pendant cette phase. Ne produire aucun patch.

### A. Audit de `category`

Recenser toutes les utilisations de `category` relatives à l'identité des célébrations :

- schéma YAML et désérialisation ;
- `IdentityProbe` et structures associées ;
- validation des valeurs ;
- résolution des identités ;
- allocation des `FeastID` ;
- lecture et écriture du `feast_registry.lock` ;
- erreurs et diagnostics ;
- corpus YAML ;
- tests et fixtures ;
- contrat `docs/contracts/liturgical-scheme.md` ;
- ADR-014 et autres documentations pertinentes ;
- éventuels consommateurs du format `.kald` ou des bindings.

Séparer explicitement ce qui relève du champ YAML `category` de tout usage homonyme sans rapport.

### B. Audit de `Rank`

Recenser toutes les utilisations de `Rank` et de ses mécanismes techniques :

- `rank_bits` ;
- `source_rank` ;
- calcul du rang d'une célébration à partir de ses sources introductrices ;
- disposition des bits dans `FeastID` ;
- allocation et validation des identifiants ;
- registres et tombstones ;
- éventuels consommateurs binaires ou applicatifs ;
- tests, fixtures, contrats et ADR.

Distinguer soigneusement le `Rank` technique de tout autre concept de rang ou de priorité présent dans le moteur.

### C. Audit des consommateurs et des invariants

Vérifier que les consommateurs internes du `FeastID` le traitent comme une identité opaque.

En particulier, rechercher toute utilisation de sa valeur numérique pour :

- ordonner des célébrations ;
- arbitrer des conflits ;
- départager des candidats ;
- déterminer une priorité ;
- classifier une célébration ;
- déduire une appartenance à une source.

La valeur numérique ne doit pas conserver de signification liturgique ou de priorité implicite.

Examiner également le format `.kald`, les bindings WASM/FFI et les autres consommateurs du moteur :

- largeur du champ ;
- offsets ;
- sérialisation et désérialisation ;
- validations ;
- hypothèses éventuellement faites sur les bits de `FeastID`.

L'objectif est de savoir si la suppression des partitions modifie uniquement les valeurs attribuées ou si elle impose une modification structurelle du format.

### D. Stratégie de reconstruction du registre

Proposer une stratégie explicite de reconstruction de `feast_registry.lock`.

Le principe est fixé : **les anciennes valeurs numériques ne sont pas à préserver**.

La nouvelle allocation devra être :

- déterministe ;
- globale à l'ensemble des célébrations du rite ;
- indépendante de l'ordre de parcours des fichiers YAML et de l'ordre des cibles demandées ;
- sans collision entre les identifiants actifs et les identifiants réservés ;
- stable une fois le nouveau registre établi.

Identifier également le traitement approprié des tombstones lors de la reconstruction initiale. Ne pas reconduire silencieusement les anciennes valeurs numériques. Si leur conservation sous forme de slugs retirés est encore utile, proposer une réattribution de leurs identifiants selon le nouveau mécanisme ; sinon, expliquer pourquoi une remise à zéro complète du registre est cohérente dans le cadre de cette nouvelle base d'identité.

Ne pas modifier `variant_registry.lock` : il s'agit d'un mécanisme distinct, hors périmètre.

### E. Rapport attendu

Fournir un rapport structuré présentant :

1. le périmètre complet de `category` ;
2. le périmètre complet de `Rank` ;
3. les consommateurs qui supposent éventuellement une signification numérique de `FeastID` ;
4. les fichiers et structures à modifier pour chaque passe ;
5. la stratégie de reconstruction du registre ;
6. les conséquences sur le format binaire, en distinguant modification de valeur et modification de structure ;
7. les tests nécessaires pour démontrer la préservation du comportement liturgique ;
8. les éventuels risques ou ambiguïtés restant à arbitrer.

**S'arrêter après ce rapport. Aucun patch ne doit être préparé à ce stade.**

---

## Passe 1 — Suppression complète de `category`

Cette passe sera demandée séparément après examen et validation de l'audit.

### Objectif

Supprimer toute trace du champ YAML `category` et de son rôle dans l'identité des célébrations.

`Rank` reste temporairement en place.

### Modèle intermédiaire attendu

Le modèle transitoire de `FeastID` devient :

`[Rank: 2 bits | Sequence: 14 bits]`

Contraintes :

- rangs actuellement admis : `0..=2` ;
- rang `3` réservé ;
- séquence non nulle ;
- séquence maximale : `16383`.

Cette disposition est un mécanisme intermédiaire, pas une architecture définitive.

Les nouveaux identifiants doivent être attribués selon une reconstruction déterministe du registre. Il n'est pas demandé de reproduire les identifiants précédents.

### Travaux attendus

Supprimer notamment :

- le champ `category` des YAML de célébration ;
- sa désérialisation et ses validations ;
- les champs et paramètres techniques qui ne servent qu'à le transporter ;
- les contrôles de cohérence de catégorie entre sources ;
- les partitions d'allocation liées à la catégorie ;
- les erreurs spécifiques devenues inutiles ;
- les tests et fixtures associés ;
- les références documentaires à cette notion.

Mettre à jour :

- le nouvel allocateur intermédiaire ;
- `feast_registry.lock`, reconstruit selon cette nouvelle allocation ;
- les tests de l'identité globale ;
- le contrat YAML ;
- ADR-014 et les documents réellement concernés ;
- les exemples du corpus.

Ne pas toucher à `class`, `precedence`, à la spécificité des sources ou à la résolution liturgique.

### Validation de la passe 1

Démontrer que :

- tous les YAML du corpus respectent le nouveau contrat ;
- chaque slug conserve une identité globale unique dans le registre reconstruit ;
- l'allocation est déterministe ;
- les identifiants sont valides selon le modèle intermédiaire ;
- les résultats liturgiques sont équivalents à ceux de la base initiale, en comparant les célébrations par `slug` et leurs propriétés, et non par leur ancien `FeastID` ;
- aucune logique de résolution ne dépend de la valeur numérique de l'identifiant.

Régénérer les artefacts `.kald` et `.lits` à partir du nouveau registre. Leur différence binaire par rapport aux anciens artefacts est attendue et ne constitue pas un échec.

Livrer un patch séparé, sans commit ni push. Attendre la validation de cette passe avant de commencer la suivante.

---

## Passe 2 — Suppression complète de `Rank`

Cette passe sera demandée séparément après application et validation de la passe 1.

### Objectif

Supprimer toutes les notions de rang utilisées uniquement pour partitionner l'identité des célébrations.

Le `FeastID` final devient un identifiant numérique global, opaque et non nul :

`FeastID = u16`, valeurs admises `1..=65535`.

Il ne doit plus encoder :

- un rang de source ;
- une catégorie ;
- une priorité ;
- une propriété liturgique quelconque.

### Travaux attendus

Supprimer notamment :

- `rank_bits` ;
- `source_rank` ;
- le calcul du rang depuis les sources introductrices ;
- les partitions d'allocation par rang ;
- les validations et erreurs associées ;
- les branches de code et commentaires propres à ce mécanisme ;
- les tests et fixtures devenus obsolètes ;
- les explications correspondantes dans les ADR et le contrat.

Reconstruire une nouvelle fois `feast_registry.lock` selon le modèle final.

L'allocateur final doit affecter des identifiants globaux uniques, non nuls, de manière déterministe. Une allocation initiale ordonnée par `slug` est une solution simple à privilégier, sous réserve de l'audit et des invariants du registre.

Le lock devient ensuite la source de stabilité des identifiants entre les compilations suivantes. Les tombstones futurs devront rester réservés conformément au contrat du registre, sans que leur numéro encode une quelconque sémantique.

Ne pas toucher à `variant_registry.lock`.

### Validation de la passe 2

Démontrer que :

- tous les `FeastID` sont dans `1..=65535` ;
- les identifiants actifs et réservés ne présentent aucune collision ;
- une célébration ne possède qu'un seul identifiant global ;
- l'allocation est déterministe et indépendante de l'ordre de parcours ;
- les consommateurs traitent l'identifiant comme une valeur opaque ;
- aucune résolution, priorité ou propriété liturgique ne dépend de sa valeur ;
- les résultats liturgiques demeurent équivalents à ceux de la base initiale, après normalisation des identités par `slug`.

Régénérer les artefacts `.kald` et `.lits`.

Ne pas chercher à obtenir une identité binaire avec les artefacts précédents. Déterminer le besoin éventuel d'une évolution de version du format uniquement à partir d'une modification réelle de son contrat structurel ou sémantique, et non dans le but de préserver artificiellement les anciens artefacts.

Livrer un patch séparé, sans commit ni push.

---

## Validation générale commune aux deux passes

La préservation recherchée est celle du comportement du calendrier, pas celle des représentations numériques.

Les tests de non-régression devront notamment couvrir :

- les célébrations fixes et mobiles ;
- les occurrences principales et secondaires ;
- les transferts ;
- les collisions et arbitrages ;
- `class` et `precedence` ;
- la spécificité générale, conférence et diocèse ;
- les propriétés liturgiques et les périodes ;
- les résultats calendaires sur plusieurs années représentatives et sur les cas limites déjà couverts par le projet.

Lorsqu'une comparaison entre ancien et nouveau moteur est pertinente, normaliser les identités par `slug`. Ne pas comparer les valeurs numériques des `FeastID` comme critère de réussite.

Exécuter, avec la toolchain exacte du dépôt (`Rust 1.100.0`) :

- `cargo fmt --check`
- `cargo test --workspace`
- `cargo clippy --workspace --all-targets -- -D warnings`
- `cargo build --workspace`

Exécuter également les contrôles pertinents du projet sur les artefacts, les bindings et les cibles prises en charge.

Si la toolchain exacte n'est pas disponible dans l'environnement de travail, le signaler explicitement. Un contrôle effectué avec une autre version de Rust ne doit pas être présenté comme équivalent.

### Livraison

Pour chacune des deux passes :

- un patch isolé ;
- une liste précise des fichiers modifiés ;
- les décisions techniques et invariants appliqués ;
- les commandes réellement exécutées et leurs résultats ;
- les contrôles non exécutés et leurs raisons ;
- aucune modification hors périmètre ;
- aucun commit ;
- aucun push.

Ne commencer la passe suivante qu'après validation explicite de la précédente.
