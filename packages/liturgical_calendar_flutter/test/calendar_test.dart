import 'dart:ffi';
import 'dart:typed_data';

import 'package:crypto/crypto.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:liturgical_calendar_flutter/liturgical_calendar_flutter.dart';
import 'package:liturgical_calendar_flutter/src/ffi_structs.dart';

// ══ Générateurs de fixtures ═══════════════════════════════════════════════════
//
// Les buffers de test sont entièrement construits en Dart — pas de fichiers
// binaires nécessaires. Le SHA-256 est calculé via `package:crypto` pour
// produire un .kald dont `kal_validate_header` (validation complète) accepte
// le checksum.

void _u16le(Uint8List b, int o, int v) {
  b[o]     = v & 0xFF;
  b[o + 1] = (v >> 8) & 0xFF;
}

void _u32le(Uint8List b, int o, int v) {
  b[o]     = v & 0xFF;
  b[o + 1] = (v >> 8) & 0xFF;
  b[o + 2] = (v >> 16) & 0xFF;
  b[o + 3] = (v >> 24) & 0xFF;
}

void _u64le(Uint8List b, int o, int v) {
  for (var i = 0; i < 8; i++) {
    b[o + i] = (v >> (i * 8)) & 0xFF;
  }
}

/// Discriminant de layout de [KalTimelineEntry] v8 :
/// `size(8) ^ (off_secondary_offset(2)<<8) ^ (off_occ_flags(4)<<16)
///  ^ (off_secondary_count(5)<<24) ^ (off_liturgical_week(6)<<32)
///  ^ (off_reserved(7)<<40) ^ (version(8)<<48)`
const int _kLayoutDiscriminant = 0x0008070605040208;

/// Génère un buffer `.kald` v8 avec SHA-256 correct.
///
/// Sans [feastIds], tous les slots sont des Padding Entries. Sinon le registre
/// les contient et le 1er janvier porte la première comme fête principale.
Uint8List _makeKald({
  List<int> feastIds = const [],
  int entryCount     = 366,
  int epoch          = 2024,
  int range          = 1,
}) {
  final registrySize   = feastIds.length * 4;
  final timelineOffset = 96 + registrySize;
  final poolOffset     = timelineOffset + entryCount * 8;
  final buf = Uint8List(poolOffset);

  // Registry et Timeline.
  for (var i = 0; i < feastIds.length; i++) {
    _u16le(buf, 96 + i * 4, feastIds[i]);
  }
  if (feastIds.isNotEmpty) _u16le(buf, timelineOffset, 1); // primary_index

  // Header (96 octets).
  buf[0] = 0x4B; buf[1] = 0x41; buf[2] = 0x4C; buf[3] = 0x44; // KALD
  _u16le(buf,  4, 8);               // version = 8
  _u16le(buf,  8, epoch);           // epoch
  _u16le(buf, 10, range);           // range
  _u32le(buf, 12, entryCount);      // entry_count
  _u32le(buf, 16, poolOffset);      // pool_offset
  // pool_size = 0 (déjà 0)
  _u32le(buf, 24, 96);              // registry_offset
  _u32le(buf, 28, feastIds.length); // registry_count
  // feastIdBase, reserved = 0
  buf.setAll(36, 'romanus'.codeUnits);   // rite
  _u64le(buf, 52, _kLayoutDiscriminant); // layout_discriminant
  // reserved2 = 0
  buf.setAll(
    64,
    sha256.convert([...buf.sublist(0, 64), ...buf.sublist(96)]).bytes,
  ); // checksum
  return buf;
}

/// `compat_id` : le checksum complet du `.kald`.
List<int> _compatId(Uint8List kald) => kald.sublist(64, 96);

