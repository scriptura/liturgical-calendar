use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use crate::error::ForgeError;
use crate::lock::FeastRegistryLock;
use crate::registry::{FeastRegistry, Scope};

// ---------------------------------------------------------------------------
// Pipeline ID Allocation — Layout [SS|CC|IIIIIIIIIIII]
// ---------------------------------------------------------------------------

/// Mappe le Scope vers son invariant binaire (2 bits).
fn scope_to_bits(scope: &Scope) -> u8 {
    match scope {
        Scope::Universal => 0,
        Scope::National(_) => 1,
        Scope::Diocesan(_) => 2,
    }
}

/// Allocation **legacy**, par cible (chemin `compile()` / CLI).
///
/// Exige une catégorie et un scope legacy (`Some`) pour chaque fête : un
/// registre effectif (`category: None`, `scope: None`) est refusé par
/// `LegacyCategoryMissing` / `LegacyScopeMissing` avant tout tombstoning,
/// toute allocation et toute écriture du lock. Les registres
/// effectifs reçoivent leurs IDs de `identity::FeastIdTable::ids_for`.
///
/// Tombstone les slugs absents du registre reçu : à ne pas exécuter sur un
/// lock construit par l'univers d'identité global (Lot 3b, D5).
pub fn allocate_feast_ids(
    registry: &FeastRegistry,
    lock: &mut FeastRegistryLock,
    lock_path: &Path,
) -> Result<BTreeMap<String, u16>, ForgeError> {
    // Pré-passe transactionnelle : aucune mutation du lock, aucun tombstoning,
    // aucune allocation ni écriture tant qu'une précondition legacy manque.
    // Premier slug fautif en ordre lexicographique ; catégorie avant scope.
    for feast in registry.iter() {
        if feast.category.is_none() {
            return Err(ForgeError::LegacyCategoryMissing {
                slug: feast.slug.clone(),
            });
        }
        if feast.scope.is_none() {
            return Err(ForgeError::LegacyScopeMissing {
                slug: feast.slug.clone(),
            });
        }
    }

    let mut id_map: BTreeMap<String, u16> = BTreeMap::new();

    // Slugs présents dans le YAML courant
    let current_slugs: BTreeSet<&str> = registry.iter().map(|f| f.slug.as_str()).collect();

    // Tombstone les slugs disparus du corpus
    for slug in lock.entries.keys().cloned().collect::<Vec<_>>() {
        if !current_slugs.contains(slug.as_str()) {
            lock.tombstone(&slug);
        }
    }

    // Itération lexicographique garantie (BTreeMap)
    for feast in registry.iter() {
        let slug = &feast.slug;

        if let Some(lock_id) = lock.get(slug) {
            id_map.insert(slug.clone(), lock_id);
        } else if let Some(revived) = lock.revive(slug) {
            // Slug réintroduit — il récupère son ancien ID (réservé).
            id_map.insert(slug.clone(), revived);
        } else {
            // Nouveau slug — allocation monotone dans (scope, category).
            let scope = feast.scope.as_ref().expect("vérifié par la pré-passe");
            let scope_bits = scope_to_bits(scope); // 0=Universal, 1=National, 2=Diocesan
            let category = feast.category.expect("vérifié par la pré-passe");
            let next = lock.allocate_new(slug, scope_bits, category)?;
            id_map.insert(slug.clone(), next);
        }
    }

    lock.save(lock_path)?;
    Ok(id_map)
}

