//! Tests d'intégration : `.kald` et `.lits` d'une même composition.
//!
//! Rites synthétiques et lock temporaire sous `CARGO_TARGET_TMPDIR`. Le test
//! « corpus réel » **copie** `corpus/romanus` dans un répertoire temporaire :
//! le corpus et ses locks ne sont jamais ouverts en écriture ; le lock utilisé
//! est un fichier neuf du répertoire temporaire.
//!
//! Le `.lits` est relu octet par octet (format v2, `lits_writer`) et le
//! `.kald` jour par jour via l'API FFI du Core.
//!
//! Couvre : `.kald ⊆ .lits` (primaires et secondaires, 1969–2399, toutes
//! locales), `compat_id`, association slug ↔ FeastID globale (et indépendance à
//! la table), déterminisme octet pour octet, repli latin par enregistrement,
//! chemin effectif sans lecture hors composition.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::{FeastEntry, TimelineEntry, ffi};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

// ── Fixtures ─────────────────────────────────────────────────────────────────

struct Rite {
    root: PathBuf,
}

impl Rite {
    fn new(name: &str) -> Self {
        let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("i18n_composition")
            .join(name);
        if root.exists() {
            fs::remove_dir_all(&root).unwrap();
        }
        fs::create_dir_all(root.join("generale")).unwrap();
        common::install_boundary_probe_feasts(&root);
        Rite { root }
    }

    fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
        self
    }

    fn feast(&self, source: &str, slug: &str, month: u8, day: u8) -> &Self {
        self.write(
            &format!("{source}/sanctorale/{slug}.yaml"),
            &format!(
                "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: {month}, day: {day} }}\n    from: 1969\n    precedence: 11\n    nature: memoria\n    color: albus\n"
            ),
        )
    }

    fn i18n(&self, source: &str, lang: &str, slug: &str, body: &str) -> &Self {
        self.write(
            &format!("{source}/i18n/{lang}/{slug}.yaml"),
            &format!("version: 1\nhistory:\n{body}"),
        )
    }

    fn ids(&self, target: &str) -> BTreeMap<String, u16> {
        let table = lock_table(&self.root);
        let registry =
            build_effective_registry(&self.root, &SourceId::parse(target).unwrap()).unwrap();
        table.ids_for(&registry).unwrap()
    }

    fn compile(&self, target: &str, ids: &BTreeMap<String, u16>, name: &str) -> Out {
        let dir = self.root.join("out").join(name);
        if dir.exists() {
            fs::remove_dir_all(&dir).unwrap();
        }
        fs::create_dir_all(&dir).unwrap();
        let kald = dir.join("t.kald");
        let checksum = compile_effective_with_i18n(
            &self.root,
            "romanus",
            &SourceId::parse(target).unwrap(),
            ids,
            &kald,
            0,
            &dir,
            liturgical_calendar_forge::YearRange::DEFAULT,
        )
        .unwrap();
        let mut lits = BTreeMap::new();
        for e in fs::read_dir(&dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "lits") {
                let lang = p.file_stem().unwrap().to_str().unwrap().to_owned();
                lits.insert(lang, fs::read(&p).unwrap());
            }
        }
        Out {
            kald: fs::read(&kald).unwrap(),
            lits,
            checksum,
        }
    }
}

struct Out {
    kald: Vec<u8>,
    lits: BTreeMap<String, Vec<u8>>,
    checksum: [u8; 32],
}

/// Table globale, lock **neuf** dans `tmp_lock/` du rite temporaire.
fn lock_table(root: &Path) -> liturgical_calendar_forge::FeastIdTable {
    let dir = root.join("tmp_lock");
    fs::create_dir_all(&dir).unwrap();
    sync_feast_registry_lock(root, &dir.join("feast.lock")).unwrap()
}

const PASCHA: &str = "version: 1\nclass: dominus\nhistory:\n  - mobile:\n      anchor: pascha\n      offset: 0\n    precedence: 1\n    nature: sollemnitas\n    color: albus\n";

