//! Horns, drums and cries for the turns of the battle, and the mood of the music.
use bevy::prelude::*;
use game_audio::assets::Sound;
use game_audio::combat::Heat;
use game_audio::engine::{AudioEngine, Cue};
use game_audio::music::{Mood, Orchestra, Situation};
use game_audio::spatial::Listener;
use game_core::state::AppState;
use naval_core::{NavalBattle, NavalEvent, Phase, Spirit};
use naval_session::NavalSession;

#[derive(Resource)]
pub struct News {
    phase: Phase,
    since_flight: f32,
}

impl Default for News {
    fn default() -> Self {
        News { phase: Phase::Deployment, since_flight: 100.0 }
    }
}

pub fn reset(mut news: ResMut<News>) {
    *news = News::default();
}

pub fn announce(
    time: Res<Time<Real>>,
    session: Res<NavalSession>,
    listener: Res<Listener>,
    mut engine: ResMut<AudioEngine>,
    mut news: ResMut<News>,
) {
    let b = &session.battle;
    let side = |ship: u32| b.ships[ship as usize].side;
    news.since_flight += time.delta_secs();
    if news.phase == Phase::Deployment && b.phase == Phase::Battle {
        engine.play(Cue::new(Sound::Horagai).echoing(0.8));
        engine.play(Cue::new(Sound::Taiko).delay(0.4).gain(0.8).echoing(0.8));
        engine.ducker.duck(0.5, 3.0);
    }
    news.phase = b.phase;
    for e in &session.frame_events {
        match *e {
            NavalEvent::FlagshipLost { side } => {
                // Lower for our own, higher for theirs.
                let ours = side == session.player;
                engine.play(Cue::new(Sound::Horagai).speed(if ours { 0.8 } else { 1.12 }).important(10.0));
                engine.play(Cue::new(Sound::Taiko).speed(0.8).delay(0.2).important(5.0));
                engine.ducker.duck(1.0, 4.0);
            }
            NavalEvent::Fleeing { ship } if news.since_flight > 6.0 && session.ship_visible(ship) => {
                news.since_flight = 0.0;
                if side(ship) == session.player {
                    engine.play(Cue::new(Sound::Taiko).speed(0.7).important(2.0));
                } else {
                    engine.play(Cue::new(Sound::Horagai).gain(0.5).speed(1.1));
                    engine.play(Cue::new(Sound::EnemyFlees).delay(0.6).important(2.0));
                }
                engine.ducker.duck(0.35, 1.5);
            }
            NavalEvent::Boarded { by, ship } if session.ship_visible(by) => {
                let pos = b.ships[ship as usize].pos;
                engine.play(Cue::at(Sound::WarCry, &listener, pos).gain(listener.volleys()).important(2.0));
            }
            NavalEvent::Taken { ship, by } if session.ship_visible(ship) || by == session.player => {
                let pos = b.ships[ship as usize].pos;
                engine.play(Cue::at(Sound::Cheer, &listener, pos).gain(listener.volleys()).important(3.0));
            }
            NavalEvent::Sinking { ship } if session.ship_visible(ship) => {
                let pos = b.ships[ship as usize].pos;
                engine.play(Cue::at(Sound::HullCrash, &listener, pos).speed(0.7).gain(listener.volleys()).important(2.0));
                engine.play(Cue::at(Sound::WaterSplash, &listener, pos).speed(0.55).gain(listener.volleys()).delay(0.8));
            }
            NavalEvent::Aground { ship } if side(ship) == session.player => {
                let pos = b.ships[ship as usize].pos;
                engine.play(Cue::at(Sound::HullCreak, &listener, pos).speed(0.7).important(2.0));
            }
            NavalEvent::Drum { ship } if side(ship) == session.player => {
                engine.play(Cue::new(Sound::Taiko).important(3.0));
                engine.play(Cue::new(Sound::RallyCry).delay(0.15).important(3.0));
                engine.ducker.duck(0.4, 2.0);
            }
            _ => {}
        }
    }
}

/// The battle as the player knows it.
fn situation(session: &NavalSession, heat: &Heat) -> Situation {
    let (b, us) = (&session.battle, session.player);
    let left = |side: u8| b.strength(side) / b.strength_at_start(side).max(1.0);
    let share = |n: usize, all: usize| n as f32 / all.max(1) as f32;
    let ours = || b.ships.iter().filter(|s| s.side == us && s.active());
    let seen = || b.ships.iter().filter(|s| s.side != us && s.in_the_fight() && session.ship_visible(s.id));
    let boarding = |b: &NavalBattle, id: u32| b.grappled(id) || b.ships[id as usize].boarded();
    Situation {
        ours: left(us),
        theirs: left(1 - us),
        in_melee: share(ours().filter(|s| boarding(b, s.id)).count(), ours().count()),
        since_shot: heat.since_shot,
        enemy_fleeing: share(seen().filter(|s| s.spirit == Spirit::Fleeing).count(), seen().count()),
        heat: heat.level,
    }
}

/// Tells the orchestra what a battle at sea calls for.
pub fn set_mood(app: Res<State<AppState>>, session: Option<Res<NavalSession>>, heat: Res<Heat>, mut orchestra: ResMut<Orchestra>) {
    let Some(session) = session else { return };
    let b = &session.battle;
    orchestra.at_sea = match (app.get(), b.phase, b.result.as_ref()) {
        (AppState::NavalBattle, Phase::Deployment, _) => Some((Mood::Deployment, 0.0)),
        (AppState::NavalBattle, Phase::Battle, _) => {
            let s = situation(&session, &heat);
            Some((s.mood(), s.fury()))
        }
        (AppState::NavalBattle | AppState::NavalResults, _, Some(r)) => Some(match r.winner {
            Some(w) if w == session.player => (Mood::Victory, 0.0),
            Some(_) => (Mood::Defeat, 0.0),
            None => (Mood::Deployment, 0.0),
        }),
        _ => None,
    };
}

/// The fleet cheers on the results screen.
pub fn cheer(session: Res<NavalSession>, mut engine: ResMut<AudioEngine>) {
    if session.battle.result.as_ref().is_some_and(|r| r.winner == Some(session.player)) {
        engine.play(Cue::new(Sound::VictoryCheer).delay(0.5).important(10.0));
    }
}
