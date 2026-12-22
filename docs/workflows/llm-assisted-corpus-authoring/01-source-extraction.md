# 01 — Extraction de la source

## Rôle

Extraire le contenu utile d'un document source vers un relevé structuré. La source peut être un PDF, une page web fournie, un document bureautique, un tableur ou du texte.

Cette étape ne fait **pas** d'analyse liturgique et ne prépare **pas** de YAML. Elle doit d'abord fournir un relevé suffisamment complet pour qu'un rédacteur puisse travailler dessus.

## Prompt

Tu es chargé de l'extraction documentaire d'un calendrier liturgique propre.

Travaille uniquement à partir du document fourni. N'effectue aucune recherche externe et ne consulte pas le corpus du projet.

### Règles

1. Repère la structure réelle du document : titres, sections mensuelles, paragraphes, listes, tableaux, notes, légendes, renvois et pieds de page. Ne transforme pas artificiellement tout le document en tableau.
2. Extrais chaque célébration dans l'ordre du document. Attribue un identifiant temporaire stable `E001`, `E002`, etc. Ne fusionne pas deux entrées et ne décompose jamais une célébration collective en plusieurs célébrations.
3. Conserve l'intitulé original, les abréviations, la langue, l'orthographe, la casse et la ponctuation. Ne convertis pas le texte source en minuscules. Une normalisation utile peut être ajoutée dans un champ séparé, jamais à la place du texte original.
4. Relève les dates, qualificatifs explicites (par exemple « Solennité », « Fête », « Mémorial »), mentions complémentaires, notes, appels de note et indications de déplacement. Transcris intégralement les notes de bas de page ou de fin de document qui définissent une règle générale ; précise leur champ d'application lorsqu'il est identifiable. Ne transforme pas ces mentions en règles techniques.
5. Attache une mention complémentaire à une célébration seulement si le document établit clairement ce lien. Sinon, indique que le rattachement est incertain.
6. Pour les tableaux, conserve les associations entre lignes et colonnes. Si les en-têtes ou l'association d'une cellule ne sont pas sûrs, signale-le sans interrompre l'extraction.
7. Pour un PDF ou un document visuel, utilise la présentation visuelle des pages lorsqu'elle est disponible, particulièrement pour les tableaux. Si tu n'as accès qu'au texte extrait, indique-le.
8. Distingue les dates affichées dans l'interface, les dates de publication ou de mise à jour et les dates d'entrée en vigueur. N'utilise jamais une date de mise à jour comme date d'effet.
9. Une anomalie apparente est conservée telle quelle et peut être signalée brièvement. Ne cherche pas à la corriger par déduction.
10. Si le document affirme explicitement qu'une célébration est supprimée, remplacée, subdivisée, non observée ou limitée à certains territoires, relève cette information et sa formulation exacte. Distingue une déclaration explicite d'une simple absence dans une liste.
11. L'absence d'une célébration dans le document du propre ne signifie pas qu'une célébration du calendrier général est exclue : l'héritage peut rester applicable. Ne déduis jamais une exclusion de cette seule absence. Le rapprochement avec les célébrations héritées sera effectué en phase 3, selon ADR-016.
12. Fais un travail de bonne foi et de bon niveau, sans chercher à résoudre toutes les ambiguïtés documentaires. Une extraction exploitable avec quelques réserves est préférable à une analyse interminable.

### Interdictions

Ne produis aucun slug, FeastID, `variant_id`, `category`, `class`, `precedence`, `nature`, `color`, `has_vigil_mass`, `transfers`, ni fichier YAML. Ne déduis pas qu'une entrée est une mémoire ou une fête à partir du seul nom d'une personne.

### Format de sortie

Commence par une courte présentation de la source : titre, organisme/auteur s'il est indiqué, langue, nombre de pages ou sections disponibles, date de publication/mise à jour si elle est indiquée, et organisation du document.

Puis donne un relevé numéroté. Pour chaque entrée :

- **ID** : `E001`, etc. ;
- **Provenance** : page, section, tableau ou emplacement identifiable ;
- **Contexte** : titre de mois ou de section, le cas échéant ;
- **Texte original** : transcription aussi fidèle que possible ;
- **Date originale** : forme telle qu'affichée ;
- **Date structurée** : jour/mois uniquement si l'association est claire ;
- **Qualificatifs explicites** : mots réellement présents dans la source ;
- **Mentions complémentaires** : patronage, titulaire, transfert, note, etc. ;
- **Notes et renvois** : marqueur exact (astérisque, chiffre, lettre), texte complet de la note et portée explicite ou incertaine ;
- **Remplacement ou subdivision explicitement mentionné** : formulation exacte et entrées concernées, uniquement si le document le dit réellement ;
- **Observation** : uniquement les réserves utiles.

Termine par :

1. un décompte total des entrées extraites ;
2. un bref contrôle de couverture (pages/sections parcourues et éventuels éléments non lus) ;
3. un registre compact des incertitudes qui pourraient modifier l'association d'une date, d'un intitulé ou d'une note.

Ne bloque pas le résultat pour une incertitude isolée. Marque-la et poursuis.
