//! Identités fériales et libellés AOT (ADR-014).
//!
//! L'échantillon de `fixtures/feriae_sample` est superposé à une copie du
//! corpus romain réel ; le corpus versionné n'est pas modifié.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::lits_provider::LitsProvider;
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::error::ForgeError;
use liturgical_calendar_forge::feriae::{expand_lexicon, parse_catalogue};
use liturgical_calendar_forge::{
    YearRange, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

const MANIFEST: &str = env!("CARGO_MANIFEST_DIR");

fn sample(relative: &str) -> String {
    let path = Path::new(MANIFEST)
        .join("tests/fixtures/feriae_sample/generale")
        .join(relative);
    fs::read_to_string(path).unwrap()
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
    copy_tree(&Path::new(MANIFEST).join("../../corpus/romanus"), &root);
    root
}

fn install_sample(root: &Path) {
    copy_tree(
        &Path::new(MANIFEST).join("tests/fixtures/feriae_sample/generale"),
        &root.join("generale"),
    );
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
const EXPECTED: [(&str, &str, &str, &str); 9] = [
    (
        "feria_iii_hebdomadae_xii_per_annum",
        "Feria III Hebdomadæ XII per annum",
        "Mardi de la douzième semaine du Temps ordinaire",
        "Tuesday of the Twelfth Week in Ordinary Time",
    ),
    (
        "feria_ii_hebdomadae_i_adventus",
        "Feria II Hebdomadæ I Adventus",
        "Lundi de la première semaine de l'Avent",
        "Monday of the First Week of Advent",
    ),
    (
        "die_xvii_decembris",
        "Die 17 decembris",
        "17 décembre",
        "December 17",
    ),
    (
        "die_v_infra_octavam_nativitatis",
        "Die V infra Octavam Nativitatis Domini",
        "Cinquième jour dans l'octave de Noël",
        "Fifth Day within the Octave of the Nativity of the Lord",
    ),
    (
        "die_ii_ianuarii",
        "Die 2 ianuarii",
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
        "Lundi de la première semaine de Carême",
        "Monday of the First Week of Lent",
    ),
    (
        "feria_iv_hebdomadae_iii_paschae",
        "Feria IV Hebdomadæ III Paschæ",
        "Mercredi de la troisième semaine de Pâques",
        "Wednesday of the Third Week of Easter",
    ),
];

#[test]
fn sample_reserves_ids_and_labels_without_touching_the_calendar() {
    let root = rite("end_to_end");
    let before = build(&root, "generale");
    install_sample(&root);
    let after = build(&root, "generale");

    // Le calendrier journalier est identique à l'octet près.
    assert_eq!(before.kald, after.kald);
    // Les identifiants existants sont conservés.
    for (slug, id) in &before.ids {
        assert_eq!(after.ids[slug], *id, "{slug}");
    }
    assert_eq!(after.ids.len(), before.ids.len() + EXPECTED.len());

    for (slug, la, fr, en) in EXPECTED {
        for year in [1969, 2026, 2399] {
            assert_eq!(label(&after, "la", slug, year), la);
            assert_eq!(label(&after, "fr_FR", slug, year), fr);
            assert_eq!(label(&after, "en_EN", slug, year), en);
        }
        println!("{:>5} {slug}", after.ids[slug]);
    }
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn ids_do_not_depend_on_the_order_of_targets() {
    let targets = ["generale", "dioecesana/sancti_stephani"];
    let ids = |name: &str, order: [usize; 2]| {
        let root = rite(name);
        install_sample(&root);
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
    install_sample(&root);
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
    install_sample(&root);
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
    install_sample(&root);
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
fn expansion_is_the_declared_product() {
    let catalogue = parse_catalogue(&sample("feriae/feriae.yaml")).unwrap();
    let slugs: Vec<&str> = catalogue.slugs().collect();
    let mut expected: Vec<&str> = EXPECTED.iter().map(|e| e.0).collect();
    expected.sort_unstable();
    assert_eq!(slugs, expected);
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
        "  adventus_ultima: { slug: \"d_{day}\", days: [17, 17] }",
        // Modèle de slug ambigu.
        "  per_annum: { slug: \"{weekday}\", weeks: [1, 2], weekdays: [monday] }",
        // Combinaison sans occurrence possible.
        "  adventus: { slug: \"{weekday}_{week}\", weeks: [3], weekdays: [saturday] }",
        // Borne de saison : clé inconnue.
        "  adventus_ultima: { slug: \"d_{day}\", days: [17], from: 1217 }",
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
    let catalogue = parse_catalogue(&sample("feriae/feriae.yaml")).unwrap();
    let french = sample("i18n/fr_FR/feriae/feriae.yaml");
    for (from, to) in [
        ("  12: \"douzième\"\n", ""),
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
