//! Cas liturgiques réels — mémoire normative du projet.
//!
//! Chaîne réelle : corpus `corpus/romanus` → composition → registre effectif →
//! résolution → matérialisation → `.kald`, relu par l'API FFI du Core. Le
//! corpus n'est que lu ; le lock des FeastID et les artefacts vivent sous
//! `CARGO_TARGET_TMPDIR`. Les identités viennent du registre (slug → FeastID),
//! les dates attendues sont écrites en clair : rien n'est recalculé ici.
//!
//! Ces tests ne sont pas des sources de droit. Ils conservent l'interprétation
//! que le projet matérialise, et le type de preuve disponible pour chaque cas :
//!
//! - **Historique — application documentée** : source officielle attestant
//!   l'application retenue ;
//! - **Historique — fondement normatif identifié** : règle établie par un texte,
//!   sans attestation directe de l'application ;
//! - **Historique — concordance calendaire contrôlée** : date contrôlée sur le
//!   Calendrier liturgique du responsable du projet (ce n'est pas une source
//!   magistérielle) ;
//! - **Prospectif** : déduit du corpus et des règles connues au 25 décembre
//!   2026, révisable par tout nouveau décret ;
//! - **Différé** : corpus ou fonctionnalité incomplet, aucun test.
//!
//! Le calendrier en ligne de l'AELF ne couvre rien avant 2016 ; au 25 décembre
//! 2026, sa couverture de 2027 s'arrêtait en octobre.
//!
//! Les références (NUALC = *Normes universelles de l'année liturgique et du
//! calendrier*, *Notitiae*, instruction, bulletin) sont celles du dossier
//! d'investigation du projet. Elles n'ont pas été relues sur pièce à la
//! rédaction de ces tests.
//!
//! Représentation d'une célébration empêchée : dans le `.kald`, une fête ou une
//! mémoire évincée reste en célébration **secondaire** de sa date ; une
//! solennité évincée est **transférée**. Exception assumée : un dimanche ou une
//! férie de rang supérieur évincé n'est ni transféré ni conservé.
//!
//! # Cas différés
//!
//! **Corneille et Cyprien en Afrique du Nord** (1 → 0 + 2). Historique —
//! application documentée par l'AELF (16 et 18 septembre 2025), concordance
//! contrôlée. Fondement : instruction *Calendaria particularia*, 24 juin 1970,
//! n° 26. Le propre retire la mémoire collective `cornelii_et_cypriani` du
//! calendrier général et la remplace par deux célébrations d'identité propre :
//! Cyprien le 16 septembre (solennité), Corneille le 18 (mémoire). L'entrée
//! générale n'est pas réutilisée sous un sens modifié. Différé : la source
//! `conferentiarum/africae_septentrionalis` est marquée `DRAFT` et, sans ce
//! marqueur, échoue sur `MissingTemporality` (`arcadii_mauretaniae`) ;
//! `cypriani_carthaginensis` n'a pas non plus de temporalité.
//!
//! **Saint Jean-Baptiste à Montréal** (exception patronale). Historique —
//! application documentée par une source diocésaine : *Synaxis*, archidiocèse
//! de Montréal, juin–juillet 2022, p. 8. Là où saint Jean-Baptiste est patron,
//! il est célébré le 24 juin 2022 et le Sacré-Cœur passe au 23 : l'inverse du
//! calendrier général (voir
//! `john_the_baptist_yields_to_the_sacred_heart_in_2022`). Différé : aucun
//! propre montréalais n'existe dans le dépôt.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use liturgical_calendar_core::{
    Disposition, FeastEntry, LiturgicalPeriod, Nature, Precedence, TimelineEntry, ffi,
};
use liturgical_calendar_forge::composition::SourceId;
use liturgical_calendar_forge::identity::list_rite_sources;
use liturgical_calendar_forge::{
    YearRange, build_effective_registry, compile_effective_with_i18n, sync_feast_registry_lock,
};

const GENERAL: &str = "generale";
const MOTHER_OF_GOD: &str = "sanctae_dei_genetricis_mariae";

// Plage des cas, fixée ici et non par la plage par défaut de production.
const FIRST_YEAR: u16 = 1969;
const LAST_YEAR: u16 = 2399;

// ── Compilation ───────────────────────────────────────────────────────────────

struct Calendar {
    kald: Vec<u8>,
    ids: BTreeMap<String, u16>,
}

fn rite_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/romanus")
        .canonicalize()
        .expect("corpus/romanus")
}

/// Compile les cibles sur `years`, avec un lock neuf sous `dir`.
fn compile(dir: &str, targets: &[SourceId], years: YearRange) -> BTreeMap<String, Calendar> {
    let rite = rite_root();
    let work = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("liturgical_cases")
        .join(dir);
    if work.exists() {
        fs::remove_dir_all(&work).unwrap();
    }
    fs::create_dir_all(&work).unwrap();
    let table = sync_feast_registry_lock(&rite, &work.join("feast_registry.lock")).unwrap();

    targets
        .iter()
        .map(|target| {
            let name = target.as_str().to_owned();
            let ids = table
                .ids_for(&build_effective_registry(&rite, target).unwrap())
                .unwrap();
            let out = work.join(name.replace('/', "_"));
            fs::create_dir_all(&out).unwrap();
            let kald = out.join("calendar.kald");
            compile_effective_with_i18n(&rite, "romanus", target, &ids, &kald, 0, &out, years)
                .unwrap_or_else(|e| panic!("{name} : {e:?}"));
            let calendar = Calendar {
                kald: fs::read(kald).unwrap(),
                ids,
            };
            (name, calendar)
        })
        .collect()
}

