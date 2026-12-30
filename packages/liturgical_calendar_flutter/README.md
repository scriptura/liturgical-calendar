# liturgical_calendar_flutter

Plugin Flutter pour l'Engine de calendrier liturgique romain.
Liaison FFI directe — sans `flutter_rust_bridge`, sans allocation Rust, sans sérialisation.

> **Statut : en cours de développement.** Ce binding n'est pas encore à considérer comme une intégration stable. Ce README décrit le comportement actuel du code ; il ne déclare pas le binding achevé.

## Architecture

```
liturgical-calendar-core       (no_std, no_alloc)
        │
        └── liturgical-calendar-flutter  (cdylib, aucune fonction propre)
                │
                └── libkal_flutter.so / .dll / .dylib
                        │
                        └── Dart FFI  (ce package)
```

La couche Dart possède tous les buffers et la poignée `.lits`. Rust ne conserve aucun état entre les appels.

Le Core n'offre **aucune fonction de fermeture** : la libération relève de l'hôte. `dispose()` libère la poignée, puis les buffers ; chaque `load()` commence par libérer le chargement précédent. Aucune lecture ne doit survenir après `dispose()` (une lecture sur une instance non chargée lève `StateError`).

## Prérequis

- Toolchain Rust + `cargo` disponibles au moment du build.
- Cibles cross-compilation installées selon la plateforme :
  - Android : `cargo install cargo-ndk` + NDK configuré.
  - Linux : `x86_64-unknown-linux-gnu` (natif).
  - Windows : `x86_64-pc-windows-gnu` ou MSVC.
  - macOS : `x86_64-apple-darwin` / `aarch64-apple-darwin`.

## Compilation de la bibliothèque native

```bash
# Depuis la racine du workspace Cargo :

# Linux / macOS (développement)
cargo build --release -p liturgical-calendar-flutter

# Android (arm64)
cargo ndk -t arm64-v8a build --release -p liturgical-calendar-flutter

# Windows (MSVC)
cargo build --release --target x86_64-pc-windows-msvc -p liturgical-calendar-flutter

# macOS universel (arm64 + x86_64)
cargo build --release --target aarch64-apple-darwin -p liturgical-calendar-flutter
cargo build --release --target x86_64-apple-darwin  -p liturgical-calendar-flutter
lipo -create -output libkal_flutter.dylib \
    target/aarch64-apple-darwin/release/libkal_flutter.dylib \
    target/x86_64-apple-darwin/release/libkal_flutter.dylib
```

La bibliothèque compilée (`libkal_flutter.so`, `.dll`, `.dylib`) doit être copiée
dans le dossier attendu par Flutter pour la plateforme cible
(ex : `android/src/main/jniLibs/arm64-v8a/libkal_flutter.so`).

## Usage

```dart
import 'package:liturgical_calendar_flutter/liturgical_calendar_flutter.dart';
import 'package:flutter/services.dart' show rootBundle;

// Charger les données depuis les assets Flutter.
Future<LiturgicalCalendar> ouvrirCalendrier() async {
  // Fichiers produits par la Forge : un .kald et un .lits de la même compilation.
  final kald = (await rootBundle.load('assets/romanus_generale.kald')).buffer.asUint8List();
  final lits = (await rootBundle.load('assets/romanus_generale_la.lits')).buffer.asUint8List();

  final cal = LiturgicalCalendar();
  cal.load(kald, lits); // valide entièrement les deux fichiers et leur appariement (compat_id)
  return cal;
}

// Interroger un jour.
void afficherJour(LiturgicalCalendar cal, int annee, int mois, int jour) {
  final data = cal.getDay(annee, mois, jour);
  if (data == null) return; // hors plage, ou lecture en échec (voir getDay)

  if (data.timeline.isPadding) {
    // Même sans fête propre, les primitives temporelles sont disponibles.
    final periode = data.timeline.liturgicalPeriod;
    final semaine = data.timeline.liturgicalWeek;
    // Construire le label côté Dart :
    // ex: "Feria II, Hebdomada $semaine Temporis Ordinarii"
    return;
  }

  final fete = data.primary!;
  final label = cal.getLabel(fete.feastId, annee);

  print('${label?.label} — ${fete.color} — ${fete.precedence}');

  // Célébrations secondaires.
  for (final idx in data.secondaryIndices) {
    final sec = cal.getFeast(idx);
    final labelSec = cal.getLabel(sec!.feastId, annee);
    print('  + ${labelSec?.label}');
  }
}

// Libérer en fin de session.
cal.dispose();
```

## API

### `LiturgicalCalendar`

