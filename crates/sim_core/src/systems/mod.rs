//! What happens in a tick: one file for each system. They are `impl Battle`
//! blocks, and `Battle::step` calls their `update_*` functions in a fixed order,
//! on which the outcome of a battle depends.
pub(crate) mod engines;
pub(crate) mod fatigue;
pub(crate) mod fire;
mod manoeuvre;
pub(crate) mod melee;
pub(crate) mod missiles;
pub(crate) mod morale;
pub(crate) mod siege;
mod steering;
mod victory;
mod visibility;
