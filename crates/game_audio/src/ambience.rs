//! The sound of the place: wind, trees, water, weather and night around the
//! camera, an army waiting, the rumble of a battle far below. Peaceful sounds
//! fade as the fighting grows.
use crate::assets::Sound;
use crate::combat::Heat;
use crate::engine::{AudioEngine, LoopBank};
use crate::mixer::{Category, Tone};
use crate::space::Room;
use crate::spatial::{ramp, Listener};
use bevy::prelude::*;
use game_core::session::BattleSession;
use game_core::state::AppState;
use sim_core::{Phase, Terrain, TerrainKind, TimeOfDay, Weather};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Moment {
    Before,
    Fighting,
    After,
}

/// The ground around the camera's focus, as shares of it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Ground {
    forest: f32,
    water: f32,
    /// Which way the water lies.
    water_pan: f32,
    /// How high and wild the place is, from 0 to 1.
    mountain: f32,
}

#[derive(Clone, Copy, Debug)]
struct Scene {
    ground: Ground,
    weather: Weather,
    time: TimeOfDay,
    moment: Moment,
    heat: f32,
    rumble: f32,
    strategic: f32,
}

#[derive(Resource)]
pub(crate) struct AmbienceSounds {
    bank: LoopBank<()>,
    ground: Ground,
    /// Lowest and highest point of the map.
    heights: (f32, f32),
    timer: f32,
}

impl Default for AmbienceSounds {
    fn default() -> Self {
        AmbienceSounds { bank: LoopBank::new(Category::Ambience), ground: Ground::default(), heights: (0.0, 0.0), timer: 0.0 }
    }
}

fn survey(t: &Terrain, listener: &Listener, heights: (f32, f32)) -> Ground {
    const N: i32 = 4; // 9 x 9 samples
    let reach = (40.0 + listener.zoom * 0.5).min(250.0);
    let (mut all, mut forest, mut water, mut pan) = (0.0f32, 0.0, 0.0, 0.0);
    for x in -N..=N {
        for y in -N..=N {
            let p = listener.focus + Vec2::new(x as f32, y as f32) * reach / N as f32;
            if !t.in_bounds(p) {
                continue;
            }
            all += 1.0;
            match t.kind_at(p) {
                TerrainKind::Forest => forest += 1.0,
                TerrainKind::ShallowWater | TerrainKind::DeepWater => {
                    water += 1.0;
                    pan += listener.hear(p).pan;
                }
                _ => {}
            }
        }
    }
    let relief = heights.1 - heights.0;
    let up = (t.height_at(t.clamp_inside(listener.focus)) - heights.0) / relief.max(1.0);
    Ground {
        forest: forest / all.max(1.0),
        water: water / all.max(1.0),
        water_pan: pan / water.max(1.0),
        mountain: ramp(25.0, 60.0, relief) * (0.4 + 0.6 * up),
    }
}

/// How the place answers a sound.
fn room(g: &Ground) -> Room {
    Room::OPEN.blend(Room::MOUNTAIN, g.mountain).blend(Room::FOREST, 1.5 * g.forest)
}

/// How loud each layer should be. More than the budget may sound; the bank
/// plays the loudest.
fn layers(s: &Scene) -> Vec<(Sound, f32)> {
    let g = &s.ground;
    let peace = (1.0 - s.heat * 1.6).clamp(0.0, 1.0) * if s.moment == Moment::After { 0.3 } else { 1.0 };
    let dry = if s.weather == Weather::Rain { 0.0 } else { 1.0 };
    let clear = if s.weather == Weather::Fog { 0.4 } else { 1.0 };
    let (day, night) = match s.time {
        TimeOfDay::Day => (1.0, 0.0),
        TimeOfDay::Dusk => (0.4, 0.4),
        TimeOfDay::Night => (0.0, 1.0),
    };
    let near = 1.0 - s.strategic;
    let open = (1.0 - g.forest - g.water).max(0.0);
    let after = s.moment == Moment::After;
    vec![
        (Sound::Wind, 0.3 + 0.4 * s.strategic + if after { 0.3 } else { 0.0 }),
        (Sound::Mountain, 0.8 * g.mountain),
        (Sound::Grass, 0.6 * open * peace * dry * near),
        (Sound::Leaves, (1.4 * g.forest).min(0.9) * near),
        (Sound::Birds, (0.12 + g.forest).min(0.7) * peace * peace * day * dry * clear * near),
        (Sound::River, (4.0 * g.water).min(1.0) * (0.3 + 0.7 * near)),
        (Sound::Rain, if dry == 0.0 { 1.0 } else { 0.0 }),
        (Sound::Crickets, 0.6 * peace * night * dry * near),
        (Sound::Camp, if s.moment == Moment::Before { 0.6 * near } else { 0.0 }),
        (Sound::Rumble, if s.moment == Moment::Fighting { s.heat * (0.15 + 0.85 * s.rumble) } else { 0.0 }),
        (Sound::Embers, if after { 0.9 } else { 0.0 }),
    ]
}