/// Toutes les sources publiées (non `DRAFT`) du rite, compilées une seule fois.
/// Un nouveau propre publié entre ainsi de lui-même dans les invariants
/// transversaux.
fn calendars() -> &'static BTreeMap<String, Calendar> {
    static CACHE: OnceLock<BTreeMap<String, Calendar>> = OnceLock::new();
    CACHE.get_or_init(|| {
        compile(
            "full",
            &list_rite_sources(&rite_root()).unwrap(),
            YearRange::new(FIRST_YEAR, LAST_YEAR).unwrap(),
        )
    })
}

fn general() -> &'static Calendar {
    &calendars()[GENERAL]
}

// ── Lecture ───────────────────────────────────────────────────────────────────

type Date = (u16, u16, u16);

/// Position de `(mois, jour)` dans les 366 emplacements d'une année du `.kald`
/// (l'emplacement 59, 29 février, existe même les années communes).
fn slot(month: u16, day: u16) -> u16 {
    const MONTH_STARTS: [u16; 12] = [0, 31, 60, 91, 121, 152, 182, 213, 244, 274, 305, 335];
    MONTH_STARTS[usize::from(month) - 1] + day - 1
}

impl Calendar {
    fn entry(&self, year: u16, doy: u16) -> TimelineEntry {
        let mut e = TimelineEntry::zeroed();
        // SAFETY : tampon et sortie valides pour la durée de l'appel.
        let rc =
            unsafe { ffi::kal_read_entry(self.kald.as_ptr(), self.kald.len(), year, doy, &mut e) };
        assert_eq!(rc, ffi::KAL_ENGINE_OK, "lecture {year}/{doy}");
        e
    }

    fn feast(&self, index: u16) -> FeastEntry {
        let mut f = FeastEntry::zeroed();
        // SAFETY : idem.
        let rc = unsafe { ffi::kal_read_feast(self.kald.as_ptr(), self.kald.len(), index, &mut f) };
        assert_eq!(rc, ffi::KAL_ENGINE_OK, "célébration d'index {index}");
        f
    }

    fn on(&self, (year, month, day): Date) -> TimelineEntry {
        self.entry(year, slot(month, day))
    }

    fn slug(&self, feast_id: u16) -> &str {
        self.ids
            .iter()
            .find(|&(_, &id)| id == feast_id)
            .map(|(slug, _)| slug.as_str())
            .unwrap_or_else(|| panic!("FeastID {feast_id} absent du registre"))
    }

    fn primary(&self, date: Date) -> &str {
        let e = self.on(date);
        assert_ne!(e.primary_index, 0, "{date:?} : aucune célébration");
        self.slug(self.feast(e.primary_index).feast_id)
    }

    fn primary_nature(&self, date: Date) -> Nature {
        self.feast(self.on(date).primary_index).nature().unwrap()
    }

    fn secondary_feasts(&self, e: &TimelineEntry) -> Vec<FeastEntry> {
        let mut indices = [0u16; 255];
        // SAFETY : tampon valide, `indices` couvre le maximum de `secondary_count`.
        let rc = unsafe {
            ffi::kal_read_secondary(
                self.kald.as_ptr(),
                self.kald.len(),
                e.secondary_offset,
                e.secondary_count,
                indices.as_mut_ptr(),
                u8::MAX,
            )
        };
        assert_eq!(rc, ffi::KAL_ENGINE_OK);
        indices[..usize::from(e.secondary_count)]
            .iter()
            .map(|&i| self.feast(i))
            .collect()
    }

    fn secondaries_at(&self, e: &TimelineEntry) -> Vec<&str> {
        self.secondary_feasts(e)
            .iter()
            .map(|f| self.slug(f.feast_id))
            .collect()
    }

    fn secondaries(&self, date: Date) -> Vec<&str> {
        self.secondaries_at(&self.on(date))
    }

    /// Toutes les dates `(mois, jour)` de `year` portant `slug`, en principale
    /// ou en secondaire. Prouve à la fois la présence et l'absence ailleurs.
    fn dates_of(&self, year: u16, slug: &str) -> Vec<(u16, u16)> {
        let id = *self
            .ids
            .get(slug)
            .unwrap_or_else(|| panic!("slug inconnu : {slug}"));
        let mut found = Vec::new();
        for month in 1..=12 {
            let start = slot(month, 1);
            let end = if month == 12 { 366 } else { slot(month + 1, 1) };
            for doy in start..end {
                let e = self.entry(year, doy);
                let is_primary = e.primary_index != 0 && self.feast(e.primary_index).feast_id == id;
                if is_primary || self.secondaries_at(&e).contains(&slug) {
                    found.push((month, doy - start + 1));
                }
            }
        }
        found
    }

