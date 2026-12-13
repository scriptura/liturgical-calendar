# ADR-015 — Référentiel temporel : pseudo-DOY et jours civils

**Statut** : Accepté
**Portée** : représentation d'un jour et arithmétique calendaire, Forge et consommateurs

## Décision

Un jour est désigné par (`année`, `doy`), où `doy` est un **pseudo-DOY** : un rang de `0` à `365` dans un calendrier qui réserve toujours la place du 29 février.

| Date | `doy` |
| --- | --- |
| 1er janvier | 0 |
| 28 février | 58 |
| 29 février | 59 |
| 1er mars | 60 |
| 31 décembre | 365 |

Chaque année occupe 366 slots. Une date fixe a donc le même `doy` toutes les années.

## Slot 59 en année non bissextile

C'est un **emplacement de remplissage**, pas un jour :

- entièrement nul dans la Timeline ; aucune célébration ne peut l'occuper ;
- jamais compté ni atteint par un décalage ;
- jamais le lendemain ni la veille d'un jour.

## Arithmétique

- Tout décalage (date mobile, cible de transfert) et toute distance entre deux jours se comptent en **jours civils**. L'addition directe sur des pseudo-DOY à travers le slot 59 est incorrecte.
- Le décalage passe par une primitive unique, qui signale la sortie de l'année civile au lieu de reporter sur l'année voisine.
- Le jour de la semaine se calcule sur la date réelle.
- Les ancres mobiles sont des fonctions pures de l'année.
- Une origine qui n'est pas un jour de l'année est une erreur.

Passage à la date réelle : en année non bissextile, un `doy` supérieur à 59 correspond au rang civil `doy − 1`.

## Couverture

La plage compilée est portée par l'en-tête du `.kald` (`epoch`, `range`) ; les consommateurs la lisent. La plage actuellement produite est une propriété de la Forge, non un invariant de ce référentiel.

## Justification

- Pas constant par année : adressage en O(1) sans table de bissextilité.
- Les dates fixes et les bornes saisonnières fixes sont des constantes.

## Conséquences

- Un consommateur qui avance ou recule d'un jour doit sauter le slot 59 en année non bissextile.
- Le layout qui exploite ce référentiel est défini par l'[ADR-006](ADR-006-binary-layout-and-vesperal-projection.md).
