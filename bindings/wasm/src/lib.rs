#![no_std]

use core::ptr::{addr_of, addr_of_mut};

use liturgical_calendar_core::{
    ffi::{
        KAL_ENGINE_OK, KAL_ERR_COMPAT_MISMATCH, KAL_LITS_ABSENT, kal_lits_get, kal_read_entry,
        kal_read_feast, kal_read_secondary, kal_validate_header,
    },
    header::{CHECKSUM_OFFSET, HEADER_LEN},
    lits_provider::{KalLitsHandle, LitsProvider},
};

#[cfg(target_arch = "wasm32")]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    core::arch::wasm32::unreachable()
}

// ── Capacités ─────────────────────────────────────────────────────────────────
// .kald v7 : 96 octets header + Registry + Timeline + Pool.
// Plage par défaut : 431 ans × 366 slots × 8 octets ≈ 1.26 MB Timeline.
// KALD_CAP borne la plage chargeable à environ 700 ans.
// Registry : ~4000 fêtes × 4 octets ≈ 16 KB.

const KALD_CAP: usize = 2 * 1024 * 1024;
const LITS_CAP: usize = 512 * 1024;
const SECONDARY_CAP: usize = 32;

// ── Buffers BSS ───────────────────────────────────────────────────────────────

static mut KALD_BUF: [u8; KALD_CAP] = [0u8; KALD_CAP];
static mut LITS_BUF: [u8; LITS_CAP] = [0u8; LITS_CAP];
static mut ENTRY_BUF: [u8; 8] = [0u8; 8]; // TimelineEntry
static mut FEAST_BUF: [u8; 4] = [0u8; 4]; // FeastEntry
static mut SECONDARY_BUF: [u16; SECONDARY_CAP] = [0u16; SECONDARY_CAP];

static mut KALD_LEN: u32 = 0;
static mut LITS_LEN: u32 = 0;
static mut BRIDGE_STATE: u8 = 0; // 0=Uninit 1=KaldLoaded 2=Ready
/// Ouverte si et seulement si l'état est `Ready`.
static mut LITS_HANDLE: KalLitsHandle = KalLitsHandle::CLOSED;

// ── Out-statics label + annotation ────────────────────────────────────────────

static mut LABEL_PTR: u32 = 0;
static mut LABEL_LEN: u32 = 0;
static mut ANNOTATION_PTR: u32 = 0; // 0 si annotation absente
static mut ANNOTATION_LEN: u32 = 0;

// ── Codes d'erreur bridge ─────────────────────────────────────────────────────

pub const KAL_ERR_NOT_READY: i32 = -20;
pub const KAL_ERR_BUF_OVERFLOW: i32 = -21;
// -22 et -30..-35 : codes `.lits` et appariement du Core.

// ── Cycle de vie ──────────────────────────────────────────────────────────────
//
// Toute régression d'état efface, dans le même appel, les sorties dérivées de
// l'état abandonné. Une longueur nulle interdit de recommiter un tampon.

/// Efface les pointeurs de libellé et d'annotation.
unsafe fn reset_label() {
    unsafe {
        *addr_of_mut!(LABEL_PTR) = 0;
        *addr_of_mut!(LABEL_LEN) = 0;
        *addr_of_mut!(ANNOTATION_PTR) = 0;
        *addr_of_mut!(ANNOTATION_LEN) = 0;
    }
}

/// Abandonne le `.lits` : l'état devient au plus `KaldLoaded`.
unsafe fn invalidate_lits() {
    unsafe {
        *addr_of_mut!(LITS_HANDLE) = KalLitsHandle::CLOSED;
        if *addr_of!(BRIDGE_STATE) == 2 {
            *addr_of_mut!(BRIDGE_STATE) = 1;
        }
        reset_label();
    }
}

/// Abandonne tout : état `Uninit`, sorties issues du `.kald` mises à zéro.
unsafe fn invalidate_all() {
    unsafe {
        *addr_of_mut!(BRIDGE_STATE) = 0;
        *addr_of_mut!(LITS_HANDLE) = KalLitsHandle::CLOSED;
        reset_label();
        *addr_of_mut!(ENTRY_BUF) = [0; 8];
        *addr_of_mut!(FEAST_BUF) = [0; 4];
        *addr_of_mut!(SECONDARY_BUF) = [0; SECONDARY_CAP];
    }
}