    /// `slug` n'apparaît qu'à `date` dans son année, et y est la principale.
    fn assert_celebrated_only_on(&self, slug: &str, date: Date) {
        let (year, month, day) = date;
        assert_eq!(self.dates_of(year, slug), [(month, day)], "{slug} {year}");
        assert_eq!(self.primary(date), slug, "{date:?}");
    }

    /// `slug` est empêché : conservé à sa date nominale en secondaire de
    /// `primary`, sans aucun report dans l'année.
    fn assert_impeded(&self, slug: &str, date: Date, primary: &str) {
        let (year, month, day) = date;
        assert_eq!(self.primary(date), primary, "{date:?}");
        assert!(
            self.secondaries(date).contains(&slug),
            "{date:?} : {slug} doit rester conservé"
        );
        assert_eq!(self.dates_of(year, slug), [(month, day)], "{slug} {year}");
    }
}

// ── A. Transferts de solennités ──────────────────────────────────────────────

const JOSEPH: &str = "ioseph_sponsi_beatae_mariae_virginis";
const ANNUNCIATION: &str = "in_annuntiatione_domini";
const IMMACULATE_CONCEPTION: &str = "in_conceptione_immaculata_beatae_mariae_virginis";
const BAPTIST: &str = "in_nativitate_ioannis_baptistae";
const SACRED_HEART: &str = "sacratissimi_cordis_iesu";
const CORPUS_CHRISTI: &str = "sanctissimi_corporis_et_sanguinis_christi";

// Historique — fondement normatif identifié (notification officielle pour le
// calendrier 2008) ; concordance contrôlée.
//
// En 2008, le 19 mars tombe pendant la Semaine sainte, qui exclut toute
// solennité de saint. Saint Joseph est alors célébré AVANT la Semaine sainte,
// le samedi 15 mars, veille des Rameaux : un transfert rétrograde, à rebours
// du report habituel après l'Octave. Le corpus porte cette règle depuis 2008.
//
// Source : Congrégation pour le Culte divin, notification sur le calendrier de
// 2008, Notitiae 475–476 (2008), dispositions relatives à saint Joseph.
//
// Intention : préserver le transfert anticipé propre à saint Joseph.
#[test]
fn saint_joseph_is_anticipated_before_holy_week_in_2008() {
    general().assert_celebrated_only_on(JOSEPH, (2008, 3, 15));
    assert_eq!(
        general().primary((2008, 3, 19)),
        "feria_iv_hebdomadae_sanctae"
    );
}

// Historique — fondement normatif identifié (même notification) ; concordance
// contrôlée.
//
// En 2008, le 25 mars est le mardi dans l'Octave de Pâques. L'Annonciation ne
// peut y être célébrée et passe au lundi après le deuxième dimanche de Pâques,
// le 31 mars. L'empêchement vient ici de l'Octave, et non de la Semaine sainte
// (cas de 2024 et 2027).
//
// Source : Notitiae 475–476 (2008), notification sur le calendrier de 2008.
//
// Intention : couvrir la seconde cause d'exclusion de l'Annonciation.
#[test]
fn annunciation_leaves_the_easter_octave_in_2008() {
    general().assert_celebrated_only_on(ANNUNCIATION, (2008, 3, 31));
    assert_eq!(
        general().primary((2008, 3, 25)),
        "feria_iii_infra_octavam_paschae"
    );
}

// Historique — application documentée par l'AELF (2023) ; concordance
// contrôlée.
//
// En 2023, le 19 mars est le quatrième dimanche de Carême, qui a la préséance
// sur une solennité de saint. Saint Joseph est célébré le lendemain, premier
// jour libre : hors Semaine sainte, ni anticipation ni renvoi après Pâques.
//
// Fondement : NUALC, n° 60 et tableau des jours liturgiques.
//
// Intention : distinguer le report au lendemain de l'anticipation de 2008.
#[test]
fn saint_joseph_moves_to_monday_after_a_lenten_sunday_in_2023() {
    general().assert_celebrated_only_on(JOSEPH, (2023, 3, 20));
    assert_eq!(
        general().primary((2023, 3, 19)),
        "dominica_iv_quadragesimae"
    );
}

// Historique — application documentée par l'AELF (2023) ; concordance
// contrôlée.
//
// Le 25 mars 2023 est un samedi de Carême ordinaire : rien ne l'emporte sur
// l'Annonciation, qui reste à sa date.
//
// Intention : témoin de contrôle. Le Carême seul ne déplace pas une solennité.
#[test]
fn annunciation_stays_on_a_lenten_saturday_in_2023() {
    general().assert_celebrated_only_on(ANNUNCIATION, (2023, 3, 25));
}

// Historique — application documentée par l'AELF (2024) ; concordance
// contrôlée.
//
// En 2024, le 25 mars est le Lundi saint. L'Annonciation saute la Semaine
// sainte et toute l'Octave de Pâques : elle est célébrée le 8 avril, lundi
// après le deuxième dimanche de Pâques.
//
// Fondement : NUALC, n° 60.
//
// Intention : protéger le saut long, qui n'est pas un report au premier jour
// apparemment libre.
#[test]
fn annunciation_leaves_holy_week_for_april_in_2024() {
    general().assert_celebrated_only_on(ANNUNCIATION, (2024, 4, 8));
    assert_eq!(
        general().primary((2024, 3, 25)),
        "feria_ii_hebdomadae_sanctae"
    );
}

