/// Codes de retour de l'Engine Rust (C-ABI).
///
/// Synchronisés avec `ffi.rs` de `liturgical-calendar-core`.
/// Les fonctions FFI retournent [kalEngineOk] (0) en cas de succès et une
/// valeur strictement négative en cas d'erreur ; `kal_lits_get` retourne en
/// outre [kalLitsAbsent].
library;

/// Succès.
const int kalEngineOk = 0;

/// Un pointeur obligatoire passé à la fonction FFI était null.
const int kalErrNullPtr = -1;

/// Le buffer est trop court pour contenir un header valide.
const int kalErrBufTooSmall = -2;

/// Signature `b"KALD"` absente ou incorrecte.
const int kalErrMagic = -3;

/// Version du format incompatible avec cet Engine.
const int kalErrVersion = -4;

/// SHA-256 du `.kald` incorrect — données corrompues ou tronquées.
const int kalErrChecksum = -5;

/// Taille totale ou offsets internes incohérents avec le header.
const int kalErrFileSize = -6;

/// `year`, `doy`, `registry_index` ou `feast_id` hors de la plage couverte.
const int kalErrIndexOob = -7;

/// `secondary_offset` ou `count` dépassent les bornes du Secondary Pool.
const int kalErrPoolOob = -8;

/// Réservé — non émis en format v5.
const int kalErrReserved = -9;

/// Discriminant de layout incompatible (structure interne modifiée).
const int kalErrSchema = -10;

/// Champ `rite` de l'en-tête `.kald` mal formé.
const int kalErrRite = -11;

/// `kal_lits_get` : aucun libellé pour ce `(feast_id, year)`. Pas une erreur.
const int kalLitsAbsent = 1;

/// `compat_id` du `.lits` différent du checksum du `.kald`.
const int kalErrBuildIdMismatch = -22;

/// `.lits` trop court.
const int kalErrLitsBufTooSmall = -30;

/// Signature `b"LITS"` absente.
const int kalErrLitsMagic = -31;

/// Version `.lits` non supportée.
const int kalErrLitsVersion = -32;

/// Longueur, octets réservés ou locale du `.lits` incohérents.
const int kalErrLitsLayout = -33;

/// Empreinte `content_sha256` du `.lits` incorrecte.
const int kalErrLitsChecksum = -34;

/// Entry Table ou String Pool du `.lits` invalide.
const int kalErrLitsContent = -35;
