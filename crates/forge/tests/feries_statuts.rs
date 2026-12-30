//! Projection des féries et dispositions : témoins datés sur le corpus romain
//! réel. Les attendus viennent des tables du contrat.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use liturgical_calendar_core::{Color, Disposition, FeastEntry, Nature, TimelineEntry, ffi};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::{
    YearRange, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

const GENERALE: &str = "generale";
const GALLIAE: &str = "conferentiarum/galliae";

struct Calendar {
    kald: Vec<u8>,
    slugs: BTreeMap<u16, String>,
}

/// Une célébration lue : `(slug, préséance, nature, couleur, disposition)`.
type Occurrence<'a> = (&'a str, u8, Nature, Color, Disposition);

fn calendars() -> &'static BTreeMap<&'static str, Calendar> {
    static CACHE: OnceLock<BTreeMap<&'static str, Calendar>> = OnceLock::new();
    CACHE.get_or_init(|| {
        let rite: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/romanus")
            .canonicalize()
            .unwrap();
        let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("feries_statuts");
        if work.exists() {
            fs::remove_dir_all(&work).unwrap();
        }
        fs::create_dir_all(&work).unwrap();
        let table = sync_feast_registry_lock(&rite, &work.join("feast.lock")).unwrap();
        [GENERALE, GALLIAE]
            .into_iter()
            .map(|name| {
                let target = SourceId::parse(name).unwrap();
                let ids = table
                    .ids_for(&build_effective_registry(&rite, &target).unwrap())
                    .unwrap();
                let out = work.join(name.replace('/', "_"));
                fs::create_dir_all(&out).unwrap();
                let kald = out.join("t.kald");
                compile_effective_with_i18n(
                    &rite,
                    "romanus",
                    &target,
                    &ids,
                    &kald,
                    0,
                    &out,
                    YearRange::DEFAULT,
                )
                .unwrap();
                let calendar = Calendar {
                    kald: fs::read(kald).unwrap(),
                    slugs: ids.into_iter().map(|(s, i)| (i, s)).collect(),
                };
                (name, calendar)
            })
            .collect()
    })
}

fn day(target: &str, year: u16, month: usize, date: u16) -> Vec<Occurrence<'static>> {
    const MONTH_STARTS: [u16; 12] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335];
    let c = &calendars()[target];
    let (ptr, len) = (c.kald.as_ptr(), c.kald.len());
    let mut e = TimelineEntry::zeroed();
    let doy = MONTH_STARTS[month - 1] + date - 1;
    // SAFETY : tampons et sorties valides pour la durée des appels.
    assert_eq!(
        unsafe { ffi::kal_read_entry(ptr, len, year, doy, &mut e) },
        0
    );
    let mut indices = vec![0u16; usize::from(e.secondary_count)];
    if !indices.is_empty() {
        let rc = unsafe {
            ffi::kal_read_secondary(
                ptr,
                len,
                e.secondary_offset,
                e.secondary_count,
                indices.as_mut_ptr(),
                e.secondary_count,
            )
        };
        assert_eq!(rc, 0);
    }
    std::iter::once(e.primary_index)
        .chain(indices)
        .map(|i| {
            let mut f = FeastEntry::zeroed();
            assert_eq!(unsafe { ffi::kal_read_feast(ptr, len, i, &mut f) }, 0);
            (
                c.slugs[&f.feast_id].as_str(),
                f.precedence().unwrap() as u8,
                f.nature().unwrap(),
                f.color().unwrap(),
                f.disposition(),
            )
        })
        .collect()
}

