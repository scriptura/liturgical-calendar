---
title: "Liturgical Calendar — arbitrages de modèle de domaine et chantier territorial"
project: "liturgical-calendar"
status: "document de travail — non normatif"
version: "0.7"
date: "2026-12-01"
language: "fr"
---

# Liturgical Calendar — arbitrages de modèle de domaine et chantier territorial

> **Statut : document de travail, non normatif.**  
> Cette note consolide les arbitrages pris au 1er décembre 2026 et le contexte nécessaire pour les poursuivre dans une autre session. La version 0.7 corrige la graphie du répertoire diocésain, adopte le schéma historique obligatoire de composition (`history`), précise les valeurs par défaut de `from`, le caractère facultatif de `include` dans chaque période et le fallback au calendrier général avant l’existence d’une source. Elle consigne également la limite assumée concernant les rattachements institutionnels antérieurs et la granularité des changements intervenant en cours d’année. Elle sert de mémoire de travail et de point de reprise. Elle ne remplace ni les textes liturgiques applicables, ni les ADR adoptés, ni le code local courant. Les décisions explicitement retenues sont distinguées des hypothèses et des questions encore ouvertes.

## 0. Instructions de reprise pour une nouvelle session

Avant toute proposition ou modification, lire cette note intégralement.

Le rôle attendu de l'assistant est celui d'un **conseiller d'architecture et de modèle de domaine** pour un moteur Rust AOT / Data-Oriented Design, et non celui d'un implémenteur autonome. Les arbitrages doivent être formulés autour des invariants, des cas métier, des conséquences sur le pipeline et des tests d'acceptation. Ne pas lancer un audit exhaustif du dépôt sans demande : partir des rapports ciblés fournis par le développeur et n'inspecter que les jonctions critiques nécessaires à l'arbitrage.

Ne pas présumer que Claude sera l'agent d'implémentation. Ce choix n'est pas arrêté. Ne pas entreprendre l'implémentation avant stabilisation des règles de domaine et validation du plan de travail.

Pour chaque décision future, séparer explicitement :

1. ce qui relève du droit liturgique et du modèle métier ;
2. ce qui relève de la composition des sources et de la sémantique de fusion ;
3. ce qui relève de la Forge et de la matérialisation AOT ;
4. ce qui relève des formats binaires et du runtime ;
5. ce qui relève des dictionnaires i18n et de la projection `.lits`.

Les statuts employés dans cette note sont :

- **Retenu pour l'instant** : arbitrage explicitement validé par le développeur, mais éventuellement révisable.
- **Principe retenu** : invariant conceptuel accepté, dont l'encodage technique reste ouvert.
- **Proposé** : piste jugée cohérente, non encore adoptée.
- **Ouvert** : question nécessitant un examen ultérieur.
- **À vérifier dans le dépôt local** : fait technique issu d'une description, d'un instantané public ou d'un contexte antérieur, qui ne doit pas être traité comme vérifié sur l'arbre de travail courant.

---

## 1. Objet du chantier

Le chantier porte sur l'évolution du modèle de domaine et de la chaîne de compilation des calendriers liturgiques particuliers du rite romain, en particulier :

- l'abandon d'un classement territorial par pays et codes ISO ;
- le remplacement de catégories géographiques approximatives par des catégories alignées sur les autorités et les propres liturgiques réels ;
- la distinction entre **corpus disponible** et **composition d'un calendrier cible** ;
- la prise en charge des calendriers diocésains, des propres de conférences épiscopales et des autres propres particuliers, sans hiérarchie universelle artificielle ;
- la garantie que l'ingestion liturgique produisant le `.kald` et l'ingestion i18n produisant les `.lits` utilisent exactement la même composition de sources ;
- la révision ultérieure de la documentation et des ADR afin de distinguer les arbitrages de domaine des décisions techniques.

Le développeur a indiqué avoir terminé l'essentiel du moteur il y a plusieurs mois et vouloir désormais se concentrer sur l'i18n et sur les propres liturgiques nationaux, diocésains, religieux ou assimilés. Le chantier actuel est donc d'abord un chantier de **modèle de domaine et de Forge**. Il ne faut pas présumer qu'il nécessite une modification du runtime.

## 2. Contexte architectural à préserver

### 2.1 Architecture générale

Le projet est un moteur de calendrier liturgique catholique fondé sur une séparation AOT entre données de compilation et consultation runtime.

- **Corpus YAML** : source déclarative des célébrations, règles, historiques et données i18n.
- **Forge** (`liturgical-calendar-forge`) : ingestion, validation, résolution des règles, calcul des dates, résolution des conflits et matérialisation des données.
- **`.kald`** : artefact binaire portant la structure/calendrier matérialisé.
- **`.lits`** : projection binaire des labels et annotations d'une langue, liée au `.kald` correspondant.
- **Engine / Core** (`liturgical-calendar-core`) : runtime minimal qui consulte les artefacts pré-calculés. Il ne doit pas réinterpréter les règles liturgiques.

La philosophie du projet est **Data over Logic** : les décisions liturgiques et les calculs dépendants des années sont résolus à la compilation. Le runtime consomme une représentation stable et matérialisée ; il ne choisit pas dynamiquement les juridictions, ne compose pas les calendriers et ne réalise pas de fallback linguistique métier.

### 2.2 Invariants architecturaux à ne pas remettre implicitement en cause

- La Forge est responsable de la complexité de compilation ; le runtime reste passif et minimal.
- La sélection des sources et la résolution de leurs règles se font avant la production des artefacts.
- Le `.kald` et le `.lits` sont deux projections cohérentes d'un même calendrier cible, pas deux produits issus de sélections indépendantes.
- L'i18n reste externalisée du modèle structurel ; les chaînes ne doivent pas réintroduire de logique linguistique dans le runtime.
- Le fallback linguistique est résolu en AOT par la Forge, conformément à l'architecture LITS existante.
- Aucune exigence de rétrocompatibilité des `FeastID`, `VariantID` ou fichiers de lock historiques n’est imposée à ce stade : le projet n’est pas encore déployé auprès d’usagers et ces verrous peuvent être reconstruits.
- En revanche, la refonte du corpus et de la composition ne doit pas, à elle seule, imposer une évolution du contrat binaire consommé par l’Engine.
- Aucune nouvelle logique runtime ne doit être proposée simplement pour simplifier la composition côté Forge.

Ces points décrivent le cadre architectural connu. Le maintien exact des formats et contrats doit être vérifié contre le dépôt local avant toute implémentation.

---

## 3. Origine du problème : abandon du classement par pays

### 3.1 Pourquoi `nationalia/` et les codes pays sont inadéquats

Le modèle historique `nationalia/<ISO>/` supposait implicitement qu'un pays civil correspondait à une juridiction liturgique nationale. Cette correspondance n'est pas fiable.

Exemples ayant motivé l'abandon :

- l'île d'Irlande et les périmètres ecclésiastiques qui ne se réduisent pas à une partition politique de l'île ;
- la Grande-Bretagne, où les périmètres des conférences et juridictions ne coïncident pas simplement avec le territoire civil ;
- les territoires ultramarins rattachés à des conférences ou organismes ecclésiastiques qui ne correspondent pas au pays souverain auquel ils sont politiquement associés ;
- les diocèses transfrontaliers ;
- les conférences ou regroupements épiscopaux couvrant plusieurs États ;
- les territoires relevant directement du Saint-Siège ou ne dépendant pas d'une conférence épiscopale donnée.

Le pays ISO peut être une métadonnée géographique utile, mais il ne doit pas déterminer l'identité d'une source normative liturgique.

### 3.2 Pourquoi un scope continental autonome a également été écarté

Un « propre européen » uniforme ne peut pas être présumé au seul motif qu'un ensemble de célébrations concerne plusieurs pays européens. Il faut identifier l'autorité compétente et le statut réel de ces célébrations. L'Europe ne constitue pas, à elle seule, une conférence épiscopale législative unique.

Les promotions de rang applicables à plusieurs conférences doivent être portées par les sources réellement compétentes, ou être factorisées par la Forge si un mécanisme de factorisation est ultérieurement justifié. Il ne faut pas créer un scope continental autonome produisant un calendrier distinct par simple commodité.

### 3.3 Invariant territorial

**Le système de fichiers doit refléter les catégories et périmètres des propres liturgiques, non une géographie politique approximative ni l'organigramme complet des institutions qui en sont titulaires.**

La composition ne se déduit pas de la seule géographie, d'un code ISO ou d'une relation institutionnelle supposée. Le développeur sélectionne un propre racine comme cible ; les autres sources sont déterminées par les déclarations de composition explicites du corpus et par les inclusions implicites adoptées (calendrier général, relation des propres de conférence au général).

---

## 4. Taxonomie retenue pour le corpus romain

### 4.1 Structure actuelle de référence dans le dépôt

**Structure communiquée par le développeur le 30 novembre 2026 et désormais répercutée dans le dépôt :**

```text
corpus/romanus/
├── alia/
├── conferentiarum/
├── dioecesana/
└── generale/
```

Les noms exacts à employer dans la documentation, les chemins, les identifiants de cible et les noms d’artefacts sont `generale`, `conferentiarum`, `dioecesana` et `alia`. La graphie `dioecesana/` est la graphie définitive à conserver partout.

Cette structure remplace l'ancien classement `nationalia/` / `continentalia/` / `ordines/`. Les quatre répertoires sont des **catégories de rangement des propres eux-mêmes** (Option B retenue), et non une classification des institutions qui les produisent ou en sont titulaires (Option A écartée). Ils ne constituent ni une arborescence canonique, ni une relation d'héritage entre autorités, ni un graphe de préséance.

### 4.2 Sens attendu des catégories