// ── Helper interne ────────────────────────────────────────────────────────────

/// Lecture par la poignée : aucune revalidation du `.lits`.
unsafe fn resolve_by_id(feast_id: u16, year: u16) -> i32 {
    let mut label: *const u8 = core::ptr::null();
    let mut label_len = 0usize;
    let mut annotation: *const u8 = core::ptr::null();
    let mut annotation_len = 0usize;
    unsafe {
        // La poignée désigne `LITS_BUF`, immuable tant que l'état est `Ready`.
        match kal_lits_get(
            addr_of!(LITS_HANDLE),
            feast_id,
            year,
            &mut label,
            &mut label_len,
            &mut annotation,
            &mut annotation_len,
        ) {
            KAL_ENGINE_OK => {
                *addr_of_mut!(LABEL_PTR) = label as u32;
                *addr_of_mut!(LABEL_LEN) = label_len as u32;
                *addr_of_mut!(ANNOTATION_PTR) = annotation as u32;
                *addr_of_mut!(ANNOTATION_LEN) = annotation_len as u32;
                1
            }
            KAL_LITS_ABSENT => 0,
            error => error,
        }
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Phase 1 — allocation
// ═════════════════════════════════════════════════════════════════════════════

/// Invalide tout l'état, que l'allocation réussisse ou non.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_alloc_kald(len: u32) -> u32 {
    unsafe {
        invalidate_all();
        *addr_of_mut!(KALD_LEN) = 0;
        *addr_of_mut!(LITS_LEN) = 0;
    }
    if len as usize > KALD_CAP {
        return 0;
    }
    unsafe {
        *addr_of_mut!(KALD_LEN) = len;
        addr_of!(KALD_BUF) as u32
    }
}

/// Invalide le `.lits`, que l'allocation réussisse ou non.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_alloc_lits(len: u32) -> u32 {
    unsafe {
        invalidate_lits();
        *addr_of_mut!(LITS_LEN) = 0;
    }
    if len as usize > LITS_CAP {
        return 0;
    }
    unsafe {
        *addr_of_mut!(LITS_LEN) = len;
        addr_of!(LITS_BUF) as u32
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Phase 2 — commit
// ═════════════════════════════════════════════════════════════════════════════

/// Valide le `.kald` v7 par `kal_validate_header` : contrôle structurel de
/// l'en-tête (dont octets réservés et rite) puis SHA-256 de tout le fichier
/// hors emplacement du checksum.
/// Passe l'état à `KaldLoaded` si OK : le `.lits` doit être (re)commité.
/// En cas d'échec, tout l'état est invalidé.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_commit_kald() -> i32 {
    unsafe {
        invalidate_all();
        let rc = kal_validate_header(
            addr_of!(KALD_BUF) as *const u8,
            *addr_of!(KALD_LEN) as usize,
            core::ptr::null_mut(),
        );
        if rc == KAL_ENGINE_OK {
            *addr_of_mut!(BRIDGE_STATE) = 1;
        } else {
            *addr_of_mut!(KALD_LEN) = 0;
            *addr_of_mut!(LITS_LEN) = 0;
        }
        rc
    }
}

/// Valide entièrement le `.lits` et son appariement avec le `.kald`.
/// Passe l'état à `Ready` si OK. En cas d'échec, seul un `.kald` déjà validé
/// est conservé.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_commit_lits() -> i32 {
    unsafe {
        invalidate_lits();
        let rc = check_lits();
        if rc == KAL_ENGINE_OK {
            *addr_of_mut!(BRIDGE_STATE) = 2;
        } else {
            *addr_of_mut!(LITS_LEN) = 0;
        }
        rc
    }
}