| Méthode                                            | Description                                                                                                        |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `load(kald, lits)`                                 | Charge et valide entièrement les deux buffers et leur appariement (`kal_open_pair`). Lève `KalValidationException` (fichier invalide) ou `KalBuildIdMismatchException` (`compat_id` ≠ checksum du `.kald`) ; l'instance reste non chargée. |
| `getDay(annee, mois, jour)`                        | Retourne `DayData`, ou `null` si l'année est hors plage **ou si une lecture échoue** : aucun code d'erreur n'est exposé. |
| `getFeast(registryIndex)`                          | Résout un registry_index en `FeastEntryData`.                                                                      |
| `getLabel(feastId, annee)`                         | `LitsEntryData`, ou `null` si, et seulement si, le libellé est absent ; lève `KalException` sur anomalie.         |
| `scanFlags(yearFrom, yearTo, flagMask, flagValue)` | Scan de flags sur une plage d'années.                                                                              |
| `dispose()`                                        | Libère les buffers natifs.                                                                                         |
| `toDoy(annee, mois, jour)`                         | Convertit une date en day-of-year 0-based (utilitaire statique).                                                   |

### Types de retour

**`DayData`** — agrège les trois niveaux d'information :

- `timeline` (`TimelineEntryData`) — données d'occurrence, toujours présent.
- `primary` (`FeastEntryData?`) — invariants de la fête principale. `null` si Padding Entry.
- `secondaryIndices` (`List<int>`) — registry_indices des célébrations secondaires.

**`TimelineEntryData`** — miroir de `TimelineEntry` (format `.kald` v8) :

| Champ              | Type                | Description                                                        |
| ------------------ | ------------------- | ------------------------------------------------------------------ |
| `primaryIndex`     | `int`               | 0 = Padding Entry (aucune fête propre)                             |
| `secondaryOffset`  | `int`               | Offset dans le Secondary Pool                                      |
| `secondaryCount`   | `int`               | Nombre de fêtes secondaires                                        |
| `hasVesperaeI`     | `bool`              | Premières Vêpres ce soir pour le lendemain                         |
| `hasVigilia`       | `bool`              | Messe de Vigile propre ce soir pour le lendemain                   |
| `liturgicalPeriod` | `LiturgicalPeriod?` | Période liturgique courante — valide même pour les Padding Entries |
| `liturgicalWeek`   | `int`               | Ordinal de semaine dans la période (0 = N/A, 1–34)                 |
| `isPadding`        | `bool` (getter)     | `true` si aucune fête propre                                       |

**`FeastEntryData`** — invariants d'une fête (independants du jour) :

| Champ          | Type               | Description                               |
| -------------- | ------------------ | ----------------------------------------- |
| `feastId`      | `int`              | Clé de lookup `.lits`                     |
| `flagsRaw`     | `int`              | Valeur brute des flags                    |
| `precedence`   | `Precedence?`      | Rang de préséance (0–12)                  |
| `color`        | `LiturgicalColor?` | Couleur liturgique                        |
| `nature`       | `Nature?`          | Nature de la célébration                  |
| `disposition`  | `Disposition`      | Statut calendaire résolu par la Forge     |
| `hasVigilMass` | `bool`             | Messe de Vigile propre associée au corpus |

> `LiturgicalPeriod` n'est pas dans `FeastEntryData`. Elle est portée
> par `TimelineEntryData.liturgicalPeriod` (issue de `TimelineEntry.occurrenceFlags[4:2]`).

**`LitsEntryData`** — label et annotation depuis le `.lits` :

- `label` (`String`) — titre officiel de la fête.
- `annotation` (`String?`) — précision liturgique ou titre alternatif. `null` si absent.

### Convention `doy`

Le format `.kald` utilise un `doy` 0-based sur **366 slots fixes par année civile**.
Le slot 59 est le Padding Feb29 — réservé même les années non-bissextiles.
`toDoy(annee, 3, 1)` retourne toujours 60, quelle que soit la bissextilité.

| Date        | doy |
| ----------- | --: |
| 1er janvier |   0 |
| 28 février  |  58 |
| 29 février  |  59 |
| 1er mars    |  60 |
| 25 décembre | 359 |

## Codes d'erreur

Absence et erreur sont distinctes : `kalLitsAbsent` (1) n'est pas une erreur et n'apparaît que comme `null` de `getLabel`.

