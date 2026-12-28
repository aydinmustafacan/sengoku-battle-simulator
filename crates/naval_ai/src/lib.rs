//! The enemy admiral. It sees only what its fleet sees and gives the orders a
//! player could give; the rules live in `naval_core`.
//!
//! It draws up the fleet, brings it on together, then gives every ship an
//! enemy: enough boats around each big ship, boarders where the odds are good,
//! fire from a distance where they aren't.

mod admiral;
mod fleets;

pub use admiral::{Admiral, Difficulty};
pub use fleets::compose_fleet;
