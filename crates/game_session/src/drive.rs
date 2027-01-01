//! Runs the simulation on a fixed timestep inside Bevy.
use crate::hot_reload::{hot_reload_units, reset_watch, UnitFileWatch};
use crate::Commanders;
use bevy::prelude::*;
use game_core::input::InputSet;
use game_core::session::*;
use game_core::state::AppState;
use sim_core::*;

pub struct SessionPlugin;

impl Plugin for SessionPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<UnitFileWatch>()
            .configure_sets(Update, SimSet.after(InputSet))
            .add_systems(OnEnter(AppState::Battle), reset_watch)
            .add_systems(Update, (step_sim, hot_reload_units).chain().in_set(SimSet).run_if(in_state(AppState::Battle)));
    }
}

fn step_sim(
    time: Res<Time>,
    mut session: ResMut<BattleSession>,
    mut clock: ResMut<SimClock>,
    mut commanders: ResMut<Commanders>,
    mut next: ResMut<NextState<AppState>>,
) {
    let session = &mut *session;
    session.frame_events.clear();
    if session.battle.phase == Phase::Ended {
        next.set(AppState::Results);
        return;
    }
    if clock.paused || session.battle.phase != Phase::Battle {
        clock.alpha = 1.0;
        return;
    }
    clock.acc += time.delta_secs() * clock.speed;
    let mut steps = 0;
    while clock.acc >= DT && steps < MAX_TICKS_PER_FRAME {
        clock.acc -= DT;
        steps += 1;
        if !commanders.give_orders(&mut session.battle) {
            session.battle.finish(None, "Replay finished".into());
            break;
        }
        clock.remember(&session.battle);
        session.battle.step();
        warn_of_time(session);
        let events = session.battle.events.clone();
        for e in &events {
            narrate(session, e);
        }
        session.frame_events.extend(events);
        if session.battle.phase != Phase::Battle {
            break;
        }
    }
    if clock.acc > DT * 4.0 {
        clock.acc = 0.0; // can't keep up: drop time rather than spiral
    }
    clock.alpha = (clock.acc / DT).clamp(0.0, 1.0);
}

/// Says how much time is left at five minutes and at one.
fn warn_of_time(session: &mut BattleSession) {
    let b = &session.battle;
    let (Some(left), Some(attacker)) = (b.ticks_left(), b.setup.attacker) else { return };
    let left = match left {
        l if l == 300 * TICK_HZ as u64 => "5 minutes",
        l if l == 60 * TICK_HZ as u64 => "1 minute",
        _ => return,
    };
    let attacking = attacker == session.player;
    let rest = match (attacking, b.terrain.castle.is_some()) {
        (true, true) => "take the castle or they keep it",
        (true, false) => "destroy the enemy or they hold the field",
        _ => "hold on",
    };
    session.push_log(format!("{left} left: {rest}!"), !attacking);
}

fn narrate(session: &mut BattleSession, e: &BattleEvent) {
    let player = session.player;
    let name = |id: UnitId| session.battle.units[id as usize].name.clone();
    let side_of = |id: UnitId| session.battle.units[id as usize].side;
    match *e {
        BattleEvent::Routed { unit } => {
            let ours = side_of(unit) == player;
            let t = if ours { format!("Our {} is routing!", name(unit)) } else { format!("Enemy {} is routing!", name(unit)) };
            session.push_log(t, !ours);
        }
        BattleEvent::Rallied { unit } => {
            let ours = side_of(unit) == player;
            session.push_log(format!("{} {} has rallied", if ours { "Our" } else { "Enemy" }, name(unit)), ours);
        }
        BattleEvent::Shattered { unit } => {
            let ours = side_of(unit) == player;
            session.push_log(format!("{} {} is shattered and flees the field", if ours { "Our" } else { "Enemy" }, name(unit)), !ours);
        }
        BattleEvent::GeneralKilled { side } => {
            let ours = side == player;
            session.push_log(if ours { "Our general has fallen!".into() } else { "The enemy general is slain!".to_string() }, !ours);
        }
        BattleEvent::RallyCry { unit } if side_of(unit) == player => {
            session.push_log("The general rallies the troops!".into(), true);
        }
        BattleEvent::PieceFell { piece, burnt } => {
            let Some(castle) = &session.battle.terrain.castle else { return };
            let p = &castle.pieces[piece as usize];
            let storey = p.tier + 1;
            let text = match (p.kind, burnt) {
                (PieceKind::Wall, false) => format!("The wall of storey {storey} is breached!"),
                (PieceKind::Gate, false) => format!("The gate of storey {storey} is broken!"),
                (PieceKind::Gate, true) => format!("The gate of storey {storey} has burnt down!"),
                (PieceKind::Tower, _) => format!("A tower of storey {storey} has come down!"),
                (PieceKind::Keep, _) => "The keep has collapsed!".into(),
                _ => return,
            };
            let ours = castle.side == player;
            session.push_log(text, !ours);
        }
        BattleEvent::Explosion { .. } => {
            let ours = session.battle.terrain.castle.as_ref().is_some_and(|c| c.side == player);
            session.push_log("A powder store has blown up!".into(), !ours);
        }
        BattleEvent::GateTaken { piece, side } => {
            let Some(castle) = &session.battle.terrain.castle else { return };
            let storey = castle.pieces[piece as usize].tier + 1;
            let ours = side == player;
            session.push_log(format!("{} the gate of storey {storey}", if ours { "We have taken" } else { "The enemy has taken" }), ours);
        }
        _ => {}
    }
}
