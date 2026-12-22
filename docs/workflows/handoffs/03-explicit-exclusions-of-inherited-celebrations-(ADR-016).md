# Mission — Implémenter les exclusions explicites de célébrations héritées (ADR-016)

## 1. Contexte et prérequis

Dépôt : `scriptura/liturgical-calendar`.

Vous travaillez sur le checkout présent dans cette session. Commencez par relever :

- le `HEAD` ;
- l'état de l'arbre Git ;
- le toolchain Rust actif ;
- l'état réel du code, du corpus et de la documentation concernés.

Ne présumez pas que le dépôt correspond à une ancienne version connue. Le checkout courant est la source de vérité.

Cette mission intervient après deux décisions préparatoires :

1. `composition.yaml` devient obligatoire pour toutes les sources non générales : `conferentiarum/`, `dioecesana/` et `alia/`. Seul `generale/` en est dispensé.
2. ADR-016 a été adopté. Le document normatif doit être présent ici :

   `docs/architecture/adr/ADR-016-composition-exclusions.md`

**Préconditions à vérifier avant toute modification :**

- L'obligation de `composition.yaml` est bien implémentée et documentée.
- Toutes les sources non générales du corpus possèdent leur fichier.
- `exclude` n'est pas déjà implémenté sous une autre forme.
- ADR-016 est présent et contient la décision adoptée.

Si une précondition manque, ne fusionnez pas silencieusement les chantiers. Décrivez précisément le blocage avant de commencer l'implémentation.

Attention : une refonte de l'identité des célébrations vient d'être effectué peu avant votre session présente, notamment la suppression de `category`, puis de `Rank`. Le checkout peut donc différer des anciens ADR et du code historique. Ne restaurez aucune structure abandonnée.

## 2. Décision architecturale

ADR-016 introduit une capacité d'exclusion explicite dans `composition.yaml`.

Une source peut retirer de sa composition une ou plusieurs célébrations héritées des sources moins spécifiques.

Syntaxe retenue :

```yaml
version: 1

history:
  - from: 1969
    exclude:
      - cornelii_et_cypriani
```

`exclude` est une liste de slugs, facultative dans chaque entrée de `history`.

L'exclusion est :

- locale à une source et à sa composition ;
- limitée à la période de l'entrée `history` ;
- appliquée aux célébrations présentes dans le résultat hérité des sources moins spécifiques ;
- sans effet sur les autres cibles ;
- sans effet sur l'univers global d'identité des célébrations.

Elle ne constitue ni une suppression globale, ni un tombstone d'identité, ni un renommage.

## 3. Sémantique obligatoire

### 3.1 Ordre d'application

Pour une cible et une année données, la chaîne de composition est ordonnée de la source la moins spécifique vers la plus spécifique.

À chaque étape, pour une source donnée :

1. déterminer les exclusions actives dans son `composition.yaml` pour l'année ;
2. vérifier que chaque slug exclu est présent dans le résultat hérité des sources moins spécifiques ;
3. retirer ces slugs du résultat effectif hérité ;
4. intégrer ensuite les déclarations de célébrations propres à la source, selon les règles normales de fusion.

L'exclusion agit donc au niveau de la composition, avant la fusion effective des célébrations de la source concernée.

La source `generale` demeure la base de la chaîne. Une source `conferentiarum/` reste directement rattachée au général et ne peut pas déclarer `include`. Son `composition.yaml` peut toutefois porter des exclusions.

Pour `dioecesana/` et `alia/`, les exclusions s'appliquent au résultat hérité de toute la chaîne amont, inclusions transitives comprises.

### 3.2 Portée temporelle

L'exclusion est évaluée année par année, avec les bornes habituelles de `history`.

Si une exclusion est active à partir de 2025 et prend fin en 2030, la célébration héritée est absente de 2025 à 2030 inclus, puis redevient héritée à partir de 2031, sauf autre exclusion applicable.

Respecter les règles existantes de segmentation temporelle et d'époques. Ne pas introduire une granularité plus fine que l'année.

### 3.3 Exclusion orpheline

Pour chaque année où une exclusion est active, le slug doit exister dans le résultat des sources moins spécifiques juste avant l'application de cette exclusion.

Si ce n'est pas le cas, la compilation échoue avec une erreur typée et contextualisée.

Ne pas ignorer silencieusement une exclusion sans effet.

Le diagnostic doit permettre d'identifier au minimum :

- la cible ;
- la source qui porte l'exclusion ;
- le slug concerné ;
- l'année ou la période concernée.

### 3.4 Contradiction locale

Une source ne peut pas exclure et déclarer simultanément le même slug pour une même année.

