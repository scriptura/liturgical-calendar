# liturgical-calendar-flutter

Flutter FFI bindings for the [liturgical-calendar-core] engine.

> **Status: under development.** This binding is not yet to be considered a
> stable integration. This README documents what the code does today; it does
> not declare the binding finished.

The crate adds no function of its own: the shared library exports the Core
C-ABI (`kal_open_pair`, `kal_lits_get`, `kal_validate_header`,
`kal_validate_header_fast`, `kal_read_entry`, `kal_read_feast`,
`kal_read_secondary`, `kal_scan_flags`), whose symbols carry `#[no_mangle]` in
the statically linked `rlib`.

**Zero-copy** — the Core performs no heap allocation; label pointers point
directly into the caller-owned `.lits` buffer.

## Architecture

```
liturgical-calendar-core  (no_std, no_alloc)
        │
        └── liturgical-calendar-flutter  (cdylib, no function of its own)
                │
                └── libkal_flutter.so / .dll / .dylib
                        │
                        └── Dart FFI  (packages/liturgical_calendar_flutter)
```

The Dart layer owns all buffers and the handle. Rust holds no global state.

## Handle lifetime

The Core has **no close function**. The host owns the `KalLitsHandle` and the
`.lits` buffer it designates: it must stop reading the handle before freeing,
replacing or modifying that buffer. The Dart package frees the handle first,
then the buffers (`LiturgicalCalendar.dispose()`), and every `load()` starts by
releasing the previous load. A handle kept on a freed or modified buffer
violates the contract. The handle contents are opaque and not part of the ABI.

## Absence versus error

`kal_lits_get` distinguishes three outcomes: `0` found, `1` real absence in a
valid file, negative code for an anomaly. The Dart package maps absence to
`null` (`getLabel`) and anomalies to exceptions (`KalException`); a corruption
is never reported as a missing label.

## C-ABI surface

```c
// Fully validates both buffers and their pairing (compat_id), then opens a
// handle on the .lits. out_header may be NULL. On error the handle is closed.
int32_t kal_open_pair(
    const uint8_t *kald, size_t kald_len,
    const uint8_t *lits, size_t lits_len,
    KalHeader *out_header, KalLitsHandle *out_handle   // 4 machine words
);

// 0 found, 1 absent, < 0 error. No hashing. Output pointers point into the
// .lits buffer; out_annotation_* may be NULL.
int32_t kal_lits_get(
    const KalLitsHandle *handle, uint16_t feast_id, uint16_t year,
    const uint8_t **out_label_ptr, size_t *out_label_len,
    const uint8_t **out_annotation_ptr, size_t *out_annotation_len
);
```

The `.lits` buffer must stay alive and unmodified as long as the handle is
read; the handle dies with it.

`KalHeader` is the 96-byte `.kald` v7 header, written by `kal_open_pair`
(`sizeOf<KalHeader>() == 96`, checked by the Dart tests). Layout:

| Offset | Size | Field                                              |
| -----: | ---: | -------------------------------------------------- |
|      0 |    4 | `magic` (`KALD`)                                   |
|      4 |    2 | `version` (7)                                      |
|      6 |    2 | `variant_id`                                       |
|      8 |    2 | `epoch`                                            |
|     10 |    2 | `range`                                            |
|     12 |    4 | `entry_count` (`range × 366`)                      |
|     16 |    4 | `pool_offset`                                      |
|     20 |    4 | `pool_size`                                        |
|     24 |    4 | `registry_offset`                                  |
|     28 |    4 | `registry_count`                                   |
|     32 |    2 | `feast_id_base`                                    |
|     34 |    2 | reserved (zero)                                    |
|     36 |   16 | `rite` (ASCII, zero-padded)                        |
|     52 |    8 | `layout_discriminant`                              |
|     60 |    4 | reserved (zero)                                    |
|     64 |   32 | `checksum` (SHA-256; the `compat_id` of the `.lits`) |

Error codes: `-1` to `-11` concern the call or the `.kald`, `-22` a `compat_id`
mismatch, `-30` to `-35` the `.lits` (size, magic, version, layout, checksum,
content).

```c
int32_t kal_validate_header(const uint8_t*, size_t, KalHeader*);
int32_t kal_validate_header_fast(const uint8_t*, size_t, KalHeader*);
int32_t kal_read_entry(const uint8_t*, size_t, uint16_t year, uint16_t doy, TimelineEntry*);
int32_t kal_read_feast(const uint8_t*, size_t, uint16_t registry_index, FeastEntry*);
int32_t kal_read_secondary(const uint8_t*, size_t, uint16_t offset, uint8_t count, uint16_t*, uint8_t capacity);
int32_t kal_scan_flags(const uint8_t*, size_t, uint16_t year_from, uint16_t year_to, uint16_t mask, uint16_t value, uint32_t*, uint32_t capacity, uint32_t*);
```

## Building

```bash
# Linux / macOS (host)
cargo build --release -p liturgical-calendar-flutter

# Android arm64-v8a
cargo ndk -t arm64-v8a build --release -p liturgical-calendar-flutter

# Android x86_64 (emulator)
cargo ndk -t x86_64 build --release -p liturgical-calendar-flutter

# Windows (MSVC)
cargo build --release --target x86_64-pc-windows-msvc -p liturgical-calendar-flutter

# macOS universal (arm64 + x86_64)
cargo build --release --target aarch64-apple-darwin -p liturgical-calendar-flutter
cargo build --release --target x86_64-apple-darwin  -p liturgical-calendar-flutter
lipo -create -output libkal_flutter.dylib \
    target/aarch64-apple-darwin/release/libkal_flutter.dylib \
    target/x86_64-apple-darwin/release/libkal_flutter.dylib
```

Output artifacts:

| Platform        | File                   |
| --------------- | ---------------------- |
| Linux / Android | `libkal_flutter.so`    |
| Windows         | `kal_flutter.dll`      |
| macOS           | `libkal_flutter.dylib` |

## Dart integration

See [`packages/liturgical_calendar_flutter`] for the complete Flutter package.
The package resolves all symbols at startup via `DynamicLibrary.open()` and
exposes `LiturgicalCalendar` as the primary entry point.

```dart
import 'package:liturgical_calendar_flutter/liturgical_calendar_flutter.dart';

final cal = LiturgicalCalendar();
cal.load(kaldBytes, litsBytes);

final day = cal.getDay(2024, 12, 25);
if (day != null && !day.timeline.isPadding) {
  final label = cal.getLabel(day.primary!.feastId, 2024);
  print(label?.label); // latin label of the compiled .lits, e.g. "In Nativitate Domini"
}

cal.dispose();
```

## Format compatibility

Requires `.kald` v7 and `.lits` v2, produced by [liturgical-calendar-forge]
(file names such as `romanus_generale.kald` and `romanus_generale_la.lits`).
The `.lits` must carry the `compat_id` of the `.kald` (its 32-byte checksum);
otherwise `kal_open_pair` returns `-22`. Integrity checks do not authenticate
the files.

## License

MIT

[liturgical-calendar-core]: https://crates.io/crates/liturgical-calendar-core
[liturgical-calendar-forge]: https://crates.io/crates/liturgical-calendar-forge
[`packages/liturgical_calendar_flutter`]: ../../packages/liturgical_calendar_flutter
