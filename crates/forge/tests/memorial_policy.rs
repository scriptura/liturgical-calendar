//! Politique de coïncidence des mémoires : déclaration, fusion, exclusion,
//! effet observé dans le `.kald`. Rites synthétiques sous `CARGO_TARGET_TMPDIR`.

mod common;

use std::fs;
use std::path::PathBuf;

use liturgical_calendar_core::{Disposition, FeastEntry, Nature, TimelineEntry, ffi};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    ForgeError, YearRange, build_effective_registry, compile_effective_with_i18n,
    parse_source_feast, sync_feast_registry_lock,
};

const G: &str = "generale";
const C: &str = "conferentiarum/c";
const D: &str = "dioecesana/d";

struct Rite {
    root: PathBuf,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("memorial_policy")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(root.join(G)).unwrap();
        common::install_boundary_probe_feasts(&root);
        let r = Rite { root };
        r.memorial(
            "cor",
            "virgo",
            "memorial_coincidence_policy: ambae_ad_libitum\n",
        )
        .memorial("antonii", "sanctus", "");
        r
    }

    fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    /// Mémoire obligatoire du 13 juin, introduite par `generale`.
    fn memorial(&self, slug: &str, class: &str, root_metadata: &str) -> &Self {
        self.write(
            &format!("{G}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\nclass: {class}\n{root_metadata}history:\n  - date: {{ month: 6, day: 13 }}\n    precedence: 11\n    nature: memoria\n    color: albus\n"
            ),
        )
        .write(
            &format!("{G}/i18n/la/{slug}.yaml"),
            &format!("version: 1\nhistory:\n  - label: \"{slug}\"\n"),
        )
    }

    fn delta(&self, source: &str, policy: &str) -> &Self {
        self.write(
            &format!("{source}/sanctorale/cor.yaml"),
            &format!("version: 1\nmemorial_coincidence_policy: {policy}\n"),
        )
    }

    fn composition(&self, source: &str, history: &str) -> &Self {
        self.write(
            &format!("{source}/composition.yaml"),
            &format!("version: 1\nhistory:\n{history}"),
        )
    }

    /// Compile et retourne `(préséance, disposition)` de la principale puis
    /// des secondaires du 13 juin de `year`.
    fn june_13(&self, target: &str, year: u16) -> Result<Vec<(u8, Disposition)>, ForgeError> {
        let target = SourceId::parse(target).unwrap();
        let table = sync_feast_registry_lock(&self.root, &self.root.join("feast.lock")).unwrap();
        let ids = table.ids_for(&build_effective_registry(&self.root, &target)?)?;
        let out = self.root.join("out");
        fs::create_dir_all(&out).unwrap();
        let path = out.join("t.kald");
        compile_effective_with_i18n(
            &self.root,
            "romanus",
            &target,
            &ids,
            &path,
            0,
            &out,
            YearRange::new(year, year).unwrap(),
        )?;
        let kald = fs::read(path).unwrap();
        let mut e = TimelineEntry::zeroed();
        // 13 juin = emplacement 164. SAFETY : tampons valides.
        unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, 164, &mut e) };
        let mut indices = vec![0u16; usize::from(e.secondary_count)];
        if !indices.is_empty() {
            unsafe {
                ffi::kal_read_secondary(
                    kald.as_ptr(),
                    kald.len(),
                    e.secondary_offset,
                    e.secondary_count,
                    indices.as_mut_ptr(),
                    e.secondary_count,
                )
            };
        }
        Ok(std::iter::once(e.primary_index)
            .chain(indices)
            .map(|i| {
                let mut f = FeastEntry::zeroed();
                unsafe { ffi::kal_read_feast(kald.as_ptr(), kald.len(), i, &mut f) };
                assert_eq!(f.nature().unwrap(), Nature::Memoria);
                (f.precedence().unwrap() as u8, f.disposition())
            })
            .collect())
    }
}

const BOTH: [(u8, Disposition); 2] = [
    (11, Disposition::Alternativa),
    (11, Disposition::Alternativa),
];
const ORDINARY: [(u8, Disposition); 2] = [(10, Disposition::Celebranda), (10, Disposition::Omissa)];

#[test]
fn neutralisation_is_inherited_by_a_silent_source() {
    let r = Rite::new("inherited");
    r.delta(C, "praecedentia_ordinaria")
        .composition(C, "  - from: 1969\n")
        .composition(D, &format!("  - include: {C}\n"));
    assert_eq!(r.june_13(G, 2026).unwrap(), BOTH);
    assert_eq!(r.june_13(C, 2026).unwrap(), ORDINARY);
    assert_eq!(r.june_13(D, 2026).unwrap(), ORDINARY);
}

/// Un delta racine ne vaut que pour les époques où sa source est dans la chaîne.
#[test]
fn root_delta_is_limited_to_the_epochs_of_its_source() {
    let r = Rite::new("epochs");
    r.delta(C, "praecedentia_ordinaria")
        .composition(C, "  - from: 1969\n")
        .composition(
            D,
            &format!("  - from: 1969\n    to: 2025\n  - from: 2026\n    include: {C}\n"),
        );
    assert_eq!(r.june_13(D, 2025).unwrap(), BOTH);
    assert_eq!(r.june_13(D, 2026).unwrap(), ORDINARY);
}

#[test]
fn excluding_and_declaring_the_policy_is_an_error() {
    let r = Rite::new("excluded");
    r.delta(C, "praecedentia_ordinaria")
        .composition(C, "  - from: 1969\n    exclude: [cor]\n");
    assert!(matches!(
        r.june_13(C, 2026),
        Err(ForgeError::ExcludedSlugDeclared { .. })
    ));
}

/// L'exclusion remet l'accumulateur à zéro : la réintroduction repart de la
/// résolution ordinaire, sauf redéclaration.
#[test]
fn reintroduction_after_exclusion_redeclares_or_defaults() {
    for (name, metadata, expected) in [
        ("plain", "", ORDINARY),
        (
            "redeclared",
            "memorial_coincidence_policy: ambae_ad_libitum\n",
            BOTH,
        ),
    ] {
        let r = Rite::new(name);
        r.composition(C, "  - from: 1969\n    exclude: [cor]\n")
            .composition(D, &format!("  - include: {C}\n"))
            .write(
                &format!("{D}/sanctorale/cor.yaml"),
                &format!(
                    "version: 1\nclass: virgo\n{metadata}history:\n  - date: {{ month: 6, day: 13 }}\n    precedence: 11\n    nature: memoria\n    color: albus\n"
                ),
            );
        assert_eq!(r.june_13(D, 2026).unwrap(), expected, "{name}");
    }
}

#[test]
fn unknown_values_and_the_former_boolean_are_rejected() {
    for metadata in [
        "memorial_coincidence_policy: memoria_signata_praevalet",
        "memorial_coincidence_policy: true",
        "optionalize_with_equal_obligatory_memorial: true",
    ] {
        let yaml = format!("version: 1\n{metadata}\n");
        assert!(parse_source_feast("cor", &yaml).is_err(), "{metadata}");
    }
}
