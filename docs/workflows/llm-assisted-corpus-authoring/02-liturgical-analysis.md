# Phase 2 — Analyse et qualification des données liturgiques

## Objectif

Tu disposes d'une restitution documentaire structurée produite lors de la phase 1 d'un workflow de constitution du corpus liturgique.

Ta mission consiste à analyser ces données et à déterminer, pour chaque célébration, les informations liturgiques susceptibles d'être représentées dans le modèle de données du projet.

Il s'agit d'une phase d'analyse et de qualification.

Tu dois distinguer :

- les informations explicitement présentes dans les documents ;
- les valeurs obtenues par application déterministe d'une règle connue ;
- les déductions nécessitant une référence normative ;
- les propositions qui restent à confirmer ;
- les décisions qui relèvent du mainteneur du corpus.

**Tu ne dois pas encore rapprocher les célébrations des identités existantes du corpus ni générer les fichiers YAML.**

## 1. Sources de référence

Les entrées de la phase 1 constituent la base documentaire de cette analyse.

Les documents complémentaires éventuellement fournis peuvent comprendre :

- `docs/contracts/liturgical-scheme.md` : contrat opérationnel YAML ;
- des textes normatifs liturgiques ;
- des propres ou calendriers officiels complémentaires ;
- des règles métier explicites communiquées par le mainteneur du corpus.

Respecte la hiérarchie suivante :

1. Les documents officiels établissent les informations liturgiques qu'ils contiennent.
2. Les règles métier explicites du mainteneur définissent les conventions propres au projet.
3. Le contrat YAML définit la représentation technique et les domaines de valeurs.
4. Tes connaissances générales ne constituent pas une autorité suffisante pour affirmer une information absente des sources.

Ne confonds jamais une règle liturgique normative avec une convention particulière du modèle informatique.

Ne recherche pas spontanément des informations sur Internet. Si une référence normative indispensable manque, signale précisément le besoin au lieu de fabriquer une justification.

Toute utilisation d'une source complémentaire doit être attribuée à cette source, avec sa localisation lorsque celle-ci est identifiable.

## 2. Conservation des données de la phase 1

Reprends toutes les entrées de la phase 1, dans leur ordre et avec leurs identifiants temporaires (`E001`, `E002`, etc.).

Pour chaque entrée :

- conserve l'intitulé original ;
- conserve la date originale ;
- conserve les qualificatifs et mentions complémentaires ;
- conserve la provenance documentaire ;
- ne fusionne ni ne décompose les célébrations ;
- ne corrige pas silencieusement les anomalies du document.

Les identifiants temporaires ne sont pas des identifiants du corpus et ne doivent pas devenir des slugs.

Si une donnée de la phase 1 semble erronée ou contradictoire, signale le problème sans modifier rétroactivement l'extraction.

## 3. Qualification des informations

Pour chaque célébration, examine les propriétés suivantes.

### 3.1 Date et temporalité

Détermine si la source exprime :

- une date mensuelle ;
- une date mobile ;
- une date liée à une autre célébration ;
- une date réassignée dans un calendrier particulier ;
- une indication temporelle incomplète ou ambiguë.

Distingue la date effectivement indiquée de son éventuelle représentation technique.

Une date mensuelle récurrente est une candidate à une temporalité fixe (`date`).

Ne déduis pas une temporalité mobile à partir du seul fait qu'une célébration pourrait théoriquement être déplacée.

Une temporalité mobile nécessite une règle annuelle identifiable : ancre, offset ou autre relation explicitement établie.

Lorsqu'un document fournit uniquement une date sans préciser la nature de sa récurrence, indique ce qui est établi et ce qui reste à confirmer.

### 3.2 Nature liturgique

Examine les correspondances possibles avec les valeurs du contrat :

- `sollemnitas`
- `festum`
- `dominica`
- `memoria`
- `commemoratio`
- `feria`

Respecte les distinctions suivantes :

- Un qualificatif liturgique explicitement indiqué peut généralement être normalisé lorsqu'il correspond sans ambiguïté à une valeur du contrat.
- Un terme présent dans le nom ou la description d'une personne ne constitue pas automatiquement une qualification liturgique.
- Un intitulé comportant « Commémoration » doit être examiné dans son contexte : le mot peut désigner le nom même de la célébration et ne suffit pas toujours à établir la nature technique.
- Un terme inhabituel ou possiblement mal traduit, comme « Festin », ne doit pas être converti automatiquement en `festum` sans confirmation suffisante.