pub(crate) fn play(
    time: Res<Time<Real>>,
    app: Res<State<AppState>>,
    session: Option<Res<BattleSession>>,
    listener: Res<Listener>,
    heat: Res<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut sounds: ResMut<AmbienceSounds>,
) {
    let sounds = &mut *sounds;
    let wanted = match (app.get(), session) {
        // The menu has its music.
        (AppState::Menu, _) | (_, None) => Vec::new(),
        (screen, Some(session)) => {
            let b = &session.battle;
            sounds.timer -= time.delta_secs();
            if sounds.timer <= 0.0 {
                sounds.timer = 0.4;
                sounds.ground = survey(&b.terrain, &listener, sounds.heights);
                engine.mixer().set_room(room(&sounds.ground));
            }
            let scene = Scene {
                ground: sounds.ground,
                // Snow falls without a sound.
                weather: if b.setup.map.season.snows(b.setup.weather) { Weather::Fog } else { b.setup.weather },
                time: b.setup.time_of_day,
                moment: match (screen, b.phase) {
                    (AppState::Results, _) | (_, Phase::Ended) => Moment::After,
                    (_, Phase::Deployment) => Moment::Before,
                    _ => Moment::Fighting,
                },
                heat: heat.level,
                rumble: listener.rumble(),
                strategic: listener.strategic(),
            };
            layers(&scene)
                .into_iter()
                .map(|(sound, gain)| {
                    let pan = if sound == Sound::River { sounds.ground.water_pan } else { 0.0 };
                    ((), sound, Tone { gain, pan, ..default() })
                })
                .collect()
        }
    };
    sounds.bank.update(&mut engine, wanted, 2.5);
}

/// Measures the new battle's map.
pub(crate) fn arrive(session: Res<BattleSession>, mut sounds: ResMut<AmbienceSounds>) {
    let bounds = |(low, high): (f32, f32), &h: &f32| (low.min(h), high.max(h));
    sounds.heights = session.battle.terrain.heights.iter().fold((f32::MAX, f32::MIN), bounds);
    sounds.timer = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIELD: Scene = Scene {
        ground: Ground { forest: 0.0, water: 0.0, water_pan: 0.0, mountain: 0.0 },
        weather: Weather::Clear,
        time: TimeOfDay::Day,
        moment: Moment::Fighting,
        heat: 0.0,
        rumble: 0.0,
        strategic: 0.0,
    };

    fn gain(s: Scene, sound: Sound) -> f32 {
        layers(&s).iter().find(|l| l.0 == sound).unwrap().1
    }

    /// The layers that get a voice.
    fn heard(s: Scene) -> Vec<Sound> {
        let mut l = layers(&s);
        l.retain(|l| l.1 > 0.01);
        l.sort_by(|a, b| b.1.total_cmp(&a.1));
        l.iter().take(Category::Ambience.budget()).map(|l| l.0).collect()
    }

    #[test]
    fn birds_fall_silent_as_the_fighting_grows() {
        let forest = Scene { ground: Ground { forest: 0.8, ..default() }, ..FIELD };
        let birds = |heat| gain(Scene { heat, ..forest }, Sound::Birds);
        assert!(birds(0.0) > birds(0.2) && birds(0.2) > birds(0.4));
        assert_eq!(birds(0.7), 0.0);
        assert!(gain(Scene { heat: 0.7, ..forest }, Sound::Leaves) > 0.5, "the trees go on rustling");
    }

    #[test]
    fn places_and_hours_sound_different() {
        assert!(heard(Scene { ground: Ground { forest: 0.8, ..default() }, ..FIELD }).starts_with(&[Sound::Leaves, Sound::Birds]));
        assert!(heard(Scene { ground: Ground { water: 0.3, ..default() }, ..FIELD }).contains(&Sound::River));
        assert!(heard(Scene { ground: Ground { mountain: 0.9, ..default() }, ..FIELD }).contains(&Sound::Mountain));
        let night = heard(Scene { time: TimeOfDay::Night, ..FIELD });
        assert!(night.contains(&Sound::Crickets) && !night.contains(&Sound::Birds));
        let rain = heard(Scene { weather: Weather::Rain, time: TimeOfDay::Night, ..FIELD });
        assert!(rain[0] == Sound::Rain && !rain.contains(&Sound::Crickets));
    }

    #[test]
    fn forests_and_mountains_answer_louder_than_plains() {
        let wet = |forest, mountain| room(&Ground { forest, mountain, ..default() }).wet;
        assert_eq!(room(&Ground::default()), Room::OPEN);
        assert!(wet(0.6, 0.0) > 2.0 * wet(0.0, 0.0) && wet(0.0, 0.9) > 2.0 * wet(0.0, 0.0));
    }

    #[test]
    fn a_battle_has_a_before_a_middle_and_an_after() {
        assert!(heard(Scene { moment: Moment::Before, ..FIELD }).contains(&Sound::Camp));
        assert_eq!(heard(Scene { heat: 0.9, rumble: 1.0, ..FIELD })[0], Sound::Rumble);
        assert_eq!(heard(Scene { moment: Moment::After, ..FIELD })[..2], [Sound::Embers, Sound::Wind]);
    }
}
