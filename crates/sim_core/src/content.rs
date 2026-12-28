//! Loading maps, scenarios and unit files from the assets folder.
use crate::defs::{DefLibrary, BUILTIN_UNITS};
use crate::setup::ScenarioDef;
use crate::world::MapDef;
use std::path::{Path, PathBuf};

/// Finds the `assets` folder: next to the executable, in the working
/// directory, or in the source tree.
pub fn find_assets_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(p) = std::env::var("BATTLE_ASSETS") {
        candidates.push(PathBuf::from(p));
    }
    candidates.push(PathBuf::from("assets"));
    if let Ok(exe) = std::env::current_exe() {
        if let Some(d) = exe.parent() {
            candidates.push(d.join("assets"));
            candidates.push(d.join("../../assets"));
        }
    }
    candidates.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets"));
    candidates.into_iter().find(|p| p.join("maps").is_dir()).unwrap_or_else(|| PathBuf::from("assets"))
}

fn load_dir<T>(dir: &Path, parse: impl Fn(&str) -> Result<T, String>) -> Vec<(String, T)> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        let mut paths: Vec<PathBuf> = rd.filter_map(|e| e.ok().map(|e| e.path())).collect();
        paths.sort();
        for p in paths {
            if p.extension().and_then(|e| e.to_str()) != Some("ron") {
                continue;
            }
            let stem = p.file_stem().unwrap().to_string_lossy().to_string();
            match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|t| parse(&t)) {
                Ok(v) => out.push((stem, v)),
                Err(e) => eprintln!("failed to load {}: {e}", p.display()),
            }
        }
    }
    out
}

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
