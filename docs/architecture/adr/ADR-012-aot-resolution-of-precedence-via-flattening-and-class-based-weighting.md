# ADR-012 — Résolution AOT de la Préséance via Aplatissement (Flattening) et Pondération par Classe

**Statut** : Accepté
**Portée** : ordre des célébrations d'un même jour, de l'élection à la matérialisation

## 1. Contexte

La table des jours liturgiques ordonne les célébrations selon 13 niveaux de préséance. Plusieurs célébrations peuvent partager un niveau et tomber le même jour. La préséance seule ne les ordonne pas.

Exemple : en 1973, le Sacré-Cœur et les saints Pierre et Paul tombent le 29 juin, tous deux en `precedence: 3`. La célébration du Seigneur l'emporte ; celle des saints est transférée.

La table fait intervenir le sujet de la célébration : le Seigneur, la Vierge Marie, les saints, un propre local. Cette information est une donnée du corpus. Elle ne se déduit ni de la préséance, ni du slug, ni du FeastID.

La Forge compile les calendriers avant leur lecture (AOT, _ahead of time_). Le Core lit des jours déjà résolus.

## 2. Décision

À préséance égale, les célébrations sont départagées par leur classe. La Forge applique ce départage à la compilation ; la classe n'est pas transmise au Core.

### 2.1 Donnée d'entrée : `class`

| `class` | Variante Rust | Poids | Sujet |
| --- | --- | --- | --- |
| `dominus` | `Dominus` | 0 | célébrations du Seigneur |
| `virgo` | `Virgo` | 1 | célébrations de la Vierge Marie |
| `sanctus` | `Sanctus` | 2 | célébrations des saints |
| `proprium` | `Proprium` | 3 | propres locaux (patron, titulaire, dédicace) |

Le plus petit poids est prioritaire : `dominus` > `virgo` > `sanctus` > `proprium`. L'ensemble est fermé et la reconnaissance exacte : toute autre valeur est une erreur.

`class` est une propriété de la célébration, non historisée :

