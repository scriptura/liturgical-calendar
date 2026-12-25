# ADR-018 — Plage d'années compilée

**Statut** : Accepté
**Date** : 24 décembre 2026
**Portée** : contrat temporel du corpus, compilation, nommage des artefacts

## Décision

Trois notions sont distinctes.

| Notion | Valeur |
| --- | --- |
| Domaine du corpus : années déclarables et calculables | 1969 à 9999 |
| Plage compilée par défaut | 1969 à 2399 |
| Plage effective d'une compilation (`YearRange`) | `1969 ≤ from ≤ to ≤ 9998` |

`YearRange` vérifie son invariant à la construction et est passé explicitement à la compilation. Aucune configuration temporelle globale.

## Historiques

- `from` absent vaut 1969. La plage compilée ne remplace jamais un `from` déclaré.
- `to` absent ou `~` sur la dernière entrée est **ouvert** : il suit la fin de la plage compilée. Il est représenté par 9999 et intersecté avec la plage à l'usage.
- Un `to` explicite est respecté.
- Une période hors de la plage est valide et ne produit rien.

Les trois historiques (composition, célébration, i18n) suivent ces règles.

## Indépendance vis-à-vis de la plage

La composition, la fusion, le registre effectif et les contrôles du corpus, i18n comprise, portent sur tout le domaine. Ils sont évalués aux points de rupture des périodes, non année par année. Une erreur de corpus est donc la même quelle que soit la plage.

`feast_registry.lock` et `variant_registry.lock` ne dépendent pas de la plage. Un slug déclaré mais hors plage n'est pas un orphelin i18n. Les règles `DRAFT` ([ADR-017](ADR-017-draft-markers.md)) sont inchangées.

Seuls dépendent de la plage : les années résolues, la Timeline, le Feast Registry du `.kald`, les tranches du `.lits` et les avertissements de repli.

## Année de garde

Les premières vêpres du dernier 31 décembre dépendent du 1er janvier suivant. L'année `to + 1` est résolue avec les mêmes règles ; seule la préséance et la messe de la veille de son 1er janvier sont lues. Elle n'entre ni dans la Timeline, ni dans le Feast Registry, ni dans le pool, ni dans le `.lits`. Une erreur de résolution de cette année fait échouer la compilation.

La borne terminale 9998 garantit que l'année de garde existe toujours.

Conséquence : toute sous-plage est identique, journée par journée, à la tranche correspondante d'une compilation plus large (les index internes et le `compat_id` diffèrent).

## Limite technique

9999 est la dernière année à quatre chiffres, forme des dates de `kal-read`. Le format `.kald` n'impose pas de limite plus basse : `epoch` et `range` sont des `u16`, `entry_count` un `u32`. Une année occupe 2 928 octets de Timeline ; 8 030 années donnent un fichier d'environ 23,5 Mo. La mémoire de compilation est proportionnelle à la plage.

Le calendrier grégorien est appliqué tel quel : la limite est celle du calcul, pas une affirmation liturgique ou astronomique sur les années lointaines.

Les consommateurs à tampon fixe gardent leur propre capacité (pont WASM : 2 Mio).

## Formats et nommage

`.kald` v7 et `.lits` v2 sont inchangés : `epoch = from`, `range = to − from + 1`, `entry_count = range × 366`.

La plage par défaut garde les noms sans années. Toute autre plage les ajoute avant l'extension, après la locale pour un `.lits` :

| Plage effective | `.kald` | `.lits` |
| --- | --- | --- |
| 1969–2399 | `<radical>.kald` | `<radical>_<locale>.lits` |
| 1990–2030 | `<radical>_1990_2030.kald` | `<radical>_<locale>_1990_2030.lits` |

Le nom dépend de la plage effective, non des options saisies. Il est construit par `artifacts::kald_file_name` et `artifacts::lits_file_name`, seuls, utilisés par `kal-forge` et `kal-read`.

### Collisions de noms

Les noms ne sont pas injectifs : un slug admet `_` et des chiffres, une locale admet `_`.

| Fichier | Lecture 1 | Lecture 2 |
| --- | --- | --- |
| `…_x_1990_2030.kald` | `x`, plage 1990–2030 | `x_1990_2030`, plage par défaut |
| `…_x_y_la.lits` | `x`, locale `y_la` | `x_y`, locale `la` |

Le format des noms est conservé ; l'en-tête du fichier lève l'ambiguïté :

- `kal-forge` ne remplace pas un `.kald` valide d'une autre plage, ni un `.lits` valide d'une autre locale : la publication de la cible est refusée avant tout déplacement ;
- `kal-read`, en résolution par convention, refuse un `.kald` dont l'en-tête ne couvre pas exactement la plage demandée. `--kald` n'est pas contrôlé.

Les deux cibles d'une collision ne peuvent donc pas partager un même `--out`. Cas non détecté : deux `.lits` de même nom **et** de même locale déclarée (exige une locale composée d'une année, telle que `2030`).
