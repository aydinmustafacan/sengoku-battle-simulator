//! Applies edits of `units.ron` to the running battle.
use bevy::prelude::*;
use game_core::session::BattleSession;
use game_core::state::Content;
use sim_core::content::units_path;
use std::time::SystemTime;

#[derive(Resource, Default)]
pub(crate) struct UnitFileWatch {
    modified: Option<SystemTime>,
    next_check: f32,
}

pub(crate) fn reset_watch(mut watch: ResMut<UnitFileWatch>) {
    *watch = UnitFileWatch::default();
}

pub(crate) fn hot_reload_units(
    time: Res<Time>,
    content: Res<Content>,
    mut watch: ResMut<UnitFileWatch>,
    mut session: ResMut<BattleSession>,
) {
    // A replay brings its own stats and reloads.
    if session.replay {
        return;
    }
    watch.next_check -= time.delta_secs();
    if watch.next_check > 0.0 {
        return;
    }
    watch.next_check = 1.0;
    let path = units_path(&content.assets);
    let Ok(modified) = std::fs::metadata(&path).and_then(|m| m.modified()) else { return };
    let before = watch.modified.replace(modified);
    if before.is_none_or(|b| b == modified) {
        return;
    }
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    match session.battle.reload_stats(&text) {
        Ok(n) => session.push_log(format!("Unit stats reloaded ({n} types)"), true),
        Err(e) => session.push_log(format!("units.ron error: {e}"), false),
    }
}
