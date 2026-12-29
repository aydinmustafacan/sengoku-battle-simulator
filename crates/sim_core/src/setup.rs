use crate::world::{MapDef, TimeOfDay, Weather};
use serde::{Deserialize, Serialize};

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

/// The same before a castle, which is worth many men to those within.
pub const STORMERS_MORE: u32 = 60;

/// What armies may cost on a map, and how many units they may have.
pub fn army_limits(map: &MapDef, budget: u32, attacks: bool) -> (u32, usize) {
    if map.castle.is_none() {
        return (army_budget(budget, attacks), max_units(attacks));
    }
    let more = |v: u32| if attacks { v * (100 + STORMERS_MORE) / 100 } else { v };
    (more(budget), more(20) as usize)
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
