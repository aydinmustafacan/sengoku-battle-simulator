//! Difficulty levels and AI configuration.
use crate::params::AiParams;
use crate::personality::Personality;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Difficulty {
    Easy,
    Normal,
    Hard,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Difficulty::Easy => "Easy",
            Difficulty::Normal => "Normal",
            Difficulty::Hard => "Hard",
        }
    }
    /// Ticks between AI decisions (its reaction time).
    pub(crate) fn think_interval(self) -> u64 {
        match self {
            Difficulty::Easy => 80,
            Difficulty::Normal => 40,
            Difficulty::Hard => 20,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AiConfig {
    pub difficulty: Difficulty,
    /// See through fog of war.
    pub cheat_vision: bool,
    pub params: AiParams,
    pub personality: Personality,
}

impl AiConfig {
    /// A fair opponent: it sees only what its units see.
    pub fn new(difficulty: Difficulty) -> Self {
        AiConfig { difficulty, cheat_vision: false, params: AiParams::default(), personality: Personality::Balanced }
    }
}

/// Developer switch for measuring what each behaviour is worth: the
/// `AI_ABLATE` environment variable lists behaviours to turn off, e.g.
/// `AI_ABLATE=missile_defence,reserve` (see `headless duel`). Names:
/// rest, no_chase, missile_defence, refuse_flank, reserve, forest, receive, roles,
/// influence, composition, manoeuvres, restless; and Hard's skills: fire, stand,
/// regroup, dodge, pursuit, assault, targets, judge.
pub(crate) fn ablated(_name: &str) -> bool {
    false // the frozen AI is always complete
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig::new(Difficulty::Normal)
    }
}