| Répertoire | Sens de rangement retenu | Limite à respecter |
|---|---|---|
| `generale/` | Source du *Calendarium Romanum generale* pour le rite romain. | Le dossier désigne le calendrier général romain au singulier ; les autres rites relèvent de leur propre espace de corpus. |
| `conferentiarum/` | Propres relevant d'une conférence épiscopale ou d'une autorité compétente de niveau comparable, selon le périmètre réellement applicable. | Ne pas assimiler conférence, pays ISO et territoire civil. Ne pas supposer qu'une conférence est obligatoire dans toute composition diocésaine. |
| `dioecesana/` | Propres diocésains et ceux des territoires ecclésiastiques juridiquement assimilés au diocèse, selon le régime liturgique applicable. | Ne pas limiter cette catégorie aux seules entités portant littéralement le titre de diocèse. |
| `alia/` | Catégorie résiduelle regroupant les autres propres particuliers : familles religieuses, instituts, sociétés de vie apostolique et autres titulaires d'un droit propre. | C'est une catégorie de rangement générique, pas une catégorie canonique officielle. Toute communauté ou association ne possède pas automatiquement un propre liturgique. |

**Convention de rangement complémentaire retenue :** si un propre national, régional ou supra-national devait être identifié sans relever proprement d'une conférence épiscopale unique, il serait néanmoins rangé dans `conferentiarum/`. Aucun dossier `regiones/` n'est introduit. Cette convention de rangement ne prétend pas qualifier juridiquement l'autorité responsable.

### 4.3 Pourquoi `alia/` a été préféré à `religiosa/`, `ordines/` ou `peculiaria/`

Le besoin est de permettre au contributeur du corpus de classer un propre qui ne relève pas des catégories générale, de conférence ou diocésaine sans l'obliger à maîtriser l'ontologie canonique exacte de son titulaire.

- `ordines/` est trop étroit : les propres possibles ne se limitent pas aux ordres religieux.
- `religiosa/` risque de ne pas couvrir correctement les sociétés de vie apostolique et les autres titulaires d'un droit propre.
- `peculiaris/` ou `peculiaria/` renvoie trop directement à la notion générale de calendrier particulier ; les calendriers diocésains et ceux des conférences sont eux aussi des calendriers particuliers.
- `propria/` serait trop généraliste.
- `alia/` exprime simplement le reliquat de classification sans prétendre constituer une catégorie canonique exhaustive.

### 4.4 Statut de la nomenclature

Les noms `generale/`, `conferentiarum/`, `dioecesana/` et `alia/` sont les noms de dossiers de référence et doivent être repris tels quels. La graphie `dioecesana/` est définitive.

### 4.5 Structure des sources et identité des célébrations

La structure est plate au niveau des catégories : les propres sont rangés directement sous leur catégorie, chacun avec son propre identifiant de source, par exemple :

```text
corpus/romanus/
├── conferentiarum/
│   └── galliae/
├── dioecesana/
│   └── sancti_stephani/
└── generale/
```

Un identifiant de source est le chemin relatif à `corpus/romanus/` jusqu'à la racine du propre, par exemple `conferentiarum/galliae` ou `dioecesana/sancti_stephani`. La structure de dossiers ne prétend pas exprimer une hiérarchie institutionnelle : la relation entre deux propres est déclarée par la composition, non déduite des chemins.

**Clarification apportée par le développeur : les slugs de célébration sont communs entre les propres.** Une même célébration conserve le même slug dans le calendrier général, les propres de conférence et diocésains, ainsi que dans les sous-dossiers i18n et les différentes langues. Par exemple, `in_epiphania_domini` identifie la même célébration dans :

```text
conferentiarum/galliae/temporale/in_epiphania_domini.yaml
generale/temporale/in_epiphania_domini.yaml
generale/i18n/la/in_epiphania_domini.yaml
generale/i18n/fr_FR/in_epiphania_domini.yaml
```

Il faut donc distinguer :

- **slug de célébration** : identifie la célébration et reste commun d'un propre à l'autre et d'une langue à l'autre ;
- **identité de source** : identifie le propre qui fournit une définition ou une surcharge, portée par son chemin de source ;
- **provenance d'une valeur** : connue par le propre et le fichier ayant fourni cette valeur, utile notamment pour les diagnostics Forge.

Aucun registre distinct de célébrations communes ni identifiant supplémentaire de source n'est justifié par cette clarification. La question précédemment formulée comme « mutualisation des célébrations communes » est retirée : le slug partagé fournit déjà l'identité de célébration nécessaire, tandis que les fichiers propres conservent leur provenance.

## 5. Fondement canonique et liturgique

Cette section distingue les notions juridiques des catégories techniques de rangement. Les dossiers ne doivent pas être lus comme une reproduction complète du droit canonique.

### 5.1 Église particulière : canon 368

Le canon 368 du Code de droit canonique indique que les Églises particulières sont « en premier lieu » les diocèses. Sont assimilés aux diocèses, sauf indication contraire :

- les prélatures territoriales ;
- les abbayes territoriales ;
- les vicariats apostoliques ;
- les préfectures apostoliques ;
- les administrations apostoliques érigées de façon stable.

Le canon 372 précise en principe leur délimitation territoriale, tout en permettant, dans certaines conditions, des Églises particulières distinctes sur un même territoire.

Une conférence épiscopale n'est pas elle-même une Église particulière au sens du canon 368 : le Code traite des conférences des évêques parmi les regroupements des Églises particulières. Les instituts de vie consacrée et les sociétés de vie apostolique ne deviennent pas non plus des Églises particulières du seul fait qu'ils disposent d'un propre liturgique.

**Implication pour `dioecesana/` :** il ne faut pas réduire cette catégorie aux seuls diocèses au sens étroit si le calendrier d'un territoire ecclésiastique équivalent relève du même régime liturgique.

### 5.2 Instruction `Calendaria particularia` du 24 juin 1970

L'Instruction de 1970 est particulièrement utile parce qu'elle décrit explicitement les catégories et les mécanismes de construction des calendriers particuliers.

Les dispositions essentielles pour notre modèle sont :

- **n. 13** : un calendrier particulier existe lorsque des célébrations particulières sont insérées dans le calendrier général ; il peut être national ou régional, diocésain ou religieux.
- **n. 14** : un calendrier national ou régional est préparé, selon les circonstances, pour une nation ou une région ; il reçoit les célébrations propres ou indultes correspondantes.
- **n. 15 a** : chaque diocèse et chaque territoire ecclésiastique équivalent au diocèse possède un calendrier diocésain.
- **n. 15 b** : le calendrier diocésain est préparé à partir du calendrier général en y insérant les célébrations propres et indultes de la nation, de la région, d'un territoire plus étendu, puis celles propres au diocèse.
- **n. 15 c** : à partir du calendrier diocésain, des calendriers plus locaux peuvent être préparés pour les lieux, les églises, les oratoires, ainsi que pour les congrégations ou instituts qui ne possèdent pas leur propre calendrier religieux.
- **n. 16 a-c** : certains ordres, congrégations, sociétés et instituts disposent d'un calendrier religieux propre ; celui-ci est préparé à partir du calendrier général avec les célébrations propres à l'ordre ou à la congrégation, puis peut être décliné pour les provinces religieuses et les lieux concernés.
- **n. 16 d** : les membres des familles religieuses s'unissent à l'Église locale pour certaines célébrations territoriales, notamment l'anniversaire de la dédicace de la cathédrale et le patron principal du lieu ou du territoire plus étendu où ils se trouvent.

Trois conséquences sont déterminantes :

1. le calendrier diocésain intègre les célébrations nationales/régionales et territoriales plus larges avant les célébrations propres au diocèse ;
2. le calendrier propre d'une famille religieuse constitue une composition distincte à partir du calendrier général et des propres de cette famille : le calendrier diocésain n'est donc pas une couche obligatoire dans la composition de **tout calendrier religieux** ;
3. le calendrier d'une église particulière reprend les célébrations propres du diocèse **ou** de la famille religieuse dont elle relève, puis ajoute les célébrations propres à cette église (Normae universales, n. 52 c). Il ne s'agit pas d'une sélection partielle du calendrier amont : l'inclusion exprime bien la composition complète du propre pertinent.

Il faut ainsi distinguer le calendrier propre d'une famille religieuse et le calendrier d'une église particulière appartenant à cette famille. Le second incorpore le propre religieux pertinent ; le premier n'incorpore pas automatiquement le calendrier diocésain du lieu où se trouve chaque communauté.

### 5.3 Décret du 22 octobre 2021 relatif au canon 838

Le décret de 2021 confirme que disposent d'un calendrier particulier, du Propre des Messes, de la Liturgie des Heures et du Martyrologe :

- les diocèses ;
- les instituts de vie consacrée ;
- les sociétés de vie apostolique ;
- les autres ayants droit (*alii ius peculiare habentes*).

Il précise également que les célébrations propres sont intégrées harmonieusement au Calendrier romain général, que le calendrier diocésain tient compte des calendriers nationaux et régionaux, et que les calendriers particuliers sont composés par l'autorité compétente et soumis à l'approbation requise.

Cette énumération confirme qu'un propre particulier ne se réduit pas aux seuls ordres religieux. Elle justifie la prudence envers une catégorie technique `ordines/` ou `religiosa/` qui prétendrait couvrir tout le reliquat.

### 5.4 Conséquence taxonomique

Le droit distingue des titulaires et des catégories de calendriers ; il ne fournit pas nécessairement un nom latin court et unique pour le dossier qui doit accueillir tout propre non diocésain.

Le corpus adopte donc une classification de rangement pragmatique : `alia/` reçoit les propres particuliers qui ne sont pas rangés dans les trois autres catégories. Cette convention ne prétend pas constituer une nouvelle catégorie de droit canonique.

### 5.5 Règle de composition des calendriers d'églises particulières

**Principe retenu à la lumière des Normae universales, n. 52 c :** le calendrier d'une église particulière ajoute au calendrier général les célébrations propres du diocèse ou de la famille religieuse pertinente, puis les célébrations propres à cette église. Dans le modèle du projet, cela correspond à une inclusion du propre diocésain ou religieux par le propre local, suivie des données particulières de l'église locale.

Il ne faut pas introduire de mécanisme de « sélection d'une partie du propre diocésain » pour ce cas. L'inclusion signifie que le calendrier amont contribue dans son ensemble ; les éventuelles surcharges sont exprimées par les données plus spécifiques du calendrier local.

