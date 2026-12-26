//! Plage de compilation (ADR-018) : bornes, historiques, année de garde,
//! registres, i18n et nommage. Le CLI est exercé sur un corpus synthétique.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

use liturgical_calendar_core::{
    KAL_ENGINE_OK,
    entry::{FeastEntry, TimelineEntry},
    kal_read_entry, kal_read_feast, kal_read_secondary,
    lits_provider::LitsProvider,
};
use liturgical_calendar_forge::{artifacts, lock::FeastRegistryLock};

mod common;

struct Sandbox {
    corpus: PathBuf,
    base: PathBuf,
}

/// Célébration à date fixe ; `from`/`to` vides = clés absentes.
struct Feast {
    slug: &'static str,
    month: u8,
    day: u8,
    from: &'static str,
    to: &'static str,
    precedence: u8,
    nature: &'static str,
}

const fn memoria(
    slug: &'static str,
    month: u8,
    day: u8,
    from: &'static str,
    to: &'static str,
) -> Feast {
    Feast {
        slug,
        month,
        day,
        from,
        to,
        precedence: 11,
        nature: "memoria",
    }
}

const fn solemnity(slug: &'static str, from: &'static str, to: &'static str) -> Feast {
    Feast {
        slug,
        month: 1,
        day: 1,
        from,
        to,
        precedence: 3,
        nature: "sollemnitas",
    }
}

const HISTORIES: [Feast; 7] = [
    memoria("open_always", 5, 4, "", ""),
    memoria("from_1970", 5, 5, "1970", ""),
    memoria("closed_1980", 5, 6, "", "1980"),
    memoria("after_2400", 5, 7, "2400", "2500"),
    memoria("straddling", 5, 8, "1985", "1995"),
    memoria("explicit_to", 5, 9, "", "2030"),
    memoria("open_from_2450", 5, 10, "2450", ""),
];

impl Sandbox {
    fn new(name: &str, feasts: &[Feast]) -> Self {
        let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
            .join("year_range")
            .join(name);
        if base.exists() {
            fs::remove_dir_all(&base).unwrap();
        }
        let sb = Self {
            corpus: base.join("corpus"),
            base,
        };
        common::install_boundary_probe_feasts(&sb.corpus.join("romanus"));
        for f in feasts {
            let bound = |key: &str, v: &str| {
                if v.is_empty() {
                    String::new()
                } else {
                    format!("    {key}: {v}\n")
                }
            };
            sb.write(
                &format!("generale/sanctorale/{}.yaml", f.slug),
                &format!(
                    "version: 1\nclass: sanctus\nhistory:\n  - date: {{ month: {}, day: {} }}\n{}{}\
                     \x20   precedence: {}\n    nature: {}\n    color: albus\n",
                    f.month,
                    f.day,
                    bound("from", f.from),
                    bound("to", f.to),
                    f.precedence,
                    f.nature
                ),
            );
            sb.write(
                &format!("generale/i18n/la/{}.yaml", f.slug),
                &format!("version: 1\nhistory:\n  - label: \"{}\"\n", f.slug),
            );
        }
        let out = sb.forge(&["--reserve-variants"], "unused");
        assert!(out.status.success(), "{}", stderr(&out));
        sb
    }

    fn write(&self, relative: &str, content: &str) {
        let path = self.corpus.join("romanus").join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    fn forge(&self, args: &[&str], out: &str) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_kal-forge"));
        cmd.arg("--corpus").arg(&self.corpus);
        if !args.contains(&"--reserve-variants") {
            cmd.arg("--out").arg(self.base.join(out));
        }
        cmd.args(args).output().unwrap()
    }

    /// Compile `[from, to]` et relit le couple publié.
    fn build(&self, from: u16, to: u16) -> Built {
        let dir = format!("{from}_{to}");
        let out = self.forge(
            &[
                "--from-year",
                &from.to_string(),
                "--to-year",
                &to.to_string(),
            ],
            &dir,
        );
        assert!(out.status.success(), "{}", stderr(&out));
        let suffix = if (from, to) == (1969, 2399) {
            String::new()
        } else {
            format!("_{from}_{to}")
        };
        let read = |name: String| fs::read(self.base.join(&dir).join(name)).unwrap();
        Built {
            kald: read(format!("romanus_generale{suffix}.kald")),
            lits: read(format!("romanus_generale_la{suffix}.lits")),
        }
    }

    fn lock(&self) -> Vec<u8> {
        fs::read(self.corpus.join("romanus/feast_registry.lock")).unwrap()
    }

