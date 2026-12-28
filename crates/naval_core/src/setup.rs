use crate::defs::ShipLibrary;
use crate::sea::SeaMap;
use serde::{Deserialize, Serialize};
use sim_base::conditions::{TimeOfDay, Weather};

/// Most ships a side.
pub const MAX_SHIPS: usize = 20;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FleetSetup {
    pub name: String,
    pub color: [f32; 3],
    /// Ids of ship types. The first one is the flagship.
    pub ships: Vec<String>,
}

/// Everything needed to start (and therefore replay) a battle.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct NavalSetup {
    pub map: SeaMap,
    pub fleets: [FleetSetup; 2],
    pub seed: u64,
    pub weather: Weather,
    pub time_of_day: TimeOfDay,
    /// 0 for no limit.
    pub time_limit_s: f32,
    /// The side that must win before the time is up. If there is none, whoever
    /// has more left then wins.
    pub attacker: Option<u8>,
}

/// A battle from a file. Side 0 is the player.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavalScenario {
    pub name: String,
    pub year: u32,
    pub description: String,
    /// File name of the map.
    pub map: String,
    pub fleets: (FleetSetup, FleetSetup),
    pub weather: Weather,
    pub time_of_day: TimeOfDay,
    pub time_limit_s: f32,
    pub attacker: Option<u8>,
    pub seed: u64,
}

impl NavalScenario {
    pub fn from_ron(s: &str) -> Result<Self, String> {
        ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME).from_str(s).map_err(|e| e.to_string())
    }

    pub fn setup(&self, map: SeaMap) -> NavalSetup {
        NavalSetup {
            map,
            fleets: [self.fleets.0.clone(), self.fleets.1.clone()],
            seed: self.seed,
            weather: self.weather,
            time_of_day: self.time_of_day,
            time_limit_s: self.time_limit_s,
            attacker: self.attacker,
        }
    }
}

pub fn fleet_cost(lib: &ShipLibrary, ships: &[String]) -> u32 {
    ships.iter().filter_map(|s| lib.index(s)).map(|i| lib.defs[i].cost).sum()
}
