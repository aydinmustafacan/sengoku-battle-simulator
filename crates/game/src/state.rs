//! Shared game state: loaded content, the running battle, view mode.
use ai::{AiCommander, Difficulty};
use bevy::prelude::*;
use sim_core::content::*;
use sim_core::*;
use sim_core::Command;
use std::path::PathBuf;

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AppState {
    #[default]
    Menu,
    Battle,
    Results,
}

#[derive(States, Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ViewMode {
    #[default]
    TwoD,
    ThreeD,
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

/// A logged message shown in the battle log.
pub struct LogLine {
    pub time: f32,
    pub text: String,
    pub good: bool,
}

pub enum Playback {
    Live,
    /// Watching a replay: commands come from the log, input is disabled.
    Replay { log: Vec<LoggedCommand>, cursor: usize, final_tick: u64 },
}

#[derive(Resource)]
pub struct BattleRes {
    pub battle: Battle,
    pub ai: AiCommander,
    /// When spectating, the player's side is commanded by this AI.
    pub player_ai: Option<AiCommander>,
    pub player: u8,
    pub speed: f32,
    pub paused: bool,
    pub acc: f32,
    pub alpha: f32,
    /// Soldier positions before the latest tick (render interpolation).
    pub prev: Vec<Vec2>,
    pub selection: Vec<UnitId>,
    pub groups: [Vec<UnitId>; 10],
    pub playback: Playback,
    pub units_ron: String,
    pub log: Vec<LogLine>,
    /// Events from ticks run this frame (effects, audio).
    pub frame_events: Vec<BattleEvent>,
    pub fog_of_war: bool,
    pub show_ai_debug: bool,
    pub tutorial: bool,
    pub title: String,
    pub hovered: Option<UnitId>,
    pub units_mtime: Option<std::time::SystemTime>,
    pub reload_timer: f32,
    pub difficulty: Difficulty,
    pub saved_replay: Option<PathBuf>,
    /// Rejected player commands (shown to input scripts).
    pub cmd_errors: Vec<String>,
}

impl BattleRes {
    pub fn new(battle: Battle, ai: AiCommander, units_ron: String, title: String, difficulty: Difficulty) -> Self {
        let prev = battle.soldiers.iter().map(|s| s.pos).collect();
        BattleRes {
            battle,
            ai,
            player_ai: None,
            player: 0,
            speed: 1.0,
            paused: false,
            acc: 0.0,
            alpha: 1.0,
            prev,
            selection: Vec::new(),
            groups: Default::default(),
            playback: Playback::Live,
            units_ron,
            log: Vec::new(),
            frame_events: Vec::new(),
            fog_of_war: true,
            show_ai_debug: false,
            tutorial: false,
            title,
            hovered: None,
            units_mtime: None,
            reload_timer: 0.0,
            difficulty,
            saved_replay: None,
            cmd_errors: Vec::new(),
        }
    }
    pub fn is_replay(&self) -> bool {
        matches!(self.playback, Playback::Replay { .. })
    }
    /// Interpolated soldier position.
    pub fn soldier_pos(&self, i: usize) -> Vec2 {
        let cur = self.battle.soldiers[i].pos;
        match self.prev.get(i) {
            Some(p) if p.distance_squared(cur) < 100.0 => p.lerp(cur, self.alpha),
            _ => cur,
        }
    }
    /// Can the player see this unit?
    pub fn unit_visible(&self, unit: UnitId) -> bool {
        let u = &self.battle.units[unit as usize];
        u.side == self.player || !self.fog_of_war || self.battle.visible[self.player as usize][unit as usize]
    }
    pub fn push_log(&mut self, text: String, good: bool) {
        let time = self.battle.time_s();
        self.log.push(LogLine { time, text, good });
        if self.log.len() > 60 {
            self.log.remove(0);
        }
    }
    pub fn issue(&mut self, cmd: Command) {
        if self.is_replay() {
            return;
        }
        if let Err(e) = self.battle.issue(self.player, cmd.clone()) {
            self.cmd_errors.push(format!("{cmd:?}: {e:?}"));
        }
    }
    pub fn side_color(&self, side: u8) -> Color {
        let c = self.battle.setup.armies[side as usize].color;
        Color::srgb(c[0], c[1], c[2])
    }
}

/// Sim (x, y) to Bevy world space for the active view.
pub fn sim_to_world(mode: ViewMode, terrain: &Terrain, p: Vec2, lift: f32) -> Vec3 {
    match mode {
        ViewMode::TwoD => Vec3::new(p.x, p.y, lift),
        ViewMode::ThreeD => Vec3::new(p.x, terrain.height_at(p) + lift, -p.y),
    }
}

/// Marker for the camera used for picking (either view).
#[derive(Component)]
pub struct MainCam;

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