    fn id(&self, slug: &str) -> u16 {
        FeastRegistryLock::load(&self.corpus.join("romanus/feast_registry.lock"))
            .unwrap()
            .entries
            .iter()
            .find(|(s, _)| s.as_str() == slug)
            .map(|(_, id)| *id)
            .unwrap_or_else(|| panic!("{slug} absent du lock"))
    }

    fn names(&self, out: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.base.join(out))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

struct Built {
    kald: Vec<u8>,
    lits: Vec<u8>,
}

/// Un emplacement, indices remplacés par leur contenu : comparable entre deux
/// artefacts dont les tables internes diffèrent.
#[derive(Debug, PartialEq, Eq)]
struct Slot {
    celebrations: Vec<(u16, u16)>,
    occurrence: u8,
    week: u8,
}

impl Built {
    /// `(epoch, range, entry_count)`.
    fn header(&self) -> (u16, u16, u32) {
        let h = artifacts::validate_kald(&self.kald).unwrap();
        (h.epoch, h.range, h.entry_count)
    }

    fn slot(&self, year: u16, doy: u16) -> Slot {
        let (ptr, len) = (self.kald.as_ptr(), self.kald.len());
        let mut e = TimelineEntry::zeroed();
        // SAFETY : tampon valide sur `len` octets, sorties inscriptibles.
        let rc = unsafe { kal_read_entry(ptr, len, year, doy, &mut e) };
        assert_eq!(rc, KAL_ENGINE_OK, "{year}/{doy}");
        let mut indices = Vec::new();
        if !e.is_padding() {
            indices.push(e.primary_index);
        }
        if e.secondary_count > 0 {
            let mut secondary = [0u16; u8::MAX as usize];
            // SAFETY : `secondary` offre `u8::MAX` cases.
            let rc = unsafe {
                kal_read_secondary(
                    ptr,
                    len,
                    e.secondary_offset,
                    e.secondary_count,
                    secondary.as_mut_ptr(),
                    u8::MAX,
                )
            };
            assert_eq!(rc, KAL_ENGINE_OK);
            indices.extend_from_slice(&secondary[..usize::from(e.secondary_count)]);
        }
        let celebrations = indices
            .into_iter()
            .map(|index| {
                let mut f = FeastEntry::zeroed();
                // SAFETY : idem.
                assert_eq!(
                    unsafe { kal_read_feast(ptr, len, index, &mut f) },
                    KAL_ENGINE_OK
                );
                (f.feast_id, f.flags)
            })
            .collect();
        Slot {
            celebrations,
            occurrence: e.occurrence_flags,
            week: e.liturgical_week,
        }
    }

    /// Années de `years` où `id` figure au calendrier.
    fn years_of(&self, id: u16, years: &[u16]) -> Vec<u16> {
        years
            .iter()
            .copied()
            .filter(|&y| (0..366).any(|d| self.slot(y, d).celebrations.iter().any(|c| c.0 == id)))
            .collect()
    }

    fn has_label(&self, id: u16, year: u16) -> bool {
        LitsProvider::new(&self.lits)
            .unwrap()
            .get(id, year)
            .unwrap()
            .is_some()
    }

