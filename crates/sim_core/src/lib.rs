//! Pure-Rust battle simulation. No rendering, no engine dependency.
//!
//! The world is a 2D plane plus a heightmap. Everything (units, soldiers,
//! projectiles, morale) lives here and advances in fixed ticks of [`DT`].

pub mod army;
pub mod battle;
pub mod combat;
pub mod content;
pub mod defs;
pub mod mapgen;
pub mod math;
pub mod missiles;
pub mod morale;
pub mod movement;
pub mod orders;
pub mod pathfind;
pub mod replay;
pub mod setup;
pub mod spatial;
pub mod terrain;
pub mod visibility;

pub use army::*;
pub use battle::*;
pub use defs::*;
pub use mapgen::MapDef;
pub use math::{Vec2, Vec3};
pub use orders::*;
pub use setup::*;
pub use terrain::*;

/// Simulation ticks per second.
pub const TICK_HZ: u32 = 20;
/// Seconds per tick.
pub const DT: f32 = 1.0 / TICK_HZ as f32;
/// Ticks between "slow" updates (visibility, morale, AI-facing caches).
pub const SLOW_TICKS: u64 = 10;
pub const GRAVITY: f32 = 9.81;
