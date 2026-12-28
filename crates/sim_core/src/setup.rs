use crate::mapgen::MapDef;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weather {
    Clear,
    Rain,
    Fog,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TimeOfDay {
    Day,
    Dusk,
    Night,
}

/// Only changes how a map looks: grass, trees, snow. Battles go the same way
/// in all of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Season {
    Spring,
    #[default]
    Summer,
    Autumn,
    Winter,
}

impl Season {
    pub const ALL: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];

    pub fn label(self) -> &'static str {
        match self {
            Season::Spring => "Spring",
            Season::Summer => "Summer",
            Season::Autumn => "Autumn",
            Season::Winter => "Winter",
        }
    }

    pub fn parse(name: &str) -> Option<Season> {
        Season::ALL.into_iter().find(|s| s.label().eq_ignore_ascii_case(name))
    }

    /// What this weather is called now: in winter rain falls as snow.
    pub fn weather_label(self, weather: Weather) -> &'static str {
        if self.snows(weather) {
            "Snow"
        } else {
            weather.label()
        }
    }

    pub fn snows(self, weather: Weather) -> bool {
        self == Season::Winter && weather == Weather::Rain
    }
}

impl Weather {
    pub fn label(self) -> &'static str {
        match self {
            Weather::Clear => "Clear",
            Weather::Rain => "Rain",
            Weather::Fog => "Fog",
        }
    }
    pub fn sight_factor(self) -> f32 {
        match self {
            Weather::Clear => 1.0,
            Weather::Rain => 0.75,
            Weather::Fog => 0.35,
        }
    }
    /// Probability that a matchlock fails to fire.
    pub fn misfire_chance(self) -> f32 {
        match self {
            Weather::Rain => 0.7,
            Weather::Fog => 0.1,
            Weather::Clear => 0.02,
        }
    }
    pub fn accuracy_factor(self) -> f32 {
        match self {
            Weather::Rain => 0.85,
            _ => 1.0,
        }
    }
    pub fn fatigue_factor(self) -> f32 {
        match self {
            Weather::Rain => 1.2,
            _ => 1.0,
        }
    }
}

impl TimeOfDay {
    pub fn label(self) -> &'static str {
        match self {
            TimeOfDay::Day => "Day",
            TimeOfDay::Dusk => "Dusk",
            TimeOfDay::Night => "Night",
        }
    }
    pub fn sight_factor(self) -> f32 {
        match self {
            TimeOfDay::Day => 1.0,
            TimeOfDay::Dusk => 0.75,
            TimeOfDay::Night => 0.45,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ArmySetup {
    pub name: String,
    pub color: [f32; 3],
    /// Unit definition ids. A `hatamoto` (general) is added if missing.
    pub units: Vec<String>,
    /// Don't add a general automatically (tests, special scenarios).
    #[serde(default)]
    pub no_general: bool,
}

/// How long a battle lasts at most, unless it says otherwise: see
/// docs/adr/0006-thirty-minutes.md.
pub const TIME_LIMIT_S: f32 = 30.0 * 60.0;

/// By how many percent an attacker's army may be bigger. With equal armies
/// standing still is the stronger choice. How much it takes depends on the
/// `CombatRules`: see docs/adr/0005-slower-fights-and-weaker-missiles.md.
pub const ATTACKER_MORE: u32 = 10;

/// What an army may cost.
pub fn army_budget(budget: u32, attacks: bool) -> u32 {
    if attacks {
        budget * (100 + ATTACKER_MORE) / 100
    } else {
        budget
    }
}

/// How many units an army may have, the general included.
pub fn max_units(attacks: bool) -> usize {
    army_budget(20, attacks) as usize
}

fn d_limit() -> f32 {
    TIME_LIMIT_S
}

/// For replays that don't say.
fn d_old_limit() -> f32 {
    40.0 * 60.0
}

/// Everything needed to start (and therefore replay) a battle.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct BattleSetup {
    pub map: MapDef,
    pub armies: [ArmySetup; 2],
    pub seed: u64,
    pub weather: Weather,
    pub time_of_day: TimeOfDay,
    /// 0 for no limit.
    #[serde(default = "d_old_limit")]
    pub time_limit_s: f32,
    /// The side that must win before the time is up. None in replays from
    /// before there were roles, which are played back by the old rules.
    #[serde(default)]
    pub attacker: Option<u8>,
}

/// A pre-made battle, e.g. a historical scenario or the tutorial.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct ScenarioDef {
    pub name: String,
    pub description: String,
    /// File stem of a map in assets/maps.
    pub map: String,
    pub armies: [ArmySetup; 2],
    pub weather: Weather,
    pub time_of_day: TimeOfDay,
    /// 0 for no limit.
    #[serde(default = "d_limit")]
    pub time_limit_s: f32,
    /// Index into `armies`; the player has the first one.
    #[serde(default)]
    pub attacker: u8,
    /// The personalities of the two generals when the AI commands, by name
    /// (see `ai::Personality`).
    pub generals: (String, String),
    #[serde(default)]
    pub tutorial: bool,
}

impl ScenarioDef {
    pub fn from_ron(text: &str) -> Result<Self, String> {
        ron::from_str(text).map_err(|e| e.to_string())
    }
}