    fn assert_paired(&self) {
        let h = artifacts::validate_kald(&self.kald).unwrap();
        assert_eq!(
            artifacts::validate_lits(&self.lits).unwrap(),
            artifacts::compat_id_of(&h)
        );
    }
}

#[test]
fn artifact_names_follow_the_effective_range() {
    let sb = Sandbox::new("names", &HISTORIES);
    let cases: [(&str, &[&str], &str); 7] = [
        ("none", &[], ""),
        (
            "explicit",
            &["--from-year", "1969", "--to-year", "2399"],
            "",
        ),
        ("from", &["--from-year", "1990"], "_1990_2399"),
        ("to", &["--to-year", "2030"], "_1969_2030"),
        (
            "both",
            &["--from-year", "1990", "--to-year", "2030"],
            "_1990_2030",
        ),
        ("beyond", &["--to-year", "2500"], "_1969_2500"),
        (
            "far",
            &["--from-year", "2200", "--to-year", "2600"],
            "_2200_2600",
        ),
    ];
    for (dir, args, suffix) in cases {
        let out = sb.forge(args, dir);
        assert!(out.status.success(), "{}", stderr(&out));
        assert_eq!(
            sb.names(dir),
            [
                format!("romanus_generale{suffix}.kald"),
                format!("romanus_generale_la{suffix}.lits")
            ],
            "{dir}"
        );
    }
    // Deux plages dans le même répertoire : aucun écrasement ni refus.
    for args in [&[][..], &["--to-year", "2030"], &[]] {
        let out = sb.forge(args, "shared");
        assert!(out.status.success(), "{}", stderr(&out));
    }
    assert_eq!(sb.names("shared").len(), 4);
    let out = sb.forge(&["--to-year", "2030", "--emit", "lits"], "shared");
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn invalid_ranges_are_usage_errors() {
    let sb = Sandbox::new("errors", &HISTORIES);
    for (args, needle) in [
        (&["--from-year", "1968"][..], "antérieure à la limite 1969"),
        (&["--to-year", "10000"], "postérieure à la limite 9999"),
        (&["--to-year", "65535"], "postérieure à la limite 9999"),
        (&["--to-year", "65536"], "--to-year"),
        (
            &["--from-year", "2000", "--to-year", "1999"],
            "antérieure à l'année de début",
        ),
        (&["--from-year", "2400"], "antérieure à l'année de début"),
    ] {
        let out = sb.forge(args, "refused");
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(stderr(&out).contains(needle), "{}", stderr(&out));
        assert!(!sb.base.join("refused").exists());
    }
}

#[test]
fn last_supported_year_compiles() {
    let sb = Sandbox::new("frontier", &[solemnity("new_year", "", "")]);
    let built = sb.build(9999, 9999);
    assert_eq!(built.header(), (9999, 1, 366));
    assert_eq!(built.slot(9999, 365).occurrence & 3, 1);
}

#[test]
fn last_december_31_equals_the_slice_of_a_wider_compilation() {
    // Le 1er janvier est la solennité installée par `install_boundary_probe_feasts`,
    // identique à celle que la sonde de bord lit dans le registre.
    let sb = Sandbox::new("last_eve", &[]);
    let narrow = sb.build(1990, 2030);
    let wide = sb.build(1990, 2031);
    assert_eq!(narrow.slot(2030, 365), wide.slot(2030, 365));
    assert_eq!(narrow.slot(2030, 365).occurrence & 3, 1);
}

#[test]
fn sub_range_equals_the_slice_of_a_wider_compilation() {
    let mut feasts: Vec<Feast> = HISTORIES.into_iter().collect();
    feasts.push(solemnity("new_year", "", ""));
    let sb = Sandbox::new("slice", &feasts);
    let narrow = sb.build(1990, 2030);
    let wide = sb.build(1969, 2500);
    narrow.assert_paired();
    wide.assert_paired();
    assert_eq!(wide.header(), (1969, 532, 532 * 366));
    for year in 1990..=2030u16 {
        for doy in 0..366 {
            assert_eq!(narrow.slot(year, doy), wide.slot(year, doy), "{year}/{doy}");
        }
    }
    let (a, b) = (
        LitsProvider::new(&narrow.lits).unwrap(),
        LitsProvider::new(&wide.lits).unwrap(),
    );
    for feast in &feasts {
        let id = sb.id(feast.slug);
        for year in 1990..=2030u16 {
            let label = |p: &LitsProvider<'_>| p.get(id, year).unwrap().map(|e| e.label.to_owned());
            assert_eq!(label(&a), label(&b), "{} {year}", feast.slug);
        }
    }
}

#[test]
fn histories_are_intersected_with_the_compiled_range() {
    let sb = Sandbox::new("histories", &HISTORIES);
    let probe: &[u16] = &[1990, 1995, 1996, 2030];
    let narrow = sb.build(1990, 2030);
    let present = |slug: &str| narrow.years_of(sb.id(slug), probe);
    assert_eq!(present("open_always"), probe);
    assert_eq!(present("from_1970"), probe);
    assert!(present("closed_1980").is_empty());
    assert!(present("after_2400").is_empty());
    assert!(present("open_from_2450").is_empty());
    assert_eq!(present("straddling"), [1990, 1995]);
    assert_eq!(present("explicit_to"), probe);
    for slug in ["closed_1980", "after_2400", "open_from_2450"] {
        assert!(!narrow.has_label(sb.id(slug), 2000), "{slug}");
    }
    // `from` déclaré avant la plage : libellé borné à la plage, pas au-delà.
    assert!(narrow.has_label(sb.id("from_1970"), 1990));
    assert!(!narrow.has_label(sb.id("from_1970"), 1989));

    // `to` ouvert suit la borne terminale ; `to` explicite reste.
    let wide = sb.build(1969, 2600);
    let present = |slug: &str, years: &[u16]| wide.years_of(sb.id(slug), years);
    assert_eq!(
        present("open_always", &[2399, 2400, 2600]),
        [2399, 2400, 2600]
    );
    assert_eq!(present("from_1970", &[1969, 1970, 2600]), [1970, 2600]);
    assert_eq!(
        present("after_2400", &[2399, 2400, 2500, 2501]),
        [2400, 2500]
    );
    assert_eq!(present("open_from_2450", &[2449, 2450, 2600]), [2450, 2600]);
    assert_eq!(present("explicit_to", &[2030, 2031]), [2030]);
}

#[test]
fn registries_do_not_depend_on_the_compiled_range() {
    let sb = Sandbox::new("registries", &HISTORIES);
    let variants = || fs::read(sb.corpus.join("romanus/variant_registry.lock")).unwrap();
    let reserved = variants();
    sb.build(1990, 2030);
    let first = sb.lock();
    let ids: BTreeSet<u16> = HISTORIES.iter().map(|f| sb.id(f.slug)).collect();
    assert_eq!(ids.len(), HISTORIES.len());
    for (from, to) in [(1969, 2399), (2400, 2500), (2200, 2600), (1975, 1976)] {
        sb.build(from, to);
        let same: BTreeSet<u16> = HISTORIES.iter().map(|f| sb.id(f.slug)).collect();
        assert_eq!(same, ids);
    }
    // Seuls des champs de date de génération pourraient différer.
    assert_eq!(sb.lock(), first);
    assert_eq!(variants(), reserved);
}

#[test]
fn i18n_outside_the_range_is_not_orphan_but_unknown_slugs_are() {
    let sb = Sandbox::new("orphans", &HISTORIES);
    // `after_2400` et `closed_1980` ont des libellés et aucune présence ici.
    sb.build(1990, 2030).assert_paired();
    sb.write(
        "generale/i18n/la/unknown_slug.yaml",
        "version: 1\nhistory:\n  - label: \"X\"\n",
    );
    let out = sb.forge(&["--from-year", "1990", "--to-year", "2030"], "orphan");
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("I18nOrphanSlug") || stderr(&out).contains("unknown_slug"));
}

#[test]
fn composition_periods_beyond_the_default_range_are_accepted() {
    let sb = Sandbox::new("composition", &HISTORIES);
    sb.write(
        "conferentiarum/c/composition.yaml",
        "version: 1\nhistory:\n  - from: 2450\n",
    );
    sb.write(
        "conferentiarum/c/sanctorale/local.yaml",
        "version: 1\nclass: sanctus\nhistory:\n  - date: { month: 6, day: 3 }\n\
         \x20   precedence: 11\n    nature: memoria\n    color: albus\n",
    );
    sb.write(
        "conferentiarum/c/i18n/la/local.yaml",
        "version: 1\nhistory:\n  - label: \"Local\"\n",
    );
    assert!(sb.forge(&["--reserve-variants"], "unused").status.success());
    let compile = |args: &[&str], dir: &str| {
        let mut all = vec!["--target", "conferentiarum/c"];
        all.extend_from_slice(args);
        let out = sb.forge(&all, dir);
        assert!(out.status.success(), "{}", stderr(&out));
    };
    compile(&[], "default");
    compile(&["--to-year", "2460"], "wide");
    let wide = Built {
        kald: fs::read(sb.base.join("wide/romanus_conferentiarum_c_1969_2460.kald")).unwrap(),
        lits: Vec::new(),
    };
    assert_eq!(
        wide.years_of(sb.id("local"), &[2449, 2450, 2460]),
        [2450, 2460]
    );
}

#[test]
fn kal_read_follows_the_header_bounds() {
    let sb = Sandbox::new("reader", &HISTORIES);
    sb.build(2200, 2600);
    let kald = sb.base.join("2200_2600/romanus_generale_2200_2600.kald");
    for (year, ok) in [(2199, false), (2200, true), (2600, true), (2601, false)] {
        let out = Command::new(env!("CARGO_BIN_EXE_kal-read"))
            .args(["day", &format!("{year}-05-04"), "--kald"])
            .arg(&kald)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{year}: {}", stderr(&out));
    }
}

impl Sandbox {
    fn read(&self, args: &[&str], dir: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_kal-read"))
            .args(["day", "2000-05-04", "--artifacts"])
            .arg(self.base.join(dir))
            .args(args)
            .output()
            .unwrap()
    }

