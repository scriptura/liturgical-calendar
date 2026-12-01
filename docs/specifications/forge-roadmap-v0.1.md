# Forge — Roadmap de migration vers la composition explicite des propres

**Version :** 0.1  
**Statut :** adopté.  
**Périmètre :** `crates/forge` et ses tests ; conservation prioritaire des contrats `.kald` / `.lits` et du runtime  
**Référence de code :** branche publique `main`, commit `7ccbcf2dd71884390dd3424754138abe42dab07f` (29 novembre 2026), consulté le 1er décembre 2026. Le dépôt local peut différer.

---

## 1. Intention

Faire évoluer la Forge de l'ancien modèle de scopes codés en dur vers une compilation AOT d'un propre cible dont la composition est déclarée, historique et résolue explicitement.

La Forge doit rester propriétaire de la sélection des sources, de leur fusion et de toute interprétation du droit liturgique. Le runtime continue à consulter un artefact déjà matérialisé ; il ne découvre ni ne résout les sources.

La direction architecturale proposée est la suivante :

```text
cible explicite
    ↓
résolution de sa composition pour chaque année
    ↓
chaîne ordonnée de sources (général → cible)
    ↓
ingestion et fusion temporelle, champ par champ
    ↓
registre effectif commun
    ├── Canonicalization → Resolution → Materialization → .kald
    └── résolution i18n issue de la même composition → .lits
```

Le chantier porte d'abord sur la couche amont de composition et de fusion. Le pipeline liturgique AOT existant doit être conservé autant que possible.

## 2. Invariants de destination

Les points suivants sont des décisions de domaine déjà validées. La roadmap ne les rouvre pas.

1. **Taxonomie plate** sous `corpus/<rite>/` : `generale/`, `conferentiarum/`, `dioecesana/`, `alia/`.
2. Les dossiers classent les propres/calendriers, pas l'intégralité des institutions ou des juridictions qui en sont titulaires.
3. Le chemin relatif à la racine du rite identifie la source : par exemple `dioecesana/sancti_stephani`.
4. La cible de compilation est un propre racine explicitement sélectionné. Forge résout sa composition ; le runtime ne le fait pas.
5. Le calendrier général du rite est toujours présent implicitement.
6. Un propre de conférence est directement et implicitement fondé sur le calendrier général.
7. Un propre diocésain ou `alia/` peut déclarer un unique propre amont direct par période. Les inclusions transitives forment donc une chaîne, pas une liste de branches.
8. `composition.yaml` est placé à la racine du propre concerné. `history` est obligatoire et non vide.
9. `include` est un scalaire facultatif dans chaque période. Son absence signifie qu'aucun propre intermédiaire explicite n'est inclus pour cette période ; le calendrier général demeure présent.
10. Dans un historique à une seule entrée, `from` est facultatif et vaut `1969` par défaut. Dans un historique à plusieurs entrées, chaque `from` doit être explicite.
11. `to` est facultatif. Lorsqu'il est omis avant une entrée suivante, il se déduit de `from` de cette entrée moins un ; la dernière période est ouverte si aucun `to` n'est donné.
12. Toute la chaîne transitive est résolue pour une seule et même année de compilation. Une relation historique active en année Y ne doit pas être combinée à une relation d'une autre année.
13. Une source qui n'est pas encore applicable pour l'année Y ne contribue pas. Avant la création du diocèse de Saint-Étienne, par exemple, la compilation de cette cible retombe sur le calendrier général, sans reconstruire automatiquement l'ancien rattachement à Lyon.
14. La source plus spécifique surcharge la source plus générale. La fusion se fait par célébration puis par champ ; l'absence d'un champ signifie héritage, pas suppression. Il n'existe pas de tombstone générique.
15. L'ordre de composition, la fusion des champs et la préséance liturgique sont trois notions distinctes.
16. `.kald` et `.lits` doivent consommer exactement la même composition résolue. Le fallback i18n est AOT ; le runtime ne recherche pas une traduction dans les sources.
17. La sélection et la composition ne doivent pas être déplacées dans l'Engine. Aucun changement de format binaire n'est présumé nécessaire.

