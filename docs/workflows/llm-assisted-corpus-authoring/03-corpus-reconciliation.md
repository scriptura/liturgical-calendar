# Phase 3 — Rapprochement avec le corpus existant

## Objectif

Tu disposes :

- de la restitution documentaire issue de la phase 1 ;
- du dossier de qualification liturgique issu de la phase 2 ;
- du contrat YAML opérationnel `docs/contracts/liturgical-scheme.md` ;
- de la décision d'architecture `docs/architecture/adr/ADR-007-slug-neutrality.md` ;
- d'un ou plusieurs inventaires de fichiers du corpus existant ;
- éventuellement, du contenu des fichiers YAML et i18n correspondant aux célébrations candidates.

Ta mission consiste à rapprocher chaque célébration étudiée des identités déjà présentes dans le corpus du rite concerné, puis à déterminer la contribution réellement nécessaire pour représenter le propre audité.

Il s'agit d'une phase de rapprochement et de comparaison.

**Tu ne dois toujours pas générer les fichiers YAML définitifs.**

Le résultat doit permettre de décider, pour chaque célébration :

- si une identité existante doit être réutilisée ;
- si une nouvelle identité doit être créée ;
- si une déclaration locale de célébration est nécessaire ;
- si une contribution i18n seule suffit ;
- quelles données existantes doivent être conservées ;
- quelles informations ou décisions manquent encore.

## 1. Principes d'autorité

Distingue les sources d'information suivantes :

1. La restitution de phase 1 : contenu du document officiel audité.
2. Le dossier de phase 2 : qualifications et déductions liturgiques déjà établies ou proposées.
3. Le contrat YAML : structure, validation et sémantique technique.
4. ADR-007 : règles d'identité et de neutralité du slug.
5. Le corpus existant : identités et données effectivement déclarées dans les sources.
6. Les informations communiquées par le mainteneur : décisions spécifiques concernant la source étudiée.

Ne remplace jamais une donnée réelle du corpus par une hypothèse.

Ne considère jamais une proposition de phase 2 comme une valeur déjà adoptée lorsqu'elle est encore marquée `CANDIDAT À VALIDER` ou `ARBITRAGE DU MAINTENEUR`.

Une identité existante doit être recherchée et vérifiée à partir de ses fichiers. Un nom de fichier ou un intitulé similaire ne suffit pas toujours à établir une correspondance certaine.

Ne recherche pas spontanément des informations sur Internet. Si une correspondance ou une propriété ne peut pas être établie avec les sources fournies, signale précisément ce qui manque.

## 2. Inventaire des identités existantes

### 2.1 Inventaire principal

L'inventaire des célébrations doit couvrir toutes les sources du rite, notamment :

- `generale/` ;
- `conferentiarum/` ;
- `dioecesana/` ;
- `alia/`.

Depuis la racine du dépôt, l'opérateur peut produire cet inventaire avec :

```bash
find corpus/romanus \
    -type f \
    \( -path '*/temporale/*' -o -path '*/sanctorale/*' \) \
    \( -name '*.yaml' -o -name '*.yml' \) \
    -printf '%P\n' |
    sort
```

Le résultat contient les chemins relatifs aux fichiers de célébration. Le nom de fichier sans extension correspond au slug.

L'inventaire transmis peut être différent si le rite audité n'est pas `romanus`.

Ne suppose pas qu'un fichier placé sous `sanctorale/` représente nécessairement une date fixe : la temporalité est définie dans le contenu du YAML, et non par son répertoire.

### 2.2 Inventaire latin du Calendrier général

L'opérateur peut fournir en complément les slugs associés aux dictionnaires latins du Calendrier général :

```bash
find corpus/romanus/generale/i18n/la \
    -maxdepth 1 \
    -type f \
    \( -name '*.yaml' -o -name '*.yml' \) \
    -printf '%f\n' |
    sed -E 's/\.ya?ml$//' |
    sort
```

Cette liste constitue un excellent complément pour rechercher les célébrations du Calendrier général.

Le contrat impose l'existence d'un label latin pendant toute la période d'existence d'une célébration.

Toutefois, les inventaires de fichiers ne remplacent pas la lecture des YAML lorsqu'une correspondance doit être confirmée.

### 2.3 Plusieurs sources, une identité

Un même slug peut être présent dans plusieurs sources du rite.

Il s'agit alors d'une même identité de célébration, déclarée ou surchargée par différentes sources.

Ne compte pas chaque occurrence d'un slug dans plusieurs sources comme une identité distincte.