// Prospectif — règles connues au 25 décembre 2026 ; la date figure aussi dans
// la couverture partielle 2027 de l'AELF ; concordance contrôlée.
//
// En 2027, le 25 mars est le Jeudi saint : même règle qu'en 2024, célébration
// reportée au lundi 5 avril.
//
// Fondement : NUALC, n° 60.
//
// Intention : vérifier la réutilisation de la règle sous une autre date de
// Pâques.
#[test]
fn annunciation_moves_from_holy_thursday_to_april_in_2027() {
    general().assert_celebrated_only_on(ANNUNCIATION, (2027, 4, 5));
    assert_eq!(
        general().primary((2027, 3, 25)),
        "feria_v_hebdomadae_sanctae"
    );
}

// Historique — application documentée par l'AELF (2024) ; concordance
// contrôlée.
//
// Le 8 décembre 2024 est le deuxième dimanche de l'Avent, qui a la préséance
// sur l'Immaculée Conception. La solennité est célébrée le lundi 9 décembre.
//
// Fondement : NUALC, n° 60 et tableau des jours liturgiques.
//
// Intention : transfert d'une solennité hors du cycle Carême–Pâques.
#[test]
fn immaculate_conception_moves_after_an_advent_sunday_in_2024() {
    general().assert_celebrated_only_on(IMMACULATE_CONCEPTION, (2024, 12, 9));
    assert_eq!(general().primary((2024, 12, 8)), "dominica_ii_adventus");
}

// Historique — application documentée : Responsum officiel et calendrier AELF
// (2022) ; concordance contrôlée.
//
// En 2022, le Sacré-Cœur tombe le 24 juin, jour de la Nativité de saint
// Jean-Baptiste. Dans le calendrier général, le Sacré-Cœur (solennité du
// Seigneur) garde le 24 et saint Jean-Baptiste est ANTICIPÉ au 23, au lieu
// d'être reporté. Les lieux dont il est patron font l'inverse (exception notée
// en tête de fichier) : ne pas l'universaliser.
//
// Source : Dicastère pour le Culte divin et la Discipline des Sacrements,
// Responsum du 11 mai 2020, « De Calendario liturgico exarando pro anno
// 2022 », § C, Notitiae 597, vol. 56 (2020), pp. 246–247.
// https://www.cultodivino.va/content/dam/cultodivino/rivista-notitiae/2020/notitiae-56-%282020%29/Notitiae-597-NS-005-2020.pdf
//
// Intention : vérifier les deux côtés de la coïncidence.
#[test]
fn john_the_baptist_yields_to_the_sacred_heart_in_2022() {
    general().assert_celebrated_only_on(BAPTIST, (2022, 6, 23));
    general().assert_celebrated_only_on(SACRED_HEART, (2022, 6, 24));
}

// Prospectif — règles connues au 25 décembre 2026.
//
// La coïncidence de 2022 se reproduit en 2033. Le titre du Responsum ne vise
// que le calendrier 2022 : sa réutilisation pour toute occurrence identique est
// l'interprétation retenue par le projet, non une application attestée en 2033.
//
// Intention : la règle appartient à la coïncidence, pas à l'année 2022.
#[test]
fn john_the_baptist_yields_to_the_sacred_heart_again_in_2033() {
    general().assert_celebrated_only_on(BAPTIST, (2033, 6, 23));
    general().assert_celebrated_only_on(SACRED_HEART, (2033, 6, 24));
}

// Prospectif — déduit du corpus et des règles connues au 25 décembre 2026.
//
// En 2038, Pâques tombe le 25 avril et la Fête-Dieu, au jeudi, le 24 juin. La
// solennité du Seigneur l'emporte et saint Jean-Baptiste est reporté au
// lendemain : l'anticipation du Responsum vise le seul Sacré-Cœur. Ce cas
// concerne le calendrier général ; là où la Fête-Dieu est célébrée le dimanche
// (propre de France), la collision n'a pas lieu le 24.
//
// Fondement : NUALC, n° 60 et tableau des jours liturgiques.
//
// Intention : deux collisions différentes de la même solennité, deux issues.
#[test]
fn john_the_baptist_moves_after_corpus_christi_in_2038() {
    general().assert_celebrated_only_on(CORPUS_CHRISTI, (2038, 6, 24));
    general().assert_celebrated_only_on(BAPTIST, (2038, 6, 25));
}

// ── B. Célébrations empêchées et préséance ───────────────────────────────────

const MARK: &str = "marci";
const CHAIR_OF_PETER: &str = "cathedrae_petri_apostoli";
const STEPHEN: &str = "stephani";
const HOLY_FAMILY: &str = "sanctae_familiae_iesu_mariae_et_ioseph";
const PRESENTATION: &str = "in_praesentatione_domini";
const ALL_SOULS: &str = "in_commemoratione_omnium_fidelium_defunctorum";