/// `generale` (alpha 10/07, beta 11/07, pascha), `conferentiarum/c`,
/// `dioecesana/d` (inclut `c`).
fn rite(name: &str) -> Rite {
    let r = Rite::new(name);
    r.write("generale/temporale/dominica_resurrectionis.yaml", PASCHA)
        .feast("generale", "alpha", 7, 10)
        .feast("generale", "beta", 7, 11)
        .i18n(
            "generale",
            "la",
            "dominica_resurrectionis",
            "  - label: \"Dominica Resurrectionis\"\n",
        )
        .i18n(
            "generale",
            "la",
            "alpha",
            "  - label: \"Alpha generalis\"\n    annotation: \"Nota generalis\"\n",
        )
        .i18n(
            "generale",
            "la",
            "beta",
            "  - label: \"Beta generalis\"\n    annotation: \"Nota beta\"\n",
        )
        .i18n(
            "generale",
            "fr_FR",
            "alpha",
            "  - label: \"Alpha général\"\n",
        )
        .write("conferentiarum/c/sanctorale/.keep", "")
        .write(
            "conferentiarum/c/composition.yaml",
            "version: 1\nhistory:\n  - from: 1969\n",
        )
        .i18n(
            "conferentiarum/c",
            "la",
            "alpha",
            "  - label: \"Alpha c\"\n",
        )
        .i18n(
            "conferentiarum/c",
            "en_EN",
            "alpha",
            "  - label: \"Alpha c en\"\n",
        )
        .write(
            "dioecesana/d/composition.yaml",
            "version: 1\nhistory:\n  - include: conferentiarum/c\n",
        )
        .i18n(
            "dioecesana/d",
            "fr_FR",
            "alpha",
            "  - annotation: \"Annotation d\"\n",
        );
    r
}

// ── Lecture `.lits` v2 ───────────────────────────────────────────────────────

struct Lits {
    compat_id: [u8; 32],
    /// (feast_id, from, to, label, annotation)
    entries: Vec<(u16, u16, u16, String, Option<String>)>,
}

fn u16le(b: &[u8], o: usize) -> u16 {
    u16::from_le_bytes([b[o], b[o + 1]])
}
fn u32le(b: &[u8], o: usize) -> u32 {
    u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]])
}

fn parse_lits(b: &[u8]) -> Lits {
    assert_eq!(&b[0..4], b"LITS");
    assert_eq!(u16le(b, 4), 2);
    let count = u32le(b, 12) as usize;
    let pool = 88 + 14 * count;
    assert_eq!(b.len(), pool + u32le(b, 16) as usize);
    let string_at = |off: u32| -> String {
        let start = pool + off as usize;
        let end = start + b[start..].iter().position(|&c| c == 0).unwrap();
        String::from_utf8(b[start..end].to_vec()).unwrap()
    };
    let entries = (0..count)
        .map(|i| {
            let o = 88 + i * 14;
            let ann = u32le(b, o + 10);
            (
                u16le(b, o),
                u16le(b, o + 2),
                u16le(b, o + 4),
                string_at(u32le(b, o + 6)),
                (ann != u32::MAX).then(|| string_at(ann)),
            )
        })
        .collect();
    Lits {
        compat_id: b[24..56].try_into().unwrap(),
        entries,
    }
}

impl Lits {
    /// Entrée couvrant `year` ; au plus une (pas de chevauchement).
    fn get(&self, id: u16, year: u16) -> Option<(&str, Option<&str>)> {
        let hits: Vec<_> = self
            .entries
            .iter()
            .filter(|e| e.0 == id && e.1 <= year && year <= e.2)
            .collect();
        assert!(hits.len() <= 1, "chevauchement id {id} année {year}");
        hits.first().map(|e| (e.3.as_str(), e.4.as_deref()))
    }
}

// ── Lecture `.kald` ──────────────────────────────────────────────────────────

/// Toutes les FeastID (primaires et secondaires) de l'année `year`.
fn feast_ids_of_year(kald: &[u8], year: u16) -> BTreeSet<u16> {
    let feast = |index: u16| {
        let mut f = FeastEntry {
            feast_id: 0,
            flags: 0,
        };
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc = unsafe { ffi::kal_read_feast(kald.as_ptr(), kald.len(), index, &mut f) };
        assert_eq!(rc, 0);
        f.feast_id
    };
    let mut out = BTreeSet::new();
    for d in 0..=365u16 {
        let mut e = TimelineEntry {
            primary_index: 0,
            secondary_offset: 0,
            occurrence_flags: 0,
            secondary_count: 0,
            liturgical_week: 0,
            _reserved: 0,
        };
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, d, &mut e) };
        assert_eq!(rc, 0, "lecture {year}/{d}");
        if e.primary_index != 0 {
            out.insert(feast(e.primary_index));
        }
        if e.secondary_count > 0 {
            let mut idx = vec![0u16; e.secondary_count as usize];
            // SAFETY : `idx` a exactement `secondary_count` éléments.
            let rc = unsafe {
                ffi::kal_read_secondary(
                    kald.as_ptr(),
                    kald.len(),
                    e.secondary_offset,
                    e.secondary_count,
                    idx.as_mut_ptr(),
                    e.secondary_count,
                )
            };
            assert_eq!(rc, 0);
            out.extend(idx.into_iter().map(feast));
        }
    }
    out
}

