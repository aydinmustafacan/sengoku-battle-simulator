//! Answers to the player: a cue and a soldier's word for each action, always
//! in the middle and at full volume, and the news of the battle that the
//! player must not miss.
use crate::assets::Sound;
use crate::engine::{AudioEngine, Cue};
use crate::spatial::Listener;
use bevy::prelude::*;
use game_core::feedback::CommandFeedback;
use game_core::session::BattleSession;
use sim_core::{Battle, BattleEvent, MissileKind, Phase, UnitClass};

/// Seconds between two words of the player's men.
const WORD_GAP: f32 = 1.6;

#[derive(Resource)]
pub(crate) struct Announcer {
    since_word: f32,
    since_rout: f32,
    phase: Phase,
}

impl Default for Announcer {
    fn default() -> Self {
        Announcer { since_word: 100.0, since_rout: 100.0, phase: Phase::Deployment }
    }
}

/// If several things happen in one frame, only the most telling is confirmed.
fn weight(f: &CommandFeedback) -> u8 {
    match f {
        CommandFeedback::UnitSelected(_) | CommandFeedback::GroupSelected => 0,
        CommandFeedback::StanceChanged => 1,
        CommandFeedback::InvalidOrder => 2,
        CommandFeedback::Halt | CommandFeedback::Rally => 3,
        CommandFeedback::Move | CommandFeedback::FormationChanged => 4,
        CommandFeedback::Attack | CommandFeedback::Charge => 5,
    }
}

/// The cue and the word for an action.
fn answer(f: CommandFeedback, b: Option<&Battle>) -> (Sound, Option<Sound>) {
    match f {
        CommandFeedback::UnitSelected(id) => {
            let Some(def) = b.map(|b| b.def_of(id)) else { return (Sound::SelectGroup, Some(Sound::AckSelect)) };
            let guns = def.missile.as_ref().is_some_and(|m| m.kind == MissileKind::Bullet);
            let cue = match def.class {
                UnitClass::General => Sound::SelectGeneral,
                UnitClass::Cavalry | UnitClass::MissileCavalry => Sound::SelectCavalry,
                UnitClass::MissileInfantry if guns => Sound::SelectMatchlocks,
                UnitClass::MissileInfantry => Sound::SelectArchers,
                UnitClass::SpearInfantry | UnitClass::SwordInfantry | UnitClass::PolearmInfantry => Sound::SelectInfantry,
            };
            (cue, Some(Sound::AckSelect))
        }
        CommandFeedback::GroupSelected => (Sound::SelectGroup, Some(Sound::AckSelect)),
        CommandFeedback::Move => (Sound::OrderMove, Some(Sound::AckMove)),
        CommandFeedback::Attack => (Sound::OrderAttack, Some(Sound::AckAttack)),
        CommandFeedback::Charge => (Sound::OrderCharge, Some(Sound::AckCharge)),
        CommandFeedback::Halt => (Sound::OrderHalt, Some(Sound::AckHalt)),
        CommandFeedback::FormationChanged => (Sound::OrderFormation, Some(Sound::AckFormation)),
        // The general's own cry follows when the order takes effect.
        CommandFeedback::Rally | CommandFeedback::StanceChanged => (Sound::Stance, None),
        CommandFeedback::InvalidOrder => (Sound::OrderInvalid, None),
    }
}

pub(crate) fn confirm(
    time: Res<Time<Real>>,
    mut messages: MessageReader<CommandFeedback>,
    session: Option<Res<BattleSession>>,
    mut engine: ResMut<AudioEngine>,
    mut state: ResMut<Announcer>,
) {
    state.since_word += time.delta_secs();
    let Some(&f) = messages.read().max_by_key(|f| weight(f)) else { return };
    let (cue, word) = answer(f, session.as_ref().map(|s| &s.battle));
    engine.play(Cue::new(cue));
    // Men asked again and again don't answer every time.
    let selected = weight(&f) == 0;
    if let Some(word) = word {
        if state.since_word > WORD_GAP && (!selected || engine.chance() < 0.6) {
            state.since_word = 0.0;
            engine.play(Cue::new(word).delay(0.2).gain(if selected { 0.7 } else { 1.0 }));
        }
    }
}

pub(crate) fn reset(mut commands: Commands) {
    commands.insert_resource(Announcer::default());
}

/// Horns and cries for the turns of the battle.
pub(crate) fn announce(
    time: Res<Time<Real>>,
    session: Res<BattleSession>,
    listener: Res<Listener>,
    mut engine: ResMut<AudioEngine>,
    mut state: ResMut<Announcer>,
) {
    let b = &session.battle;
    state.since_rout += time.delta_secs();
    if state.phase == Phase::Deployment && b.phase == Phase::Battle {
        engine.play(Cue::new(Sound::Horagai).echoing(0.8));
        engine.play(Cue::new(Sound::Taiko).delay(0.4).gain(0.8).echoing(0.8));
        engine.ducker.duck(0.5, 3.0);
    }
    state.phase = b.phase;
    for e in &session.frame_events {
        match *e {
            BattleEvent::GeneralKilled { side } => {
                // Lower for our own, higher for theirs.
                let ours = side == session.player;
                engine.play(Cue::new(Sound::Horagai).speed(if ours { 0.8 } else { 1.12 }).important(10.0));
                engine.play(Cue::new(Sound::Taiko).speed(0.8).delay(0.2).important(5.0));
                if ours {
                    engine.play(Cue::new(Sound::GeneralLost).delay(1.2).important(10.0));
                }
                engine.ducker.duck(1.0, 4.5);
            }
            BattleEvent::Routed { unit } if state.since_rout > 6.0 && session.unit_visible(unit) => {
                state.since_rout = 0.0;
                if b.units[unit as usize].side == session.player {
                    engine.play(Cue::new(Sound::Taiko).speed(0.7).important(2.0));
                } else {
                    engine.play(Cue::new(Sound::Horagai).gain(0.5).speed(1.1));
                    engine.play(Cue::new(Sound::EnemyFlees).delay(0.6).important(2.0));
                }
                engine.ducker.duck(0.35, 1.5);
            }
            BattleEvent::Rallied { unit } if session.unit_visible(unit) => {
                let pos = b.units[unit as usize].centroid;
                engine.play(Cue::at(Sound::Cheer, &listener, pos).gain(listener.volleys()).important(2.0));
            }
            BattleEvent::RallyCry { unit } if b.units[unit as usize].side == session.player => {
                engine.play(Cue::new(Sound::Taiko).important(3.0));
                engine.play(Cue::new(Sound::RallyCry).delay(0.15).important(3.0));
                engine.ducker.duck(0.4, 2.0);
            }
            _ => {}
        }
    }
}

/// The army cheers on the results screen.
pub(crate) fn cheer(session: Option<Res<BattleSession>>, mut engine: ResMut<AudioEngine>) {
    let won = session.is_some_and(|s| s.battle.result.as_ref().is_some_and(|r| r.winner == Some(s.player)));
    if won {
        engine.play(Cue::new(Sound::VictoryCheer).delay(0.5).important(10.0));
    }
}
