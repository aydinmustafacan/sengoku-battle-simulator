//! Water, wind, gulls, rain and burning ships around the camera.
use bevy::prelude::*;
use game_audio::assets::Sound;
use game_audio::combat::Heat;
use game_audio::engine::{AudioEngine, LoopBank};
use game_audio::mixer::{Category, Tone};
use game_audio::space::Room;
use game_audio::spatial::{ramp, Listener};
use game_core::state::AppState;
use naval_core::{NavalBattle, Phase, TimeOfDay, Weather};
use naval_session::NavalSession;

#[derive(Resource)]
pub struct SeaSounds(LoopBank<()>);

impl Default for SeaSounds {
    fn default() -> Self {
        SeaSounds(LoopBank::new(Category::Ambience))
    }
}

/// Cliffs far off answer a little; there is nothing else to.
pub fn reset(engine: Res<AudioEngine>) {
    engine.mixer().set_room(Room { wet: 0.14, seconds: 1.8, distance: 0.12, ..Room::OPEN });
}

/// Around the camera's focus.
#[derive(Clone, Copy, Debug)]
struct Scene {
    swell: f32,
    wind: f32,
    /// Metres of water there: gulls keep to the coast, and there the surf is.
    depth: f32,
    /// How loud the fires are from here.
    fires: f32,
    weather: Weather,
    time: TimeOfDay,
    fighting: bool,
    heat: f32,
    rumble: f32,
    strategic: f32,
}

/// The bank plays the loudest.
fn layers(s: &Scene) -> Vec<(Sound, f32)> {
    let near = 1.0 - s.strategic;
    let peace = (1.0 - s.heat * 1.6).clamp(0.0, 1.0);
    let coast = 1.0 - ramp(2.0, 14.0, s.depth);
    let day = if s.time == TimeOfDay::Day { 1.0 } else { 0.2 };
    let dry = if s.weather == Weather::Rain { 0.0 } else { 1.0 };
    vec![
        (Sound::Waves, (0.45 + 0.4 * s.swell + 0.3 * coast) * (0.4 + 0.6 * near)),
        (Sound::Wind, 0.15 + 0.35 * s.wind.min(1.2) + 0.3 * s.strategic),
        (Sound::Gulls, (0.18 + 0.3 * coast) * peace * day * dry * near),
        (Sound::Rain, 1.0 - dry),
        (Sound::Embers, s.fires.min(1.0)),
        (Sound::Rumble, if s.fighting { s.heat * (0.1 + 0.75 * s.rumble) } else { 0.0 }),
    ]
}

fn scene(b: &NavalBattle, listener: &Listener, heat: f32) -> Scene {
    let burning = b.ships.iter().filter(|s| s.afloat() && s.fire > 0.03);
    Scene {
        swell: b.sea.swell,
        wind: b.sea.wind.length(),
        depth: b.sea.depth_at(b.sea.clamp_inside(listener.focus)),
        fires: burning.map(|s| listener.hear(s.pos).gain * s.fire.sqrt() * 1.4).sum(),
        // Snow falls without a sound.
        weather: if b.map().season.snows(b.setup.weather) { Weather::Fog } else { b.setup.weather },
        time: b.setup.time_of_day,
        fighting: b.phase == Phase::Battle,
        heat,
        rumble: listener.rumble(),
        strategic: listener.strategic(),
    }
}

pub fn play(
    app: Res<State<AppState>>,
    session: Option<Res<NavalSession>>,
    listener: Res<Listener>,
    heat: Res<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut sounds: ResMut<SeaSounds>,
) {
    let wanted = match (app.get(), session) {
        (AppState::NavalBattle | AppState::NavalResults, Some(s)) => layers(&scene(&s.battle, &listener, heat.level)),
        _ => Vec::new(),
    };
    let wanted = wanted.into_iter().map(|(sound, gain)| ((), sound, Tone { gain, ..default() })).collect();
    sounds.0.update(&mut engine, wanted, 2.5);
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALM: Scene = Scene {
        swell: 0.3,
        wind: 0.4,
        depth: 16.0,
        fires: 0.0,
        weather: Weather::Clear,
        time: TimeOfDay::Day,
        fighting: true,
        heat: 0.0,
        rumble: 0.0,
        strategic: 0.0,
    };

    fn gain(s: Scene, sound: Sound) -> f32 {
        layers(&s).iter().find(|l| l.0 == sound).unwrap().1
    }

    #[test]
    fn gulls_keep_to_the_coast_and_out_of_battles() {
        let coast = Scene { depth: 1.0, ..CALM };
        assert!(gain(coast, Sound::Gulls) > gain(CALM, Sound::Gulls));
        assert_eq!(gain(Scene { heat: 0.8, ..coast }, Sound::Gulls), 0.0);
        assert_eq!(gain(Scene { weather: Weather::Rain, ..coast }, Sound::Gulls), 0.0);
    }

    #[test]
    fn a_rough_sea_is_louder() {
        assert!(gain(Scene { swell: 1.0, ..CALM }, Sound::Waves) > gain(CALM, Sound::Waves));
    }
}
