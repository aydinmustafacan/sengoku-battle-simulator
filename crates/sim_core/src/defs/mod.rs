//! What units and rules are: the contents of `units.ron`.
mod rules;
mod units;

pub use rules::CombatRules;
pub use units::{DefLibrary, EngineDef, EngineKind, MissileDef, MissileKind, UnitClass, UnitDef, BUILTIN_UNITS};