Cette règle concerne le calendrier d'une **église particulière**. Elle ne signifie pas que le calendrier propre d'une famille religieuse, pris comme calendrier de l'institut, doive automatiquement inclure le calendrier diocésain de chaque lieu où ses membres résident.

---

## 6. Composition des sources : propre racine, inclusions et calendrier cible

### 6.1 Concepts distincts, sélection par le propre racine

**Principe retenu :** il faut distinguer l'inventaire des sources disponibles, le propre racine choisi comme calendrier cible et la composition résolue par Forge.

| Concept | Définition fonctionnelle | Question à laquelle il répond |
|---|---|---|
| `SourceScope` (terme conceptuel) | Un propre identifiable du corpus, appartenant à une catégorie de rangement et possédant une identité propre. | « Quel propre/source est-ce ? » |
| `CalendarTarget` (terme conceptuel) | Le calendrier concret que l'on souhaite matérialiser. Dans le modèle retenu pour l'instant, il est sélectionné par l'identité du propre racine. | « Quel calendrier construit-on ? » |
| `CompilationPlan` (terme conceptuel) | La représentation résolue par Forge à partir du propre racine, de ses inclusions transitives et des règles implicites. | « Quelles sources contribuent au calendrier, et selon quelle spécificité ? » |

Ces noms sont des repères conceptuels, **pas des types Rust validés ni une API adoptée**. La distinction conceptuelle entre source et calendrier cible reste utile, mais il n'est pas nécessaire, à ce stade, d'inventer une identité ou un registre indépendant du propre racine : l'identifiant de ce propre sert de sélecteur du calendrier à construire. La forme exacte de l'identité et du nom des artefacts reste à vérifier avec le dépôt local.

Le plan de compilation n'est donc plus pensé comme une liste de sources que l'opérateur doit énumérer manuellement. Il est résolu par Forge à partir du propre racine et de la composition déclarée dans le corpus.

### 6.2 Taxonomie Option B et relation de composition

La taxonomie classe les **propres** selon leur catégorie, et non les institutions d'après leur nature juridique. Cette distinction permet de représenter les relations de composition sans faire de Forge un moteur de droit canonique.

**Principe retenu :** une relation de composition signifie uniquement qu'un propre contribue au calendrier construit à partir d'un autre propre. Elle ne signifie pas que le titulaire de la source incluse est juridiquement subordonné au titulaire de la source déclarante.

Le fichier retenu pour déclarer les périodes et les relations de composition est `composition.yaml`, placé à la racine du propre concerné. `graph.yaml` et `index.yaml` ne sont pas retenus : le premier nom décrit l'implémentation plutôt que la règle métier, le second est trop générique pour exprimer sans ambiguïté la composition du calendrier.

**Lorsqu'un fichier `composition.yaml` existe, son champ `history` est obligatoire.** Il décrit les périodes successives pendant lesquelles le propre et sa composition sont applicables. Il n'est jamais omis, même lorsque la composition est stable et qu'une seule période suffit.

Exemple pour le propre diocésain de Saint-Étienne :

```yaml
version: 1
history:
  - from: 1970
    include: conferentiarum/galliae
```

La forme minimale d'un propre stable peut omettre `from` lorsque l'historique ne comporte qu'une seule période : `from` vaut alors `1969`, première année minimale du corpus du *Novus Ordo*. Cette valeur par défaut exprime le point de départ du calendrier réformé ; elle ne décrit pas la date de création juridique ou institutionnelle du titulaire du propre.

Dans un historique composé de plusieurs périodes, `from` sert à ordonner et à délimiter les changements successifs. Les transitions doivent être déterminables sans ambiguïté ; les détails exacts de parsing et de validation seront confrontés au mécanisme historique déjà employé par les autres données YAML lors de la revue du code.

`to` est facultatif. Lorsqu'il est omis avant une entrée suivante, la borne supérieure de la période est déduite de l'année précédant le `from` de cette entrée. Pour la dernière période, l'absence de `to` signifie une borne supérieure ouverte (`~`). Les bornes sont exprimées en années et sont inclusives dans le modèle actuel. Une valeur explicite de `to` reste possible lorsque le corpus doit fermer une période ; elle ne doit pas créer de chevauchement avec la période suivante.

Le champ `include` est un scalaire facultatif **à l'intérieur de chaque entrée de `history`**. Une entrée peut donc ne déclarer aucun propre intermédiaire. Cette absence signifie exactement qu'aucun propre particulier supplémentaire n'est inclus pendant cette période ; elle ne supprime ni le propre racine lorsqu'il est applicable, ni le calendrier général qui reste implicitement présent.

Il ne peut y avoir qu'un seul `include` direct par entrée historique. Les inclusions transitives forment la chaîne complète. Une source n'a donc jamais plusieurs propres parents concurrents au même instant.

Une relation `A → B` signifie : pendant la période concernée, le propre `A` inclut le propre `B`. `B` contribue à la composition du calendrier de `A`, et `A` est plus particulier que `B` dans cette composition. La relation ne décrit ni une dépendance canonique, ni une proximité géographique, ni une préséance liturgique.

### 6.3 Règles d'inclusion et résolution transitive

Les règles de composition retenues sont les suivantes :

1. Le propre général du rite romain est le socle implicite de toute compilation du *Novus Ordo*, à partir de 1969. Il n'a pas à être déclaré dans chaque `composition.yaml`.
2. Chaque propre de conférence (`conferentiarum/`) est directement et implicitement associé au propre général. Il ne nécessite donc pas de `composition.yaml` pour déclarer cette relation, même si les propres disposent par ailleurs de leurs propres données historiques.
3. Chaque propre diocésain (`dioecesana/`) ou rangé dans `alia/` possède un `composition.yaml` dont `history` est obligatoire. Une entrée active peut inclure au plus un propre plus général via `include`.
4. L'absence de `include` dans une entrée est valide : aucun propre intermédiaire n'est ajouté durant cette période ; le calendrier général reste présent.
5. Toute source incluse peut elle-même déclarer son propre historique et, pour la même année de résolution, son unique `include`. Forge résout toute la chaîne en utilisant **la même année de compilation pour chaque maillon**.
6. Chaque source de la chaîne, y compris le propre racine, ne contribue que si une entrée de son `history` est applicable à l'année considérée. Si aucune entrée n'est applicable — par exemple avant la création du diocèse — cette source ne contribue pas ; le calendrier général reste le fallback. Forge ne cherche pas automatiquement un titulaire institutionnel antérieur et ne substitue pas une source historique non déclarée.
7. Une référence inconnue, invalide ou un cycle dans la chaîne effective constitue une erreur de compilation. À une année donnée, la composition est une chaîne sans embranchement.
8. Les propres de conférence demeurent implicitement associés au général ; aucun rattachement diocésain à une conférence n'est déduit de la nationalité, de la géographie ou d'une relation institutionnelle approximative.

La présence d'une source dans le corpus ne suffit jamais à l'inclure : seules la sélection du propre racine, son historique applicable, les relations `include` actives et les règles implicites ci-dessus déterminent la composition.

Le graphe représente uniquement la contribution des propres à un calendrier. Il ne modélise pas l'histoire complète des circonscriptions ecclésiastiques, les transferts de territoires, ni la succession des titulaires d'une juridiction.

### 6.4 Exemples et limites de composition

#### Exemple A — Calendrier diocésain de Saint-Étienne

```text
Avant l'entrée en vigueur du propre diocésain :
  calendrier général

À partir de la période déclarée dans history :
  propre diocésain de Saint-Étienne
    └── include → propre de la conférence de France
                       └── inclusion implicite → generale/
```

Le `composition.yaml` de Saint-Étienne peut commencer ainsi :

```yaml
version: 1
history:
  - from: 1970
    include: conferentiarum/galliae
```

Pour une compilation antérieure à 1970, aucune entrée de l'historique du propre diocésain n'est applicable : Forge revient au calendrier général. À partir de la période commençant en 1970, la chaîne est Saint-Étienne → France → général.

Pour l'Épiphanie, le calendrier général porte le 6 janvier ; le propre de France déplace la célébration au dimanche suivant ; le propre de Saint-Étienne n'apporte pas de modification supplémentaire. La valeur applicable au calendrier diocésain provient donc du propre de France, qui surcharge la valeur générale. À l'inverse, une célébration propre au diocèse, telle que saint Étienne élevé au rang de solennité dans ce diocèse, est définie par le propre diocésain.

Avant l'érection du diocèse de Saint-Étienne, le territoire concerné relevait du diocèse de Lyon. **Cette succession historique n'est pas résolue automatiquement par Forge.** Le calendrier de Saint-Étienne, avant l'applicabilité de son propre, retombe sur le général ; si un programme a besoin du calendrier historique de Lyon, il peut compiler et charger un artefact explicitement dédié au propre de Lyon. Le programme consommateur choisit le binaire correspondant au calendrier qu'il souhaite consulter. Il n'est pas demandé à Forge de reconstruire automatiquement les anciennes limites territoriales ni de transférer une source d'un propre à l'autre.

Le choix de `from: 1970` situe la première année de la période dans le modèle annuel. Le diocèse ayant été érigé le 26 décembre 1970, cet exemple met aussi en évidence la limite des changements intervenant au milieu d'une année, précisée à la section 6.7 : le modèle annuel ne représente pas à lui seul une bascule infra-annuelle exacte.

#### Exemple B — Calendrier diocésain de Monaco

```text
propre diocésain de Monaco
  └── inclusion implicite → generale/
```

Aucun propre de conférence n'est ajouté si la composition liturgique applicable ne le requiert pas. Forge ne déduit pas une conférence d'une géographie politique ou d'une relation institutionnelle approximative.

#### Exemple C — Calendrier propre d'un institut ou d'une famille religieuse

Composition minimale :

```text
propre de l'institut (alia/)
  └── inclusion implicite → generale/
```

Si la composition liturgique applicable requiert un autre propre, l'institut peut déclarer son unique propre amont direct dans l'entrée historique applicable ; la résolution est ensuite transitive. Le diocèse du lieu où résident les membres n'est pas ajouté automatiquement.

#### Exemple D — Sanctuaire doté d'un propre local

```text
propre du sanctuaire (alia/)
  └── include → propre diocésain
                     └── include → propre de conférence
                                          └── inclusion implicite → generale/
```

