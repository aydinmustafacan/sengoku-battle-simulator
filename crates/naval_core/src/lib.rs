//! Battles at sea. Pure Rust like `sim_core`, deterministic, and apart from it:
//! what a company does in ranks on a hillside has nothing to say about ships.
//!
//! The sea is a plane; ships are rigid bodies on it, pushed by oars, wind and
//! current. The men who fight are simulated one by one and live in the
//! coordinates of the deck they stand on. Waves are for the eye: the rules know
//! only how rough the sea is.
//!
//! Places: x is east and y north. On a ship x is starboard, y the bow, z up
//! from the waterline.

mod battle; // the state, its tick, taking orders
mod defs; // ship types and rules
mod fleet; // ships and men
mod formation; // where a fleet's ships go
mod orders; // what commanders can say
mod route; // the way round islands
mod sea; // maps
mod setup; // what a battle starts from
mod systems; // what happens in a tick

pub mod content;
pub mod replay;

pub use battle::{Grapple, NavalBattle, NavalEvent, NavalResult, Phase, ShipReport};
pub use defs::{Crew, DeckPlan, NavalRules, ShipDef, ShipLibrary, BUILTIN_DECKS, BUILTIN_SHIPS};
pub use fleet::{Arm, Fate, Man, ManId, ManState, Order, Ship, ShipId, Spirit};
pub use formation::{Formation, Placement};
pub use orders::{Commander, NavalCommand, NavalCommandError, NavalLogged};
pub use sea::{Current, Island, Sea, SeaMap, Shoal, Shore};
pub use setup::{fleet_cost, FleetSetup, NavalScenario, NavalSetup, MAX_SHIPS};
pub use sim_base::conditions::{Season, TimeOfDay, Weather};
pub use sim_base::math::{Vec2, Vec3};
pub use sim_base::{math, noise, DT, SLOW_TICKS, TICK_HZ};
pub use systems::boarding::LEAP_S;
pub use systems::damage::SINKING_S;
pub use systems::gunnery::{Shot, ShotKind};
