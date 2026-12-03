use crate::error::ForgeError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

// ---------------------------------------------------------------------------
// Layout FeastID — [ Scope: 2 bits | Category: 2 bits | Sequence: 12 bits ]
// ---------------------------------------------------------------------------

/// Première séquence allouable dans un compartiment (0 est réservé :
/// `0x0000` est la Padding Entry).
pub const FIRST_SEQUENCE: u16 = 1;
/// Dernière séquence allouable dans un compartiment (incluse).
pub const LAST_SEQUENCE: u16 = 0x0FFF;
/// Nombre de compartiments `(scope_bits, category)` : 4 × 4.
pub const BUCKET_COUNT: usize = 16;

/// Plus grande valeur admise des bits Scope (`11` n'est pas défini).
pub const MAX_SCOPE_BITS: u8 = 2;
/// Plus grande catégorie représentable sur deux bits.
pub const MAX_CATEGORY: u8 = 3;

/// Assemble un FeastID depuis ses trois champs.
///
/// Aucune troncature : un champ hors plage (`scope > 2`, `category > 3`,
/// séquence hors `1..=4095`) est rejeté par
/// [`ForgeError::FeastIdComponentOutOfRange`].
pub fn build_feast_id(scope: u8, category: u8, sequence: u16) -> Result<u16, ForgeError> {
    if scope > MAX_SCOPE_BITS
        || category > MAX_CATEGORY
        || !(FIRST_SEQUENCE..=LAST_SEQUENCE).contains(&sequence)
    {
        return Err(ForgeError::FeastIdComponentOutOfRange {
            scope,
            category,
            sequence,
        });
    }
    Ok(((scope as u16) << 14) | ((category as u16) << 12) | sequence)
}

/// Bits 15..14.
pub fn scope_bits_of(id: u16) -> u8 {
    (id >> 14) as u8
}

/// Bits 13..12.
pub fn category_of(id: u16) -> u8 {
    ((id >> 12) & 0x3) as u8
}

/// Bits 11..0.
pub fn sequence_of(id: u16) -> u16 {
    id & 0x0FFF
}

/// Index du compartiment `(scope_bits, category)` dans une table de
/// `BUCKET_COUNT` cases.
pub fn bucket_index(scope: u8, category: u8) -> usize {
    (((scope & 0x3) << 2) | (category & 0x3)) as usize
}

// ---------------------------------------------------------------------------
// FeastRegistryLock
// ---------------------------------------------------------------------------

/// Contenu du `feast_registry.lock`.
///
/// Invariants (vérifiés au chargement, maintenus par les opérations) :
///
/// - **I1** — chaque ID a une séquence dans `1..=4095` et des bits Scope ≠ `11` ;
/// - **I2** — un ID apparaît au plus une fois dans `entries ∪ tombstones` ;
/// - **I3** — un slug apparaît au plus une fois dans `entries ∪ tombstones`
///   (un slug n'a jamais qu'un seul FeastID au cours de sa vie) ;
/// - **I4** — un ID retiré reste réservé à son slug : il n'est jamais attribué
///   à un autre slug ; seul ce slug peut le récupérer (`revive`).
///
/// Sérialisation TOML déterministe : `entries` triées par slug,
/// `[[tombstones]]` triées par ID.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "LockFile", into = "LockFile")]
pub struct FeastRegistryLock {
    /// slug → FeastID actif.
    pub entries: BTreeMap<String, u16>,
    /// FeastID retiré → slug auquel il reste réservé.
    pub tombstones: BTreeMap<u16, String>,
}