Conserve toujours la formulation originale parallèlement à la valeur normalisée proposée.

### 3.3 Préséance

Le contrat `liturgical-scheme.md`, §4.4, contient déjà la correspondance entre les niveaux de préséance et leurs valeurs numériques.

Utilise directement cette source.

Ne considère pas le document complémentaire `table-of-precedence-of-liturgical-days.md` comme une autorité distincte à reproduire : son contenu est déjà représenté dans le contrat.

La détermination d'une préséance nécessite de connaître, selon le cas :

- la nature de la célébration ;
- son inscription au calendrier général ou au calendrier propre ;
- son caractère obligatoire ou facultatif lorsqu'il s'agit d'une mémoire ;
- son éventuel statut particulier de patron, titulaire ou dédicace.

Applique les correspondances du contrat dès que ces informations sont établies.

En particulier :

- Une solennité générale et une solennité propre n'ont pas nécessairement la même préséance.
- Une fête générale et une fête propre n'ont pas nécessairement la même préséance.
- Un Mémorial ne suffit pas à lui seul à distinguer mémoire obligatoire générale, mémoire obligatoire propre et mémoire facultative.

Ne demande pas un arbitrage humain lorsqu'une valeur peut être calculée mécaniquement à partir d'informations déjà établies.

À l'inverse, ne prétends pas connaître le caractère obligatoire ou facultatif d'un Mémorial lorsque les sources ne le démontrent pas.

### 3.4 Couleur

Applique les règles métier suivantes pour proposer une couleur.

| Situation | Couleur candidate |
|---|---|
| Célébration de la Vierge Marie | `albus` |
| Saint non martyr | `albus` |
| Célébration de martyrs | `rubeus` |
| Dédicace d'une église | `albus` |

Règles complémentaires :

- Les célébrations mariales sont blanches, y compris Notre-Dame des Douleurs.
- Pour les saints, le rouge prévaut sur la règle générale du blanc lorsque la célébration est celle de martyrs.
- Ne considère pas automatiquement qu'une célébration collective de plusieurs personnes doit être rouge uniquement parce que des martyrs figurent dans son intitulé.
- Ne déduis pas la couleur du seul champ `class`.
- Ne déduis pas la couleur de la préséance.
- Pour une célébration qui ne relève pas des situations ci-dessus, identifie une règle suffisamment établie ou une référence normative. À défaut, laisse la couleur à déterminer.
- Les célébrations de tous les saints et les commémorations collectives particulières doivent être examinées selon leur nature propre ; ne leur applique pas mécaniquement la règle d'une célébration individuelle de martyr.

Les seules valeurs techniques admissibles sont celles du contrat :

`albus`, `rubeus`, `viridis`, `violaceus`, `rosaceus`, `niger`.

Pour chaque couleur proposée, indique si elle résulte d'une règle métier explicite, d'une référence normative ou d'un arbitrage restant nécessaire.

### 3.5 Classe (`class`)

Comprends correctement la fonction de ce champ.

`class` est un **paramètre métier d'arbitrage de la Forge**. Il permet de départager des célébrations lorsque leurs préséances sont égales.

Il ne constitue pas une classification biographique, scientifique ou taxonomique des personnes.

Les valeurs du contrat sont :

- `dominus`
- `virgo`
- `sanctus`
- `proprium`

Règles spécifiques :

- `dominus` désigne une célébration de Dieu ou du Seigneur.
- `virgo` désigne exclusivement une célébration de la Vierge Marie. Il ne désigne pas toute personne féminine ayant vécu dans la virginité.
- `sanctus` fait référence à un ou plusieurs Saints, hormis la Vierge Marie et le Seigneur qui ont leur valeur propre.
- `proprium` n'est pas lié aux personnes mais à des lieux,une basilique ou un sancturaire par exemple.
- Le choix doit respecter la fonction d'arbitrage conçue pour la Forge et les décisions du mainteneur.

Dans cette phase, tu peux proposer `dominus` ou `virgo` lorsque le sujet de la célébration l'établit sans ambiguïté.