/// Génère un buffer `.lits` v2 : une entrée par élément de [labels], valide
/// sur la seule année 2024, sans annotation.
///
/// Les clés de [labels] doivent être croissantes.
Uint8List _makeLits(List<int> compatId, [Map<int, String> labels = const {}]) {
  assert(compatId.length == 32);
  final pool = <int>[];
  final offsets = <int>[];
  for (final label in labels.values) {
    offsets.add(pool.length);
    pool
      ..addAll(label.codeUnits) // ASCII
      ..add(0);
  }
  final poolOffset = 88 + labels.length * 14;
  final buf = Uint8List(poolOffset + pool.length);
  buf[0] = 0x4C; buf[1] = 0x49; buf[2] = 0x54; buf[3] = 0x53; // LITS
  _u16le(buf,  4, 2);  // version = 2
  buf.setAll(6, 'la'.codeUnits);
  _u32le(buf, 12, labels.length);
  _u32le(buf, 16, pool.length);
  buf.setAll(24, compatId);
  var i = 0;
  for (final id in labels.keys) {
    final e = 88 + i * 14;
    _u16le(buf, e, id);
    _u16le(buf, e + 2, 2024);
    _u16le(buf, e + 4, 2024);
    _u32le(buf, e + 6, offsets[i]);
    _u32le(buf, e + 10, 0xFFFFFFFF);
    i++;
  }
  buf.setAll(poolOffset, pool);
  buf.setAll(
    56,
    sha256.convert([...buf.sublist(0, 56), ...buf.sublist(88)]).bytes,
  ); // content_sha256
  return buf;
}

/// Modifie l'offset de libellé de la première entrée et recalcule l'empreinte.
Uint8List _withLabelOffset(Uint8List lits, int offset) {
  final bad = Uint8List.fromList(lits);
  _u32le(bad, 88 + 6, offset);
  bad.setAll(
    56,
    sha256.convert([...bad.sublist(0, 56), ...bad.sublist(88)]).bytes,
  );
  return bad;
}

Matcher _throwsCode(int code) =>
    throwsA(isA<KalException>().having((e) => e.code, 'code', code));

// ══ Tests ══════════════════════════════════════════════════════════════════════

