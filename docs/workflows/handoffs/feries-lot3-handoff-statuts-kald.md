# Lot 3 — Handoff d'implémentation (`.kald` v8)

- Base : `b48a429b39fd14986fe7f516cff344e4e59844f6`.
- Arbitrages complémentaires des 28 et 29 décembre 2026 intégrés : politique de coïncidence à deux valeurs (§3, §4.1, §4.6).
- Arbitrages V1, V2, V3, Cœur Immaculé et non-régression Galliae : **adoptés le 28 décembre 2026**.
- Ce document prévaut sur `feries-lot3-contrat-kald.md` et `feries-lot3-audit-v8.md`.
- Implémentation commencée (arbre de travail non commité), suspendue avant la conversion de l'ancien booléen ; aucun commit ni push.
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

## 3. Politique de coïncidence des mémoires : schéma et fusion

### 3.1 Déclaration

Champ facultatif à la racine du fichier d'identité, hors `history` :

```yaml
version: 1
class: virgo
memorial_coincidence_policy: ambae_ad_libitum
history: [...]
```

Neutralisation dans une source plus spécifique, par delta racine sans `history` :

```yaml
version: 1
memorial_coincidence_policy: praecedentia_ordinaria
```

| Valeur YAML | Variante Rust | Effet |
|---|---|---|
| `ambae_ad_libitum` | `BothOptional` | active la règle de 1998 (§4.1) |
| `praecedentia_ordinaria` | `DefaultPrecedence` | résolution ordinaire ; neutralise une politique héritée |

Toute autre valeur est une erreur. L'ancien booléen `optionalize_with_equal_obligatory_memorial` est supprimé, sans compatibilité. La valeur `memoria_signata_praevalet` n'existe pas : `sort_weight` et `ResolutionKey` produisent déjà les priorités voulues et **ne sont pas modifiés**.

### 3.2 Configuration des cibles

| Source | Fichier | Valeur |
|---|---|---|
| `generale` | `temporale/immaculati_cordis_beatae_mariae_virginis.yaml` | `ambae_ad_libitum` |
| `conferentiarum/galliae` | nouveau delta `temporale/immaculati_cordis_beatae_mariae_virginis.yaml` | `praecedentia_ordinaria` |

- Héritent de la valeur française : `anicien`, `lugdunen`, `parisien`, `tolosan`, et `sancti_stephani` à partir de 1970.
- Aucune autre cible n'est configurée sans examen de son corpus et de sa chaîne.
- *Mater Ecclesiae* ne porte aucune politique : sa classe `virgo` et sa préséance suffisent.

### 3.3 Références

| Texte | Rôle |
|---|---|
| Instruction *Calendaria particularia*, n. 23c, 24 juin 1970 | cadre général |
| Notification Prot. 2671/98/L, 8 décembre 1998 | `ambae_ad_libitum` |
| Notification du 24 mars 2018 (*Mater Ecclesiae*) | justifie le résultat produit par le classement existant ; aucune règle dédiée |
| Ordos français 2026 (13 juin) et 2027 (5 juin), vérifiés ; 2025, non revérifié | témoins de pratique pour la valeur française |

Aucun acte propre à la France n'a été identifié : la valeur française est une extrapolation de la pratique publiée aux autres années. Les ordos ne sont pas une source normative.

### 3.4 Types

| Couche | Type |
|---|---|
| `YamlSourceFeast`, `SourceFeast` | `Option<MemorialCoincidencePolicy>` |
| Accumulateur de fusion | `Option<MemorialCoincidencePolicy>` |
| `FeastHistoryEntry`, `PlacedFeast` | valeur effective ; absence dans toute la chaîne = `DefaultPrecedence` |

La politique n'est jamais sérialisée dans `.kald`.

### 3.5 Fusion

- Parcourir `epoch.chain` du général au spécifique ; la dernière déclaration gagne. `praecedentia_ordinaria` est une déclaration explicite, distincte de l'absence.
- Lire toutes les sources qui déclarent le slug, y compris les deltas sans `history`.
- Une exclusion (ADR-016) remet l'accumulateur à `None`. Une source plus spécifique qui réintroduit l'identité peut redéclarer.
- Une source qui exclut un slug et déclare sa politique sur le même segment, avec ou sans `history` : erreur `ExcludedSlugDeclared`.
- La résolution se fait par segment ; la valeur effective entre dans la comparaison qui réunit deux segments.

## 4. Résolution AOT

```
composition → registre effectif (politique résolue)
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
1. jour privilégié : toute Memoria → 11                                   (existant)
2. un candidat de préséance < 9 est présent → aucune politique
3. obl = candidats de préséance effective ∈ {9, 10}
   aucun membre de obl en BothOptional  → rien
   |obl| = 1                            → rien
   |obl| = 2                            → les deux → 11
   |obl| ≥ 3                            → erreur Forge
4. tri inchangé (precedence, class, specificity, slug), élection
```

