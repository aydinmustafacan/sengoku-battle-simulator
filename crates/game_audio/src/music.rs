//! Music that follows the battle. The battle's pieces share a tempo and a
//! length, so one can fade into another on the bar line without losing the beat.
use crate::assets::Sound;
use crate::combat::Heat;
use crate::engine::{AudioEngine, Cue};
use crate::mixer::{Category, Tone, VoiceId};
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Menu,
    Deployment,
    Approach,
    Skirmish,
    Melee,
    Losing,
    EnemyRouting,
    Victory,
    Defeat,
}

impl Mood {
    fn sound(self) -> Sound {
        match self {
            Mood::Menu => Sound::MusicMenu,
            Mood::Deployment => Sound::MusicDeployment,
            Mood::Approach => Sound::MusicApproach,
            Mood::Skirmish => Sound::MusicSkirmish,
            Mood::Melee => Sound::MusicMelee,
            Mood::Losing => Sound::MusicLosing,
            Mood::EnemyRouting => Sound::MusicRouting,
            Mood::Victory => Sound::MusicVictory,
            Mood::Defeat => Sound::MusicDefeat,
        }
    }

    /// One of the pieces in step with each other.
    fn in_battle(self) -> bool {
        matches!(self, Mood::Approach | Mood::Skirmish | Mood::Melee | Mood::Losing | Mood::EnemyRouting)
    }
}

/// The battle as the player knows it.
#[derive(Clone, Copy, Debug)]
struct Situation {
    /// Share of the player's strength still in the fight, and of the enemy's.
    ours: f32,
    theirs: f32,
    /// Share of the player's fighting units that are in melee.
    in_melee: f32,
    since_shot: f32,
    /// Share of the enemies in sight that are fleeing.
    enemy_fleeing: f32,
}

fn mood_of(s: &Situation) -> Mood {
    if s.ours < 0.6 && s.ours < s.theirs - 0.15 {
        Mood::Losing
    } else if s.enemy_fleeing > 0.4 && s.ours > s.theirs {
        Mood::EnemyRouting
    } else if s.in_melee > 0.12 {
        Mood::Melee
    } else if s.since_shot < 12.0 {
        Mood::Skirmish
    } else {
        Mood::Approach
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
    }
}

#[derive(Resource, Default)]
pub(crate) struct Orchestra {
    playing: Option<(Mood, VoiceId)>,
    /// Seconds the current piece has played.
    since: f32,
    /// The bar of the piece it was in last frame.
    bar: u32,
    /// What is called for, and for how long it has been.
    next: Option<(Mood, f32)>,
    /// Both armies' strength when the battle began.
    start: [f32; 2],
}

pub(crate) fn arrive(session: Res<BattleSession>, mut orchestra: ResMut<Orchestra>) {
    orchestra.start = [0, 1].map(|side| session.battle.side_strength(side));
}

pub(crate) fn play(
    time: Res<Time<Real>>,
    app: Res<State<AppState>>,
    session: Option<Res<BattleSession>>,
    mut heat: ResMut<Heat>,
    mut engine: ResMut<AudioEngine>,
    mut orchestra: ResMut<Orchestra>,
) {
    let dt = time.delta_secs();
    let o = &mut *orchestra;
    let called = match (app.get(), &session) {
        (AppState::Menu, _) | (_, None) => Mood::Menu,
        (AppState::Battle, Some(s)) => match s.battle.phase {
            Phase::Deployment => Mood::Deployment,
            Phase::Battle => mood_of(&assess(s, o.start, &heat)),
            // The results screen follows at once.
            Phase::Ended => return,
        },
        (AppState::Results, Some(s)) => match s.battle.result.as_ref().map(|r| r.winner) {
            Some(Some(w)) if w == s.player => Mood::Victory,
            Some(Some(_)) => Mood::Defeat,
            _ => Mood::Deployment,
        },
    };

    if std::mem::take(&mut heat.cavalry_charge) && called.in_battle() && engine.mixer().playing(Category::Music) < 2 {
        engine.play(Cue::new(Sound::MusicCharge));
    }

    o.since += dt;
    let Some((mood, voice)) = o.playing else {
        // Files may still be loading.
        o.playing = engine.start_loop(called.sound(), Tone::default(), 1.0, None).map(|v| (called, v));
        o.since = 0.0;
        return;
    };
    let bar = engine.mixer().position(voice).map_or(0, |p| (p / BAR) as u32);
    let bar_line = std::mem::replace(&mut o.bar, bar) != bar;
    if called == mood {
        o.next = None;
        return;
    }
    let waited = match o.next {
        Some((m, t)) if m == called => t + dt,
        _ => 0.0,
    };
    o.next = Some((called, waited));
    let in_step = mood.in_battle() && called.in_battle();
    if in_step && (waited < SETTLE || o.since < DWELL || !bar_line) {
        return;
    }
    if !engine.is_loaded(called.sound()) {
        return;
    }
    debug!("music: {mood:?} -> {called:?} (heat {:.2})", heat.level);
    engine.stop(voice, 2.0);
    o.playing = engine.start_loop(called.sound(), Tone::default(), 1.2, in_step.then_some(voice)).map(|v| (called, v));
    o.next = None;
    o.since = 0.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mood_follows_the_battle() {
        let quiet = Situation { ours: 1.0, theirs: 1.0, in_melee: 0.0, since_shot: f32::MAX, enemy_fleeing: 0.0 };
        assert_eq!(mood_of(&quiet), Mood::Approach);
        let shots = Situation { since_shot: 1.0, ..quiet };
        assert_eq!(mood_of(&shots), Mood::Skirmish);
        let melee = Situation { in_melee: 0.5, ours: 0.8, theirs: 0.8, ..shots };
        assert_eq!(mood_of(&melee), Mood::Melee);
        assert_eq!(mood_of(&Situation { ours: 0.4, ..melee }), Mood::Losing);
        assert_eq!(mood_of(&Situation { theirs: 0.3, enemy_fleeing: 0.6, ..melee }), Mood::EnemyRouting);
        // Both sides are spent: nobody is losing yet.
        assert_eq!(mood_of(&Situation { ours: 0.4, theirs: 0.45, ..melee }), Mood::Melee);
    }
}