/// `.kald ⊆ .lits`, 1969–2399, pour toutes les locales produites.
fn assert_kald_covered_by_lits(out: &Out, by_id: &BTreeMap<u16, String>) {
    let parsed: BTreeMap<&String, Lits> =
        out.lits.iter().map(|(l, b)| (l, parse_lits(b))).collect();
    for year in 1969..=2399u16 {
        for id in feast_ids_of_year(&out.kald, year) {
            for (lang, lits) in &parsed {
                assert!(
                    lits.get(id, year).is_some(),
                    "{lang}: {} ({id}) absent du .lits en {year}",
                    by_id.get(&id).map_or("?", String::as_str)
                );
            }
        }
    }
}

fn invert(ids: &BTreeMap<String, u16>) -> BTreeMap<u16, String> {
    ids.iter().map(|(s, i)| (*i, s.clone())).collect()
}

// ── Tests synthétiques ───────────────────────────────────────────────────────

#[test]
fn kald_is_covered_by_lits_and_compat_ids_match() {
    let r = rite("coverage");
    for target in ["generale", "conferentiarum/c", "dioecesana/d"] {
        let ids = r.ids(target);
        let out = r.compile(target, &ids, &target.replace('/', "_"));
        assert_kald_covered_by_lits(&out, &invert(&ids));
        assert!(!out.lits.is_empty());
        for (lang, bytes) in &out.lits {
            assert_eq!(
                parse_lits(bytes).compat_id,
                out.checksum,
                "{target}/{lang} : compat_id"
            );
        }
    }
}

#[test]
fn lits_locales_follow_the_composition() {
    let r = rite("locales");
    let langs = |target: &str| -> Vec<String> {
        let ids = r.ids(target);
        r.compile(target, &ids, &format!("l_{}", target.replace('/', "_")))
            .lits
            .into_keys()
            .collect()
    };
    assert_eq!(langs("generale"), ["fr_FR", "la"]);
    assert_eq!(langs("conferentiarum/c"), ["en_EN", "fr_FR", "la"]);
    assert_eq!(langs("dioecesana/d"), ["en_EN", "fr_FR", "la"]);
}

#[test]
fn merge_and_fallback_observed_in_lits() {
    let r = rite("merge");
    let ids = r.ids("dioecesana/d");
    let out = r.compile("dioecesana/d", &ids, "d");
    let lits = |lang: &str| parse_lits(&out.lits[lang]);
    let (alpha, beta) = (ids["alpha"], ids["beta"]);

    // la : `c` surcharge le label, l'annotation générale est héritée.
    assert_eq!(
        lits("la").get(alpha, 2000),
        Some(("Alpha c", Some("Nota generalis")))
    );
    // fr_FR : label hérité du général, annotation du diocèse.
    assert_eq!(
        lits("fr_FR").get(alpha, 2000),
        Some(("Alpha général", Some("Annotation d")))
    );
    // en_EN : label de `c`, pas d'annotation en en_EN → aucune annotation.
    assert_eq!(lits("en_EN").get(alpha, 2000), Some(("Alpha c en", None)));
    // `beta` : aucune traduction fr_FR/en_EN → enregistrement latin COMPLET.
    for lang in ["fr_FR", "en_EN"] {
        assert_eq!(
            lits(lang).get(beta, 2000),
            Some(("Beta generalis", Some("Nota beta"))),
            "{lang}"
        );
    }
}

#[test]
fn lits_follows_global_feast_ids_not_a_local_numbering() {
    let r = rite("ids");
    let ids = r.ids("generale");
    // Table alternative : `alpha` et `beta` échangent leurs FeastID (même catégorie).
    let mut swapped = ids.clone();
    let (a, b) = (ids["alpha"], ids["beta"]);
    swapped.insert("alpha".into(), b);
    swapped.insert("beta".into(), a);

    let o1 = r.compile("generale", &ids, "ids_1");
    let o2 = r.compile("generale", &swapped, "ids_2");
    for (table, out) in [(&ids, &o1), (&swapped, &o2)] {
        let la = parse_lits(&out.lits["la"]);
        assert_eq!(la.get(table["alpha"], 2000).unwrap().0, "Alpha generalis");
        assert_eq!(la.get(table["beta"], 2000).unwrap().0, "Beta generalis");
        // Et uniquement les FeastID de la table fournie.
        let used: BTreeSet<u16> = la.entries.iter().map(|e| e.0).collect();
        let allowed: BTreeSet<u16> = table.values().copied().collect();
        assert!(used.is_subset(&allowed));
    }
    // Les deux artefacts diffèrent (les ID changent), mais restent cohérents.
    assert_ne!(o1.lits["la"], o2.lits["la"]);
    assert_kald_covered_by_lits(&o2, &invert(&swapped));
}