Le sanctuaire inclut le propre diocésain si la composition liturgique retenue le requiert. Le propre diocésain conserve sa propre composition ; le sanctuaire n'a pas à recopier la relation vers la conférence ni à connaître toute la chaîne en amont. Pour un complexe comprenant plusieurs églises, le calendrier de chaque église doit être distingué de celui de l'institution du sanctuaire lorsque les calendriers applicables diffèrent.

#### Exemple E — Propre régional ou supra-national

Si un propre régional ou supra-national devait exister sans relever proprement d'une conférence épiscopale unique, il serait néanmoins rangé dans `conferentiarum/`, conformément à la convention de classement retenue. Il ne faut pas créer un dossier `regiones/`.

#### Exemple F — Andorre / Urgell (exemple non prioritaire)

Le territoire de la Principauté d'Andorre appartient au diocèse d'Urgell, dont le territoire comprend également des paroisses situées en Espagne. L'évêque d'Urgell participe à la Conférence épiscopale espagnole. Le *Calendario Litúrgico-Pastoral* 2025-2026 de la CEE distingue explicitement, dans les calendriers du 8 septembre, « Urgel (territorio de Andorra): Nuestra Señora de Meritxell (S) » et « Urgel (territorio de Cataluña): Nuestra Señora de Nuria (S) ».

Ces éléments illustrent la possibilité de propres locaux distincts à l'intérieur d'un même diocèse. Ils ne constituent pas un chantier d'investigation prioritaire : quelle que soit la composition liturgique finalement applicable, elle pourra être exprimée par la chaîne `include` du propre cible.

#### Exemple G — Lourdes (exemple non prioritaire)

Lourdes illustre le principe de composition locale : le propre de chaque église particulière reprend le propre diocésain ou religieux pertinent, puis ajoute les célébrations qui lui sont propres. La norme universelle n. 52 c confirme ce modèle. Il faut éviter de traiter « le Sanctuaire de Lourdes » comme un calendrier d'église unique si plusieurs basiliques et églises ont des calendriers propres distincts.

Les anniversaires de dédicace documentés par le Sanctuaire comprennent notamment : basilique Saint-Pie X (25 mars), crypte (19 mai), basilique de l'Immaculée Conception (2 juillet), basilique du Rosaire (6 octobre). Ces détails restent des exemples documentaires, non des arbitrages nécessaires au modèle. La vérification exhaustive des rangs locaux et des calendriers approuvés n'est pas prioritaire pour la conception de Forge.

### 6.5 Sélection du calendrier cible et nommage des artefacts Forge

La commande Forge désigne le propre racine à compiler ; Forge résout ensuite sa composition. L'opérateur n'a pas à connaître ni à énumérer les sources transitives.

Forme de commande proposée :

```bash
kal-forge build \
    --rite romanus \
    --target dioecesana/sancti_stephani \
    --corpus ./corpus \
    --out ./artifacts \
    --i18n
```

`--target` désigne l'identifiant du propre racine, relatif à `corpus/<rite>/`. Il n'est pas une juridiction déduite par Forge. Pour plusieurs calendriers, la répétition de `--target` dans une même invocation est proposée :

```bash
kal-forge build \
    --rite romanus \
    --target generale \
    --target conferentiarum/galliae \
    --target dioecesana/sancti_stephani \
    --target alia/fratrum_minorum \
    --corpus ./corpus \
    --out ./artifacts \
    --i18n
```

**Convention de nommage proposée :**

```text
<rite>_<target-path-normalized>.kald
<rite>_<target-path-normalized>_<locale>.lits
```

La normalisation proposée remplace les `/` de l'identifiant cible par `_`, sans perdre le préfixe de catégorie.

Exemples :

```text
romanus_generale.kald
romanus_generale_en_EN.lits
romanus_generale_fr_FR.lits
romanus_generale_la.lits

romanus_conferentiarum_galliae.kald
romanus_conferentiarum_galliae_fr_FR.lits
romanus_conferentiarum_galliae_la.lits

romanus_dioecesana_sancti_stephani.kald
romanus_dioecesana_sancti_stephani_fr_FR.lits
romanus_dioecesana_sancti_stephani_la.lits
```

Cette convention corrige le défaut observé dans l'arbre actuel de `artifacts`, où certains `.lits` linguistiques sont nommés seulement `en_EN.lits` ou `fr_FR.lits` sans le préfixe de leur calendrier cible. Chaque `.lits` doit porter l'identité de la même cible que son `.kald`.

La découverte automatique des langues disponibles à partir de la composition est la direction naturelle, mais les détails de sélection (`--i18n`, éventuelle option répétable `--lang`, langues disponibles et fallback) doivent être vérifiés contre la CLI existante avant de devenir un contrat. La répétition de `--target` est également une proposition, pas une syntaxe confirmée.

L'ancien `--scope` et son parcours automatique `universale → continentalia/* → nationalia/* → dioecesana/* → ordines/*` sont obsolètes. La nouvelle commande ne doit pas reconstituer cette hiérarchie.

### 6.6 Déterminisme de la composition résolue

Pour une cible et une année de compilation données, Forge doit résoudre une chaîne reproductible :

- le propre racine sélectionné, s'il possède une entrée historique applicable à cette année ;
- au plus un propre directement inclus par chaque propre actif, selon l'entrée `history` sélectionnée pour **cette même année** ;
- les inclusions transitives jusqu'au propre de conférence éventuel et au propre général ;
- le même ensemble ordonné de sources et les mêmes relations de spécificité pour les branches `.kald` et `.lits`.

Le graphe est une propriété du corpus et des règles implicites du rite. Il ne dépend ni de la géographie calculée par Forge, ni de la profondeur d'un chemin, ni de l'ordre fortuit de découverte des fichiers. La relation `include` donne une chaîne de spécificité : le propre racine est le plus particulier ; le propre général est le plus général.

Toutes les entrées historiques de la chaîne sont évaluées pour une seule et même année de compilation. Forge ne doit jamais résoudre un maillon à partir d'une période historique puis son parent à partir d'une autre année. Les cycles et références inconnues restent des erreurs de compilation.

### 6.7 Matérialisation à un instant T et changements en cours d'année

Le README général du projet formule le paradigme ainsi :

> Ce projet repose sur un changement de paradigme : la donnée liturgique n'est pas traitée comme un algorithme perpétuel, mais comme une **vue matérialisée** d'un état du droit à un instant T.

Cette formulation est cohérente avec la responsabilité de Forge : elle matérialise un état déterminé du corpus et du droit applicable ; l'Engine consulte ensuite le binaire produit, sans reconstituer des rattachements historiques ni appliquer de règles juridictionnelles au runtime.

La résolution d'une composition doit donc être cohérente à un même instant de référence. Dans le modèle actuellement décrit par `from` / `to`, la sélection historique est toutefois exprimée par années. Un changement juridique prenant effet au milieu d'une année — création d'un diocèse le 26 décembre 1970 dans l'exemple de Saint-Étienne — ne peut pas être représenté exactement par une simple borne annuelle sans choisir une convention de snapshot.

**Limite identifiée, dont le traitement technique reste ouvert :** le modèle ne prétend pas résoudre automatiquement les changements de composition infra-annuels. La revue ciblée du code devra établir précisément si l'instant T est déjà représenté par une date de compilation, par une année de calendrier ou par une autre clé temporelle. Il ne faut pas introduire prématurément une granularité journalière, un découpage automatique d'artefacts ou une logique runtime. Si un besoin réel de précision infra-annuelle apparaît, il fera l'objet d'un arbitrage séparé sur la granularité de la vue matérialisée.

La séparation de calendriers cibles constitue en revanche une solution simple aux changements de titulaire ou de périmètre qui ne doivent pas être inférés : un programme peut charger le binaire du propre cible approprié, au lieu d'attendre de Forge qu'elle reconstitue la succession institutionnelle d'un territoire.

## 7. Spécificité des sources, fusion des données et préséance liturgique

Ces notions sont liées, mais ne doivent pas être confondues.

### 7.1 Spécificité induite par les inclusions

**Principe retenu : le plus particulier surcharge le plus général.**

Pour une relation `A → B` signifiant que le propre `A` inclut le propre `B` :

- `B` contribue à la composition du calendrier construit à partir de `A` ;
- `A` est plus particulier que `B` dans cette composition ;
- les données définies par `A` prévalent sur les données concurrentes de `B`.

La résolution du graphe fournit ainsi une relation de spécificité. Pour traiter les données, les sources sont conceptuellement appliquées du général vers le particulier : le calendrier général, puis les sources qu'il est nécessaire d'inclure, puis les propres de plus en plus spécifiques, jusqu'au propre racine.

Exemple de la France et de Saint-Étienne : la date de l'Épiphanie fournie par le propre général est surchargée par celle du propre de France ; le propre diocésain n'apporte rien pour cette donnée et hérite donc de la valeur déjà résolue. Pour une célébration ou un rang propre à Saint-Étienne, le propre diocésain fournit au contraire la valeur plus spécifique.

Cette règle de spécificité porte sur les données du propre et leur résolution. Elle ne transforme pas le graphe en hiérarchie juridictionnelle.

### 7.2 Sémantique de fusion des données

**Arbitrages retenus par le développeur :**

1. La fusion s'effectue d'abord par célébration (fête), puis par champ.
2. Tous les champs d'une définition `.kald` peuvent être remplacés par une source plus spécifique lorsqu'elle fournit une nouvelle valeur.
3. Une source plus spécifique ne remplace pas intégralement la définition de fête : elle surcharge les champs qu'elle redéfinit et hérite des autres champs des sources moins spécifiques.
4. Les champs i18n du `.lits`, notamment les labels, descriptions et annotations, suivent la même logique de surcharge par spécificité : une valeur plus particulière remplace la valeur plus générale correspondante.
5. L'absence d'un champ dans la source plus spécifique signifie « pas de surcharge » ; elle ne supprime pas la valeur héritée.
6. Une célébration qui n'existe que dans une source particulière est simplement ajoutée à la composition résolue.
7. Il n'existe pas de mécanisme générique de suppression d'une célébration ou d'un champ. Les déplacements de célébrations sont exprimés par les données YAML de la célébration, par exemple via une propriété `mobile` et son ancre, plutôt que par une suppression suivie d'une recréation.

