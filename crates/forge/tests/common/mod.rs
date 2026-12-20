//! Ressources partagées par les suites qui compilent un calendrier romain
//! synthétique.

use std::fs;
use std::path::Path;

/// Baptême du Seigneur : définition de référence du corpus réel, réutilisée
/// telle quelle. La Forge exige exactement une occurrence de cette
/// célébration en janvier dans tout calendrier romain compilé.
pub const BAPTISMA_YAML: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../corpus/romanus/generale/temporale/in_baptismate_domini.yaml"
));

/// Libellé latin du Baptême, obligatoire pour toute célébration temporale
/// (`I18nNoLatinLabel` sinon). Aucune autre locale n'est installée.
pub const BAPTISMA_LABEL_LA: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../corpus/romanus/generale/i18n/la/in_baptismate_domini.yaml"
));

/// Installe le Baptême (définition et libellé latin) dans le `generale` du
/// rite synthétique `rite_root`.
pub fn install_baptisma(rite_root: &Path) {
    for (relative, content) in [
        (
            "generale/temporale/in_baptismate_domini.yaml",
            BAPTISMA_YAML,
        ),
        (
            "generale/i18n/la/in_baptismate_domini.yaml",
            BAPTISMA_LABEL_LA,
        ),
    ] {
        let path = rite_root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
}