// Historique — application documentée par l'AELF (2024 et 2025) ; concordance
// contrôlée.
//
// Saint Marc est une fête. Le 25 avril 2024 elle est célébrée. Le 25 avril 2025
// est le vendredi dans l'Octave de Pâques : la fête est omise cette année-là et
// n'est pas transférée, à la différence d'une solennité. Elle reste en
// secondaire : omission liturgique n'est pas suppression documentaire,
// l'application peut encore rappeler le saint.
//
// Fondement : NUALC, n° 60 et tableau des jours liturgiques.
//
// Intention : ne pas confondre transfert de solennité et omission de fête.
#[test]
fn saint_mark_is_impeded_by_the_easter_octave_in_2025() {
    general().assert_celebrated_only_on(MARK, (2024, 4, 25));
    general().assert_impeded(MARK, (2025, 4, 25), "feria_vi_infra_octavam_paschae");
}

// Historique — application documentée par l'AELF (2025 et 2026) ; concordance
// contrôlée.
//
// La Chaire de saint Pierre, fête, est célébrée le 22 février 2025. En 2026, ce
// jour est le premier dimanche de Carême, qui l'emporte : la fête est omise,
// sans report, et reste conservée à sa date pour la dévotion.
//
// Fondement : NUALC, n° 60 et tableau des jours liturgiques.
//
// Intention : préséance du dimanche de Carême sans perte de la mémoire.
#[test]
fn chair_of_saint_peter_is_impeded_by_lent_in_2026() {
    general().assert_celebrated_only_on(CHAIR_OF_PETER, (2025, 2, 22));
    general().assert_impeded(CHAIR_OF_PETER, (2026, 2, 22), "dominica_i_quadragesimae");
}

// Historique — application documentée par l'AELF (2021) ; concordance
// contrôlée.
//
// Le 26 décembre 2021 est le dimanche dans l'Octave de Noël : on y célèbre la
// Sainte Famille. Saint Étienne est omis cette année-là, sans transfert, et
// reste conservé en secondaire.
//
// Fondement : NUALC, n° 35.
//
// Intention : une fête du Seigneur mobile empêche un sanctoral fixe de
// l'Octave sans le déplacer.
#[test]
fn holy_family_impedes_saint_stephen_in_2021() {
    general().assert_impeded(STEPHEN, (2021, 12, 26), HOLY_FAMILY);
    assert_eq!(general().dates_of(2021, HOLY_FAMILY), [(12, 26)]);
}

// Historique — application documentée par l'AELF (2025) ; concordance
// contrôlée.
//
// Le 2 février 2025 est un dimanche du Temps ordinaire. La Présentation, fête
// du Seigneur, l'emporte sur ce dimanche.
//
// Fondement : tableau des jours liturgiques.
//
// Intention : « le dimanche l'emporte toujours » est une règle fausse.
#[test]
fn presentation_of_the_lord_outranks_an_ordinary_sunday_in_2025() {
    general().assert_celebrated_only_on(PRESENTATION, (2025, 2, 2));
}

// Historique — application documentée par l'AELF (2025) ; concordance
// contrôlée.
//
// Le 2 novembre 2025 est le XXXIe dimanche du Temps ordinaire. La
// Commémoration de tous les fidèles défunts y est célébrée : elle figure au
// rang 3 du tableau des jours liturgiques, les dimanches du Temps ordinaire au
// rang 6.
//
// Intention : cas particulier. Une fête ordinaire de saint ne l'emporterait pas
// sur ce dimanche ; ne pas généraliser.
#[test]
fn all_souls_outranks_an_ordinary_sunday_in_2025() {
    general().assert_celebrated_only_on(ALL_SOULS, (2025, 11, 2));
}

// Prospectif — date pascale extrême tardive et conséquence déduite des règles
// connues au 25 décembre 2026.
//
// En 2038, Pâques tombe le 25 avril, date la plus tardive du comput grégorien.
// Saint Marc, inscrit ce jour-là, est omis : aucun report, conservation en
// secondaire du dimanche de la Résurrection.
//
// Fondement : NUALC, n° 60 et tableau des jours liturgiques.
//
// Intention : deux invariants, la borne tardive de Pâques et l'omission d'une
// fête empêchée par le plus haut rang possible.
#[test]
fn latest_possible_easter_impedes_saint_mark_in_2038() {
    general().assert_impeded(MARK, (2038, 4, 25), "dominica_resurrectionis");
}

// ── C. Comput ────────────────────────────────────────────────────────────────

// Prospectif — déduit du comput grégorien ; concordance contrôlée.
//
// En 2096, le mercredi des Cendres tombe le 29 février. Le calcul est couvert
// par `canonicalization.rs` ; ce test vérifie la célébration matérialisée à
// partir du corpus réel. Il ne prouve rien sur les autres féries de Carême, que
// le corpus ne porte pas encore.
//
// Intention : le jour intercalaire peut porter une célébration.
#[test]
fn ash_wednesday_falls_on_leap_day_2096() {
    general().assert_celebrated_only_on("feria_iv_cinerum", (2096, 2, 29));
}