Exemple fourni pour le déplacement de l'Épiphanie dans le propre de France :

```yaml
version: 1
category: 0
class: lord
mobile:
  anchor: epiphania_dominica
  offset: 0
history:
  - precedence: 2
    nature: sollemnitas
    color: albus
```

Les champs temporels optionnels existants, par exemple `from` implicitement égal à `1969` et `to` implicitement ouvert (`~`), relèvent des règles de parsing/résolution déjà gérées par la Forge. Il n'est pas nécessaire de réinventer ici une sémantique générale des champs absents, nuls et vides : il faudra préserver et vérifier le comportement existant au moment de la réconciliation technique.

Le développeur indique que la Forge de l'ancien modèle `nationalia/` gérait déjà une grande partie de ces comportements. Le dépôt local est actuellement instable à la suite du déplacement de la hiérarchie des fichiers YAML ; aucune validation empirique ne doit être demandée à ce stade. Le chantier de composition doit d'abord préserver les comportements éprouvés et changer la sélection des sources, plutôt que réécrire le moteur de merge.

### 7.3 Absence de sources sœurs concurrentes

La proposition `include` au singulier impose au plus un propre amont direct par source et période de validité. Avec la résolution transitive, la composition applicable à une année donnée est une chaîne. Le cas de deux sources sœurs incomparables, qui avait conduit à envisager un échec en cas de valeurs contradictoires, ne se présente donc plus dans le modèle retenu.

La décision antérieure d'échec pour les conflits entre sources incomparables est **supersédée comme mécanisme de résolution**, puisque le modèle ne produit plus de branches concurrentes. Si la structure temporelle historique devait permettre plusieurs relations, elle devra garantir qu'elles ne se chevauchent pas : au plus une valeur de `include` peut être applicable à une année donnée.

Les contradictions entre deux définitions d'une même fête et d'un même champ dans une chaîne sont résolues par la spécificité : la source la plus particulière qui fournit une valeur l'emporte. Cette règle ne modifie pas la préséance liturgique entre fêtes distinctes.

### 7.4 Préséance liturgique

La préséance entre célébrations est une règle du domaine liturgique : rangs, classes, transferts, concurrence le même jour, etc. Elle relève du modèle liturgique et de la résolution AOT, pas de l'ordre des sources ni de l'ordre de parcours des répertoires.

Une même célébration peut avoir un rang différent selon le calendrier particulier considéré. Le propre local peut donc surcharger, pour son calendrier cible, le rang apporté par une source plus générale. Cela ne signifie pas que le rang est calculé par le graphe : le graphe détermine quelle donnée de source prévaut ; la préséance liturgique utilise ensuite les données liturgiques ainsi résolues.

L'ADR-012 traite de la résolution AOT de la préséance. Il faudra le conserver dans son périmètre propre et vérifier que les nouveaux mécanismes de composition ne le contournent pas.

---

## 8. i18n et cohérence `.kald` / `.lits`

### 8.1 Invariant expressément retenu

**`i18n.rs` doit consommer exactement la même composition de sources que `ingestion.rs`.**

Il ne doit pas reconstruire indépendamment la sélection des sources, ni scanner le corpus selon une hiérarchie parallèle qui pourrait diverger de celle utilisée pour générer le `.kald`.

Pour un propre racine `R`, Forge résout une composition `P(R)` :

```text
propre racine R
      │
      ▼
résolution composition.yaml + inclusions implicites
      │
      ▼
composition résolue P(R)
      ├──→ ingestion / règles liturgiques ──→ .kald
      └──→ ingestion i18n / labels ─────────→ .lits(locale)
```

Le même résultat de résolution — mêmes sources et mêmes relations de spécificité — doit être utilisé des deux côtés. Les deux artefacts représentent le même calendrier cible.

### 8.2 Pourquoi cette contrainte est indispensable

Une divergence de sélection peut produire un `.kald` contenant une fête dont le `.lits` associé n'a pas les labels correspondants, ou inversement une projection de labels construite à partir d'un ensemble différent de célébrations.

L'architecture LITS vise précisément à résoudre en AOT la complexité des langues et des fallbacks. Il ne faut pas réintroduire un deuxième système de sélection dans le chemin i18n.

### 8.3 Règles de surcharge i18n retenues

- Une traduction plus spécifique surcharge toujours la traduction correspondante d'une source plus générale.
- Les labels, descriptions et annotations sont fusionnés par célébration puis par champ, comme les données structurelles.
- La recherche d'une traduction remonte la chaîne des propres du plus particulier vers le plus général. L'absence d'une traduction dans le propre racine ne masque pas une traduction disponible dans le propre inclus.
- Le latin est conservé par défaut seulement lorsqu'aucune traduction utilisable n'est trouvée dans la composition complète ; la production du `.lits` émet alors un warning.
- La composition i18n réutilise exactement la même chaîne de sources et les mêmes périodes de validité que la composition `.kald`.

Il faut distinguer deux axes qui ne doivent pas être confondus :

1. **Fallback entre propres** : remonter du propre cible vers ses propres inclus, du plus particulier au plus général. Cette règle est retenue.
2. **Fallback entre langues/locales** : conserver le mécanisme linguistique AOT déjà existant (par exemple les éventuels mécanismes de repli entre tags de langue). Sa règle exacte n'est pas redéfinie par le présent arbitrage et devra être vérifiée dans la Forge.

### 8.4 Invariants i18n existants à préserver

Selon l'architecture documentée dans l'ADR-011 et la note i18n du dépôt public :

- les labels et annotations sont externalisés des YAML structurels ;
- l'identité i18n se rattache à la fête (slug/identifiant) et à son historique ;
- la Forge sélectionne l'entrée temporelle appropriée ;
- les fallbacks linguistiques sont résolus en AOT ;
- le runtime ne réalise pas de fallback ni de recherche de dictionnaire métier ;
- les `.lits` sont liés au `.kald` correspondant par un identifiant/checksum de build.

Ces détails doivent être confirmés sur le code et les ADR locaux courants avant changement. La présente session ne décide pas d'une nouvelle structure YAML i18n.

### 8.5 Point d'attention documentaire

La note `docs/notes/i18n-yaml.md` du dépôt public décrit actuellement un *shadowing vertical* entre les anciens scopes `universale`, `nationalia/<id>` et `diocesana/<id>`. Cette description doit être comparée au graphe de composition et à sa relation de spécificité. La règle de fallback linguistique peut rester valide, alors que la sélection des sources et l'ordre territorial historique doivent être réconciliés avec le nouveau modèle.

---

## 9. Frontière Forge / canonicalisation / runtime

La sélection du propre racine et la résolution de sa composition appartiennent à l'orchestration de la Forge, en amont de la constitution du registre fusionné.

D'après les éléments de code examinés antérieurement :

- `main.rs` orchestre la commande et le pipeline ;
- `ingestion.rs` est le point d'entrée principal de l'ingestion des sources ;
- `registry.rs` contient le registre des fêtes et les opérations de fusion ;
- `i18n.rs` et `lits_writer.rs` construisent la projection de labels ;
- `variant_lock.rs` et les autres mécanismes de lock gèrent la stabilité des identifiants de variantes ;
- `canonicalization.rs` canonise une année à partir d'un `FeastRegistry` déjà constitué et ne choisit pas le propre racine ni ne résout `composition.yaml`.

Cette répartition est à confirmer sur le dépôt local courant. Elle donne néanmoins un point de départ pour placer la résolution de composition en amont de la fusion et de la canonicalisation. Les verrous FeastID/VariantID et les artefacts intermédiaires peuvent être réinitialisés : aucune rétrocompatibilité historique n'est requise pour le moment. Le contrôle essentiel est que les formats binaires et le contrat de lecture du runtime ne changent pas sans nécessité démontrée.

**Hypothèse de travail :** le chantier devrait concerner principalement le corpus, l'orchestration de Forge, l'ingestion, les verrous/identifiants, i18n, le CLI et la documentation. Une modification de l'Engine ne sera justifiée que si une décision validée change réellement le contrat binaire `.kald` ou `.lits`.

---

## 10. Conséquences documentaires et ADR

### 10.1 Ne pas traiter cette note comme un ADR

Cette note est un document de synthèse évolutif. Elle sert à conserver les arbitrages de domaine et à préparer la suite. Elle ne remplace pas un ADR et ne change aucun statut d'ADR.

Les ADR existants conservent leurs identifiants, dates et statuts historiques. Une revue ultérieure pourra :

- déterminer si un ADR porte principalement sur le domaine ;
- déterminer s'il porte principalement sur la technique ;
- identifier les ADR transversaux mêlant domaine et encodage technique ;
- repérer les décisions encore valides, partiellement dépassées ou contradictoires ;
- proposer une mise à jour ou un nouvel ADR sans réécriture silencieuse de l'historique.

### 10.2 ADR et documents à examiner en priorité

D'après l'arborescence publique générée le 30 novembre 2026, le dépôt comporte les ADR suivants :

- ADR-000 — Binary validation and integrity strategy ;
- ADR-001 — DoY resolution / season independence ;
- ADR-002 — Structural prohibition of transfers ;
- ADR-003 — Ordinal field separation ;
- ADR-004 — Retrograde transfers and canonicalization extension ;
- ADR-005 — Scopes versus flags for regional variants ;
- ADR-006 — Binary layout and vesperal projection ;
- ADR-007 — Slug neutrality ;
- ADR-008 — Tempus Ordinarium segment I resolution ;
- ADR-009 — Encoding of operational liturgical phases ;
- ADR-010 — Boundary normalization ;
- ADR-011 — Separation of structure/projection and i18n architecture (LITS) ;
- ADR-012 — AOT precedence resolution via flattening and class-based weighting.

Cette liste est celle de l'instantané public consulté, pas une garantie d'exhaustivité ou de fraîcheur de l'arbre local.

### 10.3 Points documentaires à examiner en priorité

