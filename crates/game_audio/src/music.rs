//! Music that follows the battle. A piece is played in layers that start
//! together (strings, drums, flute, shamisen), and the fighting decides how
//! loud each is, so the music can grow without starting anew. The battle's
//! pieces share a tempo and a length: one can also fade into another on the
//! bar line without losing the beat.
use crate::assets::Sound;
use crate::combat::Heat;
use crate::engine::{AudioEngine, Cue};
use crate::mixer::{Category, Tone, VoiceId};
use crate::spatial::ramp;
use bevy::prelude::*;
use game_core::session::BattleSession;
use game_core::state::AppState;
use sim_core::Phase;

/// A bar of the battle music (96 beats a minute; see tools/audio/build_music.py).
const BAR: f32 = 2.5;
/// A mood lasts at least this long, or the music would be restless.
const DWELL: f32 = 10.0;
/// And has to be called for this long before it is taken up.
const SETTLE: f32 = 1.5;
/// Times a piece is repeated before another of the same mood follows.
const PASSES: u32 = 3;
/// While nothing happens the music plays for so many seconds, then rests: the
/// armies approach to the sound of their own feet.
const PLAYS: f32 = 50.0;
const RESTS: f32 = 35.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Menu,
    Deployment,
    /// From the approach to the thick of it; the layers tell how fierce it is.
    Fight,
    Losing,
    EnemyRouting,
    Victory,
    Defeat,
}

impl Mood {
    pub const ALL: [Mood; 7] = [Mood::Menu, Mood::Deployment, Mood::Fight, Mood::Losing, Mood::EnemyRouting, Mood::Victory, Mood::Defeat];

    pub fn layers(self) -> &'static [Sound] {
        use Sound::*;
        match self {
            Mood::Menu => &[MusicMenu],
            Mood::Deployment => &[MusicDeployment],
            Mood::Fight => &[FightStrings, FightPulse, FightDrums, FightFlute, FightPluck],
            Mood::Losing => &[LosingStrings, LosingDrums, LosingFlute],
            Mood::EnemyRouting => &[RoutingStrings, RoutingDrums, RoutingTune],
            Mood::Victory => &[MusicVictory],
            Mood::Defeat => &[MusicDefeat],
        }
    }

    /// How loud each layer is while the fighting is this fierce, from 0 to 1.
    fn gains(self, fury: f32) -> Vec<f32> {
        match self {
            Mood::Fight => vec![
                0.65 + 0.35 * fury,
                0.8 + 0.2 * fury,
                ramp(0.25, 0.75, fury),
                // The flute belongs to the waiting; shouting would drown it.
                1.0 - ramp(0.2, 0.6, fury),
                ramp(0.15, 0.4, fury),
            ],
            Mood::Losing | Mood::EnemyRouting => vec![1.0, 0.45 + 0.55 * ramp(0.1, 0.6, fury), 1.0],
            Mood::Menu | Mood::Deployment | Mood::Victory | Mood::Defeat => vec![1.0],
        }
    }

    /// One of the pieces in step with each other.
    pub fn in_battle(self) -> bool {
        matches!(self, Mood::Fight | Mood::Losing | Mood::EnemyRouting)
    }
}

/// The battle as the player knows it.
#[derive(Clone, Copy, Debug)]
pub struct Situation {
    /// Share of the player's strength still in the fight, and of the enemy's.
    pub ours: f32,
    pub theirs: f32,
    /// Share of the player's units (or ships) that are in melee.
    pub in_melee: f32,
    pub since_shot: f32,
    /// Share of the enemies in sight that are fleeing.
    pub enemy_fleeing: f32,
    pub heat: f32,
}

impl Situation {
    pub fn mood(&self) -> Mood {
        if self.ours < 0.6 && self.ours < self.theirs - 0.15 {
            Mood::Losing
        } else if self.enemy_fleeing > 0.4 && self.ours > self.theirs {
            Mood::EnemyRouting
        } else {
            Mood::Fight
        }
    }

    /// How fierce the music should be, from 0 to 1. Nothing until the first shot.
    pub fn fury(&self) -> f32 {
        if self.in_melee > 0.12 {
            0.6 + 0.4 * self.heat
        } else if self.since_shot < 12.0 {
            0.35 + 0.2 * self.heat
        } else {
            0.0
        }
    }
}

