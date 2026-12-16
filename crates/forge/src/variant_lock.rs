use crate::error::ForgeError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// Contenu du `variant_registry.lock`.
///
/// Garantit la stabilité des `variant_id` entre compilations successives :
/// une cible tombstonée garde son ID réservé — jamais réalloué.
///
/// Clé : `<rite>/<SourceId>` (`"romanus/generale"`,
/// `"romanus/dioecesana/sancti_stephani"`). Les clés historiques présentes
/// dans un lock restent des réservations d'ID.
/// Valeur : `variant_id` u16 inscrit dans `header[6..8]` du `.kald`.
///
/// Invariants vérifiés au chargement : aucun ID nul, chaque ID apparaît au
/// plus une fois dans `entries ∪ tombstones`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct VariantRegistryLock {
    /// cible → variant_id actifs.
    pub entries: BTreeMap<String, u16>,
    /// cible → variant_id tombstonés (jamais réalloués).
    pub tombstones: BTreeMap<String, u16>,
}

impl VariantRegistryLock {
    /// Charge depuis le disque. Retourne `Default` si le fichier est absent
    /// (aucune réservation).
    ///
    /// Un lock qui viole les invariants est rejeté par
    /// [`ForgeError::LockFileMalformed`] ; il n'est ni corrigé ni réécrit.
    pub fn load(path: &Path) -> Result<Self, ForgeError> {
        match std::fs::read_to_string(path) {
            Ok(s) => {
                let lock: Self = toml::from_str(&s)
                    .map_err(|e: toml::de::Error| ForgeError::LockFileMalformed(e.to_string()))?;
                lock.check_invariants()
                    .map_err(ForgeError::LockFileMalformed)?;
                Ok(lock)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(ForgeError::Io(e)),
        }
    }

    /// Vérifie les invariants d'identifiant. Message déterministe : premier
    /// défaut dans l'ordre `entries` puis `tombstones`, clés triées.
    fn check_invariants(&self) -> Result<(), String> {
        let mut owners: BTreeMap<u16, String> = BTreeMap::new();
        let entries = self.entries.iter().map(|(k, &id)| ("entrée", k, id));
        let tombstones = self.tombstones.iter().map(|(k, &id)| ("tombstone", k, id));
        for (section, key, id) in entries.chain(tombstones) {
            let owner = format!("{section} `{key}`");
            if id == 0 {
                return Err(format!("variant_id nul : {owner}"));
            }
            if let Some(first) = owners.insert(id, owner.clone()) {
                return Err(format!("variant_id {id} en double : {first} et {owner}"));
            }
        }
        Ok(())
    }

    /// Persiste sur le disque (écrasement atomique via fichier temporaire).
    pub fn save(&self, path: &Path) -> Result<(), ForgeError> {
        let content = toml::to_string_pretty(self)
            .map_err(|e: toml::ser::Error| ForgeError::LockFileMalformed(e.to_string()))?;
        let tmp = path.with_extension("lock.tmp");
        std::fs::write(&tmp, content).map_err(ForgeError::Io)?;
        std::fs::rename(&tmp, path).map_err(ForgeError::Io)
    }

    /// Retourne le `variant_id` pré-alloué pour cette cible, ou `None` si absent.
    pub fn get(&self, key: &str) -> Option<u16> {
        self.entries.get(key).copied()
    }

    /// Enregistre une nouvelle cible → variant_id.
    pub fn pin(&mut self, key: &str, id: u16) {
        self.entries.insert(key.to_string(), id);
    }

    /// Tombstone une cible retirée (ID jamais réalloué).
    pub fn tombstone(&mut self, key: &str) {
        if let Some(id) = self.entries.remove(key) {
            self.tombstones.insert(key.to_string(), id);
        }
    }

    /// Retourne `true` si cet ID est tombstoné — ne peut pas être réalloué.
    pub fn is_tombstoned_id(&self, id: u16) -> bool {
        self.tombstones.values().any(|&v| v == id)
    }

    /// Alloue un `variant_id` stable pour `key`.
    ///
    /// - Si déjà présent dans `entries` : retourne l'ID existant (idempotent).
    /// - Sinon : alloue le plus petit u16 ≥ 1 absent de `entries` et `tombstones`,
    ///   puis appelle `pin()`.
    ///
    /// Retourne `ForgeError::VariantIDExhausted` si tous les u16 sont épuisés
    /// (cas théorique, > 65 535 cibles).
    pub fn allocate(&mut self, key: &str) -> Result<u16, ForgeError> {
        if let Some(id) = self.get(key) {
            return Ok(id);
        }

        let occupied: std::collections::HashSet<u16> = self
            .entries
            .values()
            .chain(self.tombstones.values())
            .copied()
            .collect();

        let id = (1u32..=u16::MAX as u32)
            .map(|n| n as u16)
            .find(|n| !occupied.contains(n))
            .ok_or(ForgeError::VariantIDExhausted)?;

        self.pin(key, id);
        Ok(id)
    }

    /// Réserve un `variant_id` à chaque clé qui n'en a pas, dans l'ordre trié
    /// des clés. Les affectations et tombstones existantes ne changent pas.
    ///
    /// Retourne les réservations ajoutées.
    pub fn reserve(&mut self, keys: &BTreeSet<String>) -> Result<Vec<(String, u16)>, ForgeError> {
        let mut added = Vec::new();
        for key in keys {
            if self.get(key).is_none() {
                added.push((key.clone(), self.allocate(key)?));
            }
        }
        Ok(added)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Écrit `content` dans un lock temporaire, le charge, et vérifie que le
    /// fichier n'a pas été modifié.
    fn load(name: &str, content: &str) -> Result<VariantRegistryLock, ForgeError> {
        let dir = std::env::temp_dir().join(format!("variant_lock_{}_{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("variant_registry.lock");
        std::fs::write(&path, content).unwrap();
        let result = VariantRegistryLock::load(&path);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), content);
        std::fs::remove_dir_all(&dir).unwrap();
        result
    }

    fn rejected(name: &str, content: &str) -> String {
        match load(name, content) {
            Err(ForgeError::LockFileMalformed(message)) => message,
            other => panic!("{name} : {other:?}"),
        }
    }

    #[test]
    fn zero_id_in_entries_is_rejected() {
        let message = rejected("zero_entry", "[entries]\na = 0\n[tombstones]\n");
        assert_eq!(message, "variant_id nul : entrée `a`");
    }

    #[test]
    fn zero_id_in_tombstones_is_rejected() {
        let message = rejected("zero_tombstone", "[entries]\n[tombstones]\na = 0\n");
        assert_eq!(message, "variant_id nul : tombstone `a`");
    }

    #[test]
    fn duplicate_id_between_entries_is_rejected() {
        let message = rejected("dup_entries", "[entries]\na = 5\nb = 5\n[tombstones]\n");
        assert_eq!(message, "variant_id 5 en double : entrée `a` et entrée `b`");
    }

    #[test]
    fn duplicate_id_between_tombstones_is_rejected() {
        let message = rejected("dup_tombstones", "[entries]\n[tombstones]\na = 5\nb = 5\n");
        assert_eq!(
            message,
            "variant_id 5 en double : tombstone `a` et tombstone `b`"
        );
    }

    #[test]
    fn duplicate_id_between_entry_and_tombstone_is_rejected() {
        let message = rejected("dup_mixed", "[entries]\na = 5\n[tombstones]\nb = 5\n");
        assert_eq!(
            message,
            "variant_id 5 en double : entrée `a` et tombstone `b`"
        );
    }

    #[test]
    fn reserve_is_sorted_and_keeps_existing_assignments() {
        let mut lock = load("reserve", "[entries]\nc = 2\n[tombstones]\nz = 1\n").unwrap();
        let keys = ["d", "c", "a"].map(String::from).into_iter().collect();

        let added = lock.reserve(&keys).unwrap();
        assert_eq!(added, [("a".to_owned(), 3), ("d".to_owned(), 4)]);
        assert_eq!(lock.entries["c"], 2);
        assert_eq!(lock.tombstones["z"], 1);
        assert_eq!(lock.reserve(&keys).unwrap(), []);
    }

    #[test]
    fn entries_and_tombstones_stay_reserved_after_load() {
        let mut lock = load("reserved", "[entries]\na = 2\n[tombstones]\nb = 1\n").unwrap();
        assert_eq!(lock.allocate("c").unwrap(), 3);
        assert_eq!(lock.allocate("a").unwrap(), 2);
    }
}
