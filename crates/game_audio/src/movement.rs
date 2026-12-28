//! Marching feet and hooves: a loop for each group of units on the move,
//! which follows them across the field and changes with the ground. Over it
//! rattles the armour of those who wear much.
use crate::assets::Sound;
use crate::engine::{AudioEngine, LoopBank};
use crate::mixer::{Category, Tone};
use crate::spatial::Listener;
use bevy::prelude::*;
use game_core::session::{BattleSession, SimClock};
use sim_core::{Battle, Season, TerrainKind, Unit, UnitId, Weather, Work};

#[derive(Resource)]
pub(crate) struct MovementSounds {
    feet: LoopBank<UnitId>,
    hooves: LoopBank<UnitId>,
}

impl Default for MovementSounds {
    fn default() -> Self {
        MovementSounds { feet: LoopBank::new(Category::Marching), hooves: LoopBank::new(Category::Cavalry) }
    }
}

/// Units moving together, known by the first of them.
#[derive(Debug, PartialEq)]
struct Column {
    lead: UnitId,
    sound: Sound,
    pos: Vec2,
    men: f32,
    /// How many of them wear armour that rattles.
    clad: f32,
    /// Of the lead, in metres a second.
    speed: f32,
}

/// How fast a unit really moves, from a few of its men: some stand and fight
/// while under orders to march.
fn speed_of(b: &Battle, u: &Unit) -> f32 {
    let every = (u.soldiers.len() / 8).max(1);
    let (mut sum, mut n) = (0.0, 0);
    for &s in u.soldiers.iter().step_by(every) {
        let s = &b.soldiers[s as usize];
        if s.alive() {
            sum += s.vel.length();
            n += 1;
        }
    }
    sum / n.max(1) as f32
}

/// What feet sound like on the ground at `p`.
fn footing(b: &Battle, p: Vec2) -> Sound {
    let kind = b.terrain.kind_at(p);
    match b.terrain.work_at(p) {
        Work::Bridge { .. } => return Sound::MarchWood,
        // Whoever climbs makes no steps.
        _ => {}
    }
    let winter = b.setup.map.season == Season::Winter;
    match kind {
        TerrainKind::ShallowWater | TerrainKind::DeepWater => Sound::MarchWet,
        // The renderer shows snow on all of these in winter, falling or not.
        _ if winter => Sound::MarchSnow,
        TerrainKind::Paddy => Sound::MarchMud,
        // Rain turns a road to mud, and grass only wet.
        TerrainKind::Road if b.setup.weather == Weather::Rain => Sound::MarchMud,
        _ if b.setup.weather == Weather::Rain => Sound::MarchWet,
        _ => Sound::March,
    }
}

/// Above this, armour is more than a breastplate, and is heard.
const RATTLES: f32 = 40.0;

fn columns(b: &Battle, heard: impl Fn(&Unit) -> bool, reach: f32) -> Vec<Column> {
    let mut out: Vec<Column> = Vec::new();
    for u in b.units.iter().filter(|u| u.alive > 0 && heard(u)) {
        let speed = speed_of(b, u);
        if speed < 0.5 {
            continue;
        }
        let def = &b.defs.defs[u.def];
        let sound = match footing(b, u.centroid) {
            _ if def.class.is_cavalry() => Sound::Hooves,
            // Only firm ground has a loop of its own for running.
            Sound::March if speed > def.walk_speed * 1.5 => Sound::Run,
            ground => ground,
        };
        let men = u.alive as f32;
        let clad = if def.armour > RATTLES { men } else { 0.0 };
        match out.iter_mut().find(|c| c.sound == sound && c.pos.distance(u.centroid) < reach) {
            Some(c) => {
                c.pos = (c.pos * c.men + u.centroid * men) / (c.men + men);
                c.men += men;
                c.clad += clad;
            }
            None => out.push(Column { lead: u.id, sound, pos: u.centroid, men, clad, speed }),
        }
    }
    out
}

pub(crate) fn play(
    session: Option<Res<BattleSession>>,
    clock: Option<Res<SimClock>>,
    in_battle: Res<State<game_core::state::AppState>>,
    listener: Res<Listener>,
    mut engine: ResMut<AudioEngine>,
    mut sounds: ResMut<MovementSounds>,
) {
    let mut wanted = Vec::new();
    if let (Some(session), Some(clock), game_core::state::AppState::Battle) = (session, clock, in_battle.get()) {
        if !clock.paused {
            // The player mustn't hear an enemy he can't see.
            wanted = columns(&session.battle, |u| session.unit_visible(u.id), 30.0 + listener.zoom * 0.2);
        }
    }
    let rattle = |c: &Column| {
        let heard = listener.hear(c.pos);
        let gain = heard.gain * listener.men() * (c.clad / 120.0).sqrt().min(1.5) * (0.5 + 0.5 * crate::spatial::ramp(1.0, 4.0, c.speed));
        (c.lead, Sound::Rattle, Tone { gain, ..heard })
    };
    let armour: Vec<_> = wanted.iter().filter(|c| c.clad > 0.0).map(rattle).collect();
    let (hooves, mut feet): (Vec<_>, Vec<_>) = wanted
        .into_iter()
        .map(|c| {
            let heard = listener.hear(c.pos);
            let (band, full, pace) = match c.sound {
                // Hooves at a walk are the same loop, slower and softer.
                Sound::Hooves => (listener.volleys() * ramp_speed(c.speed), 40.0, 0.75 + c.speed / 40.0),
                Sound::Run => (listener.units(), 120.0, 1.0),
                // The same steps at a run, faster.
                _ => (listener.units(), 120.0, 1.0 + 0.4 * crate::spatial::ramp(2.0, 4.0, c.speed)),
            };
            let gain = heard.gain * band * (c.men / full).sqrt().clamp(0.4, 1.5);
            (c.lead, c.sound, Tone { gain, speed: pace, ..heard })
        })
        .partition(|w| w.1 == Sound::Hooves);
    feet.extend(armour);
    let sounds = &mut *sounds;
    sounds.feet.update(&mut engine, feet, 0.5);
    sounds.hooves.update(&mut engine, hooves, 0.5);
}