- `DefaultPrecedence` n'agit que sur sa propre identité : la concurrente en `BothOptional` déclenche la règle pour les deux.
- Une politique n'agit que si son porteur est dans `obl` (avant 1996, le Cœur immaculé est facultatif : aucun effet).
- Contrôle de cohérence : lorsque la règle agit, tout membre de `obl` a `nature = Memoria`.
- `elect` retourne un `Result` et reçoit l'année. L'erreur porte année, DOY et slugs triés.
- Réélection : la préséance antérieure est restaurée avant réévaluation.

#### Trois mémoires obligatoires ou plus

La Notification de 1998 ne règle que deux occurrences : erreur, seulement si un membre est en `BothOptional`.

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
| `generale`, 28 juin 2003 | Cœur immaculé, `Alternativa` | Irénée `Alternativa` ; pas de férie |
| `galliae`, 28 juin 2003 | Cœur immaculé, `Celebranda` | Irénée `Omissa` |
| `galliae`, 13 juin 2026 | Cœur immaculé, `Celebranda` | Antoine `Omissa` |
| *Mater Ecclesiae* + autre mémoire obligatoire | *Mater Ecclesiae*, `Celebranda` | `Omissa` |

### 4.6 Matrice des politiques

**A** = `BothOptional`. **O** = `DefaultPrecedence`, déclarée ou par absence. « obl. » = préséance effective 9 ou 10.

| Cas | Préséances | Principale | Dispositions | Choix du célébrant |
|---|---|---|---|---|
| A + O, deux obl. | 11 / 11 | tri existant | `Alternativa` / `Alternativa` | l'une, l'autre ou la férie |
| A + A, deux obl. | 11 / 11 | tri existant | `Alternativa` / `Alternativa` | idem ; une seule application |
| O + O, deux obl. | d'origine | tri existant | `Celebranda` / `Omissa` | non |
| A + au moins deux autres obl. | — | — | erreur Forge | — |
| A ou O, obl. + facultative | inchangées | l'obligatoire | `Celebranda` / `Omissa` | non |
| A porté par une facultative | 11 | tri existant | `Alternativa` | oui |
| Candidat de préséance 0–7 | aucune politique | la célébration supérieure | mémoires `Omissa` | non |
| Jour privilégié (férie à 8) | mémoires à 11 | la férie | `Commemorabilis` | commémoraison |

### 4.7 Priorités assurées par le classement existant

- La préséance domine la classe ; puis `dominus` > `virgo` > `sanctus` > `proprium` ; puis spécificité décroissante ; puis slug.
- Une mémoire générale (9) l'emporte sur une mémoire propre (10), quelles que soient les classes.
- Sur `generale`, `galliae` et `sancti_stephani` (1969–2399), le Cœur immaculé et *Mater Ecclesiae* sont principales dans toutes leurs coïncidences avec une mémoire obligatoire. Les concurrentes recensées sont de classe `sanctus`.

### 4.8 Distinction entre politiques déclarées et résultats de résolution

Le contrat définit deux déclarations de politique, et non trois.

- `BothOptional` modifie les préséances des deux mémoires obligatoires
  concernées, en les ramenant à 11.
- `DefaultPrecedence` neutralise une politique héritée pour l'identité
  qui le déclare. La résolution ordinaire reprend alors ses droits.
- L'absence de déclaration entraîne également la résolution ordinaire,
  mais continue d'hériter d'une éventuelle déclaration antérieure
  pendant la fusion des sources.

Une mémoire mariale peut ainsi l'emporter sur une autre mémoire
obligatoire sans optionalisation : à préséance égale, le classement
existant place `virgo` avant `sanctus` et `proprium`. Les concurrentes
sont alors secondaires avec la disposition `Omissa`.

Ce résultat ne constitue pas une priorité générique des identités
marquées. Il dépend des règles ordinaires de préséance et de classe.
À préséance égale et classe égale, les critères suivants de
`ResolutionKey` continuent de départager les candidats.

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

Occurrences secondaires attendues : ≈ 6 960 `Alternativa`, ≈ 15 660 `Omissa`, ≈ 5 440 `Commemorabilis`. Sur `generale`, les 80 coïncidences du Cœur immaculé passent en double `Alternativa`.

## 6. Lecteurs et bindings

| Zone | Modification |
|---|---|
| `core/src/entry.rs` | `Disposition`, `disposition()` = `(flags >> 8) & 3`, version 8, bit 10, doc de `Commemoratio`, tests |
| `core/src/header.rs` | contrôle des bits réservés, tests |
| `core/src/ffi.rs` | documentation ; signatures inchangées ; `kal_scan_flags` ne lit que la principale : le masque `0x0300` ne trouve jamais une secondaire `Commemorabilis` ou `Omissa` (lecture par le pool secondaire) |
| `core/benches/core_bench.rs`, `core/README.md` | v8 |
| `forge/src/bin/kal_read.rs` | afficher le statut (texte et TSV) |
| `bindings/wasm`, `www/app.js` | `decodeFeastFlags`, affichage du statut |
| `bindings/flutter`, `packages/liturgical_calendar_flutter` | version, `Disposition`, tests ; `Nature.commemoratio` conservé |

## 7. Modifications Forge et corpus

