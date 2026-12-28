//! Automated play-testing: scripted input (`--input-script`) and session
//! recording (`--record-script`). Optional: the `game` binary only links it
//! with the `devtools` feature.
pub mod naval;
pub mod record;
mod script;
mod sturdy;
mod validate;

pub use record::RecordPlugin;
pub use script::ScriptPlugin;
