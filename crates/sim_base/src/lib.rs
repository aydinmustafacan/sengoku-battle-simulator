//! What every simulation of a battle needs, on land (`sim_core`) or at sea
//! (`naval_core`): vectors, a hash of the state, a grid to find neighbours in,
//! ballistics, noise, weather and the length of a tick.
//!
//! Nothing here knows of units, ships or orders. What only one of them needs
//! belongs in that one.
pub mod ballistics;
pub mod conditions;
pub mod content;
pub mod math;
pub mod noise;
pub mod spatial;

/// Simulation ticks per second.
pub const TICK_HZ: u32 = 20;
/// Seconds per tick.
pub const DT: f32 = 1.0 / TICK_HZ as f32;
/// Ticks between "slow" updates (visibility, morale, AI-facing caches).
pub const SLOW_TICKS: u64 = 10;
pub const GRAVITY: f32 = 9.81;
