//! Finding and reading the assets folder.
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

/// Every `.ron` file in a folder by name, in order; what can't be read is reported and left out.
pub fn load_dir<T>(dir: &Path, parse: impl Fn(&str) -> Result<T, String>) -> Vec<(String, T)> {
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