Cette contradiction doit être détectée sur les intervalles réellement actifs, et non par une simple comparaison globale des noms de fichiers.

Une déclaration locale avec un `history` actif ne peut donc pas coexister avec l'exclusion de ce slug sur la même période.

Une déclaration locale sans `history` ne réintroduit pas un slug exclu : elle ne fait que compléter une célébration déjà présente dans le résultat hérité.

Une source plus spécifique peut en revanche réintroduire explicitement un slug exclu par une source intermédiaire, en le déclarant elle-même avec un `history` actif.

Cette réintroduction est une nouvelle contribution explicite de cette source. Elle ne restaure pas automatiquement les données de la déclaration exclue.

### 3.5 Validation de la syntaxe

Respecter le schéma fermé du corpus :

- `exclude` est facultatif ;
- lorsqu'il est présent, sa valeur est une liste non vide ;
- chaque élément est un slug conforme à `[a-z][a-z0-9_]*` ;
- un slug ne peut apparaître qu'une fois dans une même liste ;
- `exclude: []` est invalide ;
- une valeur scalaire, `null` ou une liste de types incorrects est invalide ;
- les bornes temporelles suivent les règles générales de `history`.

Aucun alias ou mécanisme implicite ne doit être ajouté.

### 3.6 Identité globale et registres

Les exclusions ne changent jamais l'univers global d'identité.

Un slug exclu d'une cible :

- demeure présent dans les sources qui le déclarent ;
- conserve son identité globale ;
- reste disponible pour les autres cibles ;
- ne devient pas un tombstone ;
- n'entraîne aucune réattribution d'identifiant.

Les célébrations locales qui remplacent une célébration collective possèdent leurs propres slugs et leurs propres identités.

Ne modifiez pas l'algorithme d'identité ni les registres pour réaliser cette fonctionnalité. Respectez leur état actuel dans le checkout, sans réintroduire les anciens compartiments `category` ou `Rank`, leur suppression est déjà effective.

### 3.7 Résolution i18n

La résolution i18n doit intervenir sur les célébrations effectivement présentes dans la cible après application des exclusions.

Les dictionnaires d'une célébration exclue peuvent rester présents dans les sources héritées : ils restent nécessaires aux autres cibles qui conservent cette célébration.

Pour la cible qui l'exclut :

- ses dictionnaires ne produisent aucun enregistrement dans le `.lits` ;
- ils ne sont pas soumis à une exigence de complétude i18n pour cette cible ;
- leur présence ne provoque pas une erreur de slug absent du registre effectif, simplement parce que la célébration a été exclue ;
- les validations i18n ordinaires continuent de s'appliquer aux célébrations effectivement présentes.

Ne masquez pas les erreurs indépendantes de la fonctionnalité d'exclusion.

## 4. Architecture d'implémentation

L'objectif est de compléter le pipeline de composition existant, pas de créer un second mécanisme de sélection des célébrations.

Respecter les invariants suivants :

- La chaîne de composition reste la source de l'ordre d'application.
- L'exclusion est traitée au niveau de la source qui la déclare.
- La fusion par champ des célébrations reste inchangée.
- Une absence de champ dans une célébration signifie toujours héritage.
- La sélection des célébrations effectives précède la projection i18n.
- L'identité globale est indépendante de la présence dans une cible.
- Les `.kald` et `.lits` résultent toujours de la même composition.

Privilégier la transformation déterministe des structures déjà employées par la Forge.

Pas de registre global de suppressions, de tombstones supplémentaires, de couche générique de filtres ou de nouvelle abstraction inutile.

Ne modifiez pas le Core : cette fonctionnalité relève exclusivement de la compilation.

Aucun changement des formats binaires, des ABI ou des API publiques ne doit être nécessaire.

## 5. Tests requis

Les tests doivent démontrer la sémantique, pas seulement la désérialisation YAML.

### A. Exclusion élémentaire

Une source générale introduit un slug ; une source spécifique l'exclut.

Vérifier que :

- la célébration appartient au registre effectif de la cible générale ;
- elle est absente du registre effectif de la cible spécifique ;
- elle n'apparaît pas dans les occurrences calendaires de cette dernière ;
- les autres célébrations héritées restent présentes.

### B. Indépendance entre cibles

L'exclusion d'une cible ne modifie pas une autre cible partageant la même source générale.

Vérifier les deux résultats avec les mêmes données d'entrée.

### C. Limites temporelles

Tester une exclusion avec plusieurs périodes :

- avant son activation : célébration héritée présente ;
- pendant sa période : célébration absente ;
- après sa période : célébration héritée à nouveau présente.