// Prospectif — déduit du comput et des règles connues au 25 décembre 2026.
//
// En 2285, Pâques tombe le 22 mars, date la plus précoce possible. Le 25 mars
// est donc dans l'Octave : l'Annonciation passe au lundi après le deuxième
// dimanche de Pâques, qui se trouve ici dès le 30 mars.
//
// Fondement : NUALC, n° 60.
//
// Intention : un « transfert après l'Octave » peut aboutir en mars.
#[test]
fn earliest_possible_easter_moves_annunciation_to_march_30_in_2285() {
    general().assert_celebrated_only_on("dominica_resurrectionis", (2285, 3, 22));
    general().assert_celebrated_only_on(ANNUNCIATION, (2285, 3, 30));
}

// ── D. Avent, Noël et frontières de l'année civile ───────────────────────────
//
// `VESPERAE_I` (premières vêpres), `VIGILIA` (indicateur de vigile) et messe de
// vigile sont trois notions distinctes. La principale d'une date civile est la
// célébration du jour ; les bits du soir ouvrent celle du lendemain.

fn assert_first_advent_sunday(eve: Date, sunday: Date) {
    let c = general();
    c.assert_celebrated_only_on("dominica_i_adventus", sunday);
    assert!(c.on(eve).has_vesperae_i(), "{eve:?} : premières vêpres");
    let period = |d| c.on(d).liturgical_period().unwrap();
    assert_ne!(period(eve), LiturgicalPeriod::TempusAdventus, "{eve:?}");
    assert_eq!(
        period(sunday),
        LiturgicalPeriod::TempusAdventus,
        "{sunday:?}"
    );
}

// Historique — application documentée par l'AELF (2016) ; concordance
// contrôlée.
//
// L'Avent commence aux premières vêpres du dimanche qui tombe le 30 novembre
// ou en est le plus proche. En 2016, ce dimanche est le 27 novembre, borne la
// plus précoce possible.
//
// Fondement : NUALC, n° 40.
//
// Intention : borne basse, avec le signal vespéral la veille.
#[test]
fn advent_opens_at_its_earliest_date_in_2016() {
    assert_first_advent_sunday((2016, 11, 26), (2016, 11, 27));
}

// Historique — application documentée par l'AELF (2023) ; concordance
// contrôlée.
//
// En 2023, le premier dimanche de l'Avent tombe le 3 décembre, borne la plus
// tardive possible.
//
// Fondement : NUALC, n° 40.
//
// Intention : borne haute, avec le signal vespéral la veille.
#[test]
fn advent_opens_at_its_latest_date_in_2023() {
    assert_first_advent_sunday((2023, 12, 2), (2023, 12, 3));
}

// Historique — application documentée par l'AELF (2023) ; concordance
// contrôlée.
//
// Le 24 décembre 2023 est le IVe dimanche de l'Avent pendant la journée ; le
// soir ouvre les premières vêpres de la Nativité. Une même date civile porte
// deux jours liturgiques, car un dimanche ou une solennité commence la veille
// au soir.
//
// Fondement : NUALC, nos 3 et 40.
//
// Intention : la célébration de demain ne remplace pas celle d'aujourd'hui.
// L'indicateur de vigile n'est pas examiné ici.
#[test]
fn fourth_advent_sunday_2023_ends_with_first_vespers_of_christmas() {
    let c = general();
    assert_eq!(c.primary((2023, 12, 24)), "dominica_iv_adventus");
    assert!(c.on((2023, 12, 24)).has_vesperae_i());
    assert_eq!(c.primary((2023, 12, 25)), "in_nativitate_domini");
}

// Historique — application documentée par l'AELF (2022–2023) ; concordance
// contrôlée.
//
// Noël 2022 est un dimanche : aucun autre dimanche ne tombe dans l'Octave avant
// le 1er janvier. La Sainte Famille est alors célébrée le 30 décembre, un
// vendredi.
//
// Fondement : NUALC, n° 35.
//
// Intention : branche « sans dimanche » de la règle.
#[test]
fn holy_family_falls_on_december_30_when_christmas_is_a_sunday() {
    let c = general();
    c.assert_celebrated_only_on("in_nativitate_domini", (2022, 12, 25));
    c.assert_celebrated_only_on(HOLY_FAMILY, (2022, 12, 30));
    c.assert_celebrated_only_on(MOTHER_OF_GOD, (2023, 1, 1));
}

// Historique — application documentée par l'AELF (2023–2024) ; concordance
// contrôlée.
//
// Noël 2023 est un lundi : le dimanche 31 décembre est dans l'Octave et reçoit
// la Sainte Famille.
//
// Fondement : NUALC, n° 35.
//
// Intention : branche « avec dimanche », à la frontière de l'année civile.
#[test]
fn holy_family_falls_on_sunday_december_31_in_2023() {
    let c = general();
    c.assert_celebrated_only_on("in_nativitate_domini", (2023, 12, 25));
    c.assert_celebrated_only_on(HOLY_FAMILY, (2023, 12, 31));
    c.assert_celebrated_only_on(MOTHER_OF_GOD, (2024, 1, 1));
}

// ── Invariant transversal : le 1er janvier ───────────────────────────────────