### Exemple de référence

```yaml
# corpus/romanus/dioecesana/sancti_stephani/composition.yaml
version: 1
history:
  - from: 1970
    include: conferentiarum/galliae
    # to implicite : période ouverte
```

Pour les années antérieures à 1970, le propre diocésain n'est pas applicable : la cible ne reçoit que le calendrier général. À partir de 1970, la chaîne est Saint-Étienne → France → Général.

## 3. Règle de prudence sur le temps juridique

Le domaine actuel exprime les historiques en années entières (`from` / `to`) et le binaire matérialise des calendriers annuels. Une création ou une modification prenant effet au milieu d'une année n'est donc pas représentable exactement par le modèle actuel.

Il faut distinguer :

- **l'instant T de matérialisation** : état du droit et du corpus que le build choisit de matérialiser ;
- **la période d'applicabilité d'une règle** : année(s) pour lesquelles cette règle s'applique dans le calendrier calculé.

Le paradigme de la vue matérialisée ne résout pas à lui seul la granularité intra-annuelle. La roadmap conserve donc ce sujet comme arbitrage explicite avant d'élargir la syntaxe temporelle. La première implémentation ne doit pas inventer silencieusement une précision journalière ni prétendre que l'année entière représente exactement un acte prenant effet le 26 décembre.

---

## 4. Roadmap par lots

Les lots sont volontairement séquentiels. Chaque lot doit être livré avec ses tests et un rapport de périmètre avant de passer au suivant. Les noms de types cités sont illustratifs : ils ne constituent pas une API imposée.

### Lot 0 — Sécuriser le chemin de compilation existant

**Priorité : P0 — préalable indépendant de la nouvelle composition.**

Constats observés dans `main.rs` et `lib.rs` :

- `main.rs` charge et sauvegarde `variant_registry.lock`, puis transmet ce même chemin à `compile()` ;
- `compile()` charge ce chemin comme un `FeastRegistryLock` et le modifie ;
- les deux registres ont des structures TOML proches mais des significations différentes.

Travail :

- séparer strictement le chemin du `VariantRegistryLock` et celui du `FeastRegistryLock` ;
- ajouter un test de compilation CLI qui vérifie que chaque fichier conserve son propre schéma et ses propres entrées ;
- en mode batch, ne pas retourner `Ok(())` si une cible a échoué : agréger les erreurs et faire échouer le processus ;
- supprimer le renommage global des `.lits` fondé sur un scan du répertoire de sortie. Le chemin de sortie de chaque artefact doit être déterminé pour la cible et la langue, sans risquer de renommer un artefact d'une autre cible.

**Critères de sortie :** les deux locks restent distincts après une compilation CLI ; un échec d'une cible rend le batch non réussi ; plusieurs cibles et locales ne se contaminent pas dans le répertoire de sortie.

### Lot 1 — Identité des sources et résolution de composition

**Priorité : P1 — premier lot architectural.**

Introduire une représentation minimale de l'identité d'une source à partir de son chemin relatif sous `corpus/<rite>/`. Éviter de faire de `Scope::National` / `Scope::Diocesan` le modèle de la nouvelle taxonomie.

Implémenter d'abord un résolveur de composition indépendant de l'ingestion des célébrations. Pour une cible et une année Y, il retourne une chaîne déterministe de sources ordonnée du général vers la cible.

Règles à couvrir :

- calendrier général implicite ; conférence directement reliée au général ;
- `include` absent : aucun propre intermédiaire explicite ;
- `include` présent : résolution transitive de la source désignée ;
- évaluation de chaque relation pour la même année Y ;
- source non applicable avant sa première période : elle ne contribue pas ; fallback au général ;
- rejet des sources inconnues, chemins sortant de `corpus/<rite>/`, auto-inclusions et cycles ;
- déterminisme de l'ordre final ;
- absence de déduction géographique ou canonique automatique.

