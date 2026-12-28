//! App-wide state: which screen and view are active, loaded content, and
//! small presentation helpers shared by the views and the UI.
use bevy::prelude::*;
use sim_core::content::*;
use sim_core::*;
use std::path::PathBuf;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Menu,
    Battle,
    Results,
    /// The same at sea. States of their own keep land and naval systems apart.
    NavalBattle,
    NavalResults,
}

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ViewMode {
    #[default]
    TwoD,
    ThreeD,
}

/// Run condition: a battle is on, on land or at sea.
pub fn in_battle(state: Res<State<AppState>>) -> bool {
    matches!(state.get(), AppState::Battle | AppState::NavalBattle)
}

#[derive(Resource)]
pub struct Content {
    pub assets: PathBuf,
    pub maps: Vec<(String, MapDef)>,
    pub scenarios: Vec<(String, ScenarioDef)>,
    pub defs: DefLibrary,
    pub units_ron: String,
}

impl Content {
    pub fn load() -> Self {
        let assets = find_assets_dir();
        let maps = load_maps(&assets);
        let scenarios = load_scenarios(&assets);
        let (defs, units_ron) = load_units(&assets);
        info!("assets at {}: {} maps, {} scenarios, {} unit types", assets.display(), maps.len(), scenarios.len(), defs.defs.len());
        Content { assets, maps, scenarios, defs, units_ron }
    }
    pub fn map(&self, stem: &str) -> Option<&MapDef> {
        self.maps.iter().find(|(s, _)| s == stem).map(|m| &m.1)
    }
}

/// Sim (x, y) to Bevy world space for the active view.
pub fn sim_to_world(mode: ViewMode, terrain: &Terrain, p: Vec2, lift: f32) -> Vec3 {
    match mode {
        ViewMode::TwoD => Vec3::new(p.x, p.y, lift),
        ViewMode::ThreeD => Vec3::new(p.x, terrain.height_at(p) + lift, -p.y),
    }
}

pub fn saves_dir(kind: &str) -> PathBuf {
    let d = PathBuf::from(kind);
    let _ = std::fs::create_dir_all(&d);
    d
}

pub fn class_abbrev(c: UnitClass) -> &'static str {
    match c {
        UnitClass::SpearInfantry => "SPR",
        UnitClass::SwordInfantry => "SWD",
        UnitClass::PolearmInfantry => "NAG",
        UnitClass::MissileInfantry => "MSL",
        UnitClass::Cavalry => "CAV",
        UnitClass::MissileCavalry => "HAR",
        UnitClass::General => "GEN",
    }
}

pub fn morale_color(s: MoraleState) -> Color {
    match s {
        MoraleState::Steady => Color::srgb(0.3, 0.85, 0.35),
        MoraleState::Wavering => Color::srgb(0.95, 0.75, 0.2),
        MoraleState::Routing => Color::srgb(0.95, 0.3, 0.2),
        MoraleState::Shattered => Color::srgb(0.5, 0.5, 0.5),
    }
}