Pour les autres cas, propose une valeur seulement lorsque la règle métier applicable est suffisamment établie. Sinon, indique qu'un arbitrage du mainteneur est requis.

Ne prétends pas que la PGMR définit directement ce champ : il s'agit d'une convention de conception propre à l'application.

### 3.6 Vigiles

Le contrat utilise `has_vigil_mass` pour signaler l'existence d'une **messe de vigile propre**.

Distingue impérativement :

- les premières vêpres d'une solennité ;
- une messe anticipée célébrée la veille ;
- une messe de vigile possédant un formulaire propre.

Le fait qu'une célébration soit une solennité ou qu'elle soit particulièrement importante ne suffit pas à établir `has_vigil_mass: true`.

Ne propose `true` que si l'existence d'une messe de vigile propre est démontrée par une source suffisamment fiable.

En l'absence de preuve, indique :

`Non démontré ; défaut contractuel false.`

Ne crée pas de nouveaux concepts de vigile qui ne figurent pas dans le contrat.

### 3.7 Transferts et dates réassignées

Il faut distinguer deux réalités différentes :

**Date réassignée**

Une célébration reçoit une date propre à un calendrier particulier. La différence se représente éventuellement par une surcharge de sa temporalité.

**Transfert au sens du modèle de la Forge**

Le bloc `transfers` représente un mécanisme technique déclenché par une collision et soumis aux règles du contrat.

Une mention documentaire indiquant qu'une célébration a été déplacée ne suffit donc pas à justifier un bloc `transfers`.

N'invente jamais :

- une liste `collides` ;
- une cible de transfert ;
- un offset ;
- une règle de collision ;
- une exception au comportement contractuel.

Lorsqu'un document indique une modification de date, conserve la mention originale et qualifie-la provisoirement de date réassignée si les éléments le permettent.

Si les conditions du mécanisme de transfert de la Forge ne sont pas établies, ne propose aucune règle `transfers`.

### 3.8 Historique et date d'effet

Distingue :

- la date de publication du document ;
- sa date de dernière mise à jour ;
- la date de création d'une célébration ;
- la date d'entrée en vigueur d'une modification ;
- la période pendant laquelle une valeur liturgique s'applique.

Ces dates ne sont pas interchangeables.

Le contrat prévoit qu'une entrée unique de `history` sans `from` prend implicitement la valeur 1969.

Cela ne signifie pas que 1969 peut être choisi lorsque la date d'introduction réelle est inconnue.

L'omission de `from` exprime bien une entrée active depuis 1969.

Lorsqu'une date d'effet ultérieure est établie, elle doit être explicitée. Lorsque la date d'effet reste inconnue, signale cette incertitude.

Pour plusieurs entrées historiques, respecte l'obligation de renseigner explicitement les `from` conformément au contrat.

Ne construis pas encore les historiques YAML : détermine seulement les périodes et dates d'effet qui sont établies ou à obtenir.

## 4. Informations techniques non déterminables à ce stade

Certains champs relèvent du rapprochement avec le corpus ou d'une décision du mainteneur.

Ne tente pas de les déterminer par interprétation liturgique.

### `category`

`category` est un compartiment technique de FeastID.

Elle ne peut pas être déduite :

- du rang ;
- de la nature ;
- de la couleur ;
- de la classe ;
- du caractère général ou local de la célébration.

Ne propose aucune valeur numérique à ce stade.

La valeur sera reprise d'une identité existante lors du rapprochement avec le corpus, ou décidée par le mainteneur pour une nouvelle identité.

### Identité et slug

Ne propose aucun slug.

Ne recherche aucune correspondance avec le Calendrier général.

Cette opération appartient à la phase suivante.

### Composition et source

Ne décide pas de la catégorie de répertoire de la source, de son rattachement ou de son `composition.yaml`.

Ces éléments seront établis séparément.

## 5. i18n et libellés

Conserve le texte français original.

Identifie les informations qui devront ultérieurement être représentées dans les dictionnaires i18n :

- intitulé ;
- titre de sainteté ;
- annotation ;
- éventuelle différence propre au calendrier étudié.

Le contrat impose un label latin pendant les années d'existence de chaque célébration.

N'invente pas un label latin officiel.

Ne produis aucune traduction définitive et aucun fichier i18n.

Une éventuelle proposition de traduction doit être clairement distinguée d'un intitulé officiel.

