# Mission — Rendre `composition.yaml` obligatoire pour toutes les sources non générales

## Dépôt et contexte

Dépôt : `scriptura/liturgical-calendar`.

Vous travaillez sur le checkout présent dans cette session. Commencez par relever le `HEAD`, l'état de l'arbre et le toolchain actif. N'imposez pas un ancien commit comme baseline : le checkout courant est la source de vérité.

Le projet est un moteur de calendrier liturgique romain, Rust AOT, alimenté par un corpus YAML. La composition des sources détermine les contributions au calendrier effectif d'une cible et d'une année.

## Décision

Nous revenons sur l'optionalité de `composition.yaml` pour les sources `conferentiarum/`.

Désormais, **toute source non générale doit posséder son propre `composition.yaml`** :

- `conferentiarum/<source>/`
- `dioecesana/<source>/`
- `alia/<source>/`

Seul `generale/` reste dispensé de ce fichier : il constitue la base implicite de toutes les compositions.

L'obligation porte sur toutes les sources découvertes dans le corpus, pas seulement celles atteignables depuis la cible compilée. Une source ne doit pas pouvoir rester dans un état incomplet au seul motif qu'aucune cible ne l'inclut actuellement.

## Objectifs

1. Auditer toutes les sources présentes dans `corpus/romanus/`.
2. Inventorier celles qui ne possèdent pas de `composition.yaml`.
3. Rendre l'absence de ce fichier explicitement invalide pour toute source non générale.
4. Supprimer le comportement implicite qui rendait une source `conferentiarum/` applicable de 1969 à 2399 en l'absence de fichier.
5. Mettre à jour le contrat YAML et les tests.
6. Préserver les comportements calendaires existants des sources déjà valides.

## Préservation sémantique du corpus

Pour les sources `conferentiarum/` qui ne possèdaient auparavant aucun `composition.yaml`, le comportement implicite actuel est une applicabilité de 1969 à 2399.

Pour préserver exactement ce comportement, leur fichier explicite doit exprimer cette période, par exemple :

```yaml
version: 1

history:
  - from: 1969
```

Pour les éventuelles sources `dioecesana/` ou `alia/` sans fichier, examinez leur état réel et leurs règles actuelles avant d'agir. N'inventez pas une période d'applicabilité pour une source dont le comportement antérieur n'est pas déterminable. Signalez tout cas qui ne peut être régularisé sans arbitrage humain. Normalement vous ne devriez pas trouver de sources sans `composition.yaml` car l'utilisateur a anticipé la présente implémentation en généralisant l'emploi de `composition.yaml` partout.

Aucun `include` ne doit être ajouté : cette clé reste interdite pour les sources `conferentiarum/`.

Nota Bene : `conferentiarum/africae_septentrionalis` est en version DRAFT, il est en cours de complétion pour ce qui est des YAML de son propre, de plus son `composition.yaml` possède un champ, `exclude`, donc non encore valide ici :
```yaml
version: 1

history:
  - from: 1969
    exclude:
      - cornelii_et_cypriani
```
`exclude` est ici définit par anticipation par rapport au handoff ici présent, ne pas anticiper son implémentation qui sera l'objet de la session suivante.
Le propre de l'Afrique échouera donc à la compilation si l'on tentait de le faire et c'est attendu, il ne faut pas tenter de compiler ce propre pour l'instant, ne surtout pas changer le code et les tests de la Forge pour lui faire réussir une compilation.

## Contraintes de périmètre

Ce travail est strictement consacré à l'obligation de `composition.yaml`.

Ne pas :

- implémenter la capacité `exclude` décrite par ADR-016, qui fera l'objet d'un travail séparé ;
- ajouter `exclude` dans les YAML du corpus ;
- modifier les définitions de célébrations, leurs slugs ou leurs fichiers i18n ;
- modifier `feast_registry.lock` ou les règles d'identité ;
- intervenir dans la suppression récente de `category` puis de `Rank` ;
- toucher aux vigiles, à `has_vigil_mass` ou aux formats binaires ;
- modifier `www/`, le WASM, la CI ou les mécanismes de publication ;
- ajouter des couches d'abstraction sans nécessité.

L'enrichissement de `africae_septentrionalis` est en cours : ne modifiez pas ses données de célébrations. Le seul changement autorisé dans cette source est l'ajout du `composition.yaml` requis, avec la sémantique actuellement applicable.

## Validation attendue

### Découverte et validation des sources

- Toute source non générale découverte doit posséder `composition.yaml`.
- Une source non générale dépourvue de fichier doit produire une erreur explicite, même si aucune cible demandée ne l'atteint.
- `generale/` reste valide sans `composition.yaml`.
- Le fichier doit respecter le schéma actuel : `version: 1`, `history` non vide, bornes temporelles valides.
- `include` demeure interdit dans `conferentiarum/`.
- Les règles d'`include` de `dioecesana/` et `alia/` restent inchangées.

### Non-régression

- Les compositions déjà explicites gardent leur comportement.
- Les sources `conferentiarum/` auparavant implicites conservent leur applicabilité de 1969 à 2399 une fois le fichier ajouté.
- Les chaînes de composition, les époques et les artefacts résultants restent identiques pour les cibles existantes, à données calendaires constantes.
- Une source non atteignable ne doit pas être ignorée lors du contrôle de présence du fichier.

Ajoutez les tests minimaux nécessaires pour démontrer ces invariants, notamment un test d'absence de `composition.yaml` sur une source découverte mais non atteinte par la cible compilée.

### Documentation

Mettre à jour `docs/contracts/liturgical-scheme.md` :

- tableau de présence de `composition.yaml` ;
- règles de validation ;
- sémantique de découverte des sources ;
- exemples si nécessaire.

Ne laissez aucune mention de l'ancien comportement optionnel pour `conferentiarum/`.

Ne transformez pas cette mise à jour en réécriture documentaire générale.

### Vérifications

Utilisez le toolchain Rust 1.100.0 du dépôt. Exécutez les tests pertinents, puis la suite de validation complète qui est disponible sans contourner les erreurs.

Présentez séparément tout contrôle non exécuté ou tout échec préexistant. Ne masquez aucun code de retour et n'utilisez pas `--ignore-rust-version` comme substitut au toolchain requis.

## Livraison

Fournissez :

1. un patch applicable au checkout initial ;
2. la liste exacte des fichiers modifiés ;
3. l'inventaire des sources auditées et des fichiers ajoutés ;
4. les résultats des tests et vérifications ;
5. les éventuels cas qui nécessitent un arbitrage humain.

Aucun commit ni push. Ne modifiez pas l'historique Git.