Le parsing de `composition.yaml` doit être propre au schéma de composition. Ne pas réutiliser aveuglément `parse_history()` des célébrations : ses valeurs par défaut et sa validation actuelles ne correspondent pas au contrat retenu.

**Tests minimaux :** général seul ; conférence ; diocèse avec inclusion directe ; inclusion transitive ; période sans `include` ; source créée plus tard ; changement historique de parent ; chaîne évaluée pour une seule année ; cycle ; chemin inconnu/invalide ; historique vide ; défaut `from: 1969` uniquement pour une entrée unique ; `from` obligatoire pour plusieurs entrées ; bornes `to` déduites.

**Critère de sortie :** le résolveur retourne la même chaîne pour les mêmes entrées, sans lire les YAML de célébrations ni les dictionnaires i18n. La sémantique est testée avant son intégration au pipeline.

### Lot 2 — Registre effectif et fusion temporelle

**Priorité : P1 — cœur de la migration.**

Intégrer la chaîne résolue à l'ingestion afin de produire, pour une cible donnée, un registre effectif équivalent à celui consommé aujourd'hui par `canonicalization` et `resolution`.

Le traitement doit couvrir tout l'horizon compilé (actuellement 1969–2399). Pour chaque année Y, les sources sont sélectionnées selon la composition active en Y ; leurs célébrations sont fusionnées du général vers la cible. Le résultat doit être normalisé en historiques compatibles avec `active_version_for(year)`.

Travaux nécessaires :

- remplacer l'ingestion codée en dur de `universale`, `nationalia`, `continentalia`, `dioecesana` et `ordines` par l'ingestion de la chaîne résolue ;
- conserver l'identité/provenance de la source assez longtemps pour appliquer les règles de fusion et de spécificité ;
- définir, à partir du schéma YAML réellement en usage, la matrice des champs fusionnables : champs de célébration au niveau racine (`date`/`mobile`, `class`, `id`, `category`, etc.) et champs d'historique (`precedence`, `nature`, `color`, `period`, `has_vigil_mass`, `transfers`, etc.) ;
- préserver la distinction entre champ absent et valeur explicitement fournie. En particulier, `has_vigil_mass: false` ne doit pas être confondu avec l'absence du champ ; une liste `transfers` absente ne doit pas être confondue avec une liste explicitement vide si cette dernière a une sémantique ;
- fusionner les historiques par périodes et par champ, au lieu de remplacer toute la liste `history` du propre général ;
- conserver la temporalité générale lorsqu'un delta local ne la redéfinit pas ; permettre l'ajout d'une célébration propre ; ne pas inventer de suppression générique ;
- produire des segments temporels effectifs lorsque la composition ou les valeurs héritées changent, puis les normaliser de manière déterministe.

Le comportement exact de `category`, `id` et de toute valeur dont la fusion n'est pas encore explicitement définie doit être arrêté par une courte matrice de décision avant implémentation. Ne pas déduire leur sémantique du simple fait qu'un champ est représenté en `Option` dans le code.

**Tests minimaux :** surcharge d'un seul champ ; héritage des autres champs ; booléen absent vs `false` ; liste absente vs vide ; historique local qui ne remplace qu'une partie des années ; périodes contiguës et bornes ; changement de composition entre années ; fête créée uniquement dans une source locale ; fête générale conservant ses valeurs hors de la période d'applicabilité locale ; absence de tombstone générique.

**Critère de sortie :** pour chaque année, le registre effectif donne exactement les célébrations et valeurs attendues de la composition de cette année. Le pipeline liturgique aval n'a pas besoin de connaître `composition.yaml`.

### Lot 3 — Spécificité et allocation des identifiants