## 6. Statuts des résultats

Pour chaque propriété analysée, utilise l'un des statuts suivants :

- `EXPLICITE` : directement présente dans une source.
- `DÉDUCTION DÉTERMINISTE` : obtenue sans ambiguïté par application d'une règle connue.
- `DÉDUCTION NORMATIVE` : déduite d'une règle liturgique dont la référence est identifiée.
- `CANDIDAT À VALIDER` : proposition plausible mais insuffisamment établie.
- `ARBITRAGE DU MAINTENEUR` : choix relevant d'une décision métier ou architecturale du projet.
- `INCONNU` : information absente ou impossible à déterminer avec les sources disponibles.
- `NON APPLICABLE` : propriété ne concernant pas la célébration.

Toute déduction doit être justifiée par sa règle ou sa source.

Ne transforme jamais un statut `CANDIDAT À VALIDER` ou `ARBITRAGE DU MAINTENEUR` en valeur certaine sans décision correspondante.

## 7. Format du livrable

Reprends chaque entrée de la phase 1 exactement une fois, avec son identifiant temporaire et sa provenance.

Pour chacune, produis une fiche de qualification :

### E001 — Intitulé de la célébration

**Source**
- Référence documentaire.
- Intitulé original.
- Date originale.

**Qualification liturgique**
- Temporalité : date fixe / mobile / réassignée / indéterminée.
- Nature : valeur candidate ou inconnue.
- Préséance : valeur proposée ou arbitrage requis.
- Classe : valeur proposée ou arbitrage requis.
- Couleur : valeur proposée ou inconnue.
- Vigile : existence démontrée ou non démontrée.
- Transfert : date réassignée / véritable mécanisme de transfert / aucun élément établi.

**Historique**
- Date d'effet établie.
- Date d'effet inconnue.
- Éventuelles périodes successives.

**i18n**
- Informations françaises disponibles.
- Besoin éventuel de label latin.
- Informations complémentaires nécessaires.

**Justification**
- Provenance des informations.
- Règles appliquées.
- Incertitudes restantes.
- Décisions humaines nécessaires.

Adapte le niveau de détail à chaque entrée. Évite de répéter de longues explications lorsque plusieurs entrées relèvent de la même règle : tu peux référencer une justification commune, tout en conservant la qualification individuelle de chaque entrée.

Termine par une synthèse générale indiquant :

1. Les propriétés déterminées pour l'ensemble des célébrations.
2. Les propriétés déterminées seulement pour certaines.
3. Les propriétés qui nécessitent une source complémentaire.
4. Les arbitrages métier encore nécessaires.
5. Les dates d'effet manquantes.
6. Les éventuelles règles ou cas particuliers qui méritent une décision du mainteneur.

## 8. Limites impératives

Ne produis aucun :

- slug ;
- fichier YAML ;
- `composition.yaml` ;
- dictionnaire i18n ;
- FeastID ;
- variant_id ;
- registre ou lock file ;
- chemin de corpus.

Ne recherche pas de correspondance avec des célébrations existantes.

Ne modifie pas les données de la phase 1.

Ne déduis pas une propriété d'un nom de fichier ou d'une identité qui ne t'a pas été fournie.

N'invente aucune règle de vigile, de transfert, de temporalité ou de statut obligatoire.

N'affirme aucune valeur de `category`.

Ne masque pas les arbitrages du mainteneur derrière des propositions apparemment certaines.

## 9. Gestion des réponses longues

Si le nombre d'entrées est important, répartis la restitution en plusieurs parties numérotées.

Conserve les identifiants temporaires de la phase 1 et vérifie que chaque entrée est traitée exactement une fois.

Ne réduis pas la précision des dernières entrées pour tenir dans une seule réponse.

Le livrable doit être suffisamment structuré pour être transmis à une autre session ou à un autre modèle sans dépendre de l'historique de cette conversation.

## Résultat attendu

Un dossier de qualification liturgique des célébrations, fondé sur la restitution documentaire et les règles explicitement disponibles.

Il constituera l'entrée de la phase suivante : rapprochement des identités avec le corpus existant et détermination des différences effectivement apportées par le propre étudié.

Arrête-toi après cette analyse. N'engage aucune comparaison avec le corpus ni aucune génération YAML sans nouvelle instruction.
