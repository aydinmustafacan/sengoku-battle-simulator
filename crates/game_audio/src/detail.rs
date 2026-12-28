//! Small things, close by or now and then: loading and bracing, breaking
//! fences, restless horses, banners in the wind, a horn far away, and crows
//! when it is over.
use crate::assets::Sound;
use crate::combat::Heat;
use crate::engine::{AudioEngine, Cue};
use crate::mixer::Tone;
use crate::spatial::Listener;
use bevy::prelude::*;
use game_core::feedback::FenceBroken;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::{BattleEvent, MissileKind, Phase, TimeOfDay, Unit, UnitId};

/// Something that happens again and again, but never on the beat.
#[derive(Default)]
struct Chance {
    /// None until first asked: then it only starts the clock, or all would come at once.
    wait: Option<f32>,
}

impl Chance {
    /// Whether it happens now, if it happens every `from` to `to` seconds.
    fn due(&mut self, dt: f32, (from, to): (f32, f32), engine: &mut AudioEngine) -> bool {
        let left = self.wait.map(|w| w - dt);
        if left.is_some_and(|w| w > 0.0) {
            self.wait = left;
            return false;
        }
        self.wait = Some(from + (to - from) * engine.chance());
        left.is_some()
    }
}

#[derive(Resource, Default)]
pub(crate) struct DetailSounds {
    /// Units with lowered spears. None until the battle has been looked at.
    braced: Option<Vec<UnitId>>,
    since_brace: f32,
    since_reload: f32,
    since_fence: f32,
    horse: Chance,
    banner: Chance,
    horn: Chance,
    crow: Chance,
}

pub(crate) fn reset(mut commands: Commands) {
    commands.insert_resource(DetailSounds::default());
}

/// What men do in battle.
pub(crate) fn handle(
    time: Res<Time>,
    session: Res<BattleSession>,
    listener: Res<Listener>,
    mut broken: MessageReader<FenceBroken>,
    mut engine: ResMut<AudioEngine>,
    mut state: ResMut<DetailSounds>,
) {
    let (dt, b, state) = (time.delta_secs(), &session.battle, &mut *state);
    state.since_brace += dt;
    state.since_reload += dt;
    state.since_fence += dt;
    let near = |a: &Vec2, b: &Vec2| listener.range(*a).total_cmp(&listener.range(*b));

    // They reach for the ramrod once the smoke has left the barrel.
    let shots = session.frame_events.iter().filter_map(|e| match *e {
        BattleEvent::Fired { pos, kind: MissileKind::Bullet, unit } if session.unit_visible(unit) => Some(pos),
        _ => None,
    });
    if let Some(pos) = shots.min_by(near).filter(|_| state.since_reload > 1.2) {
        state.since_reload = 0.0;
        let wait = 0.9 + engine.chance();
        engine.play(Cue::at(Sound::Reload, &listener, pos).gain(listener.men()).delay(wait));
    }

    let now: Vec<UnitId> = b.units.iter().filter(|u| u.braced && u.alive > 0).map(|u| u.id).collect();
    if let Some(before) = state.braced.replace(now.clone()) {
        let lowered = now.iter().filter(|&&u| !before.contains(&u) && session.unit_visible(u)).map(|&u| b.units[u as usize].centroid);
        if let Some(pos) = lowered.min_by(near).filter(|_| state.since_brace > 0.8) {
            state.since_brace = 0.0;
            engine.play(Cue::at(Sound::Brace, &listener, pos).gain(listener.units()));
        }
    }

    if let Some(pos) = broken.read().map(|f| f.pos).min_by(near).filter(|_| state.since_fence > 0.25) {
        state.since_fence = 0.0;
        engine.play(Cue::at(Sound::WoodBreak, &listener, pos).gain(listener.units()));
    }
}

/// What happens now and then.
pub(crate) fn wander(
    time: Res<Time<Real>>,
    app: Res<State<AppState>>,
    session: Option<Res<BattleSession>>,
    clock: Option<Res<SimClock>>,
    listener: Res<Listener>,
    heat: Res<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut state: ResMut<DetailSounds>,
) {
    let (Some(session), Some(clock)) = (session, clock) else { return };
    let (dt, b, state, engine) = (time.delta_secs(), &session.battle, &mut *state, &mut *engine);
    let after = *app.get() == AppState::Results || b.phase == Phase::Ended;
    if *app.get() == AppState::Menu || clock.paused && !after {
        return;
    }
    // Somewhere out there, on either side.
    let afar = |engine: &mut AudioEngine, gain: f32, cutoff: f32| Tone {
        gain: gain * (0.5 + 0.5 * engine.chance()),
        pan: engine.chance() * 1.6 - 0.8,
        width: 0.3,
        cutoff,
        speed: 0.94 + 0.12 * engine.chance(),
        echo: 1.0,
    };
    if after {
        if b.setup.time_of_day != TimeOfDay::Night && state.crow.due(dt, (3.0, 11.0), engine) {
            let tone = afar(engine, 0.9, 9000.0);
            engine.play(Cue { tone, ..Cue::new(Sound::Crow) });
        }
        return;
    }
    let nearest = |wanted: &dyn Fn(&Unit) -> bool| {
        let units = b.units.iter().filter(|u| u.alive > 0 && session.unit_visible(u.id) && wanted(u));
        units.min_by(|x, y| listener.range(x.centroid).total_cmp(&listener.range(y.centroid))).map(|u| u.centroid)
    };
    if state.horse.due(dt, (5.0, 16.0), engine) {
        if let Some(pos) = nearest(&|u| b.defs.defs[u.def].class.is_cavalry()) {
            // Calm horses snort; in a fight they scream.
            let scream = engine.chance() < 0.15 + 0.6 * heat.level;
            let (sound, band) = if scream { (Sound::HorseCry, listener.units()) } else { (Sound::HorseSnort, listener.men()) };
            engine.play(Cue::at(sound, &listener, pos).gain(band * if scream { 0.6 } else { 1.0 }));
        }
    }
    if state.banner.due(dt, (4.0, 12.0), engine) {
        if let Some(pos) = nearest(&|u| !u.is_routing()) {
            engine.play(Cue::at(Sound::Banner, &listener, pos).gain(listener.men()));
        }
    }
    if state.horn.due(dt, (35.0, 80.0), engine) && heat.level < 0.15 {
        let tone = afar(engine, 0.5, 1100.0);
        engine.play(Cue { tone, ..Cue::new(Sound::DistantHorn) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chances_keep_their_distance() {
        let mut engine = AudioEngine::default();
        let mut c = Chance::default();
        let times: Vec<i32> = (0..10_000).filter(|_| c.due(0.1, (4.0, 9.0), &mut engine)).collect();
        assert!(times[0] >= 39, "not at once");
        assert!(times.windows(2).all(|w| (39..=92).contains(&(w[1] - w[0]))), "{times:?}");
        assert!(times.windows(2).any(|w| w[1] - w[0] < 60) && times.windows(2).any(|w| w[1] - w[0] > 70));
    }
}
