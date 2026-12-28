//! Pure-Rust battle simulation. No rendering, no engine dependency.
//!
//! The world is a 2D plane plus a heightmap. Everything (units, soldiers,
//! projectiles, morale) lives here and advances in fixed ticks of [`DT`].

// Simulation subsystems. They are `impl Battle` blocks and helpers, private
// to the crate: downstream code goes through `Battle` and the re-exports
// below, so changing an internal function is not an API change.
mod army;
mod battle;
mod combat;
mod defs;
mod missiles;
mod morale;
mod movement;
mod orders;
mod pathfind;
mod rules;
mod setup;
mod spatial;
mod terrain;
mod victory;
mod visibility;

// Modules that are part of the public API and are used by path.
pub mod content;
pub mod mapgen;
pub mod math;
pub mod replay;

// The public surface, listed explicitly so that additions are deliberate.
pub use army::{formation_depth, MoraleState, Order, Soldier, SoldierId, SoldierState, Unit, UnitId};
pub use battle::{Battle, BattleEvent, BattleResult, Phase, Sighting, UnitResult};
pub use combat::armour_factor;
pub use defs::{DefLibrary, MissileDef, MissileKind, UnitClass, UnitDef, BUILTIN_UNITS};
pub use mapgen::MapDef;
pub use math::{Vec2, Vec3};
pub use missiles::Projectile;
pub use movement::fatigue_combat;
pub use orders::{Command, CommandError, LoggedCommand, StatReload};
pub use rules::CombatRules;
pub use setup::{army_budget, max_units, ArmySetup, BattleSetup, ScenarioDef, Season, TimeOfDay, Weather, ATTACKER_MORE, TIME_LIMIT_S};
pub use terrain::{Terrain, TerrainKind, Work};

/// Simulation ticks per second.
pub const TICK_HZ: u32 = 20;
/// Seconds per tick.
pub const DT: f32 = 1.0 / TICK_HZ as f32;
/// Ticks between "slow" updates (visibility, morale, AI-facing caches).
pub const SLOW_TICKS: u64 = 10;
pub const GRAVITY: f32 = 9.81;
