//! Pure-Rust battle simulation. No rendering, no engine dependency.
//!
//! The world is a 2D plane plus a heightmap. Everything (units, soldiers,
//! projectiles, morale) lives here and advances in fixed ticks of [`DT`].

// Private to the crate: downstream code goes through `Battle` and the re-exports
// below, so changing an internal function is not an API change.
mod army; // units and soldiers
mod battle; // the state, setting it up, commands and results
mod defs; // unit types and combat rules
mod orders; // what commanders can say
mod setup; // what a battle starts from
mod systems; // what happens in a tick
mod world; // terrain, maps, pathfinding

// Modules that are part of the public API and are used by path.
pub mod content;
pub mod math;
pub mod replay;
pub use world::mapgen;

// The public surface, listed explicitly so that additions are deliberate.
pub use army::{formation_depth, Engine, Fall, MoraleState, Order, Pace, Soldier, SoldierId, SoldierState, Unit, UnitId};
pub use battle::{Battle, BattleEvent, BattleResult, Phase, Sighting, UnitResult};
pub use defs::{CombatRules, DefLibrary, EngineDef, EngineKind, MissileDef, MissileKind, UnitClass, UnitDef, BUILTIN_UNITS};
pub use math::{Vec2, Vec3};
pub use orders::{Command, CommandError, LoggedCommand, StatReload};
pub use setup::{army_budget, army_limits, max_units, ArmySetup, BattleSetup, ScenarioDef, ATTACKER_MORE, STORMERS_MORE, TIME_LIMIT_S};
pub use systems::engines::{engine_place, Shot};
pub use systems::fatigue::fatigue_combat;
pub use systems::melee::armour_factor;
pub use systems::missiles::Projectile;
pub use systems::siege::HOLD_S;
pub use world::{Castle, Ladder, Piece, PieceKind, Post, Rect, Step, Storey, Walker};
pub use world::{MapDef, Season, Terrain, TerrainKind, TimeOfDay, Weather, Work};

/// Simulation ticks per second.
pub const TICK_HZ: u32 = 20;
/// Seconds per tick.
pub const DT: f32 = 1.0 / TICK_HZ as f32;
/// Ticks between "slow" updates (visibility, morale, AI-facing caches).
pub const SLOW_TICKS: u64 = 10;
pub const GRAVITY: f32 = 9.81;
