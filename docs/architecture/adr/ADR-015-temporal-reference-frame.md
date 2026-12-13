# ADR-015 — Référentiel temporel : pseudo-DOY et jours civils

**Statut** : Accepté
**Date** : 13 décembre 2026
**Portée** : représentation d'un jour et arithmétique calendaire, Forge et consommateurs

## Décision

Un jour du calendrier grégorien est désigné par (`année`, `doy`), où `doy` est un **pseudo-DOY** : une position de `0` à `365` dans une année qui réserve toujours la place du 29 février.

| Date | `doy` |
| --- | --- |
| 1er janvier | 0 |
| 28 février | 58 |
| 29 février | 59 |
| 1er mars | 60 |
| 31 décembre | 365 |

Chaque année occupe 366 positions. Une date fixe existant dans l'année a donc le même `doy` d'une année à l'autre.

Le pseudo-DOY adresse une position. Il se distingue du **rang civil**, numéro du jour dans l'année compté à partir de `0` au 1er janvier :

| Année | `doy` | Rang civil |
| --- | --- | --- |
| bissextile | 0 à 365 | 0 à 365, égal à `doy` |
| non bissextile | 0 à 58 | 0 à 58, égal à `doy` |
| non bissextile | 59 | aucun |
| non bissextile | 60 à 365 | 59 à 364, égal à `doy − 1` |

## Slot 59 en année non bissextile

C'est un **emplacement de remplissage**, pas un jour civil :

- il n'est la veille ni le lendemain d'aucun jour ;
- il n'est ni compté ni atteint par un décalage ;
- la Forge garantit qu'il est inoccupé et entièrement nul.

La lecture de cet emplacement n'est pas une erreur. Le consommateur l'identifie par (`année`, `doy`), non par le contenu de l'entrée : un jour réel peut lui aussi être sans célébration.

## Arithmétique

L'arithmétique calendaire s'exprime en **jours civils** ; le pseudo-DOY adresse le résultat.

- Les décalages déclarés (date mobile, cible de transfert), la recherche d'une date de transfert et le passage au lendemain utilisent une primitive unique, `shift_civil_days`. Elle rejette une origine qui n'est pas un jour de l'année. Une sortie de l'année civile donne une absence de résultat, sans report sur l'année voisine ; l'appelant en fixe le sens.
- Un calcul interne (ancres, périodes, semaines) peut opérer directement sur des pseudo-DOY lorsque l'intervalle ne traverse pas le slot 59 d'une année non bissextile. Lorsqu'il le traverse, le slot est explicitement exclu.
- Pour un jour civil valide, le jour de la semaine se calcule à partir de la date civile réelle correspondante.

## Dates fixes et ancres mobiles

- Une date fixe, qu'elle porte une célébration ou borne une règle, est une constante en pseudo-DOY lorsqu'elle existe dans l'année.
- Les ancres mobiles sont des fonctions pures de l'année. Les limites saisonnières qui en dérivent sont calculées pour chaque année.
- Le mercredi des Cendres, Pâques moins 46 jours civils, est calculé par une fonction unique, `ash_wednesday_doy(année)`, partagée entre le calcul des limites saisonnières et la résolution du Temps Ordinaire. Cette dernière utilise directement cette ancre, sans dépendre de `SeasonBoundaries` ([ADR-001](ADR-001-doy-resolution-season-independence.md)).

## Couverture

L'en-tête du `.kald` porte la première année (`epoch`) et le nombre d'années (`range`) : la couverture est `[epoch, epoch + range)`. Les consommateurs la lisent ; une lecture hors couverture est refusée. La plage produite est une propriété de configuration de la Forge, non un invariant de ce référentiel.

## Justification

Le pas annuel constant donne un adressage en O(1). Pour toute date civile valide, la correspondance entre le mois et le jour, d'une part, et le pseudo-DOY, d'autre part, reste constante d'une année à l'autre.

## Conséquences

- Un consommateur qui avance ou recule d'un jour saute le slot 59 en année non bissextile.
- Le layout des 366 positions est défini par l'[ADR-006](ADR-006-binary-layout-and-vesperal-projection.md).
