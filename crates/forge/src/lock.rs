use crate::error::ForgeError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

// ---------------------------------------------------------------------------
// FeastID : `u16` global et opaque, `1..=65535` (`0` = Padding Entry)
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// FeastRegistryLock
// ---------------------------------------------------------------------------

/// Contenu du `feast_registry.lock`.
///
/// Invariants (vérifiés au chargement, maintenus par les opérations) :
///
/// - **I1** — aucun ID n'est nul ;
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

    /// Plus grand ID connu parmi les actifs **et** retirés (0 si vide).
    pub fn high_water(&self) -> u16 {
        self.entries
            .values()
            .chain(self.tombstones.keys())
            .copied()
            .max()
            .unwrap_or(0)
    }

    /// Alloue un nouvel ID pour un slug inconnu du lock (ni actif ni retiré)
    /// et l'enregistre.
    ///
    /// L'ID est `max(actifs ∪ retirés) + 1` : allocation monotone, aucun ID
    /// déjà émis ne peut être réémis.
    pub fn allocate_new(&mut self, slug: &str) -> Result<u16, ForgeError> {
        let id = self
            .high_water()
            .checked_add(1)
            .ok_or(ForgeError::FeastIDExhausted)?;
        self.pin(slug, id);
        Ok(id)
    }
}

fn check_id(id: u16) -> Result<(), String> {
    if id == 0 {
        return Err("FeastID 0 interdit (Padding Entry)".to_string());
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
    fn empty_lock_roundtrip() {
        let lock = FeastRegistryLock::default();
        let text = lock.to_toml().unwrap();
        assert_eq!(parse(&text).unwrap(), lock);
    }

    #[test]
    fn roundtrip_with_entries_and_tombstones_is_byte_stable() {
        let mut lock = FeastRegistryLock::default();
        lock.allocate_new("b").unwrap();
        lock.allocate_new("a").unwrap();
        lock.allocate_new("c").unwrap();
        lock.tombstone("b");
        lock.tombstone("c");
        let text = lock.to_toml().unwrap();
        let back = parse(&text).unwrap();
        assert_eq!(back, lock);
        assert_eq!(back.to_toml().unwrap(), text);
        // Tombstones triés par ID et portant leur slug.
        let first = text.find("id = 1\n").unwrap();
        let second = text.find("id = 3\n").unwrap();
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
    fn id_zero_is_rejected_and_every_other_u16_is_accepted() {
        for zero in [
            "tombstones = []\n[entries]\na = 0\n",
            "entries = {}\ntombstones = [{ id = 0, slug = \"a\" }]\n",
        ] {
            assert!(matches!(parse(zero), Err(ForgeError::LockFileMalformed(_))));
        }
        let bounds = "tombstones = []\n[entries]\na = 1\nb = 49153\nc = 65535\n";
        assert_eq!(parse(bounds).unwrap().high_water(), u16::MAX);
    }

    #[test]
    fn unknown_key_is_rejected() {
        let s = "entries = {}\ntombstones = []\nextra = 1\n";
        assert!(matches!(parse(s), Err(ForgeError::LockFileMalformed(_))));
    }

    #[test]
    fn retire_revive_retire_keeps_single_reserved_id() {
        let mut lock = FeastRegistryLock::default();
        let id = lock.allocate_new("s").unwrap();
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
    fn allocation_skips_retired_ids_even_without_active_entry() {
        // Ancien défaut : compteur initialisé sur le seul max des actifs.
        let mut lock = FeastRegistryLock::default();
        let a = lock.allocate_new("a").unwrap();
        lock.tombstone("a");
        assert!(lock.entries.is_empty());
        let b = lock.allocate_new("b").unwrap();
        assert_ne!(a, b);
        assert_eq!(b, a + 1);
    }

    #[test]
    fn allocation_is_global_and_monotonic() {
        let mut lock = FeastRegistryLock::default();
        let ids: Vec<u16> = (0..5)
            .map(|i| lock.allocate_new(&format!("s{i}")).unwrap())
            .collect();
        assert_eq!(ids, vec![1, 2, 3, 4, 5]);
    }

    #[test]
    fn id_65535_is_allocatable_then_space_is_exhausted() {
        let mut lock = FeastRegistryLock::default();
        lock.pin("before", u16::MAX - 1);
        assert_eq!(lock.allocate_new("last").unwrap(), u16::MAX);
        let before = lock.clone();
        assert!(matches!(
            lock.allocate_new("over"),
            Err(ForgeError::FeastIDExhausted)
        ));
        assert_eq!(lock, before);
        // Un ID retiré au sommet compte toujours.
        lock.tombstone("last");
        assert!(matches!(
            lock.allocate_new("over"),
            Err(ForgeError::FeastIDExhausted)
        ));
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir =
            std::env::temp_dir().join(format!("lot3a_lock_{}_{}", std::process::id(), line!()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("feast_registry.lock");
        let mut lock = FeastRegistryLock::default();
        lock.allocate_new("a").unwrap();
        lock.allocate_new("b").unwrap();
        lock.tombstone("a");
        lock.save(&path).unwrap();
        assert_eq!(FeastRegistryLock::load(&path).unwrap(), lock);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
