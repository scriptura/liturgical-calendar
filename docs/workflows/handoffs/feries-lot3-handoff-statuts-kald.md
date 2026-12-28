# Lot 3 — Handoff d'implémentation (`.kald` v8)

- Base : `a6a4a769a34e59fc12bfe6336d57fc486c3df3bf` (vérifiée, arbre propre).
- Arbitrages V1, V2, V3, Cœur Immaculé et non-régression Galliae : **adoptés le 28 décembre 2026**.
- Ce document prévaut sur `feries-lot3-contrat-kald.md` et `feries-lot3-audit-v8.md`.
- Aucun code, patch, commit ni push à ce stade.
- **AOT** (résolution à la compilation) : la Forge décide, les consommateurs lisent.

## 0. Un écart avec la condition posée en V2

**Une déclaration réelle utilise `nature: commemoratio`** : `generale/sanctorale/11/in_commemoratione_omnium_fidelium_defunctorum.yaml` (2 novembre).

Conséquences, selon votre condition :
- `Nature::Commemoratio = 4` **reste** dans le contrat ; aucun discriminant n'est renuméroté.
- La rétrogradation **n'écrit plus** cette valeur. Elle ne provient plus que du YAML.
- Aucune modification de cette donnée du corpus n'est proposée.

## 1. Contrat de `.kald`