**ADR-005 — Scopes versus flags**  
Le principe de rejet de flags globaux de région et de sélection de données à la compilation pourrait rester pertinent. En revanche, la hiérarchie illustrative `universale < nationale/<id> < diocesana/<id>` et l'ancien modèle national sont à confronter à la nouvelle taxonomie et à la composition explicite. Ne pas conclure que tout l'ADR est obsolète : isoler les décisions techniques conservables des hypothèses territoriales dépassées.

**ADR-011 — Architecture LITS**  
Le principe de séparation structure/projection et de résolution i18n AOT doit être préservé. En revanche, la sélection des sources i18n doit dépendre du même plan que l'ingestion structurelle. Une règle de sélection territoriale parallèle serait à réviser.

**`docs/notes/i18n-yaml.md`**  
La description actuelle du shadowing vertical entre scopes est un point de jonction direct avec le nouveau modèle. Conserver les règles de temporalité et de fallback seulement après vérification ; reconsidérer la sélection des sources.

**ADR-012 — Préséance**  
Maintenir une séparation explicite entre la relation de spécificité des sources, la fusion des données et la préséance liturgique. Vérifier que le nouveau graphe de composition ne change pas les règles métier de résolution des conflits entre célébrations.

**ADR-007 — Neutralité du slug**  
Le slug identifie la célébration et reste commun d'un propre à l'autre ; il ne doit pas encoder un statut liturgique temporel. Le déplacement d'un fichier vers un autre propre modifie sa provenance, pas l'identité de la célébration. Les anciens locks pouvant être reconstruits, aucune compatibilité historique n'est à préserver pour cette migration.

### 10.4 Classification future

La classification visée pour les ADR est :

- **ADR de domaine** : définitions liturgiques, catégories de calendriers, juridictions, règles de présence, rang, préséance, transferts et obligations ;
- **ADR techniques** : frontières Forge/runtime, représentation binaire, layout mémoire, hashing, locks, CLI, formats de fichiers et mécanismes d'ingestion ;
- **ADR transversaux** : une règle de domaine dont le contrat technique constitue une partie essentielle (ex. préséance calculée en AOT, scopes et leur représentation).

La classification est une aide de navigation, pas une hiérarchie normative. Un ADR transversal ne doit pas être artificiellement découpé si ses décisions sont indissociables.

---

## 11. Questions ouvertes — ne pas trancher implicitement

Les arbitrages déjà rendus sur le classement, le slug de célébration, le merge, le fallback entre propres et le schéma historique de composition ne doivent pas être rouverts sans contradiction réelle avec le dépôt local ou avec une règle liturgique dûment établie.

1. **Granularité exacte de l'instant T.** Le projet revendique une vue matérialisée d'un état du droit à un instant T, tandis que le schéma historique actuel exprime `from` / `to` en années. Il faut établir à la revue du code quelle est la clé temporelle réelle de compilation et comment elle s'articule avec les changements prenant effet au milieu d'une année. La limite infra-annuelle est identifiée ; son traitement technique reste à arbitrer après examen de la granularité réelle de la matérialisation. Aucune solution plus fine n'est décidée.
2. **Détails de validation de l'historique.** `history` est obligatoire ; `from` peut être omis lorsqu'une seule période implique sans ambiguïté le défaut `1969` ; `to` reste facultatif et la période finale peut être ouverte. Les règles exactes de validation des périodes successives (bornes explicites, continuité et détection de chevauchements) doivent être alignées sur le modèle historique existant et vérifiées au point de code.
3. **CLI définitive.** `--target <category>/<source-slug>` est la forme proposée ; la répétition de `--target` pour le batch est proposée mais doit être confrontée à la CLI actuelle.
4. **Découverte des langues et options i18n CLI.** Conserver la production des langues pertinentes de la composition et le comportement de `--i18n` ; confirmer si une sélection explicite répétable `--lang` est nécessaire et comment elle interagit avec les fallbacks linguistiques existants.
5. **Vérification technique ciblée du dépôt local.** Après stabilisation des déplacements YAML, vérifier que les comportements historiques de fusion par fête/champ, de temporalité, de résolution des déplacements liturgiques et de fallback i18n sont conservés. Vérifier également que `.kald` et `.lits` consomment exactement le même plan de composition. Ne pas réécrire ces mécanismes sans nécessité démontrée.
6. **Réconciliation documentaire et ADR.** Actualiser les guides, exemples et ADR concernés après stabilisation des invariants ; ne pas transformer une proposition de ce document en décision normative sans validation.

**Cas d'illustration non prioritaires :** Andorre / Urgell et les églises du Sanctuaire de Lourdes restent des scénarios qui démontrent la capacité d'expression du modèle. Leur composition liturgique exacte n'est pas un préalable à la revue du code.

**Sujets explicitement hors périmètre immédiat :** reconstitution automatique des anciennes limites territoriales et des titulaires successifs d'une juridiction ; résolution juridictionnelle infra-annuelle ; compatibilité ascendante des locks et artefacts historiques ; extension de la taxonomie à d'autres rites. Le corpus `ambrosianus/` reste un espace prévu « au cas où », mais le modèle romain n'est pas automatiquement généralisé à ce rite.

## 12. Chantier proposé, dans l'ordre

Ce plan est une séquence de travail proposée ; il ne constitue pas un engagement d'implémentation.

### Étape A — Stabiliser les définitions de domaine

1. Préserver les catégories actuelles `generale`, `conferentiarum`, `dioecesana`, `alia` et leurs frontières, en maintenant la taxonomie Option B.
2. Documenter la différence entre calendrier général, propre de conférence, propre diocésain et propres religieux/locaux.
3. Constituer des cas représentatifs : Saint-Étienne, Monaco, un institut religieux, un sanctuaire, une conférence couvrant plusieurs États, un diocèse transfrontalier et un territoire ultramarin.
4. Déterminer, pour chaque cas, les inclusions de composition réellement requises ; ne pas les déduire du seul titulaire ou de la géographie.
5. Traiter séparément le calendrier propre d'une famille religieuse et le calendrier d'une église particulière qui reprend le propre religieux pertinent.

### Étape B — Définir les invariants de composition et de fusion

1. Définir l'identité du propre racine comme sélecteur du calendrier cible, sans ajouter pour l'instant de registre de cibles indépendant.
2. Implémenter et tester le schéma `composition.yaml` retenu : `history` obligatoire, `include` scalaire facultatif par période, `from` avec défaut `1969` dans le cas non ambigu, `to` facultatif et période finale ouverte.
3. Formaliser les inclusions implicites : propre général obligatoire ; chaque propre de conférence directement associé au général.
4. Définir les conditions de validité de la chaîne : références, cycles, sélection historique pour une même année et déterminisme.
5. Formaliser la règle de fallback : avant l'applicabilité du propre racine, général seul ; aucun rattachement à un prédécesseur institutionnel n'est inféré.
6. Formaliser la relation de spécificité : une source qui inclut une autre est plus particulière que celle qu'elle inclut.
7. Préserver la fusion par célébration puis par champ, sans tombstone générique ; les déplacements sont représentés par les données de célébration.
8. Établir que la composition résolue est l'unique entrée de sélection pour les deux branches `.kald` et `.lits`.

### Étape C — Relecture technique ciblée du dépôt local

Ne pas faire un audit général. Le développeur indique que l'ancienne Forge gérait déjà une grande partie des règles de fusion, des défauts temporels et de la résolution. L'arbre local est actuellement instable depuis le déplacement de la hiérarchie YAML : ne pas demander de test empirique avant stabilisation de cette réorganisation. À la reprise, vérifier de façon ciblée la préservation des comportements existants et la nouvelle sélection des sources ; ne pas réécrire le merge sans nécessité démontrée. Demander ou produire des rapports ciblés sur les jonctions suivantes :

- `crates/forge/src/main.rs` : orchestration des commandes et mode batch ;
- `crates/forge/src/ingestion.rs` : sélection et ingestion des sources ;
- `crates/forge/src/registry.rs` : règles exactes de merge ;
- `crates/forge/src/i18n.rs` : sélection indépendante éventuelle et consommation des sources ;
- `crates/forge/src/lits_writer.rs` : matérialisation `.lits` ;
- `crates/forge/src/variant_lock.rs` et `lock.rs` : identité et stabilité des IDs ;
- `crates/forge/src/parsing.rs` et `resolution.rs` : frontières entre parsing, règles et résolution ;
- `crates/forge/src/canonicalization.rs` : vérifier qu'elle reçoit bien un registre déjà constitué et ne prend pas la responsabilité de sélectionner les scopes ;
- README, guide Forge, documentation i18n, post-mortem et ADR concernés.

L'objectif est de tracer un seul flux de données réel, depuis la sélection du propre racine et la résolution de `composition.yaml` jusqu'au `.kald` et au `.lits`, puis de comparer ce flux aux invariants validés. Aucun changement de code ne doit être supposé nécessaire avant cette analyse.

### Étape D — Réconcilier documentation et ADR

1. Mettre à jour la documentation du corpus et les exemples CLI seulement après validation du modèle.
2. Mettre à jour ou compléter le post-mortem du classement par pays si la nouvelle taxonomie le nécessite.
3. Examiner ADR-005 et ADR-011 en priorité, puis ADR-012 et ADR-007 pour les interactions.
4. Inventorier tous les ADR existants et les classer domaine / technique / transversal.
5. Préserver les IDs, dates et statuts historiques ; signaler explicitement les passages supersédés ou partiellement dépassés.
6. Si nécessaire, proposer un ADR de domaine distinct des ADR purement techniques, mais ne pas créer un nouvel ADR avant de connaître précisément les contradictions à résoudre.

### Étape E — Implémentation, uniquement après validation

Une fois les invariants et le plan adoptés :

1. rédiger un handoff ciblé pour l'agent d'implémentation choisi ;
2. définir les tests de composition et les tests de cohérence `.kald` / `.lits` avant de modifier l'architecture ;
3. effectuer des changements minimaux dans la Forge ;
4. valider le déterminisme, la reconstruction des locks, les builds reproductibles et les cas de composition ;
5. vérifier qu'aucune modification runtime n'a été introduite sans nécessité démontrée.

