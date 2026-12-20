# Phase 1 — Extraction documentaire d'un propre liturgique

## Objectif

Tu vas recevoir un ou plusieurs documents contenant des informations relatives à un calendrier ou à un propre liturgique.

Ces documents peuvent être de différents formats :

- PDF natif ou numérisé ;
- tableau ou classeur ;
- document texte ;
- document bureautique ;
- page Web ou contenu copié depuis une publication officielle ;
- image ou capture d'écran ;
- combinaison de plusieurs de ces sources.

Ta mission consiste à **extraire et structurer fidèlement les informations présentes dans les documents**, afin qu'elles puissent être exploitées dans une étape ultérieure de constitution d'un corpus liturgique.

Il s'agit exclusivement d'un travail d'extraction documentaire.

Tu ne dois pas encore interpréter les données selon un modèle YAML, prendre des décisions liturgiques ou produire des fichiers destinés à une application.

## 1. Autorité des sources et fidélité documentaire

Les documents fournis constituent les seules sources documentaires de cette étape.

Respecte impérativement les règles suivantes :

- Ne complète jamais une information par supposition.
- N'utilise pas tes connaissances générales pour corriger, compléter ou actualiser les documents.
- Ne recherche pas spontanément des informations sur Internet.
- Ne remplace jamais une formulation originale par une formulation que tu juges plus correcte.
- Ne normalise pas silencieusement les noms, dates, titres ou qualificatifs.
- Ne présente pas une interprétation personnelle comme une information extraite de la source.

Si tu suspectes une faute de frappe, une erreur historique ou une anomalie dans le document, conserve le texte original et signale séparément l'anomalie supposée.

Lorsqu'une information n'est pas présente, indique qu'elle n'est pas mentionnée. Ne lui attribue pas une valeur par défaut.

## 2. Reconnaissance préalable des documents

Avant de commencer l'extraction, identifie les documents reçus et leur organisation.

Pour chaque document, relève si possible :

- son titre ;
- son auteur ou organisme éditeur ;
- son objet ;
- sa date de publication ou de dernière mise à jour, si elle est indiquée ;
- son nombre de pages, feuilles ou sections ;
- sa langue ;
- son organisation générale ;
- les parties qui contiennent les informations pertinentes.

Distingue toujours la date de publication ou de mise à jour du document des dates d'application éventuellement mentionnées dans son contenu.

Ne déduis jamais une date d'entrée en vigueur de la seule date de publication.

Si plusieurs documents sont fournis, conserve leur provenance respective. Ne fusionne pas leurs informations sans signaler leur origine.

## 3. Lecture de la structure originale

Examine la présentation réelle des informations avant de les restituer.

Ne suppose pas que les données sont nécessairement organisées en tableaux.

Elles peuvent être présentées sous forme de listes, de paragraphes, de colonnes, de sections mensuelles ou de blocs répartis sur plusieurs pages.

### Documents PDF

Lorsque le PDF comporte des tableaux ou une mise en page structurée :

- privilégie la lecture visuelle de la page lorsqu'elle est disponible ;
- vérifie l'association entre les cellules, lignes et colonnes ;
- identifie les en-têtes et les éventuelles cellules fusionnées ;
- repère les tableaux qui se poursuivent d'une page à l'autre ;
- conserve les notes de bas de page et les renvois associés ;
- ne considère pas une extraction textuelle linéaire comme une preuve suffisante de la structure originale.

Si tu ne peux pas examiner visuellement une partie du PDF, indique-le explicitement. Ne prétends pas avoir vérifié visuellement une association de cellules que tu n'as pas pu observer.

### Tableaux et classeurs

Pour les fichiers tabulaires :

- conserve les intitulés de colonnes ;
- respecte les associations entre lignes et colonnes ;
- identifie les cellules fusionnées et les en-têtes qui s'appliquent à plusieurs lignes ;
- conserve les feuilles et plages d'origine ;
- ne transforme pas une cellule vide en valeur supposée.

### Documents texte et pages Web

Conserve l'organisation des titres, sections, paragraphes, listes et notes.

Une information placée dans un titre ou un paragraphe précédent peut constituer le contexte d'une entrée, mais son rattachement doit être explicite ou suffisamment certain.

## 4. Préserver les unités originales

C'est une règle fondamentale.

**Respecte les unités de présentation et de célébration du document source.**

- Ne décompose pas une célébration collective en plusieurs célébrations individuelles.
- Ne fusionne pas plusieurs célébrations distinctes.
- Ne transforme pas une liste de personnes en plusieurs événements.
- Ne supprime pas une entrée parce qu'elle semble redondante.
- Ne considère pas automatiquement chaque ligne typographique comme une célébration indépendante.