- **K1.** Chaque jour civil a une principale et zéro à n secondaires. Seul le slot 59 d'une année commune est vide.
- **K2.** Chaque célébration sérialisée porte un statut calculé par la Forge.
- **K3.** Position (ordre de stockage) et statut (traitement) sont indépendants.
- **K4.** Aucun dimanche ni aucune férie évincés n'est conservé, à toute préséance.
- **K5.** Les saints, la BVM et les autres identités évincés restent conservés.
- **K6.** Une férie n'existe dans `.kald` que si elle est principale.
- **K7.** La Forge ne fait jamais le choix pastoral (célébrer ou non une mémoire facultative).
- **K8.** Hors `.kald` : formulaires, lectures, oraison d'IGMR 355a, messes votives, Martyrologe.
- **K9.** Trois dimensions distinctes : `nature` (type propre), préséance (effective à la date), disposition (statut de l'occurrence).

Conséquence de K6 : un jour de mémoire facultative, l'alternative fériale n'a ni identité, ni libellé, ni couleur dans `.kald`. `.lect` devra avoir son adressage temporel.

## 2. Statuts (`Disposition`, 2 bits)

| Bits | Valeur | Définition | Positions | Choix ultérieur |
|---|---|---|---|---|
| `00` | `Celebranda` | À observer telle quelle | principale | non |
| `01` | `Alternativa` | Peut être célébrée ou laissée au profit de la férie ou d'une autre alternative | principale, secondaire | oui |
| `10` | `Commemorabilis` | Non célébrée en tant que telle ; commémoraison permise | secondaire | oui |
| `11` | `Omissa` | Ni célébrée ni commémorée ; trace documentaire | secondaire | non |

- Invariant : principale ∈ {`Celebranda`, `Alternativa`}.
- Un seul champ de disposition dans .kald, exprimant le statut calendaire général de l'occurrence. Ce statut ne décrit pas les modalités détaillées de célébration propres à la Messe ou à la Liturgie des Heures. Ces modalités relèvent des livres liturgiques concernés et restent hors du contrat de .kald. Le futur .lect traitera le Lectionnaire de la Messe dans son propre périmètre ; il ne constitue pas un modèle de la Liturgie des Heures.
- Sources : NUALC 14, 16, 59, 60 et IGMR 355 (latin) ; GILH 220–221 et 234–239 (fragments anglais seulement).

## 3. Schéma YAML et fusion : marqueur du Cœur Immaculé

### 3.1 Déclaration

Niveau supérieur de l'identité, hors `history` :

```yaml
version: 1
class: virgo
optionalize_with_equal_obligatory_memorial: true
history: [...]
```

Désamorçage dans une source plus spécifique, sans `history` (delta racine, déjà admis par le parser et la fusion) :

```yaml
version: 1
optionalize_with_equal_obligatory_memorial: false
```

### 3.2 Références normatives (à citer dans le commentaire Forge)

| Texte | Rôle |
|---|---|
| Instruction *Calendaria particularia*, **n. 23c**, 24 juin 1970 | Cadre général : une mémoire propre est préférée à une mémoire générale facultative, et parfois à une obligatoire ; celle-ci devient alors facultative et jointe à la mémoire propre du même genre et du même jour, ou transférée. |
| Notification **Prot. 2671/98/L**, 8 décembre 1998 | Référence directe : le Cœur immaculé coïncidant avec une autre mémoire obligatoire de même grade ; les deux mémoires sont tenues pour facultatives cette année-là. Elle renvoie à 23c. |

Le commentaire distingue la règle générale (23c) de la disposition particulière (1998), en quelques lignes, sans longue citation. Il est rédigé en français.

- Vérifié le 28 décembre 2026 : texte officiel ([cultodivino.va](https://www.cultodivino.va/content/dam/cultodivino/documenti/Calendaria-particularia.pdf)).
- **Date :** l'arbitrage mentionnait 1973. La source officielle et la Notification de 1998 donnent le **24 juin 1970** ; c'est la date à citer.

### 3.3 Racine plutôt que `history` (choix du Lot 3)

- Le marqueur exprime une politique de résolution attachée à l'identité dans une source.
- Il ne décrit pas une propriété liturgique historisée (date, `nature`, couleur, préséance).
- La préséance effective décide chaque année si la politique s'applique.
- La chaîne de composition permet déjà une valeur différente selon la cible et l'époque.
- Le registre effectif porte la valeur résolue par segment. Sa présence dans `FeastHistoryEntry` ne fait pas du champ YAML un membre de `history`.

**Limite :** si une source doit un jour changer cette politique au cours de son propre historique, un override dans `history` pourra être étudié. Ne pas modifier le schéma maintenant.

### 3.4 Types

| Couche | Type |
|---|---|
| `YamlSourceFeast`, `SourceFeast` (`parsing.rs`) | `Option<bool>` |
| Accumulateur de fusion (`effective.rs`) | `Option<bool>` |
| `FeastHistoryEntry` (registre effectif) | `bool`, résolu **par segment** |
| `PlacedFeast` | `bool`, interne à la Forge |

Le champ n'est jamais sérialisé dans `.kald`.

### 3.5 Fusion

La valeur effective dépend de la chaîne de composition, qui varie selon l'époque. Le champ est donc déclaré à la racine mais résolu par segment.

- Parcourir `epoch.chain`, du général au spécifique ; la dernière valeur `Some` gagne.
- Lire **toutes** les sources de la chaîne qui déclarent le slug, y compris les deltas sans `history` et les sources sans tranche active cette année-là.
- Une exclusion du slug (ADR-016) remet l'accumulateur à `None` pour le segment concerné. Une réintroduction plus spécifique (avec `history`) peut redéclarer le marqueur.
- La valeur effective peut différer selon les époques de composition.
- Absence partout : `false`. `null` équivaut à l'absence.
- **Piège :** `merge_feast` réunit deux intervalles si les sources actives et la spécificité sont identiques. La valeur du marqueur doit entrer dans cette comparaison, sinon un delta racine est perdu ou étendu à tort.
- Pas de validation de grade sur le marqueur : le grade varie avec l'historique (mémoire facultative avant 1996).

## 4. Résolution AOT

```
composition → registre effectif (marqueur résolu)
  → resolve_year : placement → elect [rétrogradations, D1] → transferts
  → [NOUVEAU] project_ferias
  → [NOUVEAU] assign_dispositions
  → register_year → generate_year → vespers_lookahead_pass → packing
```

### 4.1 Optionalisation dans `elect` (avant le tri)

Un seul mécanisme, `precedence = 11`, sans écriture de `nature`.

| Préséance interne | YAML | Niveau |
|---|---|---|
| 9 | 10 | `MemoriaeObligatoriaGenerales` |
| 10 | 11 | `MemoriaeObligatoriaPropria` |
| 11 | 12 | `MemoriaeAdLibitum` |

```
1. jour privilégié : toute Memoria → 11                              (existant)
2. obl = candidats dont la préséance effective ∈ {9, 10}             (nouveau)
   aucun membre de obl marqué  → rien
   |obl| = 1                   → rien
   |obl| = 2                   → les deux → 11
   |obl| ≥ 3                   → erreur Forge
3. tri, élection
```

- **Critère : la préséance effective.** `Nature::Memoria` couvre aussi les mémoires facultatives.
- 9 et 10 forment un seul grade pour ce mécanisme : aucune comparaison d'égalité entre les deux préséances.
- Contrôle de cohérence : tout membre de `obl` a `nature = Memoria`, sinon erreur. Aucune déclaration du corpus n'y déroge.
- Le marqueur n'agit que si l'occurrence qui le porte est **elle-même** dans `obl`. Avant 1996, le Cœur immaculé est facultatif : aucun effet.
- Sur un jour privilégié, l'étape 1 vide `obl`.
- La réélection (`apply_retrograde_insert`) est idempotente.
- La règle modifie l'occurrence annuelle, jamais les propriétés historiques de l'identité.
- Entre une mémoire générale et une propre, l'ordre après rétrogradation suit la clé existante et peut différer de l'ordre antérieur.
- Arbitrage appliqué aux paires générale/propre (ex. Cœur immaculé et S. Clotilde) : 23c permettrait une préférence pour la propre ; la règle de 1998 les rend toutes deux facultatives.

#### Plus de deux mémoires obligatoires : erreur, pas d'extrapolation

- La Notification dit « una cum altera memoria obligatoria » et « hae duae memoriae » : elle ne règle que **deux** occurrences. 23c ne traite pas ce cas non plus dans le passage vérifié.
- Décision : erreur dédiée portant année, DOY et slugs. Elle exige un arbitrage normatif.
- Elle ne se déclenche **que si un membre est marqué**.

Mesure sur la base (compilation v7, 1969–9999) :

| Cible | Jours à 3 obligatoires | Avec le Cœur immaculé |
|---|---|---|
| `generale`, `galliae`, `anicien`, `lugdunen`, `parisien`, `tolosan` | 0 | 0 |
| `sancti_stephani` | 283 | **0** |
| `africae_septentrionalis`, `alia/*` | non compilables (`DRAFT`) | non vérifié |

Les 283 jours sont le 28 avril : BVM de Fourvière, S. Louis-Marie Grignion de Montfort, S. Pierre Chanel. La règle ne s'y applique pas et ne doit pas y lever d'erreur. Avec la table §4.4, les deux secondaires sortent `Omissa` : **à signaler comme question de corpus distincte, hors Lot 3**.

### 4.2 D1 étendue

Omettre les perdants `Dominica`/`Feria` **à toute préséance** (aujourd'hui < 6 seulement) et adapter `check_conservation`. La simulation n'en trouve aucun à préséance ≥ 6 sur `generale` : c'est un verrou.

### 4.3 `project_ferias`

Passe annuelle, pure, après les transferts. Lundi à samedi ; slot 59 ignoré.

Entrées : catalogue Lot 2 (317 identités), `FeastIdMap`, jour résolu, et `period_of(doy, christmas_end)` avec `christmas_end = christmas_end_doy(&resolved)`.

- **Ne pas utiliser `election_period`** : elle s'appuie sur l'ancre dominicale générique.
- Frontière ante/post : jour **effectif** de `in_epiphania_domini` dans le calendrier résolu.
- `week` : valeur de `liturgical_week_of`, ancre dominicale générique inchangée.
- Les nouveaux `PlacedFeast` ne passent pas par `elect`.

#### Descripteur unique (`match` exhaustif sur `FeriaFamily`)

| Famille | Sélection | Préséance interne | `nature` | Couleur | Vigile |
|---|---|---|---|---|---|
| `per_annum` | semaines 1–34 | 12 | `Feria` | viridis | non |
| `adventus` | semaines 1–3, avant le 17 déc. | 12 | `Feria` | violaceus | non |
| `adventus_17_24` | 17–24 déc. | 8 | `Feria` | violaceus | non |
| `nativitas_octava` | jours 5–7 (29–31 déc.) | 8 | `Feria` | albus | non |
| `ante_epiphaniam` | du 2 janv. à l'Épiphanie | 12 | `Feria` | albus | non |
| `post_epiphaniam` | de l'Épiphanie au Baptême | 12 | `Feria` | albus | non |
| `post_cineres` | jeudi à samedi après les Cendres | 8 | `Feria` | violaceus | non |
| `quadragesima` | semaines 1–5 | 8 | `Feria` | violaceus | non |
| `paschale` | semaines 2–7 | 12 | `Feria` | albus | non |

#### Règle par jour

```
F = férie du jour (aucune → rien)
pas de principale            → principale = F
préséance(F) < préséance(P)  → secondaires = [P] ++ secondaires ; principale = F
sinon                        → rien
```

### 4.4 `assign_dispositions`

P = préséance interne effective de la principale.

| P | Cas | Principale | Secondaires |
|---|---|---|---|
| 0–7 | Triduum, solennités, dimanches, fêtes, Cendres, Semaine sainte, octave de Pâques | `Celebranda` | `Omissa` |
| 8 | Féries privilégiées | `Celebranda` | mémoires → `Commemorabilis` |
| 9–10 | Mémoire obligatoire | `Celebranda` | `Omissa` |
| 11 | Mémoire facultative ou optionalisée | `Alternativa` | mémoires à 11 → `Alternativa` |
| 12 | Férie ordinaire | `Celebranda` | aucune |

Toute combinaison hors table est une erreur Forge, sans valeur par défaut.

### 4.5 Cas témoins

| Situation | Principale | Secondaires |
|---|---|---|
| Férie seule | férie, `Celebranda` | — |
| Mémoire facultative, férie à 12 | mémoire, `Alternativa` | autres mémoires `Alternativa` |
| Mémoire rétrogradée, férie à 8 | férie, `Celebranda` | mémoires `Commemorabilis` |
| Mémoire, Cendres ou Semaine sainte | temporal, `Celebranda` | `Omissa` |
| 28 juin 2003 | Cœur Immaculé, `Alternativa` | Irénée `Alternativa` ; pas de férie |
| Même jour, marqueur désactivé | Cœur Immaculé, `Celebranda` | Irénée `Omissa` |
| *Mater Ecclesiae* + autre mémoire obligatoire | *Mater Ecclesiae*, `Celebranda` | `Omissa` |

## 5. Registre et format binaire v8

`FeastEntry.flags` :

| Bits | Champ |
|---|---|
| `[3:0]` | préséance interne |
| `[7:4]` | couleur |
| `[9:8]` | **disposition** (nouveau) |
| `[10]` | réservé, nul |
| `[13:11]` | nature |
| `[14]` | vigile |
| `[15]` | réservé, nul |

- La clé de déduplication reste `(feast_id, flags)` : le statut y entre par `encode_feast_flags(…, disposition)`.
- `register_year` et `generate_year` doivent appeler le même helper.
- **Aucune nouvelle partition.** `TimelineEntry`, pool secondaire, index, offsets et en-tête : inchangés. `_reserved` reste nul.
- `KALD_FORMAT_VERSION = 8` ; `LAYOUT_DISCRIMINANT` change de ce fait.
- Aucune compatibilité v7. Recompiler ensemble `.kald` et `.lits`.
- `.lits` : format inchangé, libellés fériaux déjà présents, aucun nouveau FeastID.

### Validation

- `validate_header_fast` : version et tailles, coût constant.
- `validate_header` : ajouter après le checksum le contrôle `flags & 0x8400 == 0` sur chaque entrée du registre, sinon `ERR_RESERVED`. Une passe sur environ 3,5 Kio, négligeable devant le SHA-256.
- `disposition()` est totale : les quatre valeurs sont valides.

### Dimensions estimées (`generale` 1969–2399)

| Mesure | v7 (réel) | v8 (estimation) |
|---|---|---|
| Fichier | 1 263 886 o | ≈ 1 266 100 o |
| Registre | 323 entrées | ≤ ≈ 900 |
| Pool | 265 éléments | ≈ 287 éléments |
| Secondaires max. par jour | — | 3 (`SECONDARY_CAP = 32` inchangé) |

Occurrences secondaires attendues : ≈ 6 960 `Alternativa`, ≈ 15 660 `Omissa`, ≈ 5 440 `Commemorabilis`. 80 coïncidences du Cœur Immaculé passent en double `Alternativa`.

## 6. Lecteurs et bindings

| Zone | Modification |
|---|---|
| `core/src/entry.rs` | `Disposition`, `disposition()` = `(flags >> 8) & 3`, version 8, bit 10, doc de `Commemoratio`, tests |
| `core/src/header.rs` | contrôle des bits réservés, tests |
| `core/src/ffi.rs` | documentation ; signatures inchangées ; `kal_scan_flags` filtre le statut avec le masque `0x0300` |
| `core/benches/core_bench.rs`, `core/README.md` | v8 |
| `forge/src/bin/kal_read.rs` | afficher le statut (texte et TSV) |
| `bindings/wasm`, `www/app.js` | `decodeFeastFlags`, affichage du statut |
| `bindings/flutter`, `packages/liturgical_calendar_flutter` | version, `Disposition`, tests ; `Nature.commemoratio` conservé |

## 7. Modifications Forge et corpus

| Fichier | Modification |
|---|---|
| `parsing.rs` | champ racine du marqueur |
| `effective.rs` | fusion par segment, comparaison de segments |
| `registry.rs` | champ dans `FeastHistoryEntry` |
| `resolution.rs` | champ `PlacedFeast`, optionalisation, suppression de l'écriture de `Commemoratio`, D1 |
| nouvelles passes | `project_ferias`, `assign_dispositions` |
| `lib.rs` | transmettre catalogue fériel et `FeastIdMap` |
| `materialization.rs` | `encode_feast_flags` avec disposition |
| `corpus/…/immaculati_cordis_beatae_mariae_virginis.yaml` | marqueur `true` |
| `docs/contracts/liturgical-scheme.md` | contrat actif, voir §7.1 |
| Documentation | ADR-006, 009, 012, 014, 016 |

### 7.1 Mise à jour obligatoire de `docs/contracts/liturgical-scheme.md`

| Section | Contenu |
|---|---|
| §4.1 Racine | clé `optionalize_with_equal_obligatory_memorial` : booléen facultatif ; `false` par défaut après fusion ; à la racine, hors `history` ; admise dans un delta sans `history` pour surcharger une valeur héritée |
| §5 Fusion et héritage | absence = héritage ; `true` = activation ; `false` = désactivation ; la valeur la plus spécifique l'emporte ; l'exclusion réinitialise la contribution héritée sur le segment ; une réintroduction plus spécifique peut redéclarer ; valeur variable selon les époques |
| §5 Segmentation | résolution par segment ; deux segments ne fusionnent que si la valeur effective du marqueur est aussi identique |
| §6 Collisions | rubrique « Cœur immaculé » : références 23c (1970) et Prot. 2671/98/L ; action sur les occurrences annuelles avant l'élection ; aucune modification de l'identité ; erreur à trois mémoires ou plus ; marqueur absent de `.kald` |

Ce contrat exprime la préséance en valeurs YAML : mémoires obligatoires `10` et `11`, facultative `12`.

## 8. Tests

Commentaires en français. Attendus issus des tables, pas du comportement du code.

**Marqueur**
- Actif sur le calendrier général ; les deux mémoires à préséance 11, `nature = Memoria`, `Alternativa`.
- 28 juin 2003.
- `false` dans une source spécifique sans `history` : désamorçage.
- Source spécifique muette : héritage.
- Delta racine limité aux époques où sa source est dans la chaîne ; exclusion puis réintroduction.
- Avant 1996 : aucun effet.
- Paire générale + propre (9 et 10) : les deux à 11.
- Trois mémoires obligatoires dont une marquée : erreur (corpus synthétique).
- Trois sans marqueur (`sancti_stephani`, 28 avril) : aucune erreur.

**Projection et statuts**
- Un témoin daté par ligne des §4.3 à §4.5.
- Chaque jour civil a une principale ; slot 59 commun nul.
- Aucune secondaire `Dominica` ou `Feria`.
- Principale ∈ {`Celebranda`, `Alternativa`}.
- Aucune rétrogradation ne produit `Commemoratio` ; le 2 novembre la conserve.

**Format**
- v7 rejeté ; bit 10 ou 15 non nul rejeté par `validate_header`.
- Deux builds identiques à l'octet ; vêpres inchangées par la projection.

**Galliae : non-régression**
- Conserver `crates/forge/tests/christmas_boundary.rs` sans le modifier dans ses attendus. La correction est déjà en place : ne pas la réimplémenter.
- Projection 2024 : `galliae` en Temps de Noël jusqu'au 8 janvier inclus (Baptême, aucune férie), féries `per_annum` à partir du 9 ; `generale` à partir du 8.

**Tests existants à adapter** (changement de contrat approuvé, sans suppression)
- `resolution.rs`, assertions `Commemoratio` (environ lignes 986–1084).
- `liturgical_cases.rs` (environ ligne 830) et `resolution_scenarios.rs` si les scénarios touchés l'exigent.
- Tests de version, de registre et de pool affectés par v8 et par les féries.

## 9. Ordre proposé

Un commit cohérent par étape, seulement sur demande.

1. Format v8, `Disposition`, validation.
2. D1 étendue, arrêt de l'écriture de `Commemoratio`.
3. Marqueur : schéma, fusion, optionalisation, corpus.
4. Projection des féries.
5. Attribution des statuts.
6. Lecteurs, bindings, ADR. `liturgical-scheme.md` est mis à jour avec l'étape 3.

L'étape 1 sérialise `00` partout jusqu'à l'étape 5 : ne publier aucun artefact intermédiaire.

## 10. Hors périmètre et limites

- Hors périmètre : lectionnaire, vigiles, autres rites, i18n général, samedi de la BVM (NUALC 15), transferts déjà couverts.
- Comptages v8 : simulation sur export `kal-read`, ajustée à la main pour le marqueur ; pas une compilation.
- La divergence observée dans des publications françaises n'est pas élucidée ; la règle est intégrée sur arbitrage.
- Coïncidences du marqueur : mesurées sur les cibles non `DRAFT` ; à revérifier à la levée d'un `DRAFT` ou à l'ajout d'un propre.
- Base testée : 699 réussis, 0 échec, avec Rust **1.100.1** (1.100.0 non disponible).