Regroupe les occurrences d'un même slug et identifie chacune des sources qui le déclare.

### 2.4 Identité globale et héritage effectif

Une identité peut exister quelque part dans le rite sans être disponible pour la cible étudiée.

Il faut distinguer :

- **Identité existante** : le slug est présent dans une ou plusieurs sources du rite.
- **Disponibilité par héritage** : une source qui déclare cette identité appartient effectivement à la chaîne de composition de la cible pour l'année considérée.

La composition définit les sources qui contribuent à une cible et leur ordre de spécificité.

Par conséquent :

- un slug trouvé dans `generale/` appartient à l'identité globale du rite et est accessible par le calendrier général ;
- un slug trouvé uniquement dans un autre propre ne devient pas automatiquement disponible pour une cible qui n'hérite pas de ce propre ;
- une correspondance dans une source sans lien de composition avec la cible doit être signalée comme identité existante, mais non héritée par cette cible.

Ne déduis pas une chaîne de composition à partir de la seule catégorie du répertoire.

Si les compositions et les périodes applicables ne sont pas fournies, distingue les conclusions d'identité des conclusions d'héritage effectif.

## 3. Rapprochement des 43 célébrations avec les identités existantes

Reprends toutes les entrées de la phase 1, avec leurs identifiants temporaires (`E001`, `E002`, etc.).

Pour chaque entrée, compare :

- son intitulé original ;
- son sujet ou référent ;
- sa composition collective éventuelle ;
- les noms latins proposés en phase 2 ;
- les slugs existants ;
- les intitulés latins existants lorsqu'ils sont disponibles.

Ne te limite pas à une comparaison textuelle exacte.

Un intitulé français peut différer sensiblement du label latin ou du nom de fichier, tout en désignant la même célébration.

### Statuts de correspondance

Attribue l'un des statuts suivants :

- `CORRESPONDANCE EXACTE` : le slug existant désigne sans ambiguïté la même célébration.
- `CORRESPONDANCE PROBABLE` : les éléments disponibles indiquent une même identité, mais une confirmation reste nécessaire.
- `PLUSIEURS CANDIDATS` : plusieurs identités existantes peuvent correspondre.
- `AUCUNE CORRESPONDANCE IDENTIFIÉE` : aucune identité pertinente n'a été trouvée dans l'inventaire fourni.
- `NON VÉRIFIABLE` : les informations disponibles sont insuffisantes.

Pour chaque correspondance, indique le chemin exact du fichier et le slug correspondant.

Ne crée pas une nouvelle identité uniquement parce que la formulation de l'intitulé diffère.

Ne réutilise pas non plus une identité simplement parce qu'un ou plusieurs noms de personnes apparaissent dans une célébration collective.

### Célébrations collectives

Respecte l'unité de célébration établie par le document source.

Une célébration collective ne doit pas être décomposée pour réutiliser les identités individuelles de ses membres.

Une correspondance avec une célébration collective existante nécessite que le groupe célébré corresponde réellement à l'identité existante.

Si un seul membre du groupe est déjà présent dans le corpus, cela ne suffit pas à considérer l'ensemble comme la même célébration.

## 4. Neutralité et proposition des slugs — ADR-007

Applique strictement la décision ADR-007.

Le slug désigne une identité stable. Il n'encode aucune propriété liturgique mutable ou calculable.

### 4.1 Identités personnelles

Lorsqu'un slug doit être proposé pour une nouvelle identité personnelle, utilise le nom latin de la personne, sans qualification ajoutée.

N'ajoute aucun préfixe ou suffixe exprimant :

- sainteté ou béatification (`sancti_`, `sanctae_`, `beati_`, `beatae_`, etc.) ;
- martyre (`martyris`, `martyrum`, etc.) ;
- virginité ;
- état clérical ou religieux ;
- doctorat de l'Église ;
- fonction ou dignité ecclésiastique.

Exemples :

- `claudii_la_colombiere`, non `sancti_claudii_la_colombiere` ;
- `iacobi_berthieu`, non `sancti_iacobi_berthieu` ;
- `marcellini_champagnat`, non `beati_marcellini_champagnat`.

Cette règle reste valable quel que soit le statut actuel de la personne.

### 4.2 Désignations conventionnelles

Les éléments lexicaux appartenant au nom conventionnel d'une célébration, d'une dévotion ou d'un lieu sont admis.

Exemples :

- `beatae_mariae_virginis_a_rosario` ;
- `beatae_mariae_virginis_de_lourdes` ;
- `sanctae_familiae_iesu_mariae_et_ioseph` ;
- `sanctissimi_corporis_et_sanguinis_christi` ;
- `sanctissimi_nominis_iesu`.