// ---------------------------------------------------------------------------
// Tests — Lot 3a (cycle de vie des IDs via le chemin d'allocation actuel)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::FeastDef;

    fn feast(slug: &str, category: u8) -> FeastDef {
        FeastDef {
            slug: slug.to_string(),
            scope: Some(Scope::Universal),
            category: Some(category),
            class: None,
            history: Vec::new(),
        }
    }

    fn registry(slugs: &[&str]) -> FeastRegistry {
        let mut r = FeastRegistry::new();
        for s in slugs {
            r.insert(feast(s, 1));
        }
        r
    }

    /// Lock temporaire, jamais dans le corpus.
    struct TempLock(std::path::PathBuf);
    impl TempLock {
        fn new(tag: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("lot3a_{}_{}", std::process::id(), tag));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TempLock(dir)
        }
        fn path(&self) -> std::path::PathBuf {
            self.0.join("feast_registry.lock")
        }
        fn build(&self, slugs: &[&str]) -> BTreeMap<String, u16> {
            let mut lock = FeastRegistryLock::load(&self.path()).unwrap();
            allocate_feast_ids(&registry(slugs), &mut lock, &self.path()).unwrap()
        }
        fn lock(&self) -> FeastRegistryLock {
            FeastRegistryLock::load(&self.path()).unwrap()
        }
    }
    impl Drop for TempLock {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reintroduced_slug_recovers_its_id() {
        let t = TempLock::new("revive");
        let first = t.build(&["a", "b"]);
        t.build(&["b"]);
        assert_eq!(t.lock().tombstones[&first["a"]], "a");
        let again = t.build(&["a", "b"]);
        assert_eq!(again["a"], first["a"]);
        assert!(t.lock().tombstones.is_empty());
    }

    #[test]
    fn repeated_retirement_never_frees_a_reserved_id() {
        // Défaut historique (tombstones indexés par slug) : retrait →
        // réintroduction → retrait écrasait l'ancien ID, réattribuable.
        let t = TempLock::new("retire_cycle");
        let ids0 = t.build(&["s", "x"]);
        t.build(&["x"]);
        let ids1 = t.build(&["s", "x"]);
        assert_eq!(ids1["s"], ids0["s"]);
        t.build(&["x"]);
        t.build(&[]); // bucket entièrement retiré
        let ids2 = t.build(&["y", "z"]);
        for fresh in [ids2["y"], ids2["z"]] {
            assert_ne!(fresh, ids0["s"]);
            assert_ne!(fresh, ids0["x"]);
        }
        let lock = t.lock();
        assert_eq!(lock.tombstones[&ids0["s"]], "s");
        assert_eq!(lock.tombstones[&ids0["x"]], "x");
    }

    #[test]
    fn deterministic_build_sequence_never_reuses_an_id_for_another_slug() {
        // Séquence pseudo-aléatoire déterministe (LCG, graine fixe) sur un
        // univers de 12 slugs : l'association ID ↔ slug reste une bijection
        // stable sur toute la vie du lock.
        let t = TempLock::new("sequence");
        let universe: Vec<String> = (0..12).map(|i| format!("s{i:02}")).collect();
        let mut seen: BTreeMap<u16, String> = BTreeMap::new();
        let mut first_id: BTreeMap<String, u16> = BTreeMap::new();
        let mut state: u64 = 0x5EED_1234;
        for _ in 0..60 {
            state = state
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            let mask = (state >> 33) as u32;
            let slugs: Vec<&str> = universe
                .iter()
                .enumerate()
                .filter(|(i, _)| mask & (1 << i) != 0)
                .map(|(_, s)| s.as_str())
                .collect();
            let ids = t.build(&slugs);
            for (slug, &id) in &ids {
                if let Some(owner) = seen.get(&id) {
                    assert_eq!(owner, slug, "ID {id:#06x} réattribué");
                }
                seen.insert(id, slug.clone());
                assert_eq!(*first_id.entry(slug.clone()).or_insert(id), id);
            }
            t.lock().check_invariants().unwrap();
        }
    }

    #[test]
    fn identical_builds_produce_identical_lock_bytes() {
        let t = TempLock::new("bytes");
        t.build(&["a", "b", "c"]);
        t.build(&["a", "c"]);
        let before = std::fs::read(t.path()).unwrap();
        t.build(&["a", "c"]);
        assert_eq!(std::fs::read(t.path()).unwrap(), before);
    }

    // ── Lot 3c : catégorie legacy obligatoire ───────────────────────────────

    fn effective_like(slugs: &[&str]) -> FeastRegistry {
        let mut r = registry(slugs);
        let mut f = feast("eff", 1);
        f.category = None;
        r.insert(f);
        r
    }

    #[test]
    fn legacy_allocation_rejects_missing_category_without_writing_lock() {
        // Lock absent : il n'est pas créé.
        let t = TempLock::new("missing_category_absent");
        let mut lock = FeastRegistryLock::default();
        let err = allocate_feast_ids(&effective_like(&["a"]), &mut lock, &t.path()).unwrap_err();
        assert!(matches!(err, ForgeError::LegacyCategoryMissing { slug } if slug == "eff"));
        assert!(!t.path().exists());
        assert_eq!(lock, FeastRegistryLock::default());

        // Lock existant : octets inchangés.
        let t = TempLock::new("missing_category_existing");
        t.build(&["a", "b"]);
        let before = std::fs::read(t.path()).unwrap();
        let mut lock = t.lock();
        assert!(matches!(
            allocate_feast_ids(&effective_like(&["a", "b"]), &mut lock, &t.path()),
            Err(ForgeError::LegacyCategoryMissing { .. })
        ));
        assert_eq!(std::fs::read(t.path()).unwrap(), before);
    }

    #[test]
    fn legacy_category_check_precedes_tombstoning() {
        // `b` est absent du registre : sans la pré-passe, il serait tombstoné.
        let t = TempLock::new("missing_category_tombstone");
        t.build(&["a", "b"]);
        let mut lock = t.lock();
        let before = lock.clone();
        assert!(allocate_feast_ids(&effective_like(&["a"]), &mut lock, &t.path()).is_err());
        assert_eq!(lock, before, "aucun tombstone en mémoire");
        assert!(t.lock().tombstones.is_empty(), "aucun tombstone écrit");
    }

    // ── Lot 3d (D3d-3) : précondition `scope` legacy ─────────────────────────

    /// Registre legacy auquel s'ajoute `eff` : catégorie présente, scope absent.
    fn scope_missing_like(slugs: &[&str]) -> FeastRegistry {
        let mut r = registry(slugs);
        let mut f = feast("eff", 1);
        f.scope = None;
        r.insert(f);
        r
    }

    #[test]
    fn legacy_allocation_rejects_missing_scope_without_writing_lock() {
        // Lock absent : il n'est pas créé ; lock en mémoire inchangé.
        let t = TempLock::new("missing_scope_absent");
        let mut lock = FeastRegistryLock::default();
        let err =
            allocate_feast_ids(&scope_missing_like(&["a"]), &mut lock, &t.path()).unwrap_err();
        assert!(matches!(err, ForgeError::LegacyScopeMissing { slug } if slug == "eff"));
        assert!(!t.path().exists());
        assert_eq!(lock, FeastRegistryLock::default());

        // Lock existant : octets inchangés, lock en mémoire inchangé.
        let t = TempLock::new("missing_scope_existing");
        t.build(&["a", "b"]);
        let before = std::fs::read(t.path()).unwrap();
        let mut lock = t.lock();
        let mem_before = lock.clone();
        assert!(matches!(
            allocate_feast_ids(&scope_missing_like(&["a", "b"]), &mut lock, &t.path()),
            Err(ForgeError::LegacyScopeMissing { .. })
        ));
        assert_eq!(std::fs::read(t.path()).unwrap(), before);
        assert_eq!(lock, mem_before);
    }

    #[test]
    fn legacy_scope_check_precedes_tombstoning() {
        // `b` est absent du registre : sans la pré-passe, il serait tombstoné.
        let t = TempLock::new("missing_scope_tombstone");
        t.build(&["a", "b"]);
        let mut lock = t.lock();
        let before = lock.clone();
        assert!(allocate_feast_ids(&scope_missing_like(&["a"]), &mut lock, &t.path()).is_err());
        assert_eq!(lock, before, "aucun tombstone en mémoire");
        assert!(t.lock().tombstones.is_empty(), "aucun tombstone écrit");
    }

    /// Ordre de la pré-passe : premier slug fautif en ordre lexicographique ;
    /// pour un même slug, la catégorie avant le scope.
    #[test]
    fn legacy_precheck_order_is_deterministic() {
        let mut lock = FeastRegistryLock::default();
        let path = std::path::Path::new("/nonexistent/lot3d/never_written.lock");

        // Même slug, les deux manquent : catégorie d'abord.
        let mut r = registry(&["a"]);
        let mut both = feast("m", 1);
        both.category = None;
        both.scope = None;
        r.insert(both);
        assert!(matches!(
            allocate_feast_ids(&r, &mut lock, path),
            Err(ForgeError::LegacyCategoryMissing { slug }) if slug == "m"
        ));

        // Slugs différents : le premier en ordre lexicographique, quel que
        // soit le type de précondition manquante.
        let mut r = registry(&["a"]);
        let mut scope_first = feast("b_scope", 1);
        scope_first.scope = None;
        let mut cat_later = feast("c_category", 1);
        cat_later.category = None;
        r.insert(cat_later);
        r.insert(scope_first);
        assert!(matches!(
            allocate_feast_ids(&r, &mut lock, path),
            Err(ForgeError::LegacyScopeMissing { slug }) if slug == "b_scope"
        ));
        assert!(!path.exists());
        assert_eq!(lock, FeastRegistryLock::default());
    }
}