// Historique et prospectif — fondement normatif identifié : NUALC, n° 35.
// Source du corpus : generale/temporale/sanctae_dei_genetricis_mariae.yaml.
//
// Le 1er janvier est la solennité de sainte Marie, Mère de Dieu, dans le
// calendrier général comme dans tous les propres : aucune célébration propre ne
// s'y substitue.
//
// Motivation technique : la célébration du 1er janvier SUIVANT est ainsi connue
// d'avance, sans ambiguïté. La Forge peut donc décider des premières vêpres (et
// de la vigile) du dernier 31 décembre compilé sans compiler l'année suivante
// comme année de garde (ADR-018). Seule l'identité est fixée : les propriétés
// sont lues dans le registre effectif de la cible, et la compilation échoue
// (`BoundaryProbeInvalid`) si l'invariant y est rompu.
//
// `year_range.rs` contrôle déjà la préséance de ce jour ; ce test ajoute
// l'identité et la nature.
#[test]
fn every_published_calendar_keeps_mary_mother_of_god_on_january_first() {
    let all = calendars();
    for expected in [
        GENERAL,
        "conferentiarum/galliae",
        "dioecesana/sancti_stephani",
        "dioecesana/anicien",
        "dioecesana/lugdunen",
        "dioecesana/parisien",
        "dioecesana/tolosan",
    ] {
        assert!(all.contains_key(expected), "cible absente : {expected}");
    }
    for (target, calendar) in all {
        for year in FIRST_YEAR..=LAST_YEAR {
            let date = (year, 1, 1);
            assert_eq!(calendar.primary(date), MOTHER_OF_GOD, "{target} {year}");
            assert_eq!(
                calendar.primary_nature(date),
                Nature::Sollemnitas,
                "{target} {year}"
            );
        }
    }
}

// Prospectif — déduit du corpus et du Missel romain latin (2002), qui ne donne
// pas de messe de la veille propre à la solennité du 1er janvier.
//
// Le 31 décembre ouvre les premières Vêpres (`VESPERAE_I`) de sainte Marie,
// Mère de Dieu, sans porter `VIGILIA` : ce second indicateur annonce une messe
// de la veille propre, et dépend de `has_vigil_mass`, absent du YAML.
//
// La compilation arrêtée à 2026 n'a pas d'année de garde : la sonde de bord
// identifie le 1er janvier 2027 par son invariant et lit ses propriétés dans le
// registre effectif (ADR-018). L'année 2026 doit donc être la même que dans une
// compilation qui inclut 2027.
#[test]
fn december_31_2026_opens_first_vespers_without_vigil_mass() {
    let build = |dir, to| {
        let years = YearRange::new(2026, to).unwrap();
        compile(dir, &[SourceId::generale()], years)
    };
    let (narrow, wide) = (build("only_2026", 2026), build("with_2027", 2027));
    let (narrow, wide) = (&narrow[GENERAL], &wide[GENERAL]);

    for c in [narrow, wide] {
        let eve = c.on((2026, 12, 31));
        assert!(eve.has_vesperae_i(), "31/12/2026 : VESPERAE_I");
        assert!(!eve.has_vigilia(), "31/12/2026 : pas de VIGILIA");
    }
    assert_eq!(wide.primary((2027, 1, 1)), MOTHER_OF_GOD);

    // Toute l'année 2026, comparée par contenu et non par index de stockage.
    let day = |c: &Calendar, doy: u16| {
        let e = c.entry(2026, doy);
        let primary = (e.primary_index != 0).then(|| {
            let f = c.feast(e.primary_index);
            (c.slug(f.feast_id).to_owned(), f.flags)
        });
        let secondaries: Vec<_> = c
            .secondary_feasts(&e)
            .iter()
            .map(|f| (c.slug(f.feast_id).to_owned(), f.flags))
            .collect();
        (e.occurrence_flags, e.liturgical_week, primary, secondaries)
    };
    for doy in 0..366 {
        assert_eq!(day(narrow, doy), day(wide, doy), "emplacement {doy}");
    }
}

// ── Jours privilégiés ────────────────────────────────────────────────────────

// Prospectif — tableau des jours liturgiques, n° 9 : les féries de Carême, du
// 17 au 24 décembre et de l'octave de Noël l'emportent sur les mémoires.
//
// Intention : aucune mémoire n'est célébrée comme telle ces jours-là, dans
// aucun calendrier publié ni aucune année. Les bornes sont écrites ici sans
// reprendre le prédicat de production.
#[test]
fn no_memorial_survives_on_privileged_days() {
    for (name, calendar) in calendars() {
        for year in FIRST_YEAR..=LAST_YEAR {
            let lent = (0u16..366).filter(|&d| {
                let period = calendar.entry(year, d).occurrence_flags >> 2 & 0x07;
                // Carême (3), Triduum (4), jours saints (6).
                matches!(period, 3 | 4 | 6)
            });
            for doy in lent.chain(slot(12, 17)..=slot(12, 31)) {
                let e = calendar.entry(year, doy);
                let primary = (e.primary_index != 0).then(|| calendar.feast(e.primary_index));
                if let Some(feast) = primary {
                    assert_ne!(
                        feast.nature().unwrap(),
                        Nature::Memoria,
                        "{name} {year} slot {doy} : {}",
                        calendar.slug(feast.feast_id)
                    );
                }
                for feast in calendar.secondary_feasts(&e) {
                    if feast.nature().unwrap() == Nature::Memoria {
                        assert!(
                            matches!(
                                feast.disposition(),
                                Disposition::Commemorabilis | Disposition::Omissa
                            ),
                            "{name} {year} slot {doy} : {}",
                            calendar.slug(feast.feast_id)
                        );
                    }
                }
            }
        }
    }
}

