//! Difficulty levels and AI configuration.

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
}

/// `AI_ABLATE` is for the live AI: the benchmark always plays in full.
pub(crate) fn ablated(_: &str) -> bool {
    false
}

impl Default for AiConfig {
    fn default() -> Self {
        AiConfig { difficulty: Difficulty::Normal, cheat_vision: false }
    }
}