#[test]
fn outputs_are_deterministic_byte_for_byte() {
    let r = rite("determinism");
    let ids = r.ids("dioecesana/d");
    let o1 = r.compile("dioecesana/d", &ids, "det_1");
    let o2 = r.compile("dioecesana/d", &ids, "det_2");
    assert_eq!(o1.kald, o2.kald);
    assert_eq!(o1.checksum, o2.checksum);
    assert_eq!(o1.lits, o2.lits);
}

#[test]
fn missing_latin_label_fails_compilation() {
    let r = rite("no_latin");
    r.feast("generale", "gamma", 7, 12);
    let ids = r.ids("generale");
    let dir = r.root.join("out_err");
    fs::create_dir_all(&dir).unwrap();
    let err = compile_effective_with_i18n(
        &r.root,
        "romanus",
        &SourceId::generale(),
        &ids,
        &dir.join("t.kald"),
        0,
        &dir,
        liturgical_calendar_forge::YearRange::DEFAULT,
    )
    .unwrap_err();
    assert!(format!("{err:?}").contains("I18nNoLatinLabel"), "{err:?}");
    assert!(!dir.join("t.kald").exists(), "aucun artefact partiel");
}

/// Date mobile hors de l'année civile (offset dans la borne V4b) : aucune
/// erreur, aucune occurrence cette année-là, aucun report sur l'année voisine ;
/// identité et labels conservés. L'ancre `nativitas` tombe entre le 26 et le
/// 31/12 : `+ 30` sort toujours de l'année, `+ 3` seulement certaines années.
#[test]
fn mobile_date_outside_civil_year_is_not_placed_and_keeps_identity() {
    let r = rite("outside_year");
    for (slug, offset) in [("jamais", 30), ("parfois", 3)] {
        r.write(
            &format!("generale/temporale/{slug}.yaml"),
            &format!(
                "version: 1\nclass: sanctus\nhistory:\n  - mobile: {{ anchor: nativitas, offset: {offset} }}\n    precedence: 11\n    nature: memoria\n    color: albus\n"
            ),
        )
        .i18n("generale", "la", slug, &format!("  - label: \"{slug}\"\n"));
    }
    let ids = r.ids("generale");
    let registry = build_effective_registry(&r.root, &SourceId::generale()).unwrap();
    for slug in ["jamais", "parfois"] {
        assert!(registry.get(slug).is_some(), "{slug} : registre effectif");
        assert!(ids.contains_key(slug), "{slug} : FeastID global");
    }

    let out = r.compile("generale", &ids, "g");

    for year in 1969..=2399u16 {
        let placed = feast_ids_of_year(&out.kald, year);
        assert!(!placed.contains(&ids["jamais"]), "{year}");
    }
    // 2027 : ancre le 26/12, placée le 29/12. 2028 et 2029 : ancre les 31 et
    // 30/12 — absente, y compris en janvier de l'année suivante.
    assert!(feast_ids_of_year(&out.kald, 2027).contains(&ids["parfois"]));
    for year in [2028, 2029] {
        assert!(
            !feast_ids_of_year(&out.kald, year).contains(&ids["parfois"]),
            "{year}"
        );
    }

    for bytes in out.lits.values() {
        let lits = parse_lits(bytes);
        for slug in ["jamais", "parfois"] {
            assert_eq!(
                lits.get(ids[slug], 2028).map(|(label, _)| label),
                Some(slug),
                "{slug} : label"
            );
        }
    }
}

// ── Corpus réel (copie temporaire, lecture seule de l'original) ──────────────

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for e in fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let to = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &to);
        } else if e.path().extension().is_none_or(|x| x != "lock") {
            fs::copy(e.path(), to).unwrap();
        }
    }
}

#[test]
fn real_corpus_kald_and_lits_share_the_composition() {
    let r = Rite::new("real");
    fs::remove_dir_all(&r.root).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../corpus/romanus");
    copy_tree(&src, &r.root);

    // Lock neuf dans le répertoire temporaire : aucun lock du corpus n'est lu ni écrit.
    let table = lock_table(&r.root);
    for target in [
        "generale",
        "conferentiarum/galliae",
        "dioecesana/sancti_stephani",
    ] {
        let registry =
            build_effective_registry(&r.root, &SourceId::parse(target).unwrap()).unwrap();
        let ids = table.ids_for(&registry).unwrap();
        let out = r.compile(target, &ids, &target.replace('/', "_"));
        assert_eq!(
            out.lits.keys().map(String::as_str).collect::<Vec<_>>(),
            ["en_EN", "fr_FR", "la"],
            "{target}"
        );
        assert_kald_covered_by_lits(&out, &invert(&ids));
        for bytes in out.lits.values() {
            assert_eq!(parse_lits(bytes).compat_id, out.checksum, "{target}");
        }
    }
}
