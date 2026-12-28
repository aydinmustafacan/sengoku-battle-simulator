//! The ground of a battle and finding one's way on it.
//!
//! Nothing here knows of units, orders or battles: besides its own files, `world`
//! uses only `math`. Keep it so, and it can become a crate of its own.
pub(crate) mod castle;
mod conditions;
mod flow;
pub mod mapgen;
mod pathfind;

mod spatial;
mod terrain;

pub use castle::{Castle, Ladder, Piece, PieceKind, Post, Rect, Step, Storey, Walker};
pub use conditions::{Season, TimeOfDay, Weather};
pub(crate) use flow::Flow;
pub use mapgen::MapDef;
pub(crate) use pathfind::{find_path, path_length};
pub(crate) use spatial::SpatialGrid;
pub use terrain::{Terrain, TerrainKind, Work};
