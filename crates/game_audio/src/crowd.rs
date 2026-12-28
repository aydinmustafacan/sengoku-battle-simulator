//! The voices of the many: a roar over each melee, and the cries of those who
//! run. Loops that follow the units, as marching does.
use crate::assets::Sound;
use crate::combat::Heat;
use crate::engine::{AudioEngine, LoopBank};
use crate::mixer::{Category, Tone};
use crate::spatial::{ramp, Listener};
use bevy::prelude::*;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::{Battle, Unit};

/// A throng is remembered so long after its men stop. Units come out of a melee
/// and go back in several times a second, and the roar mustn't stutter.
const LINGERS: f32 = 2.0;
/// Seconds in which a roar grows or shrinks to its size.
const SWELLS: f32 = 1.0;

#[derive(Resource)]
pub(crate) struct CrowdSounds {
    roars: LoopBank<u32>,
    known: Known,
}

impl Default for CrowdSounds {
    fn default() -> Self {
        CrowdSounds { roars: LoopBank::new(Category::Crowd), known: Known::default() }
    }
}

/// Men shouting together.
#[derive(Clone, Debug, PartialEq)]
struct Throng {
    fleeing: bool,
    pos: Vec2,
    men: f32,
}

/// The throngs of the last moments, each with a number of its own.
#[derive(Default)]
struct Known {
    throngs: Vec<(u32, Throng, f32)>,
    last: u32,
}

impl Known {
    /// Recognises throngs by where they are, whichever units they consist of now.
    fn follow(&mut self, now: Vec<Throng>, reach: f32, dt: f32) {
        for k in &mut self.throngs {
            k.2 += dt.max(1e-6);
        }
        for t in now {
            let near = |k: &&mut (u32, Throng, f32)| k.1.fleeing == t.fleeing && k.1.pos.distance(t.pos) < reach && k.2 > 0.0;
            let nearest = self.throngs.iter_mut().filter(near).min_by(|a, b| a.1.pos.distance(t.pos).total_cmp(&b.1.pos.distance(t.pos)));
            match nearest {
                Some((_, k, since)) => {
                    let step = (dt / SWELLS).min(1.0);
                    k.pos += (t.pos - k.pos) * step;
                    k.men += (t.men - k.men) * step;
                    *since = 0.0;
                }
                None => {
                    self.last += 1;
                    self.throngs.push((self.last, t, 0.0));
                }
            }
        }
        self.throngs.retain(|k| k.2 < LINGERS);
    }
}

fn throngs(b: &Battle, heard: impl Fn(&Unit) -> bool, reach: f32) -> Vec<Throng> {
    let mut out: Vec<Throng> = Vec::new();
    for u in b.units.iter().filter(|u| u.alive > 0 && (u.in_melee || u.is_routing()) && heard(u)) {
        let (fleeing, men) = (u.is_routing(), u.alive as f32);
        match out.iter_mut().find(|t| t.fleeing == fleeing && t.pos.distance(u.centroid) < reach) {
            Some(t) => {
                t.pos = (t.pos * t.men + u.centroid * men) / (t.men + men);
                t.men += men;
            }
            None => out.push(Throng { fleeing, pos: u.centroid, men }),
        }
    }
    out
}

/// The roar of so many men fighting. A scuffle and a great melee are different
/// recordings, and the one fades into the other as men join.
pub fn roar(men: f32, heat: f32) -> [(Sound, f32); 2] {
    let many = ramp(100.0, 400.0, men);
    let fury = size(men) * (0.55 + 0.45 * heat);
    [(Sound::MeleeSmall, fury * (1.0 - many).sqrt()), (Sound::MeleeLarge, fury * many.sqrt())]
}

fn size(men: f32) -> f32 {
    (men / 250.0).sqrt().clamp(0.35, 1.5)
}

/// The loops for one throng.
fn voices(t: &Throng, heat: f32) -> [(Sound, f32); 2] {
    if t.fleeing {
        return [(Sound::Panic, size(t.men)), (Sound::Panic, 0.0)];
    }
    roar(t.men, heat)
}

pub(crate) fn play(
    time: Res<Time>,
    session: Option<Res<BattleSession>>,
    clock: Option<Res<SimClock>>,
    app: Res<State<AppState>>,
    listener: Res<Listener>,
    heat: Res<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut sounds: ResMut<CrowdSounds>,
) {
    let mut wanted = Vec::new();
    if let (Some(session), Some(clock), AppState::Battle) = (session, clock, app.get()) {
        if !clock.paused {
            let reach = 35.0 + listener.zoom * 0.2;
            let now = throngs(&session.battle, |u| session.unit_visible(u.id), reach);
            sounds.known.follow(now, reach * 1.5, time.delta_secs());
            for (id, t, _) in &sounds.known.throngs {
                let heard = listener.hear(t.pos);
                for (sound, gain) in voices(t, heat.level).into_iter().filter(|v| v.1 > 0.0) {
                    wanted.push((*id, sound, Tone { gain: heard.gain * listener.volleys() * gain, ..heard }));
                }
            }
        }
    } else {
        sounds.known = Known::default();
    }
    sounds.roars.update(&mut engine, wanted, 1.2);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gains(men: f32, heat: f32) -> [f32; 2] {
        voices(&Throng { fleeing: false, pos: Vec2::ZERO, men }, heat).map(|v| v.1)
    }

    #[test]
    fn the_roar_grows_with_the_melee_and_its_heat() {
        let total = |men, heat| gains(men, heat).iter().map(|g| g * g).sum::<f32>().sqrt();
        assert!(total(60.0, 0.5) < total(200.0, 0.5) && total(200.0, 0.5) < total(800.0, 0.5));
        assert!(total(300.0, 0.1) < total(300.0, 0.9));
        assert_eq!(gains(60.0, 0.5)[1], 0.0, "a scuffle is no battle");
        assert_eq!(gains(900.0, 0.5)[0], 0.0);
    }

    #[test]
    fn a_melee_that_flickers_keeps_its_roar() {
        let mut known = Known::default();
        let melee = |x, men| Throng { fleeing: false, pos: Vec2::new(x, 0.0), men };
        for i in 0..200 {
            // Two units take turns at fighting, and now and then neither does.
            let now = if i % 7 == 0 { vec![] } else { vec![melee((i % 2) as f32 * 30.0, 100.0), melee(300.0, 80.0)] };
            known.follow(now, 80.0, 0.05);
            assert!(known.throngs.iter().all(|k| k.0 <= 2), "a third roar at {i}");
        }
        assert_eq!(known.throngs.len(), 2);
        for _ in 0..50 {
            known.follow(Vec::new(), 80.0, 0.05);
        }
        assert!(known.throngs.is_empty());
    }
}
