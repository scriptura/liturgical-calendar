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
| Plage effective d'une compilation (`YearRange`) | `1969 ≤ from ≤ to ≤ 9999` |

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

## Dernier 31 décembre

Les premières vêpres du 31 décembre dépendent du 1er janvier suivant. Dans la plage, il est lu dans l'année résolue. Pour la dernière année, aucune année supplémentaire n'est calculée : la compilation applique les propriétés de sainte Marie, Mère de Dieu (précédence interne 1, sans messe de la veille), constante `VespersProbe::MARY_MOTHER_OF_GOD`.

La constante reproduit le corpus ; le moteur ne la contrôle pas à la compilation. Un test vérifie que chaque 1er janvier de chaque cible du corpus réel porte ces propriétés. Toute évolution de cette célébration doit modifier la constante.

Sous cette condition, une sous-plage est identique, journée par journée, à la tranche correspondante d'une compilation plus large (les index internes et le `compat_id` diffèrent).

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

- `kal-forge` compile toutes les cibles en répertoires temporaires, puis contrôle le plan complet avant la première écriture : deux cibles visant un même fichier, un `.kald` valide d'une autre plage ou un `.lits` valide d'une autre locale en place refusent la publication **entière** ;
- `kal-read`, en résolution par convention, refuse un `.kald` dont l'en-tête ne couvre pas exactement la plage demandée. `--kald` n'est pas contrôlé.

Dans une même invocation, la plage est commune : seule la collision `.lits` est possible (`.kald` : les préfixes de catégorie sont sans `_`, donc le radical est injectif). Les deux cibles d'une collision ne peuvent pas partager un même `--out`. Cas non détecté : deux `.lits` de même nom **et** de même locale déclarée (exige une locale composée d'une année, telle que `2030`).
