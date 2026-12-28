//! Loops that follow ships: oars, and the roar of men fighting on a deck. And
//! now and then a hull that creaks.
use bevy::prelude::*;
use game_audio::assets::Sound;
use game_audio::combat::Heat;
use game_audio::crowd::roar;
use game_audio::engine::{AudioEngine, Cue, LoopBank};
use game_audio::mixer::{Category, Tone};
use game_audio::spatial::Listener;
use game_core::session::SimClock;
use game_core::state::AppState;
use naval_core::{NavalBattle, Phase, Ship, ShipId};
use naval_session::NavalSession;

#[derive(Resource)]
pub struct CrewSounds {
    oars: LoopBank<ShipId>,
    roars: LoopBank<ShipId>,
    /// Seconds until the next hull creaks.
    creak: f32,
}

impl Default for CrewSounds {
    fn default() -> Self {
        CrewSounds { oars: LoopBank::new(Category::Marching), roars: LoopBank::new(Category::Crowd), creak: 3.0 }
    }
}

/// How loud a ship's oars are, and how fast the stroke is.
fn rowing(s: &Ship) -> (f32, f32) {
    let men = (s.rowers / 60.0).sqrt().clamp(0.0, 1.3);
    (men * s.stroke.clamp(0.0, 1.0).sqrt(), 0.8 + 0.4 * s.stroke.min(1.0))
}

/// Men fighting hand to hand on her deck.
fn struggling(b: &NavalBattle, s: &Ship) -> f32 {
    if s.boarded() && b.phase == Phase::Battle {
        // Fewer than in a field battle, and packed closer.
        (s.aboard[0] + s.aboard[1]) as f32 * 2.0
    } else {
        0.0
    }
}

pub fn play(
    time: Res<Time>,
    app: Res<State<AppState>>,
    session: Option<Res<NavalSession>>,
    clock: Option<Res<SimClock>>,
    listener: Res<Listener>,
    heat: Res<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut sounds: ResMut<CrewSounds>,
) {
    let (mut oars, mut roars) = (Vec::new(), Vec::new());
    if let (AppState::NavalBattle, Some(session), Some(clock)) = (app.get(), session, clock) {
        let b = &session.battle;
        let shown = b.ships.iter().filter(|s| s.afloat() && session.ship_visible(s.id));
        for s in shown.filter(|_| !clock.paused) {
            let heard = listener.hear(s.pos);
            let (gain, speed) = rowing(s);
            if s.in_the_fight() && gain > 0.05 {
                oars.push((s.id, Sound::Rowing, Tone { gain: heard.gain * gain * listener.units(), speed, ..heard }));
            }
            let men = struggling(b, s);
            if men > 0.0 {
                for (sound, gain) in roar(men, heat.level).into_iter().filter(|v| v.1 > 0.0) {
                    roars.push((s.id, sound, Tone { gain: heard.gain * listener.volleys() * gain, ..heard }));
                }
            }
        }
        sounds.creak -= time.delta_secs();
        if sounds.creak < 0.0 && !clock.paused {
            sounds.creak = 2.5 + 5.0 * engine.chance();
            // The nearest, and the rougher the sea the louder.
            let near = b.ships.iter().filter(|s| s.afloat() && session.ship_visible(s.id));
            if let Some(s) = near.min_by(|a, b| a.pos.distance(listener.focus).total_cmp(&b.pos.distance(listener.focus))) {
                let strain = if b.grappled(s.id) { 1.0 } else { 0.5 + 0.4 * b.sea.swell };
                engine.play(Cue::at(Sound::HullCreak, &listener, s.pos).gain(listener.men() * strain));
            }
        }
    }
    sounds.oars.update(&mut engine, oars, 0.8);
    sounds.roars.update(&mut engine, roars, 1.2);
}