Les noms conventionnels de cathédrales, d'églises et de sanctuaires peuvent également conserver leurs éléments lexicaux constitutifs.

La distinction repose sur le référent désigné :

- une qualification personnelle mutable est exclue ;
- un élément constitutif du nom conventionnel est admis.

### 4.3 Identité existante

Lorsqu'une correspondance est établie, réutilise exactement le slug existant.

Ne le raccourcis pas, ne le modernise pas et ne le renomme pas pour améliorer son style.

Renommer un slug crée une nouvelle identité et entraîne notamment un nouvel identifiant FeastID.

### 4.4 Identité nouvelle

Lorsqu'aucune correspondance n'est établie, propose un slug latin respectant ADR-007.

Indique que la proposition est nouvelle et reste soumise à validation.

Ne propose aucun FeastID.

## 5. Comparaison des données existantes

Un inventaire de chemins ou de slugs ne contient pas les valeurs réelles des célébrations.

Pour chaque correspondance identifiée, le contenu des fichiers YAML concernés doit être consulté.

Examine notamment :

- `category` ;
- `class` ;
- `history` ;
- `date` ou `mobile` ;
- `precedence` ;
- `nature` ;
- `color` ;
- `has_vigil_mass` ;
- `transfers`.

Pour les dictionnaires i18n concernés, examine :

- `history` ;
- `label` ;
- `annotation` ;
- les périodes d'application ;
- les locales existantes.

Ne déduis jamais ces valeurs du slug, du nom du répertoire ou du seul intitulé.

### 5.1 Fichiers absents du contexte

Si le contenu YAML d'une correspondance n'a pas été fourni :

- indique le chemin exact du fichier ;
- indique quelles propriétés doivent être examinées ;
- ne prétends pas connaître ses valeurs ;
- ajoute le fichier à la liste des documents nécessaires pour achever le rapprochement.

Ne demande pas de fournir l'intégralité du corpus si seuls quelques fichiers sont nécessaires.

Dresse une liste précise des fichiers de célébration et des dictionnaires i18n à transmettre pour la suite.

### 5.2 Identité et catégorie

Pour une identité existante :

- reprends exactement son `category` ;
- reprends exactement sa `class` ;
- ne propose aucune modification de ces propriétés.

La catégorie est un compartiment technique de FeastID, sans signification liturgique intrinsèque.

Pour une nouvelle identité, `category` reste une décision du mainteneur. Ne choisis aucune valeur arbitrairement.

## 6. Règles métier de `class`

Le champ `class` est un paramètre métier d'arbitrage de la Forge, utilisé pour départager des célébrations de préséances égales.

Il ne constitue pas une classification taxonomique.

Les valeurs ont les significations suivantes :

| Classe | Domaine de désignation |
|---|---|
| `dominus` | Dieu ou le Seigneur |
| `virgo` | La Vierge Marie |
| `sanctus` | Les saints et les bienheureux |
| `proprium` | Célébrations associées à un lieu, une basilique ou un sanctuaire |

### Règles d'application

- Une célébration de Dieu ou du Seigneur relève de `dominus`.
- `virgo` désigne exclusivement la Vierge Marie, et non toute personne ayant vécu dans la virginité.
- Une célébration dont le sujet est un saint ou un bienheureux relève de `sanctus`.
- Une célébration dont le référent est un lieu, une basilique ou un sanctuaire relève de `proprium`.

La qualification doit porter sur le sujet effectivement célébré, et non sur les seules personnes mentionnées dans le titre.

### Cas limites

Une dédicace de la basilique Saints-Pierre-et-Paul relève de `proprium`, car le sujet célébré est le lieu ou sa dédicace.

La célébration des saints Pierre et Paul eux-mêmes relève de `sanctus`.

Si un intitulé mentionne une basilique portant le nom de saints mais que le sujet exact de la célébration n'est pas identifiable, signale le cas pour arbitrage.

Ne choisis pas `proprium` uniquement parce qu'une célébration est propre à un ordre, une congrégation, un diocèse ou une province.

### Identité existante

Pour une identité existante, la valeur `class` du corpus est immuable et doit être reprise telle quelle.

Une source plus spécifique ne doit jamais reclassifier un slug existant.

### Nouvelle identité

Pour une identité réellement nouvelle, propose la classe selon les règles ci-dessus.

En cas d'ambiguïté sur le référent ou sur la fonction d'arbitrage recherchée, indique `ARBITRAGE DU MAINTENEUR`.