Les verrous d'identifiants peuvent être reconstruits ; aucun travail de migration compatible avec les anciens artefacts n'est requis. Le contrat binaire du runtime reste toutefois à préserver sauf décision distincte.

La méthode de revue recommandée reste : **invariant → test → API minimale → commit limité**. Toute extension « tant qu'on y est » doit être exclue du périmètre si elle ne répond pas à un invariant validé.

---

## 13. Exemples de tests d'acceptation du modèle

Ces exemples sont des scénarios conceptuels. Ils ne prescrivent pas encore une API de test.

| Scénario | Composition / résultat attendu | Propriété vérifiée |
|---|---|---|
| `history` absent | Échec de validation du propre | `history` est obligatoire. |
| Historique unique sans `from` | `from` vaut `1969` | Le défaut exprime le début minimal du *Novus Ordo*, pas une date de création institutionnelle. |
| Historique avec une période sans `include` | Propre racine + général implicite | L'absence d'`include` n'est pas une erreur et n'ajoute aucun propre intermédiaire. |
| Diocèse rattaché à un propre de conférence | Racine diocésaine → `include` conférence → général implicite | Le diocèse désigne un seul propre amont ; aucune déduction par pays ISO. |
| Diocèse sans propre de conférence à inclure | Racine diocésaine + général implicite | `include` absent est valide. |
| Propre de conférence compilé directement | Conférence + général implicite | Aucun `composition.yaml` n'est requis pour lier la conférence au général. |
| Propre d'un institut | Propre `alia/` + général implicite, éventuellement une chaîne `include` explicitement établie | Le diocèse n'est pas une couche automatique du calendrier de l'institut. |
| Saint-Étienne avant 1970 | Général seul | Une source dont aucune entrée historique n'est applicable ne contribue pas ; Forge ne recherche pas automatiquement l'ancien diocèse de rattachement. |
| Saint-Étienne à partir de 1970 | Saint-Étienne → conférence de France → général | Le propre local actif hérite de la composition déclarée ; le choix annuel ne prétend pas résoudre une transition infra-annuelle. |
| Calendrier historique de Lyon | Binaire distinct explicitement ciblé sur le propre de Lyon | Le consommateur choisit le calendrier voulu ; Forge ne déduit pas la succession territoriale. |
| Église particulière | Église locale → propre diocésain ou religieux pertinent → chaîne amont → général | Le calendrier de l'église reprend le propre pertinent complet, puis ajoute ses célébrations locales. |
| Épiphanie dans le calendrier de Saint-Étienne | Général : 6 janvier ; conférence : dimanche suivant ; diocèse : aucune surcharge | La valeur de conférence est héritée par le diocèse. |
| Même célébration définie dans plusieurs propres de la chaîne | Fusion par slug de célébration, puis par champ ; la valeur du propre le plus spécifique prévaut | Slug commun, provenance conservée, héritage des champs absents. |
| Résolution transitive pour une année donnée | Toutes les entrées `history` de la chaîne sont sélectionnées pour la même année | Aucun maillon ne doit être résolu sur une autre année. |
| Entrées historiques successives | Une seule période est applicable pour l'année retenue | Pas de double parent ni de priorité de composition. |
| Changement juridique en cours d'année | La limite de la granularité annuelle est explicite ; pas de résolution infra-annuelle implicite | La compilation reste une vue matérialisée cohérente, sans inventer une précision que le schéma n'exprime pas. |
| Cycle | Échec de résolution/compilation | La chaîne est validée avant ingestion. |
| Référence absente ou invalide | Échec de résolution/compilation | Toute référence doit désigner un propre existant et valide. |
| Source présente dans le corpus mais non atteinte depuis la racine | Aucun effet sur la cible | La simple présence dans le corpus ne vaut pas inclusion. |
| Même composition, sorties `.kald` et `.lits` | Un résultat de résolution partagé | Les deux artefacts utilisent exactement les mêmes sources et périodes. |
| Langue absente du propre racine mais disponible dans un propre inclus | La traduction du propre le plus proche qui la fournit est héritée | Fallback entre propres du plus particulier au plus général. |
| Aucune traduction dans la composition | Latin conservé avec warning pendant la production du `.lits` | Fallback final explicite et observable. |
| Nommage des artefacts i18n | `romanus_<target>_<locale>.lits` | Aucun `.lits` ne perd l'identité du calendrier cible. |

## 14. État de décision consolidé au 1er décembre 2026

| ID | Sujet | État | Décision / formulation de référence |
|---|---|---|---|
| D-01 | Classement par pays | Retenu | Abandon du modèle `nationalia/<ISO>` comme identité normative des sources. |
| D-02 | Scope continental | Retenu | Aucun scope continental autonome ne doit être créé par simple commodité géographique. |
| D-03 | Fondement territorial | Principe retenu | Les propres suivent leurs périmètres liturgiques réels, pas les frontières politiques. |
| D-04 | Arborescence | Retenu | Pas de hiérarchie de dossiers représentant une chaîne canonique ou géographique. |
| D-05 | Taxonomie des dossiers | Retenu | Les dossiers actuels sont `generale/`, `conferentiarum/`, `dioecesana/`, `alia/`. |
| D-06 | Signification des dossiers | Retenu | Taxonomie Option B : les catégories classent les propres eux-mêmes, pas les institutions qui les produisent ou en sont titulaires. |
| D-07 | `alia/` | Retenu pour l'instant | Catégorie résiduelle pour les autres propres particuliers ; pas une catégorie canonique officielle. |
| D-08 | Catégorie religieuse | Retenu | Ne pas conserver `ordines/` comme catégorie englobante ; `religiosa/` serait trop restrictive. |
| D-09 | Relation conférence / diocèse | Retenu | Aucun rattachement n'est déduit de la géographie ; le propre diocésain déclare explicitement son unique propre amont lorsqu'il y a lieu. |
| D-10 | Calendrier religieux et calendrier d'église locale | Retenu | Le calendrier d'une église particulière reprend le propre diocésain ou religieux pertinent avant d'ajouter ses célébrations locales ; le calendrier propre d'une famille religieuse n'inclut pas automatiquement le diocèse. |
| D-11 | Composition des sources | Retenu | Le propre racine sélectionné définit le calendrier cible ; sa composition est résolue par inclusion transitive. |
| D-12 | Modèle conceptuel | Principe retenu | Distinguer conceptuellement source, calendrier cible et composition résolue ; aucun registre indépendant de cible n'est justifié. |
| D-13 | Cohérence i18n | Retenu | `.lits` et `.kald` consomment exactement la même composition résolue. |
| D-14 | Spécificité, fusion et préséance | Retenu | Le plus particulier surcharge le plus général ; merge par célébration puis par champ ; aucun tombstone générique ; préséance liturgique distincte. |
| D-15 | Runtime | Principe retenu | La refonte Forge ne doit pas imposer de changement au contrat binaire ou au runtime sans nécessité démontrée. |
| D-16 | ADR | À entreprendre | Inventorier et classer les ADR domaine / technique / transversaux sans altérer leur historique. |
| D-17 | Nom du dossier du calendrier général romain | Retenu | `generale/` désigne le *Calendarium Romanum generale* au singulier. |
| D-18 | Moment de sélection | Retenu | La commande Forge sélectionne le propre racine au moment de la compilation ; Forge résout le reste de la composition. |
| D-19 | Identifiant de source/cible | Principe retenu | Chemin relatif à la racine du rite, incluant la catégorie et le slug du propre, par exemple `dioecesana/sancti_stephani`. |
| D-20 | Fichier de composition | Retenu | `composition.yaml` à la racine d'un propre ; `graph.yaml` et `index.yaml` non retenus. |
| D-21 | Relation directe | Retenu | `include` est un scalaire facultatif dans chaque entrée de `history` : zéro ou un propre amont direct par période. |
| D-22 | Inclusions transitives | Retenu | Une source incluse peut elle-même déclarer son `include` dans son historique ; Forge résout la chaîne transitivement pour la même année. |
| D-23 | Calendrier général implicite | Retenu | Le propre général du rite est toujours inclus, sans déclaration répétée. |
| D-24 | Propres de conférence | Retenu | Chaque propre de conférence est directement et implicitement lié au général ; il ne nécessite pas de `composition.yaml` pour cette relation. |
| D-25 | Validité de la chaîne | Retenu | Référence inconnue ou cycle invalide = erreur de compilation ; au plus un parent est applicable et tous les maillons sont résolus pour la même année. |
| D-26 | Sources incomparables | Supersédé / non applicable | L'ancien scénario de sources sœurs incomparables est éliminé par `include` unique ; aucun algorithme de priorité entre parents concurrents n'est requis. |
| D-27 | Fusion structurelle | Retenu | Fusion par célébration puis par champ ; tous les champs sont surchargeables ; une source spécifique conserve les champs hérités qu'elle ne redéfinit pas ; les célébrations nouvelles sont ajoutées. |
| D-28 | Suppression et transfert | Retenu | Aucun mécanisme générique de suppression ; les déplacements se déclarent dans les données YAML de la célébration (par exemple `mobile.anchor`). |
| D-29 | Fallback i18n entre propres | Retenu | Recherche du plus particulier au plus général ; si aucune traduction n'est disponible dans la composition complète, latin conservé et warning. |
| D-30 | Calendrier d'église particulière | Retenu | Selon *Normae universales*, n. 52 c, l'église reprend le propre diocésain ou religieux pertinent puis ajoute ses célébrations propres ; aucune sélection partielle du propre amont. |
| D-31 | `conferentiarum/` | Retenu | Un éventuel propre régional ou supra-national sans conférence unique sera rangé dans `conferentiarum/` ; pas de dossier `regiones/`. |
| D-32 | Historique de composition | Retenu | `history` est obligatoire ; il décrit les périodes successives. `from` peut être omis lorsque l'historique à une seule période rend le défaut `1969` non ambigu ; `to` est facultatif, déduit de la période suivante lorsqu'il est omis et ouvert pour la dernière période. `include` est facultatif par entrée. |
| D-33 | Slugs de célébration | Retenu | Une même célébration conserve le même slug dans tous les propres et dans les différentes langues ; le chemin du propre identifie la source et sa provenance. |
| D-34 | Nommage `.kald` / `.lits` | Proposition | Préfixer chaque artefact par `romanus_<target-normalized>` ; remplacer `/` du chemin cible par `_` et ajouter `_<locale>` pour `.lits`. |
| D-35 | CLI `--target` | Proposition | Sélectionner la source racine avec `--target <category>/<slug>` ; répétition de `--target` proposée pour le batch, à vérifier contre la CLI existante. |
| D-36 | Locks historiques | Hors contrainte de compatibilité | `FeastID`, `VariantID` et locks peuvent être reconstruits ; aucune rétrocompatibilité avec les anciens artefacts n'est exigée. |
| D-37 | Autres rites | Hors périmètre immédiat | `corpus/ambrosianus/` est prévu à titre éventuel ; aucune généralisation du modèle romain n'est décidée. |
| D-38 | Andorre / Urgell | Exemple non prioritaire | Cas limite illustratif ; la règle concrète pourra être inscrite dans la composition sans mécanisme particulier. |
| D-39 | Lourdes | Exemple non prioritaire | Cas de calendrier local illustratif ; pas de validation exhaustive des calendriers du Sanctuaire requise pour stabiliser le modèle. |
| D-40 | Source non encore applicable | Retenu | Si aucune entrée de `history` du propre racine n'est applicable à l'année considérée, le propre ne contribue pas et le calendrier général sert de fallback. Aucun ancien titulaire territorial n'est recherché automatiquement. |
| D-41 | Succession territoriale | Retenu | Un calendrier historique d'une ancienne juridiction se compile comme une cible distincte ; le programme consommateur choisit le binaire correspondant. Forge ne reconstitue pas les anciennes limites ni les transferts de territoire. |
| D-42 | Vue matérialisée et milieu d'année | Principe retenu / question ouverte | La compilation matérialise un état du droit à un instant T. Le schéma `from` / `to` est annuel et ne représente pas exactement une bascule infra-annuelle ; la granularité réelle de T et le traitement éventuel de cette limite restent à examiner dans le code. Aucune résolution runtime n'est présumée. |