// Intention : contrat de `.kald` sur toutes les cibles publiées. Chaque jour
// civil a une principale observable, aucun dimanche ni férie évincé n'est
// conservé, et seul le corpus produit `Commemoratio` (2 novembre).
#[test]
fn every_civil_day_has_an_observable_primary() {
    for (name, calendar) in calendars() {
        for year in FIRST_YEAR..=LAST_YEAR {
            let leap =
                year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
            for doy in 0u16..366 {
                let e = calendar.entry(year, doy);
                if doy == 59 && !leap {
                    assert_eq!(e.primary_index, 0, "{name} {year} : slot 59");
                    continue;
                }
                assert_ne!(e.primary_index, 0, "{name} {year} slot {doy}");
                let primary = calendar.feast(e.primary_index);
                assert!(
                    matches!(
                        primary.disposition(),
                        Disposition::Celebranda | Disposition::Alternativa
                    ),
                    "{name} {year} slot {doy}"
                );
                let secondaries = calendar.secondary_feasts(&e);
                for f in &secondaries {
                    assert!(
                        !matches!(f.nature().unwrap(), Nature::Dominica | Nature::Feria),
                        "{name} {year} slot {doy} : {}",
                        calendar.slug(f.feast_id)
                    );
                }
                for f in std::iter::once(&primary).chain(&secondaries) {
                    if f.nature().unwrap() == Nature::Commemoratio {
                        assert_eq!(
                            calendar.slug(f.feast_id),
                            "in_commemoratione_omnium_fidelium_defunctorum"
                        );
                    }
                }
            }
        }
    }
}

// Intention : les mémoires facultatives de l'octave de Noël sont conservées,
// en commémoraison ; hors des jours privilégiés, la mémoire reste une mémoire.
#[test]
fn christmas_octave_memorials_become_commemorations() {
    let calendar = general();
    for year in [2025, 2026, 2027, 2028] {
        for (day, slug) in [(29, "thomae_becket"), (31, "silvestri_i")] {
            let date = (year, 12, day);
            let e = calendar.on(date);
            let mut all = vec![calendar.feast(e.primary_index)];
            all.extend(calendar.secondary_feasts(&e));
            let feast = all
                .into_iter()
                .find(|f| calendar.slug(f.feast_id) == slug)
                .unwrap_or_else(|| panic!("{slug} perdu en {year}"));
            assert_eq!(feast.nature().unwrap(), Nature::Memoria, "{year} {slug}");
            // 31 décembre 2028 : dimanche de la Sainte Famille.
            let expected = if (year, day) == (2028, 31) {
                Disposition::Omissa
            } else {
                Disposition::Commemorabilis
            };
            assert_eq!(feast.disposition(), expected, "{year} {slug}");
        }
    }
    // Témoin : 2 janvier, mémoire obligatoire hors octave.
    assert_eq!(calendar.primary_nature((2026, 1, 2)), Nature::Memoria);
}

// Fondement normatif identifié : Notification Prot. 2671/98/L (8 décembre
// 1998). Coïncidant avec une autre mémoire obligatoire, le Cœur immaculé et
// cette mémoire deviennent toutes deux facultatives cette année-là.
#[test]
fn immaculate_heart_coincidences_make_both_memorials_optional() {
    const HEART: &str = "immaculati_cordis_beatae_mariae_virginis";
    let calendar = general();
    for (date, other) in [
        ((2026, 6, 13), "antonii_de_padova"),
        ((2027, 6, 5), "bonifatii"),
    ] {
        let e = calendar.on(date);
        let primary = calendar.feast(e.primary_index);
        let secondaries = calendar.secondary_feasts(&e);
        assert_eq!(calendar.slug(primary.feast_id), HEART, "{date:?}");
        assert_eq!(secondaries.len(), 1, "{date:?}");
        assert_eq!(calendar.slug(secondaries[0].feast_id), other, "{date:?}");
        for f in [&primary, &secondaries[0]] {
            assert_eq!(f.disposition(), Disposition::Alternativa, "{date:?}");
            assert_eq!(f.precedence().unwrap(), Precedence::MemoriaeAdLibitum);
        }
    }
}

// Invariant : le 1er janvier, sainte Marie Mère de Dieu est toujours la
// célébration principale, dans le calendrier général comme dans chaque propre
// publié. La plage commence en 1970 : le calendrier réformé entre en vigueur au
// premier dimanche de l'Avent 1969, et non au 1er janvier 1969.
#[test]
fn january_first_is_always_the_mother_of_god() {
    for (name, calendar) in calendars() {
        for year in 1970..=LAST_YEAR {
            let e = calendar.on((year, 1, 1));
            let primary = calendar.feast(e.primary_index);
            assert_eq!(
                primary.feast_id, calendar.ids[MOTHER_OF_GOD],
                "{name} {year}"
            );
            assert_eq!(
                primary.disposition(),
                Disposition::Celebranda,
                "{name} {year}"
            );
        }
    }
}