**Priorité : P1 — arbitrage technique/domain avant modification de `resolution.rs`.**

Le code actuel dérive `scope_bits` de `Universal` / `National` / `Diocesan`, puis utilise le niveau le plus local dans certaines collisions de solennités. Cette classification ne correspond plus à la taxonomie retenue. Il ne faut toutefois pas remplacer mécaniquement ces bits par la profondeur de la chaîne : l'ordre d'inclusion n'est pas, à lui seul, une règle de préséance liturgique.

Travail :

- inventorier exactement les règles de `resolution.rs` qui utilisent `scope_bits` et les confronter aux règles liturgiques et ADR applicables ;
- distinguer la provenance d'une célébration, sa spécificité dans une composition donnée et sa préséance liturgique ;
- décider quelle notion de spécificité, le cas échéant, intervient dans chaque règle de collision ;
- examiner séparément le layout FeastID actuel `[SS|CC|IIIIIIIIIIII]` : les bits `SS` sont sérialisés dans les IDs et ne doivent pas être confondus avec un ordre de composition ; préserver les IDs existants autant que possible ;
- corriger la gestion du `feast_registry.lock` pour qu'une compilation ciblée ne tombstone pas les célébrations absentes de cette seule cible mais présentes ailleurs dans le corpus du rite.

**Tests minimaux :** collisions général/conférence/diocèse/`alia` sur les rangs pertinents ; mêmes sources mais ordre de merge distinct de la règle de préséance ; compilation successive de plusieurs cibles sans tombstoning croisé ; stabilité des IDs existants ; nouveaux IDs dans `alia` ; déterminisme du lock.

**Critère de sortie :** la résolution des collisions correspond à une règle explicitement justifiée, sans dépendance accidentelle à l'ancienne enum `Scope`. Les IDs sont stables à travers les compilations ciblées.

### Lot 4 — i18n branchée sur la composition commune

**Priorité : P1 — invariant de cohérence `.kald` / `.lits`.**

`discover_and_load_i18n()` ne doit plus reconstruire de son côté une hiérarchie universel + scope. Il doit consommer exactement la composition résolue utilisée pour le registre des célébrations.

Travaux :

- charger les dictionnaires des sources dans l'ordre général → cible ;
- laisser une traduction plus spécifique remplacer la traduction générale ;
- lorsqu'une source ne fournit pas de traduction pour une célébration, poursuivre le fallback dans les sources plus générales ;
- appliquer le fallback latin à la compilation si aucune traduction n'existe ; émettre le warning convenu ;
- conserver l'héritage champ par champ pour `label` et `annotation` ;
- aligner les historiques i18n sur les segments effectifs du registre ;
- produire les `.lits` à partir de la composition exacte du `.kald` compagnon.

**Tests minimaux :** traduction uniquement générale ; surcharge de conférence ; surcharge diocésaine ; langue absente localement mais présente en amont ; fallback latin ; annotation héritée si seule la traduction locale du label est remplacée ; locale historique ; clé orpheline ; mêmes sources et mêmes périodes pour `.kald` et `.lits` ; `build_id` cohérent.

**Critère de sortie :** aucune sélection indépendante de sources dans le sous-système i18n ; toute divergence entre la composition structurelle et la composition linguistique devient impossible par construction ou détectable par test.

### Lot 5 — CLI explicite, sorties et mode batch

**Priorité : P2 — après stabilisation du contrat de composition.**

Remplacer le vocabulaire `--scope` par une sélection explicite du propre racine. `--target` est le nom proposé pour le CLI, mais la forme exacte et la politique batch restent à valider avant de figer l'interface.

Direction proposée :

- une cible correspond à une compilation indépendante ;
- une commande peut éventuellement accepter plusieurs cibles en répétant l'argument ;
- chaque cible résout sa propre composition et produit son propre `.kald` et ses `.lits` ;
- aucune relation entre cibles n'est déduite du fait qu'elles sont compilées dans la même commande ;
- le nom du fichier est dérivé du rite et du chemin cible aplati, puis de la locale pour `.lits`.

