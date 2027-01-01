//! Sounds of a siege: cannon, what their balls break, rams at a gate, and the
//! wall that comes down. They are made of the sounds of the field, slower.
use crate::assets::Sound;
use crate::engine::{AudioEngine, Cue};
use crate::spatial::Listener;
use bevy::prelude::*;
use game_core::session::BattleSession;
use sim_core::{BattleEvent, EngineKind, PieceKind};

/// Seconds between two blows of a ram, and two men who fall crying out.
const RAM: f32 = 2.4;
const CRY: f32 = 0.5;

#[derive(Default)]
pub(crate) struct Waits {
    ram: f32,
    cry: f32,
}

pub(crate) fn play(
    time: Res<Time>,
    session: Res<BattleSession>,
    listener: Res<Listener>,
    mut engine: ResMut<AudioEngine>,
    mut waits: Local<Waits>,
) {
    let b = &session.battle;
    waits.ram -= time.delta_secs();
    waits.cry -= time.delta_secs();
    for e in &session.frame_events {
        match *e {
            BattleEvent::EngineFired { pos, unit } => {
                let cannon = b.def_of(unit).engine.as_ref().is_some_and(|e| e.kind == EngineKind::Cannon);
                let (near, far) = listener.hear_loud(pos);
                if cannon {
                    engine.play(Cue::new(Sound::MatchlockVolley).heard(&listener, pos, near).speed(0.55).gain(1.3).important(4.0));
                    engine.play(Cue::new(Sound::MatchlockFar).heard(&listener, pos, far).speed(0.55).gain(1.2).important(3.0));
                    engine.ducker.blast(near.gain);
                } else {
                    engine.play(Cue::at(Sound::KatanaSwing, &listener, pos).speed(0.45).gain(1.4).important(1.5));
                    engine.play(Cue::at(Sound::WoodBreak, &listener, pos).speed(0.7).gain(0.6).delay(0.15).important(1.5));
                }
            }
            BattleEvent::EngineHit { pos, piece, .. } => {
                engine.play(Cue::at(Sound::GroundHit, &listener, pos).speed(0.5).gain(1.6).important(2.0));
                if piece.is_some() {
                    engine.play(Cue::at(Sound::WoodBreak, &listener, pos).speed(0.8).important(2.0));
                }
            }
            BattleEvent::Rammed { pos } if waits.ram <= 0.0 => {
                waits.ram = RAM;
                engine.play(Cue::at(Sound::GroundHit, &listener, pos).speed(0.7).gain(1.8).important(2.0));
                engine.play(Cue::at(Sound::WoodBreak, &listener, pos).speed(0.6).gain(0.5).important(2.0));
            }
            BattleEvent::PieceGivesWay { piece, .. } => {
                let Some(p) = b.terrain.castle.as_ref().map(|c| &c.pieces[piece as usize]) else { continue };
                for k in 0..3 {
                    let creak = Cue::at(Sound::WoodBreak, &listener, p.centre()).speed(0.34 + 0.07 * k as f32).gain(0.7);
                    engine.play(creak.delay(0.45 * k as f32).important(2.5));
                }
            }
            BattleEvent::PieceFell { piece, .. } => {
                let Some(p) = b.terrain.castle.as_ref().map(|c| &c.pieces[piece as usize]) else { continue };
                let (near, far) = listener.hear_loud(p.centre());
                let slow = if p.kind == PieceKind::Keep { 0.35 } else { 0.5 };
                for k in 0..3 {
                    let cue = Cue::new(Sound::WoodBreak).heard(&listener, p.centre(), near).speed(slow + 0.08 * k as f32);
                    engine.play(cue.delay(0.25 * k as f32).gain(1.4).important(5.0));
                }
                engine.play(Cue::new(Sound::MatchlockFar).heard(&listener, p.centre(), far).speed(0.4).important(4.0));
                engine.ducker.blast(near.gain);
            }
            BattleEvent::Explosion { pos } => {
                let (near, far) = listener.hear_loud(pos);
                engine.play(Cue::new(Sound::MatchlockVolley).heard(&listener, pos, near).speed(0.3).gain(1.8).important(9.0));
                engine.play(Cue::new(Sound::MatchlockFar).heard(&listener, pos, far).speed(0.28).gain(1.8).important(8.0));
                for k in 0..3 {
                    let rubble = Cue::new(Sound::WoodBreak).heard(&listener, pos, near).speed(0.45 + 0.1 * k as f32);
                    engine.play(rubble.delay(0.5 + 0.35 * k as f32).important(5.0));
                }
                engine.ducker.blast(near.gain);
            }
            BattleEvent::GateTaken { side, .. } => {
                let ours = side == session.player;
                engine.play(Cue::new(Sound::Taiko).speed(if ours { 1.0 } else { 0.75 }).important(6.0));
                engine.play(Cue::new(if ours { Sound::Cheer } else { Sound::Horagai }).delay(0.3).gain(0.7).important(6.0));
            }
            BattleEvent::LadderRaised { pos } => {
                engine.play(Cue::at(Sound::Brace, &listener, pos).speed(0.8).important(1.2));
            }
            BattleEvent::LadderFell { pos } => {
                engine.play(Cue::at(Sound::WoodBreak, &listener, pos).important(1.5));
            }
            BattleEvent::Fell { pos, height } if height > 3.0 && waits.cry <= 0.0 => {
                waits.cry = CRY;
                engine.play(Cue::at(Sound::DeathCry, &listener, pos).gain(listener.units()).important(1.2));
            }
            _ => {}
        }
    }
}