    /// Ajoute un propre diocésain vide et le réserve.
    fn add_source(&self, slug: &str) {
        self.write(
            &format!("dioecesana/{slug}/composition.yaml"),
            "version: 1\nhistory:\n  - from: 1969\n",
        );
        let out = self.forge(&["--reserve-variants"], "unused");
        assert!(out.status.success(), "{}", stderr(&out));
    }
}

#[test]
fn kal_read_opens_the_names_published_by_kal_forge() {
    let sb = Sandbox::new("read_names", &HISTORIES);
    let ranges: [&[&str]; 4] = [
        &[],
        &["--from-year", "1990"],
        &["--to-year", "2030"],
        &["--from-year", "1990", "--to-year", "2030"],
    ];
    for (i, range) in ranges.iter().enumerate() {
        // Un répertoire par plage : seul le nom attendu peut être ouvert.
        let dir = format!("r{i}");
        let out = sb.forge(range, &dir);
        assert!(out.status.success(), "{}", stderr(&out));
        let out = sb.read(range, &dir);
        assert!(out.status.success(), "{range:?}: {}", stderr(&out));
        let other = sb.read(ranges[(i + 1) % ranges.len()], &dir);
        assert_eq!(other.status.code(), Some(1), "{range:?}");
    }
    // La plage par défaut écrite en clair ne suffixe pas les noms.
    let explicit = ["--from-year", "1969", "--to-year", "2399"];
    let out = sb.read(&explicit, "r0");
    assert!(out.status.success(), "{}", stderr(&out));
}

#[test]
fn kal_read_range_errors_and_explicit_paths() {
    let sb = Sandbox::new("read_errors", &HISTORIES);
    for range in [
        &["--from-year", "1968"][..],
        &["--to-year", "10000"],
        &["--from-year", "2400"],
        &["--from-year", "2001", "--to-year", "2000"],
    ] {
        let out = sb.read(range, "none");
        assert_eq!(out.status.code(), Some(2), "{range:?}: {}", stderr(&out));
    }
    // --kald n'est jamais remplacé par une résolution conventionnelle.
    for range in [["--from-year", "1990"], ["--to-year", "2030"]] {
        let out = Command::new(env!("CARGO_BIN_EXE_kal-read"))
            .args(["day", "2000-05-04", "--kald", "absent.kald"])
            .args(range)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "{}", stderr(&out));
        assert!(stderr(&out).contains("--kald"), "{}", stderr(&out));
    }
}

