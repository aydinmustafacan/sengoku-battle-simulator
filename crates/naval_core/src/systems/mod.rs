//! What happens in a tick, one file per concern. Each adds methods to
//! `NavalBattle`; `NavalBattle::step` says in which order they run.
pub mod boarding;
pub mod damage;
pub mod gunnery;
pub mod morale;
pub mod sailing;
pub mod victory;
