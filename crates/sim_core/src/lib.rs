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
pub mod replay;
pub use sim_base::math;
pub use world::mapgen;

// The public surface, listed explicitly so that additions are deliberate.
pub use army::{formation_depth, Engine, Fall, MoraleState, Order, Pace, Soldier, SoldierId, SoldierState, Unit, UnitId};
pub use battle::{Battle, BattleEvent, BattleResult, Phase, Sighting, UnitResult};
pub use defs::{CombatRules, DefLibrary, EngineDef, EngineKind, MissileDef, MissileKind, UnitClass, UnitDef, BUILTIN_UNITS};
pub use math::{Vec2, Vec3};
pub use orders::{Command, CommandError, Gait, LoggedCommand, StatReload};
pub use setup::{army_budget, army_limits, max_units, ArmySetup, BattleSetup, ScenarioDef, ATTACKER_MORE, STORMERS_MORE, TIME_LIMIT_S};
pub use systems::engines::{engine_place, Shot};
pub use systems::fatigue::fatigue_combat;
pub use systems::melee::armour_factor;
pub use systems::missiles::Projectile;
pub use systems::morale::{inspiration, INSPIRING_RANGE};
pub use systems::siege::HOLD_S;
pub use world::{Building, BuildingDef, Castle, Ladder, Make, Piece, PieceKind, Post, Rect, Step, Storey, Walker};
pub use world::{MapDef, Season, Terrain, TerrainKind, TimeOfDay, Weather, Work};

// What land and naval battles have in common.
pub use sim_base::{DT, GRAVITY, SLOW_TICKS, TICK_HZ};