/// Contrôles du tampon `.lits` contre le `.kald` validé. N'ouvre la poignée
/// qu'en cas de succès.
unsafe fn check_lits() -> i32 {
    unsafe {
        if *addr_of!(BRIDGE_STATE) < 1 {
            return KAL_ERR_NOT_READY;
        }
        let lits_slice = core::slice::from_raw_parts(
            addr_of!(LITS_BUF) as *const u8,
            *addr_of!(LITS_LEN) as usize,
        );
        let provider = match LitsProvider::new(lits_slice) {
            Ok(p) => p,
            Err(e) => return e.code(),
        };

        // Le `.kald` est déjà validé : comparer son checksum, sans le rehacher.
        let kald_checksum = core::slice::from_raw_parts(
            (addr_of!(KALD_BUF) as *const u8).add(CHECKSUM_OFFSET),
            HEADER_LEN - CHECKSUM_OFFSET,
        );
        if provider.compat_id() != kald_checksum {
            return KAL_ERR_COMPAT_MISMATCH;
        }
        *addr_of_mut!(LITS_HANDLE) = provider.handle();
        KAL_ENGINE_OK
    }
}

// ═════════════════════════════════════════════════════════════════════════════
// Lecture Timeline — pattern out-static (ENTRY_BUF)
// ═════════════════════════════════════════════════════════════════════════════

/// Lit la `TimelineEntry` pour `(year, doy)` dans `ENTRY_BUF`.
///
/// Layout `TimelineEntry` (8 octets, LE) :
///   [0..2] primary_index    u16  — 0 = Padding Entry
///   [2..4] secondary_offset u16
///   [4]    occurrence_flags u8   — bits [1:0] vespers/vigil, [4:2] LiturgicalPeriod
///   [5]    secondary_count  u8
///   [6]    liturgical_week  u8   — 0 = N/A, 1–34 = semaine active
///   [7]    _reserved        u8   — nul
///
/// Un jour sans fête propre (`primary_index == 0`) porte néanmoins
/// `occurrence_flags[4:2]` et `liturgical_week` ; le slot 59 d'une année non
/// bissextile est entièrement nul.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_read_day(year: u16, doy: u16) -> i32 {
    unsafe {
        if *addr_of!(BRIDGE_STATE) != 2 {
            return KAL_ERR_NOT_READY;
        }
        kal_read_entry(
            addr_of!(KALD_BUF) as *const u8,
            *addr_of!(KALD_LEN) as usize,
            year,
            doy,
            addr_of_mut!(ENTRY_BUF) as *mut _,
        )
    }
}

/// Pointeur vers `ENTRY_BUF` (8 octets, `TimelineEntry`).
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_entry_ptr() -> u32 {
    addr_of!(ENTRY_BUF) as u32
}

/// `primary_index` de la dernière `TimelineEntry` lue (0 = Padding Entry).
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_entry_primary_index() -> u16 {
    unsafe { u16::from_le_bytes([*addr_of!(ENTRY_BUF[0]), *addr_of!(ENTRY_BUF[1])]) }
}

/// `1` si Padding Entry (primary_index == 0), `0` sinon.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_entry_is_padding() -> u32 {
    unsafe {
        let pi = u16::from_le_bytes([*addr_of!(ENTRY_BUF[0]), *addr_of!(ENTRY_BUF[1])]);
        if pi == 0 { 1 } else { 0 }
    }
}

/// `LiturgicalPeriod` du slot courant — bits [4:2] de `occurrence_flags`.
/// Significative pour tout jour réel, avec ou sans fête propre ; nulle et sans
/// signification sur le slot 59 d'une année non bissextile.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_entry_liturgical_period() -> u8 {
    unsafe { (*addr_of!(ENTRY_BUF[4]) >> 2) & 0x07 }
}

/// Ordinal de semaine liturgique (byte 6). 0 = N/A, 1–34 = semaine active.
/// Significatif pour tout jour réel, avec ou sans fête propre ; nul sur le
/// slot 59 d'une année non bissextile.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_entry_liturgical_week() -> u8 {
    unsafe { *addr_of!(ENTRY_BUF[6]) }
}

/// `occurrence_flags` bruts — bits [1:0] vespers/vigil, bits [4:2] période.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_entry_occurrence_flags() -> u8 {
    unsafe { *addr_of!(ENTRY_BUF[4]) }
}

