//! What happens in a tick: one file for each system. They are `impl Battle`
//! blocks, and `Battle::step` calls their `update_*` functions in a fixed order,
//! on which the outcome of a battle depends.
pub(crate) mod fatigue;
mod manoeuvre;
pub(crate) mod melee;
pub(crate) mod missiles;
mod morale;
mod steering;
mod victory;
mod visibility;