| Code | Constante               | Signification                                 |
| ---: | ----------------------- | --------------------------------------------- |
|    0 | `kalEngineOk`           | Succès                                        |
|    1 | `kalLitsAbsent`         | `kal_lits_get` : libellé absent (absence réelle) |
|   -1 | `kalErrNullPtr`         | Pointeur obligatoire nul, ou poignée fermée   |
|   -2 | `kalErrBufTooSmall`     | Buffer trop court                             |
|   -3 | `kalErrMagic`           | Signature invalide                            |
|   -4 | `kalErrVersion`         | Version non supportée                         |
|   -5 | `kalErrChecksum`        | SHA-256 incorrect                             |
|   -6 | `kalErrFileSize`        | Taille incohérente                            |
|   -7 | `kalErrIndexOob`        | Année, doy ou registry_index hors plage       |
|   -8 | `kalErrPoolOob`         | Référence hors du pool des secondaires        |
|   -9 | `kalErrReserved`        | Octet réservé de l'en-tête `.kald` non nul    |
|  -10 | `kalErrSchema`          | Discriminant de layout incompatible           |
|  -11 | `kalErrRite`            | Champ `rite` de l'en-tête `.kald` mal formé   |
|  -22 | `kalErrBuildIdMismatch` | `compat_id` différent du checksum `.kald`     |
|  -30 | `kalErrLitsBufTooSmall` | `.lits` trop court                            |
|  -31 | `kalErrLitsMagic`       | Signature `.lits` invalide                    |
|  -32 | `kalErrLitsVersion`     | Version `.lits` non supportée                 |
|  -33 | `kalErrLitsLayout`      | Structure `.lits` incohérente                 |
|  -34 | `kalErrLitsChecksum`    | Empreinte `.lits` incorrecte                  |
|  -35 | `kalErrLitsContent`     | Contenu `.lits` invalide                      |

Le nom `kalErrBuildIdMismatch` (et `KalBuildIdMismatchException`) est hérité de l'ancien `build_id` : il désigne aujourd'hui l'échec de l'appariement par `compat_id` (`KAL_ERR_COMPAT_MISMATCH`, -22).

## Disposition de `KalHeader`

`KalHeader` (`ffi_structs.dart`, non exporté) miroite l'en-tête `.kald` v8 de **96 octets**, écrit par `kal_open_pair` (`sizeOf<KalHeader>() == 96`, vérifié par les tests) : `magic` [0..4], `version` [4..6], `variant_id` [6..8], `epoch` [8..10], `range` [10..12], `entry_count` [12..16], `pool_offset` [16..20], `pool_size` [20..24], `registry_offset` [24..28], `registry_count` [28..32], `feast_id_base` [32..34], réservé nul [34..36], `rite` ASCII 16 octets [36..52], `layout_discriminant` [52..60], réservé nul [60..64], `checksum` SHA-256 [64..96] (le `compat_id` des `.lits` associés). Aucun champ n'est interprété côté Dart.

## Tests

```bash
flutter test
```

Les tests génèrent leurs propres fixtures en mémoire (SHA-256 calculé via
`package:crypto`) — aucun fichier binaire requis. La bibliothèque native
compilée doit être accessible depuis `LD_LIBRARY_PATH` (Linux) /
`DYLD_LIBRARY_PATH` (macOS) / `PATH` (Windows).

## Compatibilité des formats

Requiert `.kald` v8 et `.lits` v2, produits par `liturgical-calendar-forge`.
`load()` confie la validation et l'appariement à `kal_open_pair` ; les lectures
de libellés passent par la poignée obtenue, sans recalcul d'empreinte. Les
contrôles d'intégrité n'authentifient pas les fichiers.

## Notes

- **iOS** non supporté dans cette version (le format `cdylib` nécessite une
  configuration `staticlib` + Xcode spécifique).
- **Pas de `flutter_rust_bridge`** — liaison FFI directe, zéro overhead de sérialisation.
- **Thread safety** : les fonctions FFI du Core sont stateless. `LiturgicalCalendar`
  lui-même n'est pas thread-safe pour `load`/`dispose`.

## Structure

```
bindings/
├── flutter/                       ← crate Rust `liturgical-calendar-flutter` (cdylib `kal_flutter`)
│   ├── Cargo.toml
│   └── src/lib.rs                 ← ré-export de la C-ABI du Core
│
packages/liturgical_calendar_flutter/   ← ce package
├── pubspec.yaml
└── lib/src/
    ├── bindings.dart              ← DynamicLibrary + typedefs FFI
    ├── ffi_structs.dart           ← KalTimelineEntry, KalFeastEntry, KalHeader
    ├── calendar.dart              ← LiturgicalCalendar
    ├── types.dart                 ← exceptions, enums, data classes
    └── error_codes.dart           ← constantes kalErr*
```
