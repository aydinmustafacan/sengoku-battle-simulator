//! Loading maps, scenarios and unit files from the assets folder.
use crate::defs::{DefLibrary, BUILTIN_UNITS};
use crate::setup::ScenarioDef;
use crate::world::MapDef;
pub use sim_base::content::find_assets_dir;
use sim_base::content::load_dir;
use std::path::{Path, PathBuf};

pub fn load_maps(assets: &Path) -> Vec<(String, MapDef)> {
    let mut maps = load_dir(&assets.join("maps"), MapDef::from_ron);
    // Whoever just takes the first ones wants a field, not a castle.
    maps.sort_by_key(|(_, m)| m.castle.is_some());
    if maps.is_empty() {
        maps.push(("test_field".into(), MapDef::test_field()));
    }
    maps
}

pub fn load_scenarios(assets: &Path) -> Vec<(String, ScenarioDef)> {
    load_dir(&assets.join("scenarios"), ScenarioDef::from_ron)
}

pub fn units_path(assets: &Path) -> PathBuf {
    assets.join("data/units.ron")
}

/// Unit definitions from disk (falls back to the built-in copy). Returns the
/// raw text too, so it can be embedded in replays.
pub fn load_units(assets: &Path) -> (DefLibrary, String) {
    if let Ok(text) = std::fs::read_to_string(units_path(assets)) {
        match DefLibrary::from_ron(&text) {
            Ok(lib) => return (lib, text),
            Err(e) => eprintln!("units.ron invalid, using built-in: {e}"),
        }
    }
    (DefLibrary::builtin(), BUILTIN_UNITS.to_string())
}