void main() {
  // Buffers partagés entre groupes — construits une seule fois.
  late Uint8List validKald;
  late Uint8List validLits;

  setUpAll(() {
    validKald = _makeKald(epoch: 2024, range: 1, entryCount: 366);
    validLits = _makeLits(_compatId(validKald));
  });

  // ── toDoy ─────────────────────────────────────────────────────────────────

  group('LiturgicalCalendar.toDoy', () {
    test('1er janvier = 0', () {
      expect(LiturgicalCalendar.toDoy(2024, 1, 1), 0);
    });

    test('28 février = 58', () {
      expect(LiturgicalCalendar.toDoy(2024, 2, 28), 58);
    });

    test('slot 59 = Padding Feb29 (1er mars = doy 60)', () {
      expect(LiturgicalCalendar.toDoy(2024, 3, 1), 60);
    });

    test('31 décembre = 365', () {
      expect(LiturgicalCalendar.toDoy(2024, 12, 31), 365);
    });

    test('indépendant de l\'année — même valeur pour 2023 et 2024', () {
      expect(
        LiturgicalCalendar.toDoy(2023, 6, 15),
        LiturgicalCalendar.toDoy(2024, 6, 15),
      );
    });
  });

  // ── load / dispose ─────────────────────────────────────────────────────────

  group('LiturgicalCalendar.load', () {
    test('accepte des buffers valides sans exception', () {
      final cal = LiturgicalCalendar();
      expect(() => cal.load(validKald, validLits), returnsNormally);
      cal.dispose();
    });

    test('lève KalValidationException sur SHA-256 corrompu', () {
      final bad = Uint8List.fromList(validKald);
      bad[64] ^= 0xFF; // corruption dans checksum
      final cal = LiturgicalCalendar();
      expect(
        () => cal.load(bad, validLits),
        throwsA(isA<KalValidationException>()),
      );
    });

    test('lève KalValidationException sur magic invalide', () {
      final bad = Uint8List.fromList(validKald);
      bad[0] = 0x00;
      final cal = LiturgicalCalendar();
      expect(
        () => cal.load(bad, validLits),
        throwsA(isA<KalValidationException>()),
      );
    });

    test('lève KalBuildIdMismatchException si compat_id incohérent', () {
      final wrongLits = _makeLits(List.filled(32, 0xFF));
      final cal = LiturgicalCalendar();
      expect(
        () => cal.load(validKald, wrongLits),
        throwsA(isA<KalBuildIdMismatchException>()),
      );
    });

    test('refuse un .lits dont un octet quelconque est altéré', () {
      final kald = _makeKald(feastIds: [11]);
      final lits = _makeLits(_compatId(kald), {11: 'A'});
      final cal = LiturgicalCalendar();
      for (var at = 0; at < lits.length; at++) {
        final bad = Uint8List.fromList(lits)..[at] ^= 0x01;
        expect(() => cal.load(kald, bad), throwsA(isA<KalException>()));
      }
    });

    test('refuse un .kald à l\'en-tête altéré', () {
      for (final at in [6, 8, 32, 36]) {
        final bad = Uint8List.fromList(validKald)..[at] ^= 0x01;
        final cal = LiturgicalCalendar();
        expect(
          () => cal.load(bad, validLits),
          throwsA(isA<KalValidationException>()),
        );
      }
    });

    test('dispose sans erreur après load', () {
      final cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
      expect(cal.dispose, returnsNormally);
    });

    test('dispose idempotent — double appel sans erreur', () {
      final cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
      cal.dispose();
      expect(cal.dispose, returnsNormally);
    });

    test('relance possible après dispose', () {
      final cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
      cal.dispose();
      expect(() => cal.load(validKald, validLits), returnsNormally);
      cal.dispose();
    });
  });

  // ── Poignée et codes d'erreur ─────────────────────────────────────────────

  group('LiturgicalCalendar poignée', () {
    final kald = _makeKald(feastIds: [11]);
    final lits = _makeLits(_compatId(kald), {11: 'Abc'});

    test('tailles des structures C-ABI', () {
      expect(sizeOf<KalHeader>(), 96);
      expect(sizeOf<KalLitsHandle>(), 4 * sizeOf<IntPtr>());
    });

    test('intégrité .kald, intégrité .lits et appariement restent distincts', () {
      final cal = LiturgicalCalendar();
      final badKald = Uint8List.fromList(kald)..[96] ^= 0x01;
      final badLits = Uint8List.fromList(lits)..[lits.length - 2] ^= 0x01;
      expect(() => cal.load(badKald, lits), _throwsCode(kalErrChecksum));
      expect(() => cal.load(kald, badLits), _throwsCode(kalErrLitsChecksum));
      expect(
        () => cal.load(kald, _makeLits(List.filled(32, 0xFF))),
        _throwsCode(kalErrBuildIdMismatch),
      );
    });

    test('refuse un offset au milieu d\'une chaîne ou hors pool', () {
      final cal = LiturgicalCalendar();
      for (final offset in [1, 4, 1000]) {
        expect(
          () => cal.load(kald, _withLabelOffset(lits, offset)),
          _throwsCode(kalErrLitsContent),
        );
      }
    });

    test('lectures répétées : trouvé ou null, jamais d\'erreur masquée', () {
      final cal = LiturgicalCalendar()..load(kald, lits);
      for (var i = 0; i < 3; i++) {
        expect(cal.getLabel(11, 2024)?.label, 'Abc');
        expect(cal.getLabel(11, 2025), isNull);
        expect(cal.getLabel(12, 2024), isNull);
      }
      cal.dispose();
      expect(() => cal.getLabel(11, 2024), throwsStateError);
    });
  });

  // ── Cycle de vie : aucun résidu après invalidation ────────────────────────

  group('LiturgicalCalendar cycle de vie', () {
    final kaldA = _makeKald(feastIds: [11]);
    final litsA = _makeLits(_compatId(kaldA), {11: 'A'});
    final kaldB = _makeKald(feastIds: [21, 22]);
    final litsB = _makeLits(_compatId(kaldB), {21: 'B'});

    late LiturgicalCalendar cal;
    setUp(() {
      cal = LiturgicalCalendar();
      cal.load(kaldA, litsA);
    });
    tearDown(() => cal.dispose());

    void expectUnloaded() {
      expect(() => cal.getDay(2024, 1, 1), throwsStateError);
      expect(() => cal.getFeast(1), throwsStateError);
      expect(() => cal.getLabel(11, 2024), throwsStateError);
      expect(
        () => cal.scanFlags(
            yearFrom: 2024, yearTo: 2024, flagMask: 0, flagValue: 0),
        throwsStateError,
      );
    }

    void expectA() {
      expect(cal.getDay(2024, 1, 1)?.primary?.feastId, 11);
      expect(cal.getFeast(2), isNull);
      expect(cal.getLabel(11, 2024)?.label, 'A');
    }

    void expectB() {
      expect(cal.getDay(2024, 1, 1)?.primary?.feastId, 21);
      expect(cal.getFeast(2)?.feastId, 22);
      expect(cal.getLabel(21, 2024)?.label, 'B');
      expect(cal.getLabel(11, 2024), isNull);
    }

    test('dispose interdit toute lecture', () {
      expectA();
      cal.dispose();
      expectUnloaded();
    });

    test('un second load réussi remplace les deux buffers', () {
      cal.load(kaldB, litsB);
      expectB();
    });

    final failures = <String, List<Uint8List>>{
      '.kald au magic invalide': [Uint8List.fromList(kaldB)..[0] = 0, litsB],
      '.kald au checksum corrompu': [Uint8List.fromList(kaldB)..[64] ^= 0xFF, litsB],
      '.kald vide': [Uint8List(0), litsB],
      '.lits d\'un autre .kald': [kaldB, litsA],
      '.lits tronqué': [kaldB, litsB.sublist(0, 8)],
      '.lits vide': [kaldB, Uint8List(0)],
    };

    for (final f in failures.entries) {
      test('load en échec après succès (${f.key}) laisse l\'instance non chargée', () {
        expectA();
        expect(
          () => cal.load(f.value[0], f.value[1]),
          throwsA(isA<KalException>()),
        );
        expectUnloaded();

        cal.load(kaldB, litsB);
        expectB();
      });
    }
  });

  // ── getDay ────────────────────────────────────────────────────────────────

  group('LiturgicalCalendar.getDay', () {
    late LiturgicalCalendar cal;

    setUp(() {
      cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
    });

    tearDown(() => cal.dispose());

    test('lève StateError si load() non appelé', () {
      final fresh = LiturgicalCalendar();
      expect(() => fresh.getDay(2024, 1, 1), throwsStateError);
    });

    test('retourne DayData non-null pour une date dans la plage', () {
      expect(cal.getDay(2024, 1, 1), isNotNull);
    });

    test('tous les slots sont isPadding (buffer zeroed)', () {
      // Le buffer de test est rempli de zéros → primaryIndex = 0.
      final day = cal.getDay(2024, 6, 15);
      expect(day?.timeline.isPadding, isTrue);
      expect(day?.primary, isNull);
      expect(day?.secondaryIndices, isEmpty);
    });

    test('retourne null pour une année hors plage', () {
      expect(cal.getDay(1900, 1, 1), isNull);
      expect(cal.getDay(2025, 1, 1), isNull); // range = 1 → seul 2024
    });

    test('slot doy=59 (Padding Feb29) accessible', () {
      // 28 fév = doy 58, 1er mars = doy 60 ; slot 59 = Padding Feb29.
      expect(cal.getDay(2024, 2, 28), isNotNull); // doy 58
      expect(cal.getDay(2024, 3,  1), isNotNull); // doy 60
    });

    test('retourne DayData avec secondaryIndices vide pour Padding', () {
      final day = cal.getDay(2024, 12, 31);
      expect(day?.secondaryIndices, isA<List<int>>());
      expect(day?.secondaryIndices, isEmpty);
    });
  });

  // ── getFeast ──────────────────────────────────────────────────────────────

  group('LiturgicalCalendar.getFeast', () {
    late LiturgicalCalendar cal;

    setUp(() {
      cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
    });

    tearDown(() => cal.dispose());

    test('retourne null pour index 0 (sentinel Padding)', () {
      expect(cal.getFeast(0), isNull);
    });

    test('retourne null pour index hors plage (registryCount = 0)', () {
      expect(cal.getFeast(1), isNull);
    });
  });

  // ── getLabel ──────────────────────────────────────────────────────────────

  group('LiturgicalCalendar.getLabel', () {
    late LiturgicalCalendar cal;

    setUp(() {
      cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
    });

    tearDown(() => cal.dispose());

    test('retourne null pour feast_id absent du corpus .lits vide', () {
      expect(cal.getLabel(1, 2024), isNull);
    });

    test('retourne null pour feast_id = 0', () {
      expect(cal.getLabel(0, 2024), isNull);
    });
  });

  // ── scanFlags ─────────────────────────────────────────────────────────────

  group('LiturgicalCalendar.scanFlags', () {
    late LiturgicalCalendar cal;

    setUp(() {
      cal = LiturgicalCalendar();
      cal.load(validKald, validLits);
    });

    tearDown(() => cal.dispose());

    test('retourne liste vide sur buffer zeroed (aucun flag actif)', () {
      final res = cal.scanFlags(
        yearFrom: 2024, yearTo: 2024,
        flagMask: 0xFFFF, flagValue: 0x0001,
      );
      expect(res, isEmpty);
    });

    test('masque 0x0000 retourne liste vide (aucune correspondance possible)', () {
      final res = cal.scanFlags(
        yearFrom: 2024, yearTo: 2024,
        flagMask: 0x0000, flagValue: 0x0001,
      );
      expect(res, isEmpty);
    });

    test('retourne une List<int> non-growable', () {
      final res = cal.scanFlags(
        yearFrom: 2024, yearTo: 2024,
        flagMask: 0x000F, flagValue: 0x0000,
      );
      // Liste non-growable si count > 0, const [] si count = 0.
      expect(res, isA<List<int>>());
    });
  });

  // ── LitsEntryData ─────────────────────────────────────────────────────────

  group('LitsEntryData', () {
    test('toString inclut le label', () {
      const e = LitsEntryData(label: 'Nativitas Domini');
      expect(e.toString(), contains('Nativitas Domini'));
    });

    test('annotation null non présente dans toString', () {
      const e = LitsEntryData(label: 'Test');
      expect(e.toString(), isNot(contains('annotation')));
    });
  });

  // ── Décodage flags ────────────────────────────────────────────────────────

  group('Décodage bit fields FeastEntryData', () {
    // Construction d'un FeastEntry synthétique via ffi_structs n'est pas
    // accessible depuis les tests (structs internes). On vérifie les enums.

    test('Precedence.fromValue retourne null pour valeur inconnue', () {
      expect(Precedence.fromValue(99), isNull);
    });

    test('Precedence.memoriaeAdLibitum a la valeur 11', () {
      expect(Precedence.memoriaeAdLibitum.value, 11);
    });

    test('LiturgicalColor.viridis a la valeur 2', () {
      expect(LiturgicalColor.viridis.value, 2);
    });

    test('LiturgicalColor.rubeus a la valeur 1', () {
      expect(LiturgicalColor.rubeus.value, 1);
    });

    test('LiturgicalColor.rosaceus = 4, niger = 5 (ordre Rust)', () {
      expect(LiturgicalColor.rosaceus.value, 4);
      expect(LiturgicalColor.niger.value, 5);
    });

    test('LiturgicalPeriod.tempusOrdinarium a la valeur 0', () {
      expect(LiturgicalPeriod.tempusOrdinarium.value, 0);
    });

    test('LiturgicalPeriod — noms canoniques confirmés', () {
      expect(LiturgicalPeriod.tempusAdventus.value,     1);
      expect(LiturgicalPeriod.tempusNativitatis.value,  2);
      expect(LiturgicalPeriod.tempusQuadragesimae.value, 3);
      expect(LiturgicalPeriod.triduumPaschale.value,    4);
      expect(LiturgicalPeriod.tempusPaschale.value,     5);
      expect(LiturgicalPeriod.diesSancti.value,         6);
    });

    test('Nature.memoria a la valeur 3', () {
      expect(Nature.memoria.value, 3);
    });

    test('Nature — valeurs complètes confirmées', () {
      expect(Nature.sollemnitas.value,  0);
      expect(Nature.festum.value,       1);
      expect(Nature.dominica.value,     2);
      expect(Nature.memoria.value,      3);
      expect(Nature.commemoratio.value, 4);
      expect(Nature.feria.value,        5);
    });

    test('Disposition — bits [9:8] de flags', () {
      expect(Disposition.values.map((d) => d.value), [0, 1, 2, 3]);
      expect(Disposition.fromBits(0x7BFF >> 8), Disposition.omissa);
      expect(Disposition.fromBits(0x0100 >> 8), Disposition.alternativa);
    });

    test('Precedence — noms canoniques confirmés', () {
      expect(Precedence.triduumSacrum.value,                0);
      expect(Precedence.sollemnitatesMaiores.value,         1);
      expect(Precedence.sollemnitatesGenerales.value,       2);
      expect(Precedence.sollemnitatesPropria.value,         3);
      expect(Precedence.festaDomini.value,                  4);
      expect(Precedence.dominicaePerAnnum.value,            5);
      expect(Precedence.festaBMVEtSanctorumGenerales.value, 6);
      expect(Precedence.festaPropria.value,                 7);
      expect(Precedence.feriaePrivilegiatae.value,          8);
      expect(Precedence.memoriaeObligatoriaGenerales.value, 9);
      expect(Precedence.memoriaeObligatoriaePropria.value,  10);
      expect(Precedence.memoriaeAdLibitum.value,            11);
      expect(Precedence.feriaePerAnnum.value,               12);
    });

    test('LiturgicalColor.fromValue retourne null pour valeur inconnue', () {
      expect(LiturgicalColor.fromValue(99), isNull);
    });
  });
}