Exemples de noms attendus :

```text
romanus_generale.kald
romanus_conferentiarum_galliae.kald
romanus_dioecesana_sancti_stephani.kald
romanus_dioecesana_sancti_stephani_fr_FR.lits
```

Le mode batch doit être déterministe, rapporter toutes les erreurs et retourner un code d'échec si au moins une cible échoue. La découverte automatique de toutes les cibles ne doit pas être conservée par simple inertie de l'ancien CLI.

**Critères de sortie :** aucun argument ou message utilisateur ne parle encore de `scope` si ce concept est retiré du contrat CLI ; une locale telle que `fr_FR` reçoit bien le préfixe de cible ; deux cibles compilées dans le même répertoire ne se renomment ni ne s'écrasent mutuellement.

### Lot 6 — Nettoyage, documentation et verrouillage du contrat

**Priorité : P2 — clôture.**

- supprimer les anciennes branches d'ingestion et de découverte devenues obsolètes (`universale`, `nationalia`, `continentalia`, `ordines`) après migration vérifiée du corpus ;
- mettre à jour `crates/forge/README.md`, le README racine, les schémas YAML, les exemples CLI et la documentation d'arborescence ;
- inventorier les ADR affectés et distinguer ceux qui restent valides de ceux qui sont supersédés ; préserver leur historique ;
- vérifier que les docs ne présentent plus l'ancien modèle comme comportement courant ;
- conserver les formats `.kald` v5 et `.lits` v1 si les tests démontrent qu'ils suffisent ; toute évolution de format doit faire l'objet d'une justification séparée.

**Critères de sortie :** README, exemples, schémas, corpus et code racontent le même modèle ; tous les tests Forge et Core passent ; builds déterministes ; aucune régression du lecteur runtime ; aucune référence active à l'ancienne composition implicite.

---

## 5. Ordre d'exécution recommandé

```text
Lot 0  Sécurisation CLI / locks
  ↓
Lot 1  Résolution de composition (isolée et testée)
  ↓
Lot 2  Registre effectif et fusion temporelle
  ↓
Lot 3  Spécificité + identifiants
  ↓
Lot 4  i18n sur la composition commune
  ↓
Lot 5  CLI cible / batch / sorties
  ↓
Lot 6  Nettoyage et documentation
```

Le Lot 3 peut commencer son **analyse** en parallèle du Lot 2, mais aucune modification de la règle de collision ne doit être fusionnée avant que la sémantique de spécificité soit explicitement établie.

Le Lot 4 dépend du contrat de composition du Lot 1 et de la normalisation temporelle du Lot 2. Le Lot 5 dépend du résolveur stable, mais le défaut de locks du Lot 0 doit être corrigé avant toute nouvelle utilisation CLI.

## 6. Points à arbitrer avant ou pendant l'implémentation

| Sujet | État | Moment recommandé |
|---|---|---|
| Précision temporelle intra-annuelle des actes prenant effet en cours d'année | Ouvert ; le modèle actuel est annuel | Avant de figer les règles de bornes temporelles ; ne pas élargir sans cas métier démontré |
| `to` explicite dans `composition.yaml` vs borne toujours déduite | Le champ est facultatif ; règles de cohérence à formaliser | Lot 1 |
| Champ `include` absent et source active sans propre intermédiaire | Validé : général seul en amont | Lot 1 |
| Sémantique de merge de chaque champ YAML, notamment `category`, `id`, booléens et listes | À documenter en matrice avant codage | Lot 2 |
| Sens exact de la spécificité dans les règles de collision | À confronter aux règles liturgiques/ADR ; ne pas assimiler à l'ordre de composition | Lot 3 |
| Maintien et évolution du découpage FeastID `[SS|CC|IIIIIIIIIIII]` | Contrat binaire existant à préserver si possible | Lot 3 |
| Forme exacte de `--target`, sélection unique ou répétée, batch explicite ou découverte | Proposition, pas encore contrat CLI | Lot 5 |
| Granularité du versionnage de la vue matérialisée (instant T) | Philosophie projet existante ; articulation avec l'applicabilité historique à préciser | À traiter avec le modèle temporel, sans confondre les deux axes |