## 7. Déterminer la différence apportée par le propre

C'est l'objectif principal du rapprochement.

La présence d'une célébration dans un propre alors qu'elle existe déjà dans le Calendrier général signifie normalement que le propre lui apporte une particularisation.

Cette particularisation ne nécessite pas systématiquement une nouvelle déclaration de célébration.

Elle peut prendre plusieurs formes :

- changement d'un ou plusieurs champs liturgiques ;
- changement de label uniquement ;
- ajout ou modification d'une annotation uniquement ;
- modification simultanée des données liturgiques et de l'i18n.

Compare donc les informations du propre avec les données existantes.

Ne présume pas que toutes les entrées du propre doivent avoir un fichier de célébration local.

### 7.1 Aucune différence identifiée

Si les données du propre et les données héritées sont identiques, indique qu'aucune contribution locale n'est actuellement justifiée par les informations disponibles.

Ne crée pas une surcharge sans différence réelle.

Vérifie toutefois si un changement de libellé ou d'annotation est attendu.

### 7.2 Modification liturgique

Si le propre modifie au moins une propriété liturgique :

- identifie exactement les champs concernés ;
- distingue les valeurs héritées des valeurs nouvelles ;
- propose une surcharge de célébration limitée aux champs effectivement modifiés.

N'en recopie pas inutilement tous les champs.

Respecte les règles d'héritage et de fusion du contrat.

### 7.3 Modification i18n uniquement

Si la particularisation ne concerne que le label ou l'annotation :

- ne propose aucun fichier de célébration local ;
- identifie le ou les dictionnaires i18n à compléter ou surcharger ;
- indique les locales concernées ;
- identifie les valeurs héritées et les valeurs locales attendues.

Le changement de titre de sainteté ou de formulation d'un intitulé appartient aux données i18n, pas au slug.

### 7.4 Modification simultanée

Lorsque le propre modifie à la fois les données liturgiques et l'i18n, distingue explicitement les deux contributions.

Ne mélange pas les modifications dans un seul type de fichier.

## 8. Historiques et périodes d'application

Le contrat distingue les périodes d'application de chaque célébration et les périodes de composition des sources.

Ne confonds pas ces deux niveaux.

Pour chaque différence identifiée, détermine :

- si elle s'applique depuis l'introduction du propre ;
- si elle constitue une modification historique ultérieure ;
- si une date d'effet est explicitement documentée ;
- si plusieurs périodes doivent être représentées.

La date de dernière mise à jour d'un document ne doit jamais être utilisée comme date d'effet sans preuve.

Le contrat permet d'omettre `from` lorsqu'une seule entrée historique commence en 1969.

Cette omission exprime effectivement le début d'application en 1969 ; elle ne doit pas servir à masquer une date d'effet inconnue.

Ne crée pas de période historique artificielle pour résoudre une incertitude.

## 9. Composition et disponibilité par héritage

Le rapprochement doit tenir compte de la composition de la cible.

Pour chaque célébration existante, indique :

- dans quelle source elle est introduite ;
- quelles sources la déclarent ou la surchargent ;
- si une de ces sources appartient à la chaîne de la cible ;
- pour quelles périodes cette disponibilité est établie.

Si les fichiers `composition.yaml` ne sont pas fournis :

- ne déduis pas la chaîne ;
- identifie les fichiers nécessaires ;
- indique les conclusions qui restent provisoires.

Ne crée pas de nouvelle composition.

Ne propose pas de relations géographiques, hiérarchiques ou institutionnelles qui ne sont pas explicitement définies dans les compositions.

## 10. Distinguer dates réassignées et transferts Forge

Une célébration peut recevoir une date propre à une source sans relever du mécanisme `transfers`.

Une date réassignée doit être analysée comme une modification de temporalité, lorsque cette modification est établie.

Le bloc `transfers` du contrat représente un mécanisme précis déclenché par une collision et soumis à ses propres conditions.

N'utilise pas `transfers` pour représenter :

- un simple déplacement historique ;
- une date locale différente de celle du calendrier général ;
- une modification de date appliquée à une source particulière ;
- une mention documentaire de transfert qui ne décrit pas les collisions et la cible du mécanisme de la Forge.

Si le propre indique une date réassignée, compare-la à la date existante.

N'invente aucun `collides`, `offset`, `date` ou `mobile` de transfert.

## 11. Résultat attendu pour chaque entrée

Reprends les 43 entrées, exactement une fois, dans l'ordre de la phase 1.

Pour chaque entrée, présente une fiche de rapprochement.