## 15. Références documentaires

### Sources canoniques et liturgiques

1. **Code de droit canonique, canon 368 et canons 368–374**, texte français officiel du Saint-Siège :  
   <https://www.vatican.va/archive/cod-iuris-canonici/fra/documents/cic_libro2_cann368-374_fr.html>
2. **Code de droit canonique, texte latin**, canons 368 et suivants :  
   <https://press.vatican.va/archive/cod-iuris-canonici/latin/documents/cic_liberII_la.html>
3. **Sacrée Congrégation pour le Culte Divin, Instruction `Calendaria particularia`, 24 juin 1970**, notamment nos 13–16 :  
   <https://www.cultodivino.va/content/dam/cultodivino/documenti/Calendaria-particularia.pdf>
4. **Décret d'application du canon 838, 22 octobre 2021**, notamment section 50–52 :  
   <https://www.vatican.va/roman_curia/congregations/ccdds/documents/rc_con_ccdds_doc_20211022_decreto-can838-cdc_fr.html>
5. **Normae universales de anno liturgico et de Calendario**, notamment nn. 52, 59, texte publié dans *Notitiae* 46 (1969), pp. 173–176 :  
   <https://www.cultodivino.va/content/dam/cultodivino/rivista-notitiae/1960/notitiae-05-%281969%29/Notitiae-046-1969.pdf#page=58>
6. **Conférence épiscopale espagnole — nomenclateur du diocèse d'Urgell** (territoire d'Andorre inclus) :  
   <https://www.conferenciaepiscopal.es/wp-content/uploads/Nomenclator/urgell.pdf>
7. **Conférence épiscopale espagnole — calendrier liturgique-pastoral 2025-2026**, entrée du 8 septembre distinguant le territoire d'Andorre et celui de Catalogne dans le diocèse d'Urgell :  
   <https://www.conferenciaepiscopal.es/wp-content/uploads/2025/12/WEB_CLP-2025-2026.pdf>
8. **Conférence épiscopale espagnole — fiche de l'évêque d'Urgell**, membre de la CEE :  
   <https://www.conferenciaepiscopal.es/obispos/josep-lluis-serrano-pentinat/>
9. **Diocèse de Tarbes et Lourdes — FAQ**, rôle du diocèse envers le Sanctuaire :  
   <https://catholique65.fr/faq/>
10. **Sanctuaire Notre-Dame de Lourdes — mémoire des dédicaces des basiliques et de la crypte** :  
    <https://www.lourdes-france.com/memoire-de-la-dedicace-de-la-basilique-de-limmaculee-conception-a-lourdes/>  
    <https://www.lourdes-france.com/6-octobre-dedicace-de-la-basilique-du-rosaire/>  
    <https://www.lourdes-france.com/25-mars-1958-dedicace-de-la-basilique-souterraine-saint-pie-x/>
11. **Sanctuaire Notre-Dame de Lourdes — Notre-Dame de Lourdes et sainte Bernadette** :  
    <https://www.lourdes-france.com/les-membres-de-la-famille-notre-dame-de-lourdes/>  
    <https://www.lourdes-france.com/pelerin-dun-jour/activite-feter-sainte-bernadette-a-lourdes/>

### Documents du dépôt public consultés comme instantané de référence

> Les documents ci-dessous proviennent de la branche publique `main` consultée le 30 novembre 2026. Le développeur a signalé que le dépôt public peut ne pas refléter toutes les modifications locales récentes. Ils servent à orienter les vérifications, non à remplacer l'arbre de travail.

- README : <https://github.com/scriptura/liturgical-calendar/blob/main/README.md>
- Arborescence documentaire générée : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/generate/tree.md>
- Post-mortem du classement par pays : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/post-mortem/country-ranking-dead-end-fix.md>
- Note de portée temporelle du corpus : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/notes/note-arch-001-corpus-temporal-scope.md>
- ADR-005 — Scopes versus flags (sujet couvert par l'ADR-013 — Composition des sources) : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/architecture/adr/ADR-013-source-composition.md>
- ADR-007 — Neutralité du slug : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/architecture/adr/ADR-007-slug-neutrality.md>
- ADR-011 — Architecture LITS : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/architecture/adr/ADR-011-separation-of-structure-projection-and-i18n-Architecture-(LITS-System).md>
- ADR-012 — Préséance AOT : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/architecture/adr/ADR-012-aot-resolution-of-precedence-via-flattening-and-class-based-weighting.md>
- Note de structure YAML i18n : <https://github.com/scriptura/liturgical-calendar/blob/main/docs/notes/i18n-yaml.md>

---

## 16. Journal de révision

| Version | Date | Modifications |
|---|---|---|
| 0.1 | 2026-11-30 | Première consolidation de la session : abandon du classement par pays, taxonomie provisoire à quatre catégories, distinction entre calendrier diocésain et religieux, composition explicite, invariant de composition i18n identique, séparation ordre de merge / préséance, plan de travail et questions ouvertes. |
| 0.2 | 2026-11-30 | Adoption de `generale/` à la place de `universalia/` ; clarification que la composition est sélectionnée par la commande de Forge au moment de la compilation ; consignation de l'ancien `--scope` hiérarchique comme comportement obsolète et maintien de la nouvelle syntaxe CLI en question ouverte. |
| 0.3 | 2026-11-30 | Confirmation de la taxonomie Option B (catégories des propres, non des institutions) ; adoption de `composition.yaml`, des inclusions transitives et des liens implicites propre général / propres de conférence ; sélection du propre racine comme cible Forge ; formalisation du principe de surcharge du plus particulier sur le plus général ; distinction des conflits entre sources incomparables et de la préséance liturgique. |
| 0.4 | 2026-11-30 | Correction du modèle des calendriers d'églises particulières selon Normae universales n. 52 c : inclusion cumulative du propre diocésain ou religieux pertinent, sans sélection partielle ; adoption de l'échec par défaut pour les conflits de même champ entre sources incomparables ; formalisation de la fusion par fête/champ, de l'absence comme non-surcharge et de l'absence de suppression générique ; règles i18n de surcharge, latin + warning en fallback ; intégration des cas Andorre/Urgell et Lourdes comme exemples de référence, avec points liturgiques restant à vérifier ; confirmation de `conferentiarum/` comme catégorie de rangement de repli pour un éventuel propre régional/supra-national. |
| 0.5 | 2026-11-30 | Précision du cas de Lourdes : nouveau statut de sanctuaire national, distinction juridique sans séparation pastorale du diocèse, distinction entre calendrier de l'institution et calendriers des églises du complexe ; correction du rang diocésain marial (Marie patronne principale, 8 septembre fête de tout le diocèse ; 11 février commémore la première apparition sans rang local approuvé établi par les sources consultées) ; ajout des références diocésaines et de la CEF. |
| 0.6 | 2026-11-30 | Consolidation de la composition à parent unique (`include` scalaire), des identités de source et de célébration, du fallback i18n, de la proposition CLI `--target` et du nommage cible-préfixé des artefacts. Cette version contenait une graphie erronée du répertoire diocésain et laissait ouverte la représentation des rattachements successifs ; ces points sont corrigés ou arbitrés en 0.7. |
| 0.7 | 2026-12-01 | Correction de la graphie définitive `dioecesana/` ; adoption de `history` obligatoire pour `composition.yaml`, de `from` optionnel avec défaut `1969` lorsqu'il n'y a qu'une période, de `to` facultatif et de `include` scalaire facultatif par période ; résolution transitive pour une même année ; fallback au général avant l'applicabilité d'un propre ; absence de résolution automatique des anciens rattachements territoriaux (binaire distinct pour l'ancienne juridiction) ; consignation de la limite des changements en cours d'année au regard de la vue matérialisée à un instant T. |

**Règle de mise à jour :** toute nouvelle itération doit modifier cette note en conservant les distinctions de statut. Une proposition discutée ne devient pas une décision adoptée par simple présence dans le document. Les modifications importantes doivent être inscrites dans le journal de révision et, si nécessaire, reliées à un ADR spécifique.