Vérifier les bornes inclusives et la segmentation.

### D. Exclusion orpheline

Tester au minimum :

- slug inconnu du corpus ;
- slug connu globalement, mais absent de la chaîne héritée de cette cible ;
- slug présent dans une source, mais sans contribution effective pendant l'année considérée.

La compilation doit produire l'erreur attendue, sans sortie partielle.

### E. Contradiction locale

Tester une source qui exclut un slug tout en le déclarant elle-même sur une période qui chevauche l'exclusion : erreur.

Tester des périodes non chevauchantes : elles ne doivent pas être rejetées à tort.

Tester une déclaration locale sans `history` : elle ne doit pas annuler l'exclusion.

### F. Réintroduction plus spécifique

Une source intermédiaire exclut un slug hérité.

Une source plus spécifique le déclare explicitement avec un `history` actif.

Vérifier qu'il est absent au niveau intermédiaire et réintroduit dans la cible finale.

Vérifier également qu'une source plus spécifique sans déclaration introductrice ne le réintroduit pas.

### G. Validation YAML

Couvrir :

- liste vide ;
- slug dupliqué ;
- forme scalaire ;
- valeur `null` ;
- slug syntaxiquement invalide ;
- clé inconnue ;
- bornes temporelles invalides.

### H. i18n et artefacts

Une célébration héritée est exclue, alors que ses dictionnaires i18n restent présents dans les sources.

Vérifier :

- absence d'erreur provoquée par ces dictionnaires pour la cible qui exclut ;
- absence du libellé dans le `.lits` de cette cible ;
- présence du libellé dans le `.lits` d'une autre cible qui conserve la célébration ;
- conformité de l'appariement `.kald` / `.lits`.

### I. Identité

Vérifier que l'exclusion n'altère pas l'identité globale ni les réservations existantes.

Ne pas figer les tests sur l'ancien layout numérique de FeastID : utiliser les invariants d'identité effectivement présents dans le checkout.

### J. Non-régression

Les cibles existantes sans `exclude` doivent produire les mêmes résultats qu'avant, à entrées constantes.

Les règles actuelles de composition, `include`, fusion, transferts, résolution des dates et matérialisation restent inchangées.

Ne pas modifier les données réelles d'`africae_septentrionalis` pour exercer la fonctionnalité. Utiliser des fixtures synthétiques isolées ; le propriétaire du corpus décidera ensuite de l'introduction effective des exclusions dans les YAML réels.

## 6. Documentation à réaligner

La documentation fait partie intégrante de cette mission. Ne vous limitez pas à ajouter la nouvelle clé au contrat YAML.

### A. ADR-016

Relire `docs/architecture/adr/ADR-016-composition-exclusions.md`.

- Le document accepté est normatif.
- Ne pas réécrire sa décision pour la faire correspondre à une implémentation plus simple.
- Si une contradiction réelle avec le code ou le modèle existant apparaît, la signaler et proposer un arbitrage ; ne pas changer silencieusement l'ADR.
- Mettre à jour uniquement les références ou précisions éditoriales nécessaires à la cohérence du dépôt.
- Conserver son statut de décision acceptée.

### B. `docs/contracts/liturgical-scheme.md`

Mettre à jour le contrat YAML pour que la syntaxe et la sémantique implémentées soient normatives.

Au minimum :

**§2 — `composition.yaml`**
- documenter `history[].exclude` dans la table des clés ;
- ajouter un exemple de syntaxe ;
- préciser que `exclude` est facultatif, mais non vide lorsqu'il est présent ;
- documenter les règles de validation des slugs et doublons ;
- documenter son application temporelle et son ordre d'application ;
- préciser que `include` reste interdit dans `conferentiarum/`.

**§5 — Fusion et héritage**
- distinguer l'absence d'un champ de célébration, qui signifie toujours héritage, de l'exclusion explicite au niveau composition ;
- décrire comment l'exclusion modifie l'ensemble effectif avant la fusion des déclarations de la source ;
- préciser les règles de réintroduction et de contradiction locale ;
- préciser que l'exclusion n'est pas une suppression d'identité globale.

**§8 — Dictionnaires i18n**
- préciser que la résolution porte sur le registre effectif après exclusions ;
- préciser le traitement des dictionnaires hérités dont le slug est exclu de la cible.

**§9 — Liste de contrôle**
- ajouter la vérification des exclusions dans `composition.yaml`.

**§10 — Limites et sujets futurs**
- supprimer toute affirmation devenue fausse selon laquelle aucune exclusion locale n'existe ;
- conserver la distinction entre exclusion de composition et suppression globale/tombstone, qui n'est pas prise en charge.