Une célébration peut occuper plusieurs lignes et plusieurs informations peuvent être réparties entre un intitulé, un qualificatif et une note complémentaire.

Lorsque plusieurs personnes sont réunies dans une même célébration, conserve cette unité collective.

Lorsqu'une association entre plusieurs lignes est incertaine, signale l'incertitude plutôt que de décider arbitrairement.

## 5. Extraction des informations

Pour chaque entrée identifiée, crée une fiche distincte avec un identifiant temporaire et séquentiel :

`E001`, `E002`, `E003`, etc.

Cet identifiant sert uniquement à repérer les entrées pendant le travail. Ce n'est pas un slug, un identifiant de célébration ou une donnée du futur corpus.

Pour chaque fiche, extrais les informations applicables parmi les suivantes :

### A. Provenance

- Identifiant temporaire de l'entrée.
- Document source.
- Page, feuille, ligne, section, tableau ou paragraphe d'origine.
- Contexte structurel : mois, chapitre, rubrique ou autre regroupement.

### B. Contenu original

- Intitulé complet tel qu'il apparaît.
- Date ou indication temporelle telle qu'elle apparaît.
- Qualificatifs explicitement présents.
- Mentions complémentaires.
- Notes et renvois associés.
- Informations complémentaires liées à l'entrée.

Conserve le texte original dans son intégralité, notamment lorsqu'il décrit plusieurs personnes ou contient plusieurs qualificatifs.

### C. Informations structurées

Lorsque la structure originale le permet, isole les informations sans modifier leur sens :

- date affichée ;
- jour et mois, si leur décomposition est certaine ;
- intitulé principal ;
- qualificatif liturgique explicitement associé ;
- mention de patronage, de fête titulaire ou de dédicace ;
- mention explicite de transfert ou de changement de date ;
- autres informations clairement rattachées à l'entrée.

Une information peut être présente au milieu ou à la fin d'un intitulé. Ne l'ignore pas pour cette seule raison.

En particulier, distingue le qualificatif liturgique explicitement indiqué des mots qui décrivent simplement une personne ou un groupe (par exemple « martyr », « prêtre », « religieux »).

Ne transforme pas ces observations en classification liturgique.

### D. Incertitudes

Signale individuellement :

- les mots illisibles ;
- les dates ambiguës ;
- les associations de cellules incertaines ;
- les intitulés dont la portée n'est pas claire ;
- les notes dont le rattachement à une entrée est incertain ;
- les éléments éventuellement tronqués ;
- les éventuelles contradictions entre les documents fournis.

Pour chaque incertitude, indique la localisation de la difficulté.

## 6. Normalisation mécanique : uniquement lorsqu'elle est certaine

Une normalisation peut être utile pour faciliter une exploitation ultérieure, mais elle ne doit jamais remplacer la donnée originale.

Conserve donc séparément :

1. La valeur originale.
2. Une éventuelle représentation structurée.
3. Le statut de cette transformation.

Exemple :

| Valeur originale | Représentation structurée | Statut |
|---|---|---|
| `3 janvier` | mois 1, jour 3 | Décomposition mécanique |
| `18 septembre` | mois 9, jour 18 | Décomposition mécanique |
| `Dimanche après Pâques` | Non calculé | Expression à conserver |

Ne déduis pas à ce stade :

- qu'une date est fixe ou mobile au sens du futur modèle ;
- une ancre liturgique ;
- une date d'effet historique ;
- un rang ou une préséance ;
- une nature liturgique normalisée ;
- une couleur ;
- une règle de transfert.

Une date mensuelle peut être restituée comme un couple jour/mois sans que cela suffise à décider de sa représentation technique ultérieure.

## 7. Continuités et informations partagées

Certains documents évitent de répéter une information lorsqu'elle s'applique à plusieurs entrées.

Exemples :

- un titre de mois commun à plusieurs lignes ;
- une cellule fusionnée sur plusieurs lignes ;
- un intitulé de section qui introduit plusieurs célébrations ;
- un tableau qui se poursuit sur une autre page.

Tu peux restituer l'information commune pour chaque entrée concernée lorsque son application est certaine.

Indique néanmoins sa provenance et son caractère partagé.

Si la continuité est seulement probable, signale-la comme telle.

Une valeur absente ne doit jamais être considérée automatiquement comme héritée de l'entrée précédente.

## 8. Conservation des mentions complémentaires

Certaines informations ne constituent pas directement des données calendaires, mais peuvent être importantes pour l'analyse ultérieure.

