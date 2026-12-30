//! Identités fériales et libellés AOT (ADR-014), sur le corpus romain réel.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::entry::TimelineEntry;
use liturgical_calendar_core::ffi;
use liturgical_calendar_core::lits_provider::LitsProvider;
use liturgical_calendar_core::types::LiturgicalPeriod;
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::error::ForgeError;
use liturgical_calendar_forge::feriae::{FeriaCatalogue, expand_lexicon, parse_catalogue};
use liturgical_calendar_forge::lock::FeastRegistryLock;
use liturgical_calendar_forge::{
    YearRange, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");
const LANGS: [&str; 3] = ["la", "fr_FR", "en_EN"];

fn corpus() -> PathBuf {
    Path::new(MANIFEST).join("../../corpus/romanus")
}

fn declaration(relative: &str) -> String {
    fs::read_to_string(corpus().join("generale").join(relative)).unwrap()
}

fn catalogue() -> FeriaCatalogue {
    parse_catalogue(&declaration("feriae/feriae.yaml")).unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let target = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).unwrap();
        }
    }
}

/// Copie jetable du rite réel, avec son lock.
fn rite(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("feriae_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    copy_tree(&corpus(), &root);
    root
}

fn remove_feriae(root: &Path) {
    fs::remove_dir_all(root.join("generale/feriae")).unwrap();
    for lang in LANGS {
        fs::remove_dir_all(root.join(format!("generale/i18n/{lang}/feriae"))).unwrap();
    }
}

struct Built {
    ids: BTreeMap<String, u16>,
    kald: Vec<u8>,
    lits: BTreeMap<&'static str, Vec<u8>>,
}

fn build(root: &Path, target: &str) -> Built {
    let target = SourceId::parse(target).unwrap();
    let table = sync_feast_registry_lock(root, &root.join("feast_registry.lock")).unwrap();
    let registry = build_effective_registry(root, &target).unwrap();
    let ids = table.ids_for(&registry).unwrap();
    let out = root.join("out");
    fs::create_dir_all(&out).unwrap();
    let kald = out.join("t.kald");
    compile_effective_with_i18n(
        root,
        "romanus",
        &target,
        &ids,
        &kald,
        1,
        &out,
        YearRange::DEFAULT,
    )
    .unwrap();
    Built {
        ids,
        kald: fs::read(&kald).unwrap(),
        lits: ["la", "fr_FR", "en_EN"]
            .map(|l| (l, fs::read(out.join(format!("{l}.lits"))).unwrap()))
            .into(),
    }
}

fn label(built: &Built, lang: &str, slug: &str, year: u16) -> String {
    let provider = LitsProvider::new(&built.lits[lang]).unwrap();
    let entry = provider.get(built.ids[slug], year).unwrap().unwrap();
    entry.label.to_string()
}

fn annotation(built: &Built, lang: &str, slug: &str) -> Option<String> {
    let provider = LitsProvider::new(&built.lits[lang]).unwrap();
    let entry = provider.get(built.ids[slug], 2026).unwrap().unwrap();
    entry.annotation.map(str::to_owned)
}

/// (slug, latin, français, anglais)
const EXPECTED: [(&str, &str, &str, &str); 12] = [
    (
        "feria_iii_hebdomadae_xii_per_annum",
        "Feria III Hebdomadæ XII per annum",
        "Mardi de la 12ème semaine du Temps ordinaire",
        "Tuesday of the Twelfth Week in Ordinary Time",
    ),
    (
        "sabbato_hebdomadae_xxxiv_per_annum",
        "Sabbato Hebdomadæ XXXIV per annum",
        "Samedi de la 34ème semaine du Temps ordinaire",
        "Saturday of the Thirty-Fourth Week in Ordinary Time",
    ),
    (
        "feria_ii_hebdomadae_i_adventus",
        "Feria II Hebdomadæ I Adventus",
        "Lundi de la 1ère semaine de l'Avent",
        "Monday of the First Week of Advent",
    ),
    (
        "feria_ii_hebdomadae_iii_adventus",
        "Feria II Hebdomadæ III Adventus",
        "Lundi de la 3ème semaine de l'Avent",
        "Monday of the Third Week of Advent",
    ),
    (
        "feria_ii_hebdomadae_iii_adventus_17_24",
        "Feria II Hebdomadæ III Adventus",
        "Lundi de la 3ème semaine de l'Avent",
        "Monday of the Third Week of Advent",
    ),
    (
        "sabbato_hebdomadae_iv_adventus_17_24",
        "Sabbato Hebdomadæ IV Adventus",
        "Samedi de la 4ème semaine de l'Avent",
        "Saturday of the Fourth Week of Advent",
    ),
    (
        "die_v_infra_octavam_nativitatis",
        "De V die infra octavam Nativitatis",
        "5ème jour dans l'octave de Noël",
        "Fifth Day within the Octave of the Nativity of the Lord",
    ),
    (
        "sabbato_temporis_nativitatis_ante_epiphaniam",
        "Sabbato temporis Nativitatis",
        "Samedi du temps de Noël",
        "Saturday of Christmas Time",
    ),
    (
        "feria_ii_temporis_nativitatis_post_epiphaniam",
        "Feria II temporis Nativitatis",
        "Lundi du temps de Noël",
        "Monday of Christmas Time",
    ),
    (
        "feria_v_post_cineres",
        "Feria V post Cineres",
        "Jeudi après les Cendres",
        "Thursday after Ash Wednesday",
    ),
    (
        "feria_ii_hebdomadae_i_quadragesimae",
        "Feria II Hebdomadæ I Quadragesimæ",
        "Lundi de la 1ère semaine de Carême",
        "Monday of the First Week of Lent",
    ),
    (
        "sabbato_hebdomadae_vii_paschae",
        "Sabbato Hebdomadæ VII Paschæ",
        "Samedi de la 7ème semaine de Pâques",
        "Saturday of the Seventh Week of Easter",
    ),
];

#[test]
fn catalogue_is_reserved_in_the_committed_lock() {
    let catalogue = catalogue();
    assert_eq!(catalogue.len(), 317);
    let root = rite("lock");
    let path = root.join("feast_registry.lock");
    let committed = fs::read(&path).unwrap();
    let table = sync_feast_registry_lock(&root, &path).unwrap();
    // Le lock versionné est à jour : la synchronisation ne le modifie pas.
    assert_eq!(fs::read(&path).unwrap(), committed);
    for slug in catalogue.slugs() {
        assert!(table.get(slug).is_some(), "{slug}");
    }
    assert!(
        FeastRegistryLock::load(&path)
            .unwrap()
            .tombstones
            .is_empty()
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn labels_are_complete_and_projection_only_adds_principals() {
    let root = rite("end_to_end");
    let with = build(&root, "generale");
    remove_feriae(&root);
    let without = build(&root, "generale");

    // La projection n'ajoute que des principales fériales : célébrations,
    // ordre, période et semaine sont inchangés.
    let ferial: BTreeSet<u16> = catalogue().slugs().map(|s| with.ids[s]).collect();
    let mut added = 0usize;
    for year in 1969..=2399 {
        for doy in 0..=365 {
            let (a, b) = (entry(&with, year, doy), entry(&without, year, doy));
            assert_eq!(a.liturgical_period(), b.liturgical_period(), "{year}/{doy}");
            assert_eq!(a.liturgical_week, b.liturgical_week, "{year}/{doy}");
            let mut projected = celebrations(&with, &a);
            if projected.first().is_some_and(|id| ferial.contains(id)) {
                projected.remove(0);
                added += 1;
            }
            assert_eq!(projected, celebrations(&without, &b), "{year}/{doy}");
        }
    }
    assert!(added > 0);
    for (slug, id) in &without.ids {
        assert_eq!(with.ids[slug], *id, "{slug}");
    }
    assert_eq!(with.ids.len(), without.ids.len() + 317);

    for (slug, la, fr, en) in EXPECTED {
        for year in [1969, 2026, 2399] {
            assert_eq!(label(&with, "la", slug, year), la);
            assert_eq!(label(&with, "fr_FR", slug, year), fr);
            assert_eq!(label(&with, "en_EN", slug, year), en);
        }
    }
    fs::remove_dir_all(root).unwrap();
}

/// Annotations par famille : (slug, latin, français, anglais).
#[test]
fn christmas_families_are_told_apart_by_their_annotation() {
    let root = rite("annotations");
    let built = build(&root, "generale");
    for (slug, la, fr, en) in [
        (
            "feria_ii_temporis_nativitatis_ante_epiphaniam",
            "Ante Epiphaniam",
            "Avant l'Épiphanie",
            "Before Epiphany",
        ),
        (
            "feria_ii_temporis_nativitatis_post_epiphaniam",
            "Post Epiphaniam",
            "Après l'Épiphanie",
            "After Epiphany",
        ),
    ] {
        for (lang, expected) in [("la", la), ("fr_FR", fr), ("en_EN", en)] {
            assert_eq!(
                annotation(&built, lang, slug).as_deref(),
                Some(expected),
                "{lang} {slug}"
            );
        }
    }
    assert_eq!(
        annotation(&built, "la", "feria_ii_hebdomadae_i_adventus"),
        None
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn every_label_is_explicit_and_complete() {
    let root = rite("labels");
    let built = build(&root, "generale");
    for slug in catalogue().slugs() {
        for lang in LANGS {
            let text = label(&built, lang, slug, 2026);
            assert!(!text.contains(['{', '}']), "{slug} : {text}");
            assert!(!text.contains("De Ea") && !text.contains("De Eo"), "{text}");
        }
    }
    for lang in LANGS {
        let lexicon = declaration(&format!("i18n/{lang}/feriae/feriae.yaml"));
        assert!(!lexicon.contains("day_ordinal"), "{lang}");
    }
    fs::remove_dir_all(root).unwrap();
}

/// Jour de la semaine (0 = dimanche), calendrier grégorien.
fn weekday(year: u16, month: u16, day: u16) -> usize {
    const SHIFT: [u16; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = year - u16::from(month < 3);
    usize::from((y + y / 4 - y / 100 + y / 400 + SHIFT[usize::from(month) - 1] + day) % 7)
}

const WEEKDAY_SLUGS: [&str; 7] = [
    "",
    "feria_ii",
    "feria_iii",
    "feria_iv",
    "feria_v",
    "feria_vi",
    "sabbato",
];

fn entry(built: &Built, year: u16, doy: u16) -> TimelineEntry {
    let mut e = TimelineEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc =
        unsafe { ffi::kal_read_entry(built.kald.as_ptr(), built.kald.len(), year, doy, &mut e) };
    assert_eq!(rc, 0, "{year}/{doy}");
    e
}

fn primary_id(built: &Built, year: u16, doy: u16) -> u16 {
    let e = entry(built, year, doy);
    let mut f = liturgical_calendar_core::entry::FeastEntry::zeroed();
    if e.primary_index == 0 {
        return 0;
    }
    // SAFETY : idem.
    let rc = unsafe {
        ffi::kal_read_feast(
            built.kald.as_ptr(),
            built.kald.len(),
            e.primary_index,
            &mut f,
        )
    };
    assert_eq!(rc, 0);
    f.feast_id
}

/// FeastID de la principale puis des secondaires, dans l'ordre du `.kald`.
fn celebrations(built: &Built, e: &TimelineEntry) -> Vec<u16> {
    if e.primary_index == 0 {
        return Vec::new();
    }
    let mut indices = vec![e.primary_index];
    if e.secondary_count > 0 {
        let mut secondaries = vec![0u16; usize::from(e.secondary_count)];
        // SAFETY : `secondaries` a exactement `secondary_count` éléments.
        let rc = unsafe {
            ffi::kal_read_secondary(
                built.kald.as_ptr(),
                built.kald.len(),
                e.secondary_offset,
                e.secondary_count,
                secondaries.as_mut_ptr(),
                e.secondary_count,
            )
        };
        assert_eq!(rc, 0);
        indices.extend(secondaries);
    }
    indices
        .into_iter()
        .map(|index| {
            let mut f = liturgical_calendar_core::entry::FeastEntry::zeroed();
            // SAFETY : tampon et sortie valides pour la durée de l'appel.
            let rc = unsafe {
                ffi::kal_read_feast(built.kald.as_ptr(), built.kald.len(), index, &mut f)
            };
            assert_eq!(rc, 0);
            f.feast_id
        })
        .collect()
}

/// Le domaine déclaré couvre exactement les jours lus dans le calendrier
/// compilé ; aucune identité ne sert deux fois la même année. Épiphanie fixe
/// (`generale`) puis dominicale (`sancti_stephani`).
#[test]
fn christmas_weekdays_cover_the_calendar_until_baptism() {
    let root = rite("christmas");
    for target in ["generale", "dioecesana/sancti_stephani"] {
        let built = build(&root, target);
        let epiphany = built.ids["in_epiphania_domini"];
        let baptism = built.ids["in_baptismate_domini"];
        let mut seen = BTreeSet::new();
        for year in 1969..=2399 {
            let mut side = "ante";
            let mut used = BTreeSet::new();
            // DOY 1 = 2 janvier.
            for doy in 1.. {
                let id = primary_id(&built, year, doy);
                if id == baptism {
                    break;
                }
                let period = entry(&built, year, doy).liturgical_period().unwrap();
                assert_eq!(period, LiturgicalPeriod::TempusNativitatis, "{year}/{doy}");
                if id == epiphany {
                    side = "post";
                    continue;
                }
                let day = weekday(year, 1, doy + 1);
                if day == 0 {
                    continue;
                }
                let slug = format!(
                    "{}_temporis_nativitatis_{side}_epiphaniam",
                    WEEKDAY_SLUGS[day]
                );
                assert!(built.ids.contains_key(&slug), "{slug}");
                assert!(used.insert(slug.clone()), "{target} {year} {slug}");
                seen.insert(slug);
            }
        }
        assert_eq!(seen.len(), 12, "{target}");
    }
    fs::remove_dir_all(root).unwrap();
}

/// Les féries du 17 au 24 décembre, lues dans le calendrier compilé, occupent
/// exactement les douze identités `adventus_17_24`.
#[test]
fn late_advent_domain_is_exact() {
    const DECEMBER_17: u16 = 351;
    let root = rite("advent");
    let built = build(&root, "generale");
    let mut seen = BTreeSet::new();
    for year in 1969..=2399 {
        for (doy, day) in (DECEMBER_17..).zip(17..=24) {
            let weekday = weekday(year, 12, day);
            if weekday == 0 {
                continue;
            }
            let week =
                ["", "i", "ii", "iii", "iv"][usize::from(entry(&built, year, doy).liturgical_week)];
            seen.insert(format!(
                "{}_hebdomadae_{week}_adventus_17_24",
                WEEKDAY_SLUGS[weekday]
            ));
        }
    }
    let declared: BTreeSet<String> = catalogue()
        .slugs()
        .filter(|s| s.ends_with("_adventus_17_24"))
        .map(str::to_owned)
        .collect();
    assert_eq!(declared.len(), 12);
    assert_eq!(seen, declared);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ids_do_not_depend_on_the_order_of_targets() {
    let targets = ["generale", "dioecesana/sancti_stephani"];
    let ids = |name: &str, order: [usize; 2]| {
        let root = rite(name);
        fs::remove_file(root.join("feast_registry.lock")).unwrap();
        for i in order {
            build(&root, targets[i]);
        }
        let lock = fs::read(root.join("feast_registry.lock")).unwrap();
        fs::remove_dir_all(root).unwrap();
        lock
    };
    assert_eq!(ids("order_a", [0, 1]), ids("order_b", [1, 0]));
}

#[test]
fn missing_locale_template_falls_back_to_latin() {
    let root = rite("fallback");
    let path = root.join("generale/i18n/fr_FR/feriae/feriae.yaml");
    let text = fs::read_to_string(&path).unwrap();
    let text: String = text
        .lines()
        .filter(|l| !l.contains("post_cineres:"))
        .map(|l| format!("{l}\n"))
        .collect();
    fs::write(&path, text).unwrap();
    let built = build(&root, "generale");
    assert_eq!(
        label(&built, "fr_FR", "feria_v_post_cineres", 2026),
        "Feria V post Cineres"
    );
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn missing_latin_is_an_error() {
    let root = rite("no_latin");
    fs::remove_file(root.join("generale/i18n/la/feriae/feriae.yaml")).unwrap();
    let target = SourceId::generale();
    let table = sync_feast_registry_lock(&root, &root.join("feast_registry.lock")).unwrap();
    let registry = build_effective_registry(&root, &target).unwrap();
    let result = compile_effective_with_i18n(
        &root,
        "romanus",
        &target,
        &table.ids_for(&registry).unwrap(),
        &root.join("t.kald"),
        1,
        &root,
        YearRange::DEFAULT,
    );
    assert!(format!("{result:?}").contains("I18nNoLatinLabel"));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn celebration_file_cannot_reuse_a_ferial_slug() {
    let root = rite("collision");
    fs::write(
        root.join("generale/temporale/feria_v_post_cineres.yaml"),
        "version: 1\nhistory:\n  - from: 1969\n",
    )
    .unwrap();
    let result = sync_feast_registry_lock(&root, &root.join("feast_registry.lock"));
    assert!(matches!(result, Err(ForgeError::InvalidFeriae { .. })));
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn invalid_declarations_are_rejected() {
    let head = "version: 1\nweekday_slugs: { saturday: sabbato, monday: feria_ii }\nfamilies:\n";
    for families in [
        // Semaine hors domaine.
        "  quadragesima: { slug: \"{weekday}_{week}\", weeks: [6], weekdays: [monday] }",
        // Dimension non admise, puis manquante.
        "  post_cineres: { slug: \"{weekday}\", weeks: [1], weekdays: [saturday] }",
        // Semaine 2 : jamais entre le 17 et le 24 décembre.
        "  adventus_17_24: { slug: \"{weekday}_{week}\", weeks: [2], weekdays: [monday] }",
        "  paschale: { slug: \"{weekday}\", weekdays: [monday] }",
        // Dimension répétée.
        "  nativitas_octava: { slug: \"d_{day}\", days: [5, 5] }",
        // Modèle de slug ambigu.
        "  per_annum: { slug: \"{weekday}\", weeks: [1, 2], weekdays: [monday] }",
        // Combinaison sans occurrence possible.
        "  adventus: { slug: \"{weekday}_{week}\", weeks: [3], weekdays: [saturday] }",
        // Borne de saison : clé inconnue.
        "  nativitas_octava: { slug: \"d_{day}\", days: [5], from: 1225 }",
        // Famille inconnue.
        "  sacrum_triduum: { slug: \"x\" }",
    ] {
        assert!(
            parse_catalogue(&format!("{head}{families}\n")).is_err(),
            "{families}"
        );
    }
}

#[test]
fn incomplete_or_incoherent_lexicon_is_rejected() {
    let catalogue = catalogue();
    let french = declaration("i18n/fr_FR/feriae/feriae.yaml");
    for (from, to) in [
        ("  12: \"12ème\"\n", ""),
        ("  monday: \"Lundi\"\n", ""),
        ("{weekday} après les Cendres", "après les Cendres"),
        ("{weekday} après les Cendres", "{weekday} {ordinal} après"),
        ("{weekday} après les Cendres", "{weekday après les Cendres"),
        ("{ordinal} jour", "{day_ordinal} jour"),
        ("annotations:\n", "annotations:\n  paschale_typo: \"x\"\n"),
        ("  post_epiphaniam: \"{weekday} du temps de Noël\"\n", ""),
    ] {
        assert!(french.contains(from), "{from}");
        let broken = french.replacen(from, to, 1);
        assert!(
            expand_lexicon(&broken, "test", &catalogue).is_err(),
            "{from} -> {to}"
        );
    }
}