- elle est écrite à la racine du fichier, hors de `history` ;
- une déclaration peut l'omettre : la valeur est alors héritée de la chaîne des sources ;
- le registre effectif (résultat de la fusion des sources d'une cible) doit en fournir une pour chaque célébration ;
- toutes les déclarations explicites d'un même slug sont identiques dans tout le rite, y compris entre sources sans lien de composition.

Aucune valeur par défaut n'existe. La syntaxe et la validation sont définies par le [contrat YAML](../../contracts/liturgical-scheme.md) (`docs/contracts/liturgical-scheme.md`).

### 2.2 Priorité composite

La préséance et la classe sont aplaties en un seul entier :

```
sort_weight = (internal_precedence << 2) | class_weight
```

| Bits | Contenu | Domaine encodable |
| --- | --- | --- |
| 5:2 | préséance interne (`precedence` YAML − 1) | 0–15 ; le corpus produit 0–12 |
| 1:0 | poids de classe | 0–3 |

`sort_weight` tient dans un `u8`. Une valeur plus faible est prioritaire. La préséance occupant les bits de poids fort, **aucune classe ne compense un écart de préséance**.

`sort_weight` est le premier terme d'une clé comparée dans l'ordre lexicographique (`ResolutionKey`) :

| Ordre | Critère | Sens |
| --- | --- | --- |
| 1 | `sort_weight` : préséance, puis classe | croissant |
| 2 | spécificité de la source | la plus spécifique d'abord |
| 3 | slug | croissant |

La spécificité est la position, dans la chaîne de la cible pour l'année résolue, de la source active la plus spécifique. Le slug, unique, est le dernier critère déterministe : il départage les candidats admis par les contrôles préalables (§2.3) et ne rend pas acceptable une collision que ces contrôles rejettent. La clé ne contient pas de FeastID et ne dépend pas de l'ordre d'insertion des candidats.

La Forge conserve la préséance et le poids de classe de chaque célébration placée ; la clé est calculée à partir de ces valeurs lors des comparaisons.

### 2.3 Portée dans la résolution

**Élection d'un jour.** La clé ordonne tous les candidats d'un jour, quel que soit leur niveau de préséance. Elle détermine :

- la célébration primaire ;
- l'ordre des célébrations secondaires ;
- par conséquent, quelles célébrations évincées sont soumises aux règles de transfert.

La même clé s'applique lorsqu'un jour est réélu après l'arrivée d'une célébration transférée.

La préséance comparée est la préséance **au moment de l'élection** : une mémoire déclassée en commémoraison par la saison est classée avec sa préséance déclassée. Sa classe ne change pas.

**Collisions rejetées.** Certaines situations sont des erreurs de compilation, contrôlées sur les célébrations à leur date naturelle, avant l'élection :

| Situation à la date naturelle | Rôle de la classe |
| --- | --- |
| deux célébrations de `precedence` 1 ou 2 | aucun : erreur quelles que soient les classes |
| deux célébrations de même `precedence` 3 ou 4 | erreur si la classe **et** la spécificité sont aussi égales ; sinon la clé les ordonne |
| autres niveaux | la clé les ordonne |

Ces contrôles ne sont pas rejoués sur les célébrations arrivées par transfert.

**Hors de la clé.** La classe n'intervient pas dans la recherche d'une date de report sans règle déclarée :

- les célébrations en attente sont traitées par date courante, puis par slug ;
- une date est disponible si elle est libre ou si la préséance de sa célébration primaire est strictement inférieure en priorité ; une classe plus prioritaire ne suffit pas à préséance égale.

**Déclassement saisonnier.** Avant l'élection, une célébration de nature `memoria` passe à la préséance interne 11, sans changer de nature, pendant les jours privilégiés : Carême, jours saints, Triduum, 17 au 24 décembre et octave de Noël ([ADR-009](ADR-009-encoding-of-operational-liturgical-phases.md)).

**Coïncidence de mémoires.** Ensuite, si aucun candidat n'a une préséance inférieure à 9 et si l'une de deux mémoires obligatoires déclare `ambae_ad_libitum`, les deux passent à 11 ([contrat, §6](../../contracts/liturgical-scheme.md)). À trois ou plus, la compilation échoue. Une réélection restaure la préséance antérieure avant réévaluation.

**Passes postérieures.** Après les transferts, `project_ferias` place la férie du jour lorsque celui-ci n'a pas de principale ou que sa préséance est strictement supérieure en priorité ; l'ancienne principale devient la première secondaire. Une férie ne passe pas par l'élection et n'est jamais secondaire. `assign_dispositions` calcule ensuite le statut de chaque occurrence ([ADR-006](ADR-006-binary-layout-and-vesperal-projection.md)).

Les règles de transfert et les omissions relèvent de l'[ADR-002](ADR-002-declarative-transfers.md) ; la fusion des sources et la spécificité, de l'[ADR-013](ADR-013-source-composition.md).

### 2.4 Matérialisation

Le résultat du départage est porté par la structure du calendrier compilé :

- l'index de la célébration primaire de chaque jour ;
- la liste ordonnée des secondaires ;
- la date de chaque célébration après transfert éventuel.

**L'ordre canonique est une propriété du résultat matérialisé**, et pas seulement de l'élection :

- le Secondary Pool restitue la séquence élue telle quelle, sans tri ultérieur ;
- deux jours ne partagent un segment du pool que si leurs séquences sont identiques, ordre compris ;
- ni l'index du registre ni le FeastID n'expriment un ordre.

Un consommateur obtient l'ordre canonique en lisant le segment de gauche à droite.

Les entrées de fête du `.kald` portent le FeastID, la préséance effective, la couleur, la disposition, la nature et l'indicateur de messe de vigile. Elles ne contiennent ni `class`, ni spécificité, ni `sort_weight`. Les `.lits` portent les textes, pas les critères de résolution.

Le Core n'a donc ni comparaison de classe à effectuer, ni champ à décoder pour interpréter le résultat.

## 3. Justification

1. **Hiérarchie garantie par l'encodage.** Placer la préséance dans les bits de poids fort rend impossible une inversion préséance / classe.
2. **Un seul ordre.** L'élection initiale et les réélections utilisent la même clé.
3. **Déterminisme.** Les mêmes sources produisent le même ordre, indépendamment des identifiants alloués et de l'ordre de lecture.
4. **Séparation des responsabilités.** La règle métier et ses données restent dans la Forge ; le format binaire ne transporte que le résultat.
5. **Donnée explicite.** Une célébration sans classe après fusion est une erreur : le départage ne repose jamais sur une valeur supposée.

## 4. Conséquences

### 4.1 Forge

- Elle valide `class`, contrôle sa cohérence dans le rite et l'exige après fusion.
- Elle porte l'intégralité du départage.
- Les deux bits de classe sont tous utilisés : une cinquième classe imposerait de modifier l'encodage de la clé.

### 4.2 Corpus

- La source qui introduit une célébration, ou une autre source de sa chaîne, doit déclarer sa classe.
- Modifier une classe peut changer la célébration primaire, l'ordre des secondaires ou une date de transfert. Le calendrier doit être recompilé.
- À égalité de préséance, de classe et de spécificité, le nom du slug a un effet observable sur l'ordre.

### 4.3 Core

- Aucune dépendance à la classe.
- Le départage n'ajoute aucun champ au format binaire.

## 5. Table de référence

| `precedence` YAML | Préséance interne | Classe | `sort_weight` | Exemple |
| --- | --- | --- | --- | --- |
| 1 | 0 | `Dominus` | `0x00` | Triduum pascal |
| 3 | 2 | `Dominus` | `0x08` | Sacré-Cœur |
| 3 | 2 | `Virgo` | `0x09` | Assomption |
| 3 | 2 | `Sanctus` | `0x0A` | Nativité de saint Jean-Baptiste |
| 6 | 5 | `Dominus` | `0x14` | dimanche du Temps Ordinaire |