#[test]
fn colliding_kald_names_are_never_overwritten() {
    let sb = Sandbox::new("collision", &HISTORIES);
    sb.add_source("x");
    sb.add_source("x_1990_2030");
    let default = ["-t", "dioecesana/x_1990_2030"];
    let ranged = [
        "-t",
        "dioecesana/x",
        "--from-year",
        "1990",
        "--to-year",
        "2030",
    ];
    let name = "romanus_dioecesana_x_1990_2030.kald";

    for (dir, first, second) in [
        ("a", &default[..], &ranged[..]),
        ("b", &ranged[..], &default[..]),
    ] {
        let out = sb.forge(first, dir);
        assert!(out.status.success(), "{}", stderr(&out));
        let files = sb.names(dir);
        let kald = fs::read(sb.base.join(dir).join(name)).unwrap();

        let out = sb.forge(second, dir);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        assert!(
            stderr(&out).contains("collision de noms"),
            "{}",
            stderr(&out)
        );
        assert_eq!(sb.names(dir), files, "aucun fichier ajouté");
        assert_eq!(fs::read(sb.base.join(dir).join(name)).unwrap(), kald);

        // Recompiler la même cible reste permis.
        let out = sb.forge(first, dir);
        assert!(out.status.success(), "{}", stderr(&out));
    }

    // Lecture : le fichier de l'autre cible est refusé par sa plage.
    let mut args = ranged[2..].to_vec();
    args.extend(["-t", "dioecesana/x", "--no-labels"]);
    let out = sb.read(&args, "a");
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("collision de noms"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn colliding_lits_names_are_never_overwritten() {
    let sb = Sandbox::new("collision_lits", &HISTORIES);
    sb.add_source("x");
    sb.add_source("x_y");
    // (x, langue « y_la ») et (x_y, langue « la ») portent le même nom.
    sb.write(
        "dioecesana/x/i18n/y_la/open_always.yaml",
        "version: 1\nhistory:\n  - label: \"autre\"\n",
    );
    let name = "romanus_dioecesana_x_y_la.lits";
    let out = sb.forge(&["-t", "dioecesana/x_y"], "a");
    assert!(out.status.success(), "{}", stderr(&out));
    let files = sb.names("a");
    let lits = fs::read(sb.base.join("a").join(name)).unwrap();

    let out = sb.forge(&["-t", "dioecesana/x"], "a");
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(
        stderr(&out).contains("collision de noms"),
        "{}",
        stderr(&out)
    );
    assert_eq!(sb.names("a"), files, "aucun fichier ajouté");
    assert_eq!(fs::read(sb.base.join("a").join(name)).unwrap(), lits);
}

#[test]
fn colliding_targets_of_one_invocation_publish_nothing() {
    let sb = Sandbox::new("collision_plan", &HISTORIES);
    sb.add_source("x");
    sb.add_source("x_y");
    sb.write(
        "dioecesana/x/i18n/y_la/open_always.yaml",
        "version: 1\nhistory:\n  - label: \"autre\"\n",
    );
    let args = [
        "-t",
        "generale",
        "-t",
        "dioecesana/x",
        "-t",
        "dioecesana/x_y",
    ];
    for emit in ["all", "lits"] {
        if emit == "lits" {
            // `.kald` compatibles en place : seuls les `.lits` se heurtent.
            for t in ["dioecesana/x", "dioecesana/x_y", "generale"] {
                let out = sb.forge(&["-t", t, "--emit", "kald"], emit);
                assert!(out.status.success(), "{}", stderr(&out));
            }
        } else {
            fs::create_dir_all(sb.base.join(emit)).unwrap();
        }
        let before = sb.names(emit);
        let mut all = args.to_vec();
        all.extend(["--emit", emit]);
        let out = sb.forge(&all, emit);
        assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
        assert!(stderr(&out).contains("est produit par"), "{}", stderr(&out));
        assert_eq!(sb.names(emit), before, "{emit}");
    }
    // Sans `.lits`, aucune destination commune.
    let mut all = args.to_vec();
    all.extend(["--emit", "kald"]);
    let out = sb.forge(&all, "kald");
    assert!(out.status.success(), "{}", stderr(&out));
}

/// Invariant du corpus réel sur lequel s'appuie la sonde de bord : tout
/// 1er janvier de chaque cible a la précédence 1 ; le corpus actuel n'y
/// déclare aucune messe de la veille.
#[test]
fn real_corpus_january_1_has_top_precedence_and_no_vigil_mass() {
    fn copy(from: &std::path::Path, to: &std::path::Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    let base = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("year_range/real_jan1");
    if base.exists() {
        fs::remove_dir_all(&base).unwrap();
    }
    let corpus = base.join("corpus");
    copy(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus"),
        &corpus,
    );
    let rite = corpus.join("romanus");
    let mut targets = vec!["generale".to_owned()];
    for category in ["conferentiarum", "dioecesana", "alia"] {
        for entry in fs::read_dir(rite.join(category)).into_iter().flatten() {
            let entry = entry.unwrap();
            if entry.path().is_dir() && !entry.path().join("DRAFT").exists() {
                let slug = entry.file_name().into_string().unwrap();
                targets.push(format!("{category}/{slug}"));
            }
        }
    }
    let sb = Sandbox { corpus, base };
    for (i, target) in targets.iter().enumerate() {
        let dir = format!("t{i}");
        let out = sb.forge(&["-t", target, "--emit", "kald"], &dir);
        assert!(out.status.success(), "{target}: {}", stderr(&out));
        let kald = fs::read(sb.base.join(&dir).join(&sb.names(&dir)[0])).unwrap();
        let built = Built {
            kald,
            lits: Vec::new(),
        };
        for year in 1969..=2399 {
            let mut entry = TimelineEntry::zeroed();
            let mut feast = FeastEntry::zeroed();
            // SAFETY : tampon valide, sorties inscriptibles.
            unsafe {
                let (ptr, len) = (built.kald.as_ptr(), built.kald.len());
                assert_eq!(kal_read_entry(ptr, len, year, 0, &mut entry), KAL_ENGINE_OK);
                assert_eq!(
                    kal_read_feast(ptr, len, entry.primary_index, &mut feast),
                    KAL_ENGINE_OK
                );
            }
            assert_eq!(feast.flags & 0x0F, 1, "{target} {year}");
            assert!(!feast.has_vigil_mass(), "{target} {year}");
        }
    }
}