| Fichier | Modification |
|---|---|
| `parsing.rs` | champ racine `memorial_coincidence_policy` |
| `effective.rs` | fusion par segment, comparaison de segments |
| `registry.rs` | enum, champ dans `FeastHistoryEntry` ; `FeastRegistry.ferial` conserve le catalogue typé (et non les seuls slugs) |
| `resolution.rs` | champ `PlacedFeast`, `elect` faillible, optionalisation, suppression de l'écriture de `Commemoratio`, D1 |
| nouvelles passes | `project_ferias`, `assign_dispositions` |
| `effective.rs`, `i18n.rs`, `identity.rs` | consommateurs du catalogue typé |
| `lib.rs` | transmettre catalogue fériel et `FeastIdMap` aux nouvelles passes |
| `materialization.rs` | `encode_feast_flags` avec disposition |
| Corpus, Cœur immaculé | configuration du §3.2 |
| `docs/contracts/liturgical-scheme.md` | contrat actif, voir §7.1 |
| Documentation | ADR-006, 009, 012, 014, 016 |

### 7.1 Mise à jour obligatoire de `docs/contracts/liturgical-scheme.md`

| Section | Contenu |
|---|---|
| §4.1 Racine | `memorial_coincidence_policy` : facultatif, hors `history`, admis dans un delta sans `history` ; valeurs `ambae_ad_libitum`, `praecedentia_ordinaria` |
| §5 Fusion et héritage | absence = héritage ; toute valeur déclarée remplace l'héritée ; exclusion et déclaration sur le même segment : erreur ; réintroduction : redéclaration possible |
| §5 Segmentation | résolution par segment ; la valeur effective entre dans la réunion des segments |
| §6 Collisions | règle de 1998 avant l'élection ; court-circuit sous 9 ; erreur à trois ; priorités mariales assurées par `class` ; politique absente de `.kald` |

Ce contrat exprime la préséance en valeurs YAML : mémoires obligatoires `10` et `11`, facultative `12`.

## 8. Tests

Commentaires en français. Attendus issus des tables, pas du comportement du code.

**Politique de coïncidence**
- `generale`, 28 juin 2003 : deux `Alternativa`, `nature = Memoria`.
- `galliae`, 28 juin 2003 et 13 juin 2026 : neutralisation héritée.
- Héritage par une source muette ; delta racine limité aux époques de sa source ; valeur inconnue rejetée.
- Exclusion et déclaration : erreur ; réintroduction avec redéclaration.
- A + A, A + O, A + facultative, court-circuit sous 9, avant 1996.
- Trois obligatoires dont une en A : erreur. Trois sans A (`sancti_stephani`, 28 avril) : aucune erreur.

**Classement (preuves existantes, à conserver)**
- `class_order_dominus_virgo_sanctus_proprium` : preuve centrale de l'ordre des classes, et de la classe avant la spécificité.
- `class_dominates_specificity_at_equal_precedence`, `equal_class_falls_through_to_next_criteria`, `slug_decides_last`, `precedence_dominates_class`, `sort_weight_order_equivalent_exhaustive`.
- À ajouter : mémoire générale (9, `sanctus`) contre propre (10, `virgo`) ; *Mater Ecclesiae* contre S. Boniface le 5 juin 2028.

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
- `full_range.rs`, `full_range_immaculati_cordis_flags_post_1996` : le 13 juin 2026 passe à la préséance 11. Déplacer la preuve historique au 9 juin 2029 (préséance 9) et ajouter l'assertion 2026 (11, `Alternativa`).
- `resolution.rs`, assertions `Commemoratio` (environ lignes 986–1084).
- `liturgical_cases.rs` (environ ligne 830) et `resolution_scenarios.rs` si les scénarios touchés l'exigent.
- Tests de version, de registre et de pool affectés par v8 et par les féries.

## 9. Ordre proposé

Un commit cohérent par étape, seulement sur demande.

1. Format v8, `Disposition`, validation.
2. D1 étendue, arrêt de l'écriture de `Commemoratio`.
3. Politique de coïncidence : schéma, fusion, optionalisation, corpus.
4. Projection des féries.
5. Attribution des statuts.
6. Lecteurs, bindings, ADR. `liturgical-scheme.md` est mis à jour avec l'étape 3.

L'étape 1 sérialise `00` partout jusqu'à l'étape 5 : ne publier aucun artefact intermédiaire.

## 10. Hors périmètre et limites

- Hors périmètre : lectionnaire, vigiles, autres rites, i18n général, samedi de la BVM (NUALC 15), transferts déjà couverts.
- Comptages v8 : simulation sur export `kal-read`, ajustée à la main pour la règle de 1998 ; pas une compilation.
- La valeur française repose sur la pratique publiée ; aucun acte normatif propre n'a été identifié.
- L'erreur à trois mémoires est levée à la première élection du jour : une célébration supérieure insérée ensuite par transfert rétrograde ne l'annule pas. Aucun cas avec le Cœur immaculé sur les cibles mesurées.
- Coïncidences du Cœur immaculé : mesurées sur les cibles non `DRAFT` ; à revérifier à la levée d'un `DRAFT` ou à l'ajout d'un propre.
- Base testée : 699 réussis, 0 échec, avec Rust **1.100.1**.
