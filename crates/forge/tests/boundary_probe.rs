//! Sonde de bord des Vêpres : les premières Vêpres et la vigile du dernier
//! 31 décembre compilé dépendent du 1er janvier suivant, qui n'est pas
//! compilé. Son identité est un invariant du rite ; ses propriétés viennent de
//! l'entrée `history` du registre effectif applicable à cette année-là.

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use liturgical_calendar_core::{TimelineEntry, ffi};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::error::{BoundaryAnomaly, ForgeError, RegistryError};
use liturgical_calendar_forge::{
    YearRange, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

const MARY: &str = "sanctae_dei_genetricis_mariae";
const DECEMBER_31: u16 = 365;

/// Une période d'`history` du 1er janvier synthétique.
struct Period {
    from: u16,
    to: Option<u16>,
    date: (u8, u8),
    precedence: u8,
    nature: &'static str,
    has_vigil_mass: bool,
}

/// Période conforme à l'invariant : solennité du 1er janvier, précédence 2.
fn solemnity(from: u16, has_vigil_mass: bool) -> Period {
    Period {
        from,
        to: None,
        date: (1, 1),
        precedence: 2,
        nature: "sollemnitas",
        has_vigil_mass,
    }
}

/// Rite synthétique : Baptême du Seigneur, `mary` comme 1er janvier (absente
/// si vide), et `others` comme célébrations fixes supplémentaires.
fn rite(name: &str, mary: &[Period], others: &[(&str, Period)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("boundary_probe")
        .join(name)
        .join("romanus");
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    common::install_boundary_probe_feasts(&root);
    // `install_boundary_probe_feasts` pose la solennité réelle : chaque cas la remplace.
    for relative in ["temporale", "i18n/la"] {
        fs::remove_file(root.join(format!("generale/{relative}/{MARY}.yaml"))).unwrap();
    }
    let write = |relative: String, content: String| {
        let path = root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    };
    let declare = |slug: &str, periods: &[&Period]| {
        let mut yaml = "version: 1\nclass: sanctus\nhistory:\n".to_owned();
        for p in periods {
            let to = p.to.map_or(String::new(), |to| format!("    to: {to}\n"));
            yaml += &format!(
                "  - date: {{ month: {}, day: {} }}\n    from: {}\n{to}    precedence: {}\n\
                 \x20   nature: {}\n    color: albus\n    has_vigil_mass: {}\n",
                p.date.0, p.date.1, p.from, p.precedence, p.nature, p.has_vigil_mass
            );
        }
        write(format!("generale/sanctorale/{slug}.yaml"), yaml);
        write(
            format!("generale/i18n/la/{slug}.yaml"),
            format!("version: 1\nhistory:\n  - from: 1969\n    label: \"{slug}\"\n"),
        );
    };
    if !mary.is_empty() {
        declare(MARY, &mary.iter().collect::<Vec<_>>());
    }
    for (slug, period) in others {
        declare(slug, &[period]);
    }
    root
}

/// Compile `[from, to]` et rend le `.kald`.
fn compile(root: &Path, from: u16, to: u16) -> Result<Vec<u8>, ForgeError> {
    let target = SourceId::generale();
    let work = root.parent().unwrap().join(format!("{from}_{to}"));
    fs::create_dir_all(&work).unwrap();
    let ids = sync_feast_registry_lock(root, &work.join("feast_registry.lock"))?
        .ids_for(&build_effective_registry(root, &target)?)?;
    let kald = work.join("calendar.kald");
    let years = YearRange::new(from, to).unwrap();
    compile_effective_with_i18n(root, "romanus", &target, &ids, &kald, 0, &work, years)?;
    Ok(fs::read(kald).unwrap())
}

fn slot(kald: &[u8], year: u16, doy: u16) -> TimelineEntry {
    let mut e = TimelineEntry::zeroed();
    // SAFETY : tampon et sortie valides pour la durée de l'appel.
    let rc = unsafe { ffi::kal_read_entry(kald.as_ptr(), kald.len(), year, doy, &mut e) };
    assert_eq!(rc, ffi::KAL_ENGINE_OK, "lecture {year}/{doy}");
    e
}

/// `(VESPERAE_I, VIGILIA)` au 31 décembre de `year`, dernière année compilée.
fn last_eve(root: &Path, year: u16) -> (bool, bool) {
    let e = slot(&compile(root, year, year).unwrap(), year, DECEMBER_31);
    (e.has_vesperae_i(), e.has_vigilia())
}

#[test]
fn probe_reads_the_history_entry_of_the_boundary_year() {
    // Trois périodes : sans, avec puis sans messe de la veille. Ni une
    // constante, ni la dernière entrée, ni les valeurs de l'année compilée ne
    // donnent les quatre résultats.
    let root = rite(
        "history",
        &[
            Period {
                to: Some(2030),
                ..solemnity(1969, false)
            },
            Period {
                to: Some(2040),
                ..solemnity(2031, true)
            },
            solemnity(2041, false),
        ],
        &[],
    );
    assert_eq!(last_eve(&root, 2029), (true, false));
    assert_eq!(last_eve(&root, 2030), (true, true));
    assert_eq!(last_eve(&root, 2039), (true, true));
    assert_eq!(last_eve(&root, 2040), (true, false));

    // La sonde annonce la même chose que la compilation de l'année suivante.
    let narrow = compile(&root, 2030, 2030).unwrap();
    let wide = compile(&root, 2030, 2031).unwrap();
    assert_eq!(
        slot(&narrow, 2030, DECEMBER_31).occurrence_flags,
        slot(&wide, 2030, DECEMBER_31).occurrence_flags
    );
}

#[test]
fn probe_precedence_uses_the_internal_scale() {
    // Le 31/12 et le 1/1 déclarent la même précédence YAML. Une valeur recopiée
    // sans la conversion (YAML - 1) donnerait au 31 une priorité stricte et
    // supprimerait les premières Vêpres.
    let eve = Period {
        date: (12, 31),
        ..solemnity(1969, false)
    };
    let root = rite("scale", &[solemnity(1969, false)], &[("sylvester", eve)]);
    assert_eq!(last_eve(&root, 2030), (true, false));
}

#[test]
fn broken_january_1_invariant_refuses_the_compilation() {
    let base = || solemnity(1969, false);
    let closed = |to| Period {
        to: Some(to),
        ..base()
    };
    let moved = Period {
        date: (1, 2),
        ..base()
    };
    let demoted = Period {
        precedence: 3,
        ..base()
    };
    let not_solemn = Period {
        nature: "festum",
        ..base()
    };
    for (name, mary, anomaly) in [
        ("absent", None, BoundaryAnomaly::Absent),
        ("inactive", Some(closed(2030)), BoundaryAnomaly::Inactive),
        ("moved", Some(moved), BoundaryAnomaly::NotFixedJanuary1),
        ("nature", Some(not_solemn), BoundaryAnomaly::NotSollemnitas),
        ("rank", Some(demoted), BoundaryAnomaly::Outrankable),
    ] {
        let mary: Vec<Period> = mary.into_iter().collect();
        let root = rite(name, &mary, &[]);
        match compile(&root, 2030, 2030) {
            Err(ForgeError::BoundaryProbeInvalid {
                target,
                year,
                slug,
                anomaly: found,
            }) => assert_eq!(
                (target.as_str(), year, slug, found),
                ("generale", 2031, MARY, anomaly),
                "{name}"
            ),
            other => panic!("{name} : {other:?}"),
        }
    }
}

#[test]
fn only_an_open_entry_extends_past_the_last_supported_year() {
    // Aucune période ne peut commencer en 10000 : l'entrée ouverte (`to`
    // absent, soit 9999) reste en vigueur.
    let open = rite("open_end", &[solemnity(9999, true)], &[]);
    assert_eq!(last_eve(&open, 9999), (true, true));

    // `to: 9999` explicite est la même période : artefact identique.
    let explicit = Period {
        to: Some(9999),
        ..solemnity(9999, true)
    };
    let explicit = rite("explicit_end", &[explicit], &[]);
    assert_eq!(
        compile(&open, 9999, 9999).unwrap(),
        compile(&explicit, 9999, 9999).unwrap()
    );

    // Deux périodes : la borne prend celle qui est en vigueur, pas la
    // première déclarée.
    let early = Period {
        to: Some(9998),
        ..solemnity(1969, true)
    };
    let split = rite("split_end", &[early, solemnity(9999, false)], &[]);
    assert_eq!(last_eve(&split, 9998), (true, false));
    assert_eq!(last_eve(&split, 9999), (true, false));

    // Historique fermé avant la borne : refus, sans reprise de la dernière
    // entrée.
    let closed = Period {
        to: Some(9998),
        ..solemnity(1969, true)
    };
    let closed = rite("closed_end", &[closed], &[]);
    assert!(matches!(
        compile(&closed, 9999, 9999),
        Err(ForgeError::BoundaryProbeInvalid {
            year: 10000,
            anomaly: BoundaryAnomaly::Inactive,
            ..
        })
    ));

    // Le corpus ne peut pas déclarer de période au-delà du domaine.
    let beyond = rite("beyond_end", &[solemnity(10000, true)], &[]);
    assert!(matches!(
        compile(&beyond, 9999, 9999),
        Err(ForgeError::Registry(RegistryError::InvalidTemporalRange {
            from: 10000,
            ..
        }))
    ));
}
