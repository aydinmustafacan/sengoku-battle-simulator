//! Runs the simulation on a fixed timestep inside Bevy, drives the AI,
//! feeds replays and hot-reloads unit stats.
use crate::state::*;
use bevy::prelude::*;
use sim_core::content::units_path;
use sim_core::*;

pub struct BridgePlugin;

/// The simulation step. Order within a frame: cursor -> player input -> sim
/// -> rendering / audio. Without this the scheduler could run the sim before
/// or after this frame's clicks, so orders landed a tick early or late at random.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct SimSet;

impl Plugin for BridgePlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(Update, SimSet.after(crate::input::InputSet))
            .add_systems(Update, (step_sim, hot_reload_units).chain().in_set(SimSet).run_if(in_state(AppState::Battle)));
    }
}

fn step_sim(time: Res<Time>, mut br: ResMut<BattleRes>, mut next: ResMut<NextState<AppState>>) {
    br.frame_events.clear();
    if br.battle.phase == Phase::Ended {
        next.set(AppState::Results);
        return;
    }
    if br.paused || br.battle.phase != Phase::Battle {
        br.alpha = 1.0;
        return;
    }
    let speed = br.speed;
    br.acc += time.delta_secs() * speed;
    let mut steps = 0;
    while br.acc >= DT && steps < 16 {
        br.acc -= DT;
        steps += 1;
        let br = &mut *br;
        match &mut br.playback {
            Playback::Live => {
                for c in br.ai.think(&br.battle) {
                    let _ = br.battle.issue(br.ai.side, c);
                }
                if let Some(pai) = br.player_ai.as_mut() {
                    for c in pai.think(&br.battle) {
                        let _ = br.battle.issue(pai.side, c);
                    }
                }
            }
            Playback::Replay { log, cursor, final_tick } => {
                if br.battle.tick >= *final_tick {
                    let r = br.battle.result.clone();
                    let winner = r.as_ref().and_then(|r| r.winner);
                    br.battle.finish(winner, "Replay finished".into());
                    break;
                }
                while *cursor < log.len() && log[*cursor].tick <= br.battle.tick {
                    let c = log[*cursor].clone();
                    let _ = br.battle.issue(c.side, c.cmd);
                    *cursor += 1;
                }
            }
        }
        br.prev.clear();
        br.prev.extend(br.battle.soldiers.iter().map(|s| s.pos));
        br.battle.step();
        let events = br.battle.events.clone();
        for e in &events {
            narrate(br, e);
        }
        br.frame_events.extend(events);
        if br.battle.phase != Phase::Battle {
            break;
        }
    }
    if br.acc > DT * 4.0 {
        br.acc = 0.0; // can't keep up: drop time rather than spiral
    }
    br.alpha = (br.acc / DT).clamp(0.0, 1.0);
}

fn narrate(br: &mut BattleRes, e: &BattleEvent) {
    let player = br.player;
    let name = |id: UnitId| br.battle.units[id as usize].name.clone();
    let side_of = |id: UnitId| br.battle.units[id as usize].side;
    match *e {
        BattleEvent::Routed { unit } => {
            let ours = side_of(unit) == player;
            let t = if ours { format!("Our {} is routing!", name(unit)) } else { format!("Enemy {} is routing!", name(unit)) };
            br.push_log(t, !ours);
        }
        BattleEvent::Rallied { unit } => {
            let ours = side_of(unit) == player;
            br.push_log(format!("{} {} has rallied", if ours { "Our" } else { "Enemy" }, name(unit)), ours);
        }
        BattleEvent::Shattered { unit } => {
            let ours = side_of(unit) == player;
            br.push_log(format!("{} {} is shattered and flees the field", if ours { "Our" } else { "Enemy" }, name(unit)), !ours);
        }
        BattleEvent::GeneralKilled { side } => {
            let ours = side == player;
            br.push_log(if ours { "Our general has fallen!".into() } else { "The enemy general is slain!".to_string() }, !ours);
        }
        BattleEvent::RallyCry { unit } => {
            if side_of(unit) == player {
                br.push_log("The general rallies the troops!".into(), true);
            }
        }
        _ => {}
    }
}

fn hot_reload_units(time: Res<Time>, content: Res<Content>, mut br: ResMut<BattleRes>) {
    br.reload_timer -= time.delta_secs();
    if br.reload_timer > 0.0 {
        return;
    }
    br.reload_timer = 1.0;
    let path = units_path(&content.assets);
    let Ok(mtime) = std::fs::metadata(&path).and_then(|m| m.modified()) else { return };
    match br.units_mtime {
        None => br.units_mtime = Some(mtime),
        Some(old) if old != mtime => {
            br.units_mtime = Some(mtime);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            match DefLibrary::from_ron(&text) {
                Ok(lib) => {
                    let n = br.battle.defs.hot_reload_from(&lib);
                    br.push_log(format!("Unit stats reloaded ({n} types)"), true);
                }
                Err(e) => br.push_log(format!("units.ron error: {e}"), false),
            }
        }
        _ => {}
    }
}