Ne pas réécrire les sections étrangères à cette fonctionnalité.

### C. `docs/architecture/adr/ADR-013-source-composition.md`

Relire ADR-013 et le réaligner avec ADR-016.

En particulier, sa formulation actuelle indique qu'aucune composition ne retire de célébration. Cette affirmation doit être nuancée :

- l'absence d'une déclaration ou d'un champ continue de signifier héritage ;
- une exclusion explicite au niveau de la composition peut retirer localement une célébration héritée du registre effectif d'une cible ;
- cette opération ne supprime pas l'identité globale ni la déclaration d'origine ;
- la composition reste annuelle et ordonnée.

Documenter la relation entre les deux décisions par un renvoi vers ADR-016.

Ne pas recopier dans ADR-013 tout le détail de la syntaxe ou des validations, qui relève du contrat YAML et d'ADR-016.

Vérifier également que les passages sur `conferentiarum/` ne supposent plus l'absence de `composition.yaml`. Le rattachement direct au général et l'interdiction d'`include` restent valables.

### D. `docs/architecture/README.md`

C'est le README architectural de navigation : il ne doit pas devenir un document de spécification.

Mettre à jour les éléments suivants :

1. **Invariants transverses** : ajouter l'invariant selon lequel une célébration héritée peut être exclue explicitement d'une cible sans que son identité globale soit modifiée ; référencer ADR-013, ADR-016 et ADR-014.
2. **Parcours de lecture** : placer ADR-016 dans le parcours du modèle d'ensemble/composition, à proximité d'ADR-013 et ADR-014.
3. **Table des ADR actifs** : ajouter ADR-016 avec son titre et sa décision principale.
4. **Documents et autorité** : ne pas changer la hiérarchie documentaire ; le contrat YAML reste la référence normative de syntaxe et ADR-016 la décision architecturale.

Ne pas modifier inutilement le diagramme général de la Forge si le pipeline reste identique.

Ne pas transformer le README en résumé détaillé d'ADR-016.

### E. Cohérence documentaire générale

Rechercher les mentions de l'ancien invariant « aucune suppression » ou de l'absence de mécanisme d'exclusion, dans les seuls documents directement concernés.

Corriger les contradictions avérées, avec un renvoi vers ADR-016.

Ne pas entreprendre une campagne de réécriture documentaire globale. Ne pas créer de nouvel ADR pour cette même capacité.

## 7. Périmètre strict

Ne pas :

- modifier le Core ;
- modifier les formats `.kald` ou `.lits` ;
- modifier les ABI ou API publiques ;
- toucher aux règles d'identité, aux FeastID ou aux locks ;
- réintroduire `category` ou `Rank` ;
- modifier les données calendaires réelles du propre d'Afrique septentrionale ;
- ajouter des exclusions réelles dans le corpus ;
- modifier le traitement des vigiles ;
- réviser la taxonomie des sources ou la sémantique générale de `include` ;
- modifier la CI, la démonstration `www/` ou le processus de publication ;
- ajouter des migrations ou de la compatibilité avec des formats antérieurs ;
- ajouter des couches d'abstraction non justifiées.

Le chantier d'enrichissement des YAML d'`africae_septentrionalis` est parallèle. Préservez son contenu et ses changements non liés à cette tâche.

## 8. Vérifications

Toolchain de référence du dépôt : Rust 1.100.0.

Exécuter :

1. les tests unitaires de lecture et validation de `composition.yaml` ;
2. les tests d'intégration de composition et de fusion ;
3. les tests i18n ;
4. les tests de non-régression des cibles existantes ;
5. la suite complète disponible avec le toolchain requis ;
6. `cargo fmt --check` et les vérifications pertinentes ;
7. `git diff --check`.

Ne pas utiliser `--ignore-rust-version` comme substitut au toolchain de référence.

Ne pas masquer les codes de retour.

Si une vérification ne peut pas être exécutée, l'indiquer explicitement et distinguer ce qui est validé de ce qui ne l'est pas.

## 9. Livraison

Fournir :

1. un patch applicable au checkout initial ;
2. la liste exacte des fichiers modifiés ;
3. une description courte du flux d'application des exclusions dans la Forge ;
4. les erreurs typées ajoutées, le cas échéant ;
5. les tests ajoutés et leurs résultats ;
6. les changements documentaires effectués, fichier par fichier ;
7. les vérifications non exécutées et leurs raisons ;
8. les éventuels écarts entre ADR-016, le contrat et le comportement existant.

Aucun commit ni push.

Ne modifiez pas l'historique Git.
