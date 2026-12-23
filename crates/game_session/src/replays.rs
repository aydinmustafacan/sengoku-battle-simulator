//! Saving finished battles and watching them again.
use crate::{start, Commanders};
use bevy::prelude::Commands;
use game_core::session::BattleSession;
use game_core::state::saves_dir;
use sim_core::replay::{Replay, ReplayPlayer};
use std::path::{Path, PathBuf};

/// Writes the battle to `replays/` and returns the file.
pub fn save_replay(session: &BattleSession) -> std::io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let path = saves_dir("replays").join(format!("battle_{stamp}.ron"));
    std::fs::write(&path, Replay::from_battle(&session.battle, &session.units_ron).to_ron())?;
    Ok(path)
}

/// Like `start_battle`, for a saved replay.
pub fn start_replay(commands: &mut Commands, path: &Path) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let title = format!("Replay: {}", path.file_stem().unwrap_or_default().to_string_lossy());
    watch(commands, Replay::from_ron(&text)?, title)
}

pub(crate) fn watch(commands: &mut Commands, replay: Replay, title: String) -> Result<(), String> {
    let (battle, player) = ReplayPlayer::start(&replay)?;
    let mut session = BattleSession::new(battle, replay.units_ron, title);
    session.replay = true;
    session.fog_of_war = false;
    start::insert(commands, session, Commanders::Replay(player));
    Ok(())
}
