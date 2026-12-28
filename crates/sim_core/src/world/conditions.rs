//! Weather, time of day and season.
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
