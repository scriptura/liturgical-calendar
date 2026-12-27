//! Identités fériales et libellés AOT (ADR-014), sur le corpus romain réel.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::lits_provider::LitsProvider;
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
        "die_xvii_decembris",
        "Die XVII decembris",
        "17 décembre",
        "December 17",
    ),
    (
        "die_xxiv_decembris",
        "Die XXIV decembris",
        "24 décembre",
        "December 24",
    ),
    (
        "die_v_infra_octavam_nativitatis",
        "Die V infra Octavam Nativitatis Domini",
        "5ème jour dans l'octave de Noël",
        "Fifth Day within the Octave of the Nativity of the Lord",
    ),
    (
        "die_ii_ianuarii",
        "Die II ianuarii ante Epiphaniam",
        "2 janvier",
        "January 2",
    ),
    (
        "feria_ii_post_epiphaniam",
        "Feria II post Epiphaniam",
        "Lundi après l'Épiphanie",
        "Monday after Epiphany",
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
        "feria_iv_hebdomadae_iii_paschae",
        "Feria IV Hebdomadæ III Paschæ",
        "Mercredi de la 3ème semaine de Pâques",
        "Wednesday of the Third Week of Easter",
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
    assert_eq!(catalogue.len(), 313);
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
fn labels_are_complete_and_the_calendar_is_untouched() {
    let root = rite("end_to_end");
    let with = build(&root, "generale");
    remove_feriae(&root);
    let without = build(&root, "generale");

    // Le calendrier journalier est identique à l'octet près.
    assert_eq!(with.kald, without.kald);
    for (slug, id) in &without.ids {
        assert_eq!(with.ids[slug], *id, "{slug}");
    }
    assert_eq!(with.ids.len(), without.ids.len() + 313);

    for (slug, la, fr, en) in EXPECTED {
        for year in [1969, 2026, 2399] {
            assert_eq!(label(&with, "la", slug, year), la);
            assert_eq!(label(&with, "fr_FR", slug, year), fr);
            assert_eq!(label(&with, "en_EN", slug, year), en);
        }
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn days_before_epiphany_follow_the_effective_date_of_the_target() {
    let root = rite("epiphany");
    // Épiphanie au 6 janvier : seuls les 2 à 5 janvier peuvent la précéder.
    // Épiphanie dominicale (jusqu'au 8 janvier) : jusqu'au 7.
    for (target, last) in [("generale", 5), ("dioecesana/sancti_stephani", 7)] {
        let built = build(&root, target);
        let provider = LitsProvider::new(&built.lits["la"]).unwrap();
        for (day, roman) in (2..=7).zip(["ii", "iii", "iv", "v", "vi", "vii"]) {
            let id = built.ids[&format!("die_{roman}_ianuarii")];
            let present = provider.get(id, 2026).unwrap().is_some();
            assert_eq!(present, day <= last, "{target} {day}");
        }
    }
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
        root.join("generale/temporale/die_ii_ianuarii.yaml"),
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
        "  paschale: { slug: \"{weekday}\", weekdays: [monday] }",
        // Dimension répétée.
        "  adventus_17_24: { slug: \"d_{day}\", days: [17, 17] }",
        // Modèle de slug ambigu.
        "  per_annum: { slug: \"{weekday}\", weeks: [1, 2], weekdays: [monday] }",
        // Combinaison sans occurrence possible.
        "  adventus: { slug: \"{weekday}_{week}\", weeks: [3], weekdays: [saturday] }",
        // Borne de saison : clé inconnue.
        "  adventus_17_24: { slug: \"d_{day}\", days: [17], from: 1217 }",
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
        ("{day} janvier", "janvier"),
        ("{day} janvier", "{day} {week} janvier"),
        ("{day} janvier", "{day janvier"),
    ] {
        assert!(french.contains(from), "{from}");
        let broken = french.replacen(from, to, 1);
        assert!(
            expand_lexicon(&broken, "test", &catalogue).is_err(),
            "{from} -> {to}"
        );
    }
}