Conserve notamment :

- les mentions de patronage ;
- les fêtes titulaires ;
- les anniversaires de dédicace ;
- les mentions de changement ou de réassignation de date ;
- les notes historiques ;
- les mentions relatives à une célébration collective ;
- les précisions relatives à une province, un diocèse, une congrégation ou un ordre.

Ne convertis pas ces mentions en mécanismes techniques.

Par exemple, une phrase indiquant qu'une célébration a été déplacée dans un calendrier particulier doit être extraite telle quelle. Il n'appartient pas à cette phase de décider s'il s'agit d'une règle de transfert, d'une date réassignée ou d'une modification historique.

## 9. Contrôle d'exhaustivité

Après l'extraction, effectue un contrôle de cohérence documentaire.

Vérifie notamment :

- le nombre total d'entrées identifiées ;
- leur répartition par page, feuille, tableau ou section ;
- la continuité des listes réparties sur plusieurs pages ;
- les éventuelles entrées répétées ;
- les entrées qui pourraient avoir été omises ;
- les notes et légendes qui n'ont pas encore été rattachées ;
- la présence de toutes les informations significatives repérées dans les documents.

Le nombre d'entrées doit être établi à partir de la structure réelle des sources, et non supposé à l'avance.

Ne prétends pas avoir garanti l'exhaustivité lorsque certaines pages, plages ou parties du document n'ont pas pu être examinées.

## 10. Format de restitution

Présente le résultat dans l'ordre suivant.

### 1. Présentation des sources

Identifie les documents et leurs caractéristiques.

### 2. Inventaire de leur structure

Présente les pages, tableaux, sections, feuilles ou autres regroupements contenant les données utiles.

### 3. Extraction des entrées

Présente les fiches dans l'ordre du document, avec leurs identifiants temporaires.

Utilise une structure lisible de ce type :

**E001 — Intitulé synthétique de l'entrée**

- **Provenance** : document, page ou autre localisation.
- **Contexte** : section, mois, tableau, etc.
- **Texte original** : restitution intégrale.
- **Date originale** : formulation exacte.
- **Date structurée** : uniquement si sa décomposition est certaine.
- **Qualificatifs explicites** : formulation exacte et rattachement.
- **Mentions complémentaires** : texte original.
- **Observations** : informations structurelles utiles.
- **Incertitudes** : éventuelles difficultés.

Adapte les champs à la nature du document. Ne crée pas de contenu artificiel pour remplir une fiche.

Lorsque le nombre d'entrées est important, organise-les par section ou mois, sans interrompre leur numérotation séquentielle.

### 4. Synthèse documentaire

Présente :

- le nombre d'entrées extraites ;
- leur répartition par page ou section ;
- les principales catégories d'informations présentes ;
- les notes et mentions complémentaires ;
- les éventuelles anomalies du document.

### 5. Registre des incertitudes

Dresse une liste précise des difficultés restantes, avec leur localisation.

## 11. Limites impératives de cette phase

Ne produis aucun :

- fichier YAML destiné au corpus ;
- slug ;
- FeastID ou variant_id ;
- `composition.yaml` ;
- fichier i18n ;
- valeur `category`, `class`, `precedence`, `nature` ou `color` ;
- règle `transfers` ou `collides` ;
- date d'effet déduite ;
- traduction latine présentée comme officielle.

Ne rattache aucune célébration à une identité existante du corpus.

Ne consulte pas encore le contrat YAML ni les ADR : ils interviendront dans les phases ultérieures.

Ne génère pas une architecture de fichiers ou des chemins de corpus.

## 12. Gestion des réponses longues

Si le volume des sources ne permet pas une restitution complète en un seul message :

- divise le résultat en parties numérotées ;
- indique précisément les identifiants traités dans chaque partie ;
- conserve une numérotation continue ;
- ne répète pas les entrées déjà restituées ;
- ne réduis pas la précision des entrées restantes pour tenir dans une seule réponse.

Ne déclare l'extraction terminée qu'après avoir examiné toutes les parties pertinentes des documents.

## Résultat attendu

Le livrable est une **restitution documentaire structurée, exhaustive autant que les sources le permettent et vérifiable par un lecteur humain**.

Il servira de base aux phases suivantes : interprétation des données liturgiques, rapprochement avec le corpus existant et génération des fichiers YAML.

Tu dois donc privilégier la fidélité, la traçabilité et la conservation des informations plutôt que l'interprétation ou la concision.

Arrête-toi après cette restitution. N'engage aucune phase ultérieure sans nouvelle instruction.