## 7. Méthode de travail pour l'intervenant

Chaque lot doit suivre une boucle courte :

1. **Invariants** : rappeler les règles concernées et les comportements existants qui doivent rester inchangés.
2. **Tests** : écrire les cas d'acceptation avant ou avec la modification, notamment les cas temporels et les frontières entre sources.
3. **API minimale** : proposer uniquement les types et fonctions nécessaires au lot ; les noms illustratifs de cette roadmap ne sont pas imposés.
4. **Implémentation ciblée** : éviter les refontes latérales, les nouveaux niveaux d'abstraction non requis et les optimisations prématurées.
5. **Rapport** : lister les fichiers touchés, les tests exécutés, les tests non exécutés et les décisions qui restent ouvertes.
6. **Commit isolé** : un lot cohérent par commit, après revue de ses invariants et résultats.

Ne pas modifier le runtime ou les formats binaires par anticipation. Ne pas réaliser un audit exhaustif hors périmètre du lot. Ne pas déclarer une validation qui n'a pas été exécutée dans le dépôt concerné.

## 8. État de la lecture de référence

La lecture statique de la Forge publique a porté en priorité sur :

- `crates/forge/src/main.rs`, `lib.rs`, `ingestion.rs`, `parsing.rs`, `registry.rs`, `resolution.rs`, `i18n.rs`, `id_alloc.rs`, `variant_lock.rs`, `lock.rs`, `materialization.rs`, `packing.rs` ;
- `crates/forge/tests/conformity_2025.rs`, `full_range.rs`, `kal_read_integration.rs` ;
- `crates/forge/README.md`, `crates/forge/Cargo.toml` fourni dans la conversation et ADR-012 consulté dans le dépôt.

Cette lecture a révélé que :

- l'ingestion et l'i18n codent séparément l'ancienne chaîne universel + cible ;
- `FeastRegistry::merge()` remplace entièrement `history` du delta ;
- le parsing actuel efface la distinction absent/valeur pour certains champs (`has_vigil_mass`, `transfers`) ;
- `resolution.rs` utilise une classification `Universal / National / Diocesan` pour une règle de spécificité ;
- l'allocation de FeastID tombstone les slugs absents du registre reçu, ce qui est dangereux avec un registre limité à une cible ;
- le chemin transmis à `compile()` depuis le CLI est actuellement aussi celui du `variant_registry.lock` ;
- les tests d'intégration actuels ne couvrent pas encore la composition transitive et historique.

Aucun test n'a été exécuté dans le cadre de cette lecture distante. La roadmap est donc une cartographie de migration fondée sur le code inspecté, pas un rapport de validation du dépôt local.

---

## 9. Références de code

- [`main.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/main.rs)
- [`lib.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/lib.rs)
- [`ingestion.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/ingestion.rs)
- [`parsing.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/parsing.rs)
- [`registry.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/registry.rs)
- [`resolution.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/resolution.rs)
- [`i18n.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/i18n.rs)
- [`id_alloc.rs`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/crates/forge/src/id_alloc.rs)
- [`ADR-012`](https://github.com/scriptura/liturgical-calendar/blob/7ccbcf2dd71884390dd3424754138abe42dab07f/docs/architecture/adr/ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md)

## 10. Journal de révision

- **0.1 — 1er décembre 2026** : première roadmap issue de la lecture statique de la Forge et des arbitrages de composition validés. Séparation explicite entre décisions de domaine acquises, travaux techniques proposés et points encore ouverts.