// ═════════════════════════════════════════════════════════════════════════════
// Lecture Feast Registry — pattern out-static (FEAST_BUF)
// ═════════════════════════════════════════════════════════════════════════════

#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_read_feast(registry_index: u16) -> i32 {
    unsafe {
        if *addr_of!(BRIDGE_STATE) != 2 {
            return KAL_ERR_NOT_READY;
        }
        kal_read_feast(
            addr_of!(KALD_BUF) as *const u8,
            *addr_of!(KALD_LEN) as usize,
            registry_index,
            addr_of_mut!(FEAST_BUF) as *mut _,
        )
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_feast_ptr() -> u32 {
    addr_of!(FEAST_BUF) as u32
}

// ═════════════════════════════════════════════════════════════════════════════
// Fêtes secondaires — pattern out-static (SECONDARY_BUF)
// ═════════════════════════════════════════════════════════════════════════════

#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_read_secondary(secondary_offset: u16, count: u8) -> i32 {
    unsafe {
        if *addr_of!(BRIDGE_STATE) != 2 {
            return KAL_ERR_NOT_READY;
        }
        kal_read_secondary(
            addr_of!(KALD_BUF) as *const u8,
            *addr_of!(KALD_LEN) as usize,
            secondary_offset,
            count,
            addr_of_mut!(SECONDARY_BUF) as *mut u16,
            SECONDARY_CAP as u8,
        )
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_secondary_ptr() -> u32 {
    addr_of!(SECONDARY_BUF) as u32
}

// ═════════════════════════════════════════════════════════════════════════════
// Résolution label + annotation
// ═════════════════════════════════════════════════════════════════════════════

/// Résout label + annotation pour `(year, doy)`.
/// Retourne 1 (trouvé), 0 (Padding Entry ou absent), < 0 (erreur).
/// Les pointeurs de libellé sont nuls après tout retour autre que 1.
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_get_label(year: u16, doy: u16) -> i32 {
    unsafe {
        reset_label();
        if *addr_of!(BRIDGE_STATE) != 2 {
            return KAL_ERR_NOT_READY;
        }

        let rc = kal_read_entry(
            addr_of!(KALD_BUF) as *const u8,
            *addr_of!(KALD_LEN) as usize,
            year,
            doy,
            addr_of_mut!(ENTRY_BUF) as *mut _,
        );
        if rc != KAL_ENGINE_OK {
            return rc;
        }

        let primary_index = u16::from_le_bytes([*addr_of!(ENTRY_BUF[0]), *addr_of!(ENTRY_BUF[1])]);
        if primary_index == 0 {
            return 0;
        }

        let rc2 = kal_read_feast(
            addr_of!(KALD_BUF) as *const u8,
            *addr_of!(KALD_LEN) as usize,
            primary_index,
            addr_of_mut!(FEAST_BUF) as *mut _,
        );
        if rc2 != KAL_ENGINE_OK {
            return rc2;
        }

        let feast_id = u16::from_le_bytes([*addr_of!(FEAST_BUF[0]), *addr_of!(FEAST_BUF[1])]);

        resolve_by_id(feast_id, year)
    }
}

/// Résout label + annotation par `feast_id` — pour les fêtes secondaires.
/// Retourne 1 (trouvé), 0 (absent), < 0 (erreur).
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_get_label_by_id(feast_id: u16, year: u16) -> i32 {
    unsafe {
        reset_label();
        if *addr_of!(BRIDGE_STATE) != 2 {
            return KAL_ERR_NOT_READY;
        }
        resolve_by_id(feast_id, year)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_label_ptr() -> u32 {
    unsafe { *addr_of!(LABEL_PTR) }
}
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_label_len() -> u32 {
    unsafe { *addr_of!(LABEL_LEN) }
}
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_annotation_ptr() -> u32 {
    unsafe { *addr_of!(ANNOTATION_PTR) }
}
#[unsafe(no_mangle)]
pub extern "C" fn kal_wasm_annotation_len() -> u32 {
    unsafe { *addr_of!(ANNOTATION_LEN) }
}