### E001 — Intitulé de la célébration

**Source**
- Référence documentaire.
- Intitulé original.
- Date affichée.

**Identité**
- Slug existant ou proposition nouvelle.
- Statut de correspondance.
- Chemin de chaque fichier correspondant.
- Justification de l'identité.
- Éventuelles alternatives.

**Données existantes**
- `category` et `class` si le YAML est disponible.
- Temporalité, nature, préséance et couleur existantes.
- Historique et périodes.
- Données i18n existantes.

Indique explicitement les propriétés impossibles à examiner faute de contenu YAML.

**Différence apportée par le propre**
- Aucune différence identifiée.
- Modification liturgique.
- i18n uniquement.
- Modification liturgique et i18n.
- Indéterminée.

Détaille les champs qui changent et leurs valeurs respectives lorsqu'elles sont établies.

**Héritage**
- Source introductrice.
- Disponibilité dans la chaîne de composition.
- Périodes établies ou inconnues.

**Contribution envisagée**
- Nouvelle déclaration de célébration.
- Surcharge partielle de célébration.
- i18n uniquement.
- Aucune contribution identifiée.
- Arbitrage ou informations complémentaires nécessaires.

Ne produis aucun YAML dans cette fiche.

## 12. Synthèse générale

Après les 43 fiches, fournis un bilan :

1. Nombre d'identités existantes retrouvées.
2. Nombre de correspondances exactes.
3. Nombre de correspondances probables ou ambiguës.
4. Nombre de nouvelles identités candidates.
5. Nombre de célébrations nécessitant une modification liturgique.
6. Nombre de contributions limitées à i18n.
7. Nombre de célébrations ne nécessitant aucune modification identifiée.
8. Nombre de cas encore indéterminés.

Distingue toujours les identités globalement existantes de celles effectivement disponibles par héritage pour la cible.

Présente ensuite :

- les slugs existants à réutiliser ;
- les nouveaux slugs proposés, conformes à ADR-007 ;
- les catégories et classes existantes à préserver ;
- les différences liturgiques établies ;
- les différences i18n établies ;
- les compositions ou périodes encore inconnues ;
- les arbitrages du mainteneur.

## 13. Fichiers complémentaires nécessaires

Termine par une liste précise de tous les fichiers dont le contenu est nécessaire pour achever le rapprochement.

Distingue :

- fichiers de célébration existants ;
- dictionnaires i18n existants ;
- fichiers `composition.yaml` ;
- informations complémentaires à demander au mainteneur.

Ne réclame pas des fichiers qui ne sont pas utiles aux décisions restantes.

Si l'inventaire fourni permet d'identifier un candidat mais pas de confirmer son contenu, indique-le explicitement.

Lorsque des fichiers complémentaires manquent, il est permis de produire un premier rapport de correspondances provisoires, puis de s'arrêter pour attendre leur transmission.

Ne présente pas le rapprochement comme complet tant que les contenus nécessaires n'ont pas été examinés.

## 14. Limites impératives

Ne produis aucun :

- fichier YAML ;
- dictionnaire i18n définitif ;
- `composition.yaml` ;
- `feast_registry.lock` ;
- `variant_registry.lock` ;
- FeastID ;
- variant_id.

Ne modifie aucune identité existante.

Ne renomme aucun slug.

Ne modifie aucune valeur `category` ou `class` existante.

Ne transforme pas une hypothèse en correspondance certaine.

Ne déduis pas l'héritage effectif de la seule présence d'un slug dans une autre source.

Ne génère pas une déclaration locale sans identifier une différence réelle.

Ne transforme pas une date réassignée en règle de transfert Forge.

Ne complète pas artificiellement les historiques.

## 15. Gestion des réponses longues

Si le volume des informations est important :

- répartis les fiches en parties numérotées ;
- conserve les identifiants temporaires de phase 1 ;
- traite chaque célébration exactement une fois ;
- ne réduis pas les justifications pour tenir dans une seule réponse ;
- conserve les chemins complets des fichiers nécessaires.

Le rapport doit pouvoir être transmis à une autre session ou à un autre modèle sans dépendre de l'historique de la conversation.

## Résultat attendu

Un dossier de rapprochement établissant, pour chaque entrée du propre, son identité dans le corpus et la différence réelle apportée par la source étudiée.

Cette phase prépare la dernière opération : la génération des fichiers YAML strictement nécessaires.

**Arrête-toi après le rapport de rapprochement. N'engage aucune génération YAML sans validation humaine et sans les informations complémentaires nécessaires.**