fn assess(session: &BattleSession, start: [f32; 2], heat: &Heat) -> Situation {
    let b = &session.battle;
    let (us, them) = (session.player as usize, 1 - session.player as usize);
    let left = |side: usize| b.side_strength(side as u8) / start[side].max(1.0);
    let ours = b.units.iter().filter(|u| u.side as usize == us && u.is_active());
    let (fighting, all) = ours.fold((0, 0), |(f, n), u| (f + u.in_melee as u32, n + 1));
    let seen = b.units.iter().filter(|u| u.side as usize == them && u.alive > 0 && session.unit_visible(u.id));
    let (fleeing, enemies) = seen.fold((0, 0), |(f, n), u| (f + u.is_routing() as u32, n + 1));
    let share = |a: u32, n: u32| a as f32 / n.max(1) as f32;
    Situation {
        ours: left(us),
        theirs: left(them),
        in_melee: share(fighting, all),
        since_shot: heat.since_shot,
        enemy_fleeing: share(fleeing, enemies),
        heat: heat.level,
    }
}

/// What is being played.
struct Piece {
    mood: Mood,
    /// One for each layer.
    voices: Vec<VoiceId>,
    /// Seconds it has played.
    since: f32,
    /// Where it was last frame, in seconds, and how often it has begun again.
    at: f32,
    passes: u32,
}

#[derive(Resource, Default)]
pub struct Orchestra {
    piece: Option<Piece>,
    /// What is called for, and for how long it has been.
    next: Option<(Mood, f32)>,
    /// How fierce the music is; follows the fighting without haste.
    fury: f32,
    /// Seconds without any fighting.
    calm: f32,
    /// 1 while playing, 0 while resting.
    presence: f32,
    /// Both armies' strength when the battle began.
    start: [f32; 2],
    /// What a battle at sea calls for, and how fierce it is. This crate knows
    /// only battles on land; whoever knows the ships sets it.
    pub at_sea: Option<(Mood, f32)>,
}

pub(crate) fn arrive(session: Res<BattleSession>, mut orchestra: ResMut<Orchestra>) {
    orchestra.start = [0, 1].map(|side| session.battle.side_strength(side));
    orchestra.fury = 0.0;
    orchestra.calm = 0.0;
}

/// Whether the music pauses after so many seconds without fighting.
fn rests(calm: f32) -> bool {
    calm % (PLAYS + RESTS) > PLAYS
}

/// From `now` towards `goal`, in steps no faster than these.
fn glide(now: f32, goal: f32, rise: f32, fall: f32) -> f32 {
    goal.clamp(now - fall, now + rise)
}

fn begin(engine: &mut AudioEngine, mood: Mood, gains: &[f32], fade: f32, offset: f32) -> Option<Piece> {
    let layers = mood.layers();
    // Files may still be loading; then it is tried again.
    let variation = engine.variation(layers[0])?;
    let wanted: Vec<_> = layers.iter().copied().zip(gains.iter().copied()).collect();
    let voices = engine.start_layers(&wanted, variation, fade, offset)?;
    debug!("music: {mood:?} {}", variation + 1);
    Some(Piece { mood, voices, since: 0.0, at: offset, passes: 0 })
}