fn statuses(occurrences: &[Occurrence<'static>]) -> Vec<(&'static str, Disposition)> {
    occurrences.iter().map(|o| (o.0, o.4)).collect()
}

const COR: &str = "immaculati_cordis_beatae_mariae_virginis";

/// Une ligne par famille fériale : slug, préséance et couleur.
#[test]
fn one_witness_per_ferial_family() {
    use Color::{Albus, Violaceus, Viridis};
    for ((year, month, date), slug, precedence, color) in [
        (
            (2026, 7, 7),
            "feria_iii_hebdomadae_xiv_per_annum",
            12,
            Viridis,
        ),
        (
            (2026, 12, 1),
            "feria_iii_hebdomadae_i_adventus",
            12,
            Violaceus,
        ),
        (
            (2026, 12, 18),
            "feria_vi_hebdomadae_iii_adventus_17_24",
            8,
            Violaceus,
        ),
        ((2026, 12, 29), "die_v_infra_octavam_nativitatis", 8, Albus),
        (
            (2025, 1, 4),
            "sabbato_temporis_nativitatis_ante_epiphaniam",
            12,
            Albus,
        ),
        (
            (2025, 1, 9),
            "feria_v_temporis_nativitatis_post_epiphaniam",
            12,
            Albus,
        ),
        ((2026, 2, 19), "feria_v_post_cineres", 8, Violaceus),
        (
            (2026, 2, 24),
            "feria_iii_hebdomadae_i_quadragesimae",
            8,
            Violaceus,
        ),
        ((2026, 4, 14), "feria_iii_hebdomadae_ii_paschae", 12, Albus),
    ] {
        let found = day(GENERALE, year, month, date);
        assert_eq!(
            found[0],
            (
                slug,
                precedence,
                Nature::Feria,
                color,
                Disposition::Celebranda
            ),
            "{year}-{month}-{date}"
        );
    }
}

#[test]
fn optional_memorial_over_an_ordinary_feria_is_an_alternative() {
    let found = day(GENERALE, 2026, 7, 9);
    assert_eq!(found[0].1, 11);
    assert!(found.iter().all(|o| o.4 == Disposition::Alternativa));
    assert!(found.iter().all(|o| o.2 == Nature::Memoria), "pas de férie");
}

#[test]
fn memorial_demoted_under_a_privileged_feria_is_commemorable() {
    let found = day(GENERALE, 2026, 12, 29);
    assert_eq!(
        statuses(&found),
        [
            ("die_v_infra_octavam_nativitatis", Disposition::Celebranda),
            ("thomae_becket", Disposition::Commemorabilis),
        ]
    );
    assert_eq!(found[1].2, Nature::Memoria);
}

/// Mercredi des Cendres, 23 février 1977 : saint Polycarpe est omis.
#[test]
fn memorial_on_ash_wednesday_is_omitted() {
    assert_eq!(
        statuses(&day(GENERALE, 1977, 2, 23)),
        [
            ("feria_iv_cinerum", Disposition::Celebranda),
            ("polycarpi", Disposition::Omissa),
        ]
    );
}

#[test]
fn immaculate_heart_policy_differs_between_generale_and_galliae() {
    use Disposition::{Alternativa, Celebranda, Omissa};
    let general = day(GENERALE, 2003, 6, 28);
    assert_eq!(
        statuses(&general),
        [(COR, Alternativa), ("irenaei", Alternativa)]
    );
    assert!(general.iter().all(|o| o.2 == Nature::Memoria && o.1 == 11));
    assert_eq!(
        statuses(&day(GALLIAE, 2003, 6, 28)),
        [(COR, Celebranda), ("irenaei", Omissa)]
    );
    assert_eq!(
        statuses(&day(GALLIAE, 2026, 6, 13)),
        [(COR, Celebranda), ("antonii_de_padova", Omissa)]
    );
}

/// *Mater Ecclesiae* l'emporte par sa classe `virgo`, sans règle dédiée.
#[test]
fn mother_of_the_church_outranks_saint_boniface_in_2028() {
    assert_eq!(
        statuses(&day(GENERALE, 2028, 6, 5)),
        [
            (
                "beatae_mariae_virginis_ecclesiae_matris",
                Disposition::Celebranda
            ),
            ("bonifatii", Disposition::Omissa),
        ]
    );
}

/// 2024 : Épiphanie le 7 janvier et Baptême le 8 pour `galliae`.
#[test]
fn galliae_christmas_time_ends_on_the_baptism_in_2024() {
    let galliae = day(GALLIAE, 2024, 1, 8);
    assert_eq!(galliae[0].0, "in_baptismate_domini");
    assert_eq!(galliae.len(), 1, "aucune férie");
    assert_eq!(
        day(GALLIAE, 2024, 1, 9)[0].0,
        "feria_iii_hebdomadae_i_per_annum"
    );
    assert_eq!(
        day(GENERALE, 2024, 1, 8)[0].0,
        "feria_ii_hebdomadae_i_per_annum"
    );
}