/// A walking horse is a third as loud as a galloping one.
fn ramp_speed(speed: f32) -> f32 {
    0.33 + 0.67 * crate::spatial::ramp(2.0, 9.0, speed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::content::{find_assets_dir, load_maps};
    use sim_core::{ArmySetup, BattleSetup, Command, DefLibrary, TimeOfDay};

    fn battle(units: &[&str], weather: Weather) -> Battle {
        let maps = load_maps(&find_assets_dir());
        let map = maps.iter().find(|(stem, _)| stem == "open_plains").unwrap().1.clone();
        let army = |units: &[&str]| ArmySetup {
            name: "Army".into(),
            color: [1.0; 3],
            units: units.iter().map(|u| u.to_string()).collect(),
            no_general: true,
        };
        let armies = [army(units), army(&["yari_ashigaru"])];
        let setup = BattleSetup { map, armies, seed: 1, weather, time_of_day: TimeOfDay::Day, time_limit_s: 0.0, attacker: None };
        Battle::new(setup, DefLibrary::builtin())
    }

    fn march(b: &mut Battle, run: bool) {
        b.issue(0, Command::StartBattle).unwrap();
        for id in 0..b.units.len() as UnitId {
            let u = &b.units[id as usize];
            if u.side == 0 {
                let dest = u.anchor + Vec2::Y * 80.0;
                b.issue(0, Command::Move { unit: id, dest, facing: None, files: None, run }).unwrap();
            }
        }
        b.run_ticks(60);
    }

    #[test]
    fn neighbours_march_as_one_and_horses_apart() {
        let mut b = battle(&["yari_ashigaru", "yari_ashigaru", "yari_ashigaru", "yari_cavalry"], Weather::Clear);
        assert!(columns(&b, |_| true, 60.0).is_empty(), "nobody moves yet");
        march(&mut b, false);
        let mut found: Vec<_> = columns(&b, |_| true, 200.0).iter().map(|c| (c.sound, c.men as u32)).collect();
        found.sort_by_key(|c| c.1);
        assert_eq!(found, [(Sound::Hooves, 40), (Sound::March, 360)]);
        assert!(columns(&b, |u| u.side == 1, 200.0).is_empty(), "the unseen are not heard");
    }

    #[test]
    fn pace_and_ground_change_the_sound() {
        let sound = |run, weather| {
            let mut b = battle(&["yari_ashigaru"], weather);
            march(&mut b, run);
            columns(&b, |_| true, 60.0)[0].sound
        };
        assert_eq!(sound(false, Weather::Clear), Sound::March);
        assert_eq!(sound(false, Weather::Rain), Sound::MarchWet);
        assert_eq!(sound(true, Weather::Clear), Sound::Run);
    }

    #[test]
    fn bridges_paddies_and_snow_are_heard_underfoot() {
        let mut b = battle(&["yari_ashigaru"], Weather::Clear);
        let p = Vec2::new(100.0, 100.0);
        assert_eq!(footing(&b, p), Sound::March);
        let cell = (p.y / b.terrain.cell) as usize * b.terrain.cols + (p.x / b.terrain.cell) as usize;
        b.terrain.kinds[cell] = TerrainKind::Paddy;
        assert_eq!(footing(&b, p), Sound::MarchMud);
        b.setup.map.season = Season::Winter;
        assert_eq!(footing(&b, p), Sound::MarchSnow);
        b.terrain.kinds[cell] = TerrainKind::ShallowWater;
        assert_eq!(footing(&b, p), Sound::MarchWet);
        b.terrain.works = vec![Work::None; b.terrain.kinds.len()];
        b.terrain.works[cell] = Work::Bridge { deck: 0, over: TerrainKind::ShallowWater };
        assert_eq!(footing(&b, p), Sound::MarchWood);
    }

    #[test]
    fn samurai_rattle_and_peasants_do_not() {
        let mut b = battle(&["yari_ashigaru", "katana_samurai"], Weather::Clear);
        march(&mut b, false);
        let c = columns(&b, |_| true, 200.0);
        assert_eq!(c.len(), 1);
        assert!(c[0].clad > 0.0 && c[0].clad < c[0].men);
    }
}