/// Représentation disque du lock.
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LockFile {
    entries: BTreeMap<String, u16>,
    tombstones: Vec<TombstoneRecord>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TombstoneRecord {
    id: u16,
    slug: String,
}

impl From<FeastRegistryLock> for LockFile {
    fn from(lock: FeastRegistryLock) -> Self {
        LockFile {
            entries: lock.entries,
            // BTreeMap : itération par ID croissant.
            tombstones: lock
                .tombstones
                .into_iter()
                .map(|(id, slug)| TombstoneRecord { id, slug })
                .collect(),
        }
    }
}

impl TryFrom<LockFile> for FeastRegistryLock {
    type Error = String;

    fn try_from(file: LockFile) -> Result<Self, Self::Error> {
        let mut tombstones = BTreeMap::new();
        for TombstoneRecord { id, slug } in file.tombstones {
            if tombstones.insert(id, slug).is_some() {
                return Err(format!("FeastID {id:#06x} tombstoné plusieurs fois"));
            }
        }
        let lock = FeastRegistryLock {
            entries: file.entries,
            tombstones,
        };
        lock.check_invariants()?;
        Ok(lock)
    }
}

impl FeastRegistryLock {
    /// Charge depuis le disque. Retourne `Default` si le fichier est absent (premier build).
    pub fn load(path: &Path) -> Result<Self, ForgeError> {
        match std::fs::read_to_string(path) {
            Ok(s) => toml::from_str::<Self>(&s)
                .map_err(|e: toml::de::Error| ForgeError::LockFileMalformed(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ForgeError::Io(e)),
        }
    }

    /// Sérialisation TOML déterministe (mêmes données → mêmes octets).
    pub fn to_toml(&self) -> Result<String, ForgeError> {
        toml::to_string_pretty(self)
            .map_err(|e: toml::ser::Error| ForgeError::LockFileMalformed(e.to_string()))
    }

    /// Persiste sur le disque (écrasement atomique via fichier temporaire).
    pub fn save(&self, path: &Path) -> Result<(), ForgeError> {
        let content = self.to_toml()?;
        let tmp = path.with_extension("lock.tmp");
        std::fs::write(&tmp, content).map_err(ForgeError::Io)?;
        std::fs::rename(&tmp, path).map_err(ForgeError::Io)
    }

    /// Vérifie I1–I3. Message d'erreur déterministe (premier défaut rencontré
    /// dans l'ordre des clés).
    pub fn check_invariants(&self) -> Result<(), String> {
        let mut ids: BTreeSet<u16> = BTreeSet::new();
        for (slug, &id) in &self.entries {
            check_id(id).map_err(|e| format!("slug `{slug}` : {e}"))?;
            if !ids.insert(id) {
                return Err(format!("FeastID {id:#06x} attribué à plusieurs slugs"));
            }
        }
        let mut retired_slugs: BTreeSet<&str> = BTreeSet::new();
        for (&id, slug) in &self.tombstones {
            check_id(id).map_err(|e| format!("tombstone `{slug}` : {e}"))?;
            if !ids.insert(id) {
                return Err(format!("FeastID {id:#06x} à la fois actif et tombstoné"));
            }
            if self.entries.contains_key(slug) {
                return Err(format!("slug `{slug}` à la fois actif et tombstoné"));
            }
            if !retired_slugs.insert(slug) {
                return Err(format!("slug `{slug}` tombstoné sous plusieurs FeastID"));
            }
        }
        Ok(())
    }

    /// FeastID actif de ce slug, ou `None`.
    pub fn get(&self, slug: &str) -> Option<u16> {
        self.entries.get(slug).copied()
    }

    /// FeastID retiré réservé à ce slug, ou `None`.
    pub fn retired_id(&self, slug: &str) -> Option<u16> {
        self.tombstones
            .iter()
            .find_map(|(&id, s)| (s == slug).then_some(id))
    }

    /// Retourne `true` si cet ID est tombstoné.
    pub fn is_tombstoned_id(&self, id: u16) -> bool {
        self.tombstones.contains_key(&id)
    }

    /// Enregistre un slug → FeastID actif.
    ///
    /// Précondition (assertion debug) : ni le slug ni l'ID ne sont déjà
    /// connus du lock. Les chemins d'allocation passent par `revive` ou
    /// `allocate_new`, qui la garantissent.
    pub fn pin(&mut self, slug: &str, id: u16) {
        debug_assert!(!self.entries.contains_key(slug));
        debug_assert!(self.retired_id(slug).is_none());
        debug_assert!(!self.is_tombstoned_id(id));
        debug_assert!(!self.entries.values().any(|&v| v == id));
        self.entries.insert(slug.to_string(), id);
    }

    /// Retire un slug actif : son ID passe dans les tombstones, réservé à ce
    /// slug. Sans effet si le slug n'est pas actif.
    pub fn tombstone(&mut self, slug: &str) {
        if let Some(id) = self.entries.remove(slug) {
            // I2/I3 : l'ID n'était pas tombstoné et le slug n'avait pas
            // d'autre ID retiré ; aucune entrée n'est écrasée.
            let previous = self.tombstones.insert(id, slug.to_string());
            debug_assert!(previous.is_none());
        }
    }

    /// Réactive un slug tombstoné avec son ancien ID. Retourne cet ID, ou
    /// `None` si le slug n'a pas d'ID retiré.
    pub fn revive(&mut self, slug: &str) -> Option<u16> {
        let id = self.retired_id(slug)?;
        self.tombstones.remove(&id);
        self.entries.insert(slug.to_string(), id);
        Some(id)
    }

    /// Hauts de compartiment : pour chaque `(scope_bits, category)`, la plus
    /// grande séquence connue parmi les IDs actifs **et** retirés (0 si vide).
    pub fn high_water(&self) -> [u16; BUCKET_COUNT] {
        let mut hw = [0u16; BUCKET_COUNT];
        for &id in self.entries.values().chain(self.tombstones.keys()) {
            let slot = &mut hw[bucket_index(scope_bits_of(id), category_of(id))];
            *slot = (*slot).max(sequence_of(id));
        }
        hw
    }

    /// Alloue un nouvel ID dans `(scope, category)` pour un slug inconnu du
    /// lock (ni actif ni retiré) et l'enregistre.
    ///
    /// La séquence est `max(actifs ∪ retirés du compartiment) + 1` : allocation
    /// monotone, aucun ID déjà émis ne peut être réémis.
    pub fn allocate_new(&mut self, slug: &str, scope: u8, category: u8) -> Result<u16, ForgeError> {
        // Garde avant tout calcul d'index : `bucket_index` masque ses entrées.
        build_feast_id(scope, category, FIRST_SEQUENCE)?;
        let next = self.high_water()[bucket_index(scope, category)] + 1;
        if next > LAST_SEQUENCE {
            return Err(ForgeError::FeastIDExhausted { scope, category });
        }
        let id = build_feast_id(scope, category, next)?;
        self.pin(slug, id);
        Ok(id)
    }
}

fn check_id(id: u16) -> Result<(), String> {
    let seq = sequence_of(id);
    if !(FIRST_SEQUENCE..=LAST_SEQUENCE).contains(&seq) {
        return Err(format!("FeastID {id:#06x} : séquence 0 interdite"));
    }
    if scope_bits_of(id) == 0b11 {
        return Err(format!("FeastID {id:#06x} : bits Scope `11` non définis"));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(s: &str) -> Result<FeastRegistryLock, ForgeError> {
        toml::from_str::<FeastRegistryLock>(s)
            .map_err(|e| ForgeError::LockFileMalformed(e.to_string()))
    }

    #[test]
    fn build_and_split_feast_id() {
        let id = build_feast_id(2, 3, 0x0ABC).unwrap();
        assert_eq!(id, 0xBABC);
        assert_eq!(scope_bits_of(id), 2);
        assert_eq!(category_of(id), 3);
        assert_eq!(sequence_of(id), 0x0ABC);
    }

    #[test]
    fn build_feast_id_rejects_out_of_range_components() {
        for category in [4u8, 255] {
            assert!(matches!(
                build_feast_id(0, category, 1),
                Err(ForgeError::FeastIdComponentOutOfRange { category: c, .. }) if c == category
            ));
        }
        assert!(build_feast_id(3, 0, 1).is_err());
        assert!(build_feast_id(0, 0, 0).is_err());
        assert!(build_feast_id(0, 0, 4096).is_err());
        assert_eq!(build_feast_id(2, 3, 4095).unwrap(), 0xBFFF);
    }

    #[test]
    fn allocate_new_rejects_category_4_and_255_without_touching_the_lock() {
        let mut lock = FeastRegistryLock::default();
        lock.allocate_new("a", 0, 0).unwrap();
        let before = lock.clone();
        for category in [4u8, 255] {
            assert!(matches!(
                lock.allocate_new("x", 0, category),
                Err(ForgeError::FeastIdComponentOutOfRange { .. })
            ));
        }
        assert!(lock.allocate_new("x", 3, 0).is_err());
        assert_eq!(lock, before);
    }

    #[test]
    fn empty_lock_roundtrip() {
        let lock = FeastRegistryLock::default();
        let text = lock.to_toml().unwrap();
        assert_eq!(parse(&text).unwrap(), lock);
    }

    #[test]
    fn roundtrip_with_entries_and_tombstones_is_byte_stable() {
        let mut lock = FeastRegistryLock::default();
        lock.allocate_new("b", 0, 1).unwrap();
        lock.allocate_new("a", 0, 1).unwrap();
        lock.allocate_new("c", 2, 2).unwrap();
        lock.tombstone("b");
        lock.tombstone("c");
        let text = lock.to_toml().unwrap();
        let back = parse(&text).unwrap();
        assert_eq!(back, lock);
        assert_eq!(back.to_toml().unwrap(), text);
        // Tombstones triés par ID et portant leur slug.
        let first = text.find("id = 4097").unwrap();
        let second = text.find("id = 40961").unwrap();
        assert!(first < second, "{text}");
    }

    #[test]
    fn same_data_different_insertion_order_same_bytes() {
        let mut x = FeastRegistryLock::default();
        x.pin("a", 0x1001);
        x.pin("b", 0x1002);
        x.pin("c", 0x2001);
        x.tombstone("c");
        x.tombstone("a");
        let mut y = FeastRegistryLock::default();
        y.pin("c", 0x2001);
        y.pin("a", 0x1001);
        y.tombstone("a");
        y.pin("b", 0x1002);
        y.tombstone("c");
        assert_eq!(x.to_toml().unwrap(), y.to_toml().unwrap());
    }

    #[test]
    fn legacy_slug_indexed_tombstones_are_rejected() {
        let legacy = "[entries]\na = 4097\n\n[tombstones]\nb = 4098\n";
        assert!(matches!(
            parse(legacy),
            Err(ForgeError::LockFileMalformed(_))
        ));
    }

    #[test]
    fn duplicate_tombstone_id_is_rejected() {
        let s = "entries = {}\n[[tombstones]]\nid = 4097\nslug = \"a\"\n\
                 [[tombstones]]\nid = 4097\nslug = \"b\"\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn id_active_and_tombstoned_is_rejected() {
        let s = "tombstones = [{ id = 4097, slug = \"b\" }]\n[entries]\na = 4097\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn slug_active_and_tombstoned_is_rejected() {
        let s = "tombstones = [{ id = 4098, slug = \"a\" }]\n[entries]\na = 4097\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn slug_tombstoned_twice_is_rejected() {
        let s = "entries = {}\ntombstones = [{ id = 4097, slug = \"a\" }, { id = 4098, slug = \"a\" }]\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn duplicate_active_id_is_rejected() {
        let s = "tombstones = []\n[entries]\na = 4097\nb = 4097\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn sequence_zero_and_scope_11_are_rejected() {
        let zero = "tombstones = []\n[entries]\na = 4096\n"; // 0x1000
        assert!(matches!(parse(zero), Err(ForgeError::LockFileMalformed(_))));
        let padding = "tombstones = []\n[entries]\na = 0\n";
        assert!(matches!(
            parse(padding),
            Err(ForgeError::LockFileMalformed(_))
        ));
        let scope3 = "tombstones = []\n[entries]\na = 49153\n"; // 0xC001
        assert!(matches!(
            parse(scope3),
            Err(ForgeError::LockFileMalformed(_))
        ));
    }

    #[test]
    fn unknown_key_is_rejected() {
        let s = "entries = {}\ntombstones = []\nextra = 1\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn retire_revive_retire_keeps_single_reserved_id() {
        let mut lock = FeastRegistryLock::default();
        let id = lock.allocate_new("s", 0, 1).unwrap();
        lock.tombstone("s");
        assert_eq!(lock.retired_id("s"), Some(id));
        assert_eq!(lock.revive("s"), Some(id));
        assert!(lock.tombstones.is_empty());
        lock.tombstone("s");
        assert_eq!(lock.tombstones.len(), 1);
        assert_eq!(lock.tombstones[&id], "s");
        lock.check_invariants().unwrap();
    }

    #[test]
    fn allocation_skips_retired_ids_even_when_bucket_has_no_active_entry() {
        // Ancien défaut : compteur initialisé sur le seul max des actifs.
        let mut lock = FeastRegistryLock::default();
        let a = lock.allocate_new("a", 0, 1).unwrap();
        lock.tombstone("a");
        assert!(lock.entries.is_empty());
        let b = lock.allocate_new("b", 0, 1).unwrap();
        assert_ne!(a, b);
        assert_eq!(sequence_of(b), sequence_of(a) + 1);
    }

    #[test]
    fn allocation_is_monotonic_per_bucket() {
        let mut lock = FeastRegistryLock::default();
        let ids: Vec<u16> = (0..5)
            .map(|i| lock.allocate_new(&format!("s{i}"), 1, 2).unwrap())
            .collect();
        assert_eq!(ids, vec![0x6001, 0x6002, 0x6003, 0x6004, 0x6005]);
        // Un autre compartiment est indépendant.
        assert_eq!(lock.allocate_new("t", 0, 2).unwrap(), 0x2001);
    }

    #[test]
    fn sequence_4095_is_allocatable_then_bucket_is_exhausted() {
        let mut lock = FeastRegistryLock::default();
        lock.pin("before", build_feast_id(2, 1, 4094).unwrap());
        let last = lock.allocate_new("last", 2, 1).unwrap();
        assert_eq!(sequence_of(last), 4095);
        assert_eq!(last, 0x9FFF);
        assert!(matches!(
            lock.allocate_new("over", 2, 1),
            Err(ForgeError::FeastIDExhausted {
                scope: 2,
                category: 1
            })
        ));
        // Un ID retiré au sommet du compartiment compte toujours.
        lock.tombstone("last");
        assert!(matches!(
            lock.allocate_new("over", 2, 1),
            Err(ForgeError::FeastIDExhausted { .. })
        ));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir =
            std::env::temp_dir().join(format!("lot3a_lock_{}_{}", std::process::id(), line!()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("feast_registry.lock");
        let mut lock = FeastRegistryLock::default();
        lock.allocate_new("a", 0, 0).unwrap();
        lock.allocate_new("b", 0, 0).unwrap();
        lock.tombstone("a");
        lock.save(&path).unwrap();
        assert_eq!(FeastRegistryLock::load(&path).unwrap(), lock);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