pub fn play(
    time: Res<Time<Real>>,
    app: Res<State<AppState>>,
    session: Option<Res<BattleSession>>,
    mut heat: ResMut<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut orchestra: ResMut<Orchestra>,
) {
    let dt = time.delta_secs();
    let o = &mut *orchestra;
    let (called, fury) = match (app.get(), &session) {
        (AppState::NavalBattle | AppState::NavalResults, _) => o.at_sea.unwrap_or((Mood::Deployment, 0.0)),
        (AppState::Menu, _) | (_, None) => (Mood::Menu, 0.0),
        (AppState::Battle, Some(s)) => match s.battle.phase {
            Phase::Deployment => (Mood::Deployment, 0.0),
            Phase::Battle => {
                let situation = assess(s, o.start, &heat);
                (situation.mood(), situation.fury())
            }
            // The results screen follows at once.
            Phase::Ended => return,
        },
        (AppState::Results, Some(s)) => match s.battle.result.as_ref().map(|r| r.winner) {
            Some(Some(w)) if w == s.player => (Mood::Victory, 0.0),
            Some(Some(_)) => (Mood::Defeat, 0.0),
            _ => (Mood::Deployment, 0.0),
        },
    };
    // Up within three seconds, down over fifteen.
    o.fury = glide(o.fury, fury, dt / 3.0, dt / 15.0);
    o.calm = if called == Mood::Fight && fury == 0.0 { o.calm + dt } else { 0.0 };
    o.presence = glide(o.presence, if rests(o.calm) { 0.0 } else { 1.0 }, dt, dt / 5.0);

    if std::mem::take(&mut heat.cavalry_charge) && called.in_battle() && engine.mixer().playing(Category::Music) < Category::Music.budget()
    {
        engine.play(Cue::new(Sound::MusicCharge));
    }

    let gains = |mood: Mood| mood.gains(o.fury).iter().map(|g| g * o.presence).collect::<Vec<_>>();
    let Some(piece) = &mut o.piece else {
        o.piece = begin(&mut engine, called, &gains(called), 1.0, 0.0);
        return;
    };
    piece.since += dt;
    let at = engine.mixer().position(piece.voices[0]).unwrap_or(0.0);
    let again = at < piece.at;
    let bar_line = (at / BAR) as u32 != (piece.at / BAR) as u32;
    piece.at = at;
    piece.passes += again as u32;
    for ((&sound, &voice), gain) in piece.mood.layers().iter().zip(&piece.voices).zip(gains(piece.mood)) {
        engine.set_loop(voice, sound, Tone { gain, ..Tone::default() });
    }

    let mood = piece.mood;
    let offset = if called == mood {
        o.next = None;
        // Another piece of the same mood, when this one has been heard enough.
        if !again || piece.passes < PASSES || mood.layers()[0].files().len() < 2 {
            return;
        }
        0.0
    } else {
        let waited = match o.next {
            Some((m, t)) if m == called => t + dt,
            _ => 0.0,
        };
        o.next = Some((called, waited));
        let in_step = mood.in_battle() && called.in_battle();
        if in_step && (waited < SETTLE || piece.since < DWELL || !bar_line) {
            return;
        }
        if in_step {
            at
        } else {
            0.0
        }
    };
    let old = std::mem::take(&mut piece.voices);
    match begin(&mut engine, called, &gains(called), 1.2, offset) {
        Some(new) => {
            for voice in old {
                engine.stop(voice, 2.0);
            }
            o.piece = Some(new);
            o.next = None;
        }
        // Not loaded yet: the old one goes on.
        None => piece.voices = old,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const QUIET: Situation = Situation { ours: 1.0, theirs: 1.0, in_melee: 0.0, since_shot: f32::MAX, enemy_fleeing: 0.0, heat: 0.0 };

    #[test]
    fn the_mood_follows_the_battle() {
        assert_eq!(QUIET.mood(), Mood::Fight);
        let melee = Situation { in_melee: 0.5, ours: 0.8, theirs: 0.8, ..QUIET };
        assert_eq!(melee.mood(), Mood::Fight);
        assert_eq!(Situation { ours: 0.4, ..melee }.mood(), Mood::Losing);
        assert_eq!(Situation { theirs: 0.3, enemy_fleeing: 0.6, ..melee }.mood(), Mood::EnemyRouting);
        // Both sides are spent: nobody is losing yet.
        assert_eq!(Situation { ours: 0.4, theirs: 0.45, ..melee }.mood(), Mood::Fight);
    }

    #[test]
    fn the_layers_follow_the_fighting() {
        let shots = Situation { since_shot: 1.0, heat: 0.3, ..QUIET };
        let melee = Situation { in_melee: 0.5, heat: 1.0, ..shots };
        let [quiet, shots, melee] = [QUIET, shots, melee].map(|s| Mood::Fight.gains(s.fury()));
        let [_, _, drums, flute, pluck] = [0, 1, 2, 3, 4];
        assert_eq!((quiet[drums], quiet[flute], quiet[pluck]), (0.0, 1.0, 0.0));
        assert!(shots[drums] > 0.0 && shots[drums] < 0.7 && shots[pluck] > 0.9);
        assert_eq!((melee[drums], melee[flute], melee[pluck]), (1.0, 0.0, 1.0));
        for mood in Mood::ALL {
            assert_eq!(mood.gains(0.5).len(), mood.layers().len(), "{mood:?}");
        }
    }

    #[test]
    fn a_long_approach_has_silences() {
        assert!(!rests(10.0) && rests(PLAYS + 10.0) && !rests(PLAYS + RESTS + 10.0));
    }

    #[test]
    fn it_grows_faster_than_it_calms_down() {
        assert_eq!(glide(0.5, 1.0, 0.2, 0.1), 0.7);
        assert_eq!(glide(0.5, 0.0, 0.2, 0.1), 0.4);
        assert_eq!(glide(0.5, 0.55, 0.2, 0.1), 0.55);
    }
}
