//! Saving finished battles and watching them again.
use crate::{start, Admirals, NavalSession};
use bevy::prelude::Commands;
use game_core::state::{saves_dir, NAVAL_REPLAY};
use naval_core::replay::{NavalReplay, NavalReplayPlayer};
use std::path::{Path, PathBuf};

/// Whether a file in `replays/` is of a battle at sea.
pub fn is_naval(path: &Path) -> bool {
    path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(NAVAL_REPLAY))
}

/// Writes the battle to `replays/` and returns the file.
pub fn save_replay(session: &NavalSession) -> std::io::Result<PathBuf> {
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let path = saves_dir("replays").join(format!("{NAVAL_REPLAY}{stamp}.ron"));
    std::fs::write(&path, NavalReplay::from_battle(&session.battle, &session.files).to_ron())?;
    Ok(path)
}

/// Like `start_battle`, for a saved replay.
pub fn start_replay(commands: &mut Commands, path: &Path) -> Result<(), String> {
    let replay = NavalReplay::from_ron(&std::fs::read_to_string(path).map_err(|e| e.to_string())?)?;
    let (battle, player) = NavalReplayPlayer::start(&replay)?;
    let title = format!("Replay: {}", path.file_stem().unwrap_or_default().to_string_lossy());
    let mut session = NavalSession::new(battle, [replay.ships_ron, replay.decks_ron], title);
    session.replay = true;
    session.fog_of_war = false;
    start::insert(commands, session, Admirals::Replay(player));
    Ok(())
}
