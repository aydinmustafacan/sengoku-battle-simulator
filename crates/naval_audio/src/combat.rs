//! Shots, blows, bombs, collisions, and those who fall. As on land, what
//! happens close together within a moment is one sound.
use bevy::prelude::*;
use game_audio::assets::Sound;
use game_audio::combat::{Groups, Heat, Kind, CRY_GAP, WINDOW};
use game_audio::engine::{AudioEngine, Cue};
use game_audio::spatial::Listener;
use naval_core::{NavalBattle, NavalEvent, ShotKind};
use naval_session::NavalSession;

#[derive(Resource, Default)]
pub struct Fight {
    groups: Groups,
    timer: f32,
    since_death: f32,
    since_splash: f32,
    /// Blows and shots since the last window, and the tick it ended at.
    fierce: f32,
    tick: u64,
}

pub fn reset(mut commands: Commands) {
    commands.insert_resource(Fight::default());
    commands.insert_resource(Heat { since_shot: f32::MAX, ..default() });
}

/// Adds the blows being struck now; the rules report only those that kill.
fn gather_blows(b: &NavalBattle, groups: &mut Groups, reach: f32) -> u32 {
    let mut blows = 0;
    for m in b.men.iter().filter(|m| m.fit() && m.attack_anim > 0.0) {
        groups.add(Kind::Blow, b.ships[m.on as usize].to_world(m.pos), reach);
        blows += 1;
    }
    blows
}

pub fn play(
    time: Res<Time>,
    session: Res<NavalSession>,
    listener: Res<Listener>,
    mut engine: ResMut<AudioEngine>,
    mut fight: ResMut<Fight>,
    mut heat: ResMut<Heat>,
) {
    let (dt, fight, b) = (time.delta_secs(), &mut *fight, &session.battle);
    let reach = 12.0 + listener.zoom * 0.12;
    heat.since_shot += dt;
    fight.since_splash += dt;
    // Heard as far as volleys are, close by and from afar.
    let carries = |sound, pos: Vec2, gain: f32| {
        let (near, far) = listener.hear_loud(pos);
        let tone = if near.gain > far.gain { near } else { far };
        Cue::new(sound).heard(&listener, pos, tone).gain(gain).important(3.0)
    };
    for e in &session.frame_events {
        match *e {
            NavalEvent::Fired { kind, pos, .. } => {
                heat.since_shot = 0.0;
                fight.fierce += 1.0;
                match kind {
                    ShotKind::Bullet => fight.groups.add(Kind::Shot, pos.truncate(), reach),
                    ShotKind::Arrow | ShotKind::FireArrow => fight.groups.add(Kind::Bow, pos.truncate(), reach),
                    ShotKind::Ball => {
                        engine.play(carries(Sound::Cannon, pos.truncate(), 1.0));
                        engine.ducker.blast(listener.hear_loud(pos.truncate()).0.gain);
                    }
                    ShotKind::Bomb => {}
                }
            }
            NavalEvent::Explosion { pos } => {
                fight.fierce += 6.0;
                engine.play(carries(Sound::Horoku, pos.truncate(), 1.0));
            }
            NavalEvent::HullHit { pos, kind, .. } => match kind {
                ShotKind::Ball => drop(engine.play(carries(Sound::HullCrash, pos.truncate(), 0.8))),
                ShotKind::Arrow | ShotKind::FireArrow => fight.groups.add(Kind::ArrowHit, pos.truncate(), reach),
                ShotKind::Bullet | ShotKind::Bomb => {}
            },
            NavalEvent::Splash { pos, kind: ShotKind::Ball } => drop(engine.play(carries(Sound::WaterSplash, pos, 1.0))),
            NavalEvent::Rammed { ship, force, .. } if force > 0.6 => {
                let pos = b.ships[ship as usize].pos;
                engine.play(carries(Sound::HullCrash, pos, (force / 2.5).clamp(0.3, 1.2)));
            }
            NavalEvent::Killed { pos, overboard, .. } => {
                fight.groups.add(Kind::Death, pos, reach);
                if overboard && fight.since_splash > 0.4 {
                    fight.since_splash = 0.0;
                    engine.play(Cue::at(Sound::WaterSplash, &listener, pos).gain(0.6 * listener.units()).delay(0.7));
                }
            }
            _ => {}
        }
    }
    fight.timer += dt;
    fight.since_death += dt;
    if fight.timer < WINDOW {
        return;
    }
    // While the game is paused, swords hang in the air.
    if b.tick != fight.tick {
        fight.fierce += gather_blows(b, &mut fight.groups, reach) as f32;
        fight.tick = b.tick;
    }
    heat.follow(fight.fierce, fight.timer);
    (fight.fierce, fight.timer) = (0.0, 0.0);
    let mut played: Vec<Kind> = Vec::new();
    for g in fight.groups.take_ranked(&listener) {
        if played.iter().filter(|&&k| k == g.kind).count() >= g.kind.most() {
            continue;
        }
        played.push(g.kind);
        match g.kind {
            Kind::Blow => g.play_blows(&mut engine, &listener, None),
            Kind::Shot => g.play_shots(&mut engine, &listener),
            Kind::Bow => g.play_bows(&mut engine, &listener),
            Kind::ArrowHit => drop(engine.play(g.cue(&listener, Sound::ArrowHit, listener.units()))),
            Kind::Death => {
                let gap = CRY_GAP * (1.0 + 2.0 * engine.chance());
                if fight.since_death >= gap {
                    fight.since_death = 0.0;
                    engine.play(g.cue(&listener, Sound::DeathCry, listener.units()));
                }
            }
            Kind::GroundHit | Kind::Charge | Kind::HorseDown => {}
        }
    }
}
