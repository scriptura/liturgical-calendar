# liturgical-calendar

Façade Rust du calendrier liturgique catholique (Novus Ordo) : lecture, à l'exécution, d'artefacts précompilés `.kald` (structure) et `.lits` (libellés).

Ce crate ne contient aucune règle liturgique et ne lit pas de corpus YAML. Il consomme des artefacts déjà résolus, produits par la Forge.

## Rôle de la façade

`liturgical-calendar` ré-exporte l'API de lecture de [`liturgical-calendar-core`](../core/README.md) sous un seul nom de dépendance. C'est le point d'entrée recommandé pour une application Rust : les noms et les signatures sont ceux du Core.

Ce que la façade ré-exporte :

- les fonctions de lecture : `kal_validate_header`, `kal_read_entry`, `kal_read_feast`, `kal_read_secondary` ;
- les structures `Header`, `TimelineEntry`, `FeastEntry` ;
- les codes de retour `KAL_ENGINE_OK`, `KAL_ERR_NULL_PTR`, `KAL_ERR_BUF_TOO_SMALL`, `KAL_ERR_MAGIC`, `KAL_ERR_VERSION`, `KAL_ERR_CHECKSUM`, `KAL_ERR_FILE_SIZE`, `KAL_ERR_INDEX_OOB`, `KAL_ERR_POOL_OOB`, `KAL_ERR_RESERVED` et `KAL_ERR_SCHEMA` ;
- les types de domaine `Color`, `DomainError`, `LiturgicalPeriod`, `Nature`, `Precedence` ;
- le module `lits_provider` (lecture des libellés) : `LitsProvider`, `LitsEntry`, `LitsError`, `KalLitsHandle`.

Ce qu'elle ne ré-exporte pas : `kal_scan_flags` (filtrage par flags sur une plage d'années), `kal_validate_header_fast` (validation structurelle sans SHA-256), les fonctions C-ABI `kal_open_pair` et `kal_lits_get` (ouverture de paire et lecture par poignée, pour les hôtes non Rust), ni les codes `KAL_ERR_RITE`, `KAL_ERR_COMPAT_MISMATCH`, `KAL_ERR_LITS_*` et `KAL_LITS_ABSENT`. Pour les utiliser, dépendre directement de `liturgical-calendar-core`. Depuis Rust, `LitsProvider` suffit : il valide le `.lits` et expose l'appariement par `matches`.

Le contrat détaillé des fonctions, des structures et des codes de retour est documenté dans le [README du Core](../core/README.md).

## Installation

- Version du crate : Voir le manifeste du workspace. Le crate est publié sur [crates.io](https://crates.io/crates/liturgical-calendar).
- Aucune feature Cargo n'est déclarée.
- Le crate est `no_std` ; les exemples ci-dessous utilisent `std` pour charger les fichiers.

## Préparation des données

Le crate ne fournit aucun artefact. Les fichiers `.kald` (un par propre compilé) et `.lits` (un par locale) sont produits par la Forge à partir du corpus YAML ; leur production est décrite dans le [README de la Forge](../forge/README.md) et la vue d'ensemble dans le [README du workspace](../../docs/README.md).

Le `.lits` doit provenir de la même compilation que le `.kald` : leur appariement se vérifie par le `compat_id` du `.lits`, égal au `checksum` de 32 octets du `.kald` (`LitsProvider::matches`, voir l'exemple). Cet appariement atteste la compatibilité, ni la fraîcheur des libellés ni l'authenticité des fichiers.

## Utilisation

Les fonctions `kal_*` sont `unsafe extern "C"` : le contrat de pointeurs est celui de la C-ABI du Core, y compris depuis Rust. Le consommateur valide le `.kald` une fois au chargement, puis effectue ses lectures.

```rust
use core::mem::MaybeUninit;
use liturgical_calendar::lits_provider::LitsProvider;
use liturgical_calendar::{
    FeastEntry, Header, KAL_ENGINE_OK, TimelineEntry, kal_read_entry, kal_read_feast,
    kal_validate_header,
};

fn main() {
    // Octets chargés par l'application (fichier, ressource embarquée, réseau…).
    let kald = std::fs::read("romanus_generale.kald").unwrap();
    let lits = std::fs::read("romanus_generale_la.lits").unwrap();

    // 1. Validation complète du .kald (SHA-256 compris), une seule fois.
    let mut header = MaybeUninit::<Header>::uninit();
    let rc = unsafe { kal_validate_header(kald.as_ptr(), kald.len(), header.as_mut_ptr()) };
    assert_eq!(rc, KAL_ENGINE_OK);
    let header = unsafe { header.assume_init() };

    // 2. Validation complète du .lits (une seule fois), puis appariement :
    //    `matches` compare son `compat_id` (32 octets) au checksum du .kald.
    let provider = LitsProvider::new(&lits).expect(".lits invalide");
    assert!(provider.matches(&header), ".lits d'un autre .kald");

    // 3. Occurrence d'un jour : année, puis jour de l'année 0-based (366 emplacements).
    let mut entry = TimelineEntry::zeroed();
    let rc = unsafe { kal_read_entry(kald.as_ptr(), kald.len(), 2025, 160, &mut entry) };
    assert_eq!(rc, KAL_ENGINE_OK);

    // `primary_index == 0` : aucun principal (en pratique, le slot de remplissage).
    if !entry.is_padding() {
        // 4. Invariants de la célébration principale.
        let mut feast = FeastEntry::zeroed();
        let rc = unsafe {
            kal_read_feast(kald.as_ptr(), kald.len(), entry.primary_index, &mut feast)
        };
        assert_eq!(rc, KAL_ENGINE_OK);
        println!(
            "{:?} {:?} {:?}",
            feast.precedence().unwrap(),
            feast.nature().unwrap(),
            feast.color().unwrap()
        );

        // 5. Libellé : `Ok(None)` est une absence réelle ; `Err` est une anomalie,
        //    jamais une absence de traduction.
        match provider.get(feast.feast_id, 2025) {
            Ok(Some(l)) => println!("{} {:?}", l.label, l.annotation),
            Ok(None) => println!("aucun libellé pour cette célébration et cette année"),
            Err(e) => panic!("anomalie de lecture du .lits : {e:?}"),
        }
    }
}
```

Cet exemple a été compilé et exécuté contre des artefacts produits par la Forge (`romanus_generale.kald` et `romanus_generale_la.lits`).

Pour les célébrations secondaires d'un jour (`kal_read_secondary`), les domaines des énumérations et le modèle de lecture, voir le [README du Core](../core/README.md).

## Intégration C

Cette façade n'intervient pas dans l'intégration C. L'interface C-ABI, le rôle de l'en-tête `kal_engine.h` et la contrainte d'une bibliothèque native sont décrits dans le [README du Core](../core/README.md).

## Stabilité

La surface API de ce crate est évolutive et n'est pas stabilisée à ce stade : signatures et contrats peuvent changer entre versions.
