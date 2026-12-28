//! Loading sea maps, scenarios and ships from `assets/naval`.
use crate::defs::{ShipLibrary, BUILTIN_DECKS, BUILTIN_SHIPS};
use crate::sea::SeaMap;
use crate::setup::NavalScenario;
pub use sim_base::content::find_assets_dir;
use sim_base::content::load_dir;
use std::path::Path;

pub fn load_sea_maps(assets: &Path) -> Vec<(String, SeaMap)> {
    let mut maps = load_dir(&assets.join("naval/maps"), SeaMap::from_ron);
    if maps.is_empty() {
        maps.push(("open_water".into(), SeaMap::open(1600.0, 1400.0)));
    }
    maps
}

pub fn load_naval_scenarios(assets: &Path) -> Vec<(String, NavalScenario)> {
    load_dir(&assets.join("naval/scenarios"), NavalScenario::from_ron)
}

/// The ships, and the text of both files, which replays keep.
pub fn load_ships(assets: &Path) -> (ShipLibrary, [String; 2]) {
    let read = |f: &str| std::fs::read_to_string(assets.join("naval").join(f)).map_err(|e| format!("{f}: {e}"));
    let loaded = read("ships.ron").and_then(|s| {
        let d = read("decks.ron")?;
        Ok((ShipLibrary::from_ron(&s, &d)?, [s, d]))
    });
    loaded.unwrap_or_else(|e| {
        eprintln!("{e}; using the built-in ships");
        (ShipLibrary::builtin(), [BUILTIN_SHIPS.to_string(), BUILTIN_DECKS.to_string()])
    })
}
