//! The sounds of fighting. Thousands of blows and shots a second become a few
//! voices: what happens close together within a moment is one group, the
//! groups are ranked by how well they are heard, and only the best are played.
//! Deaths are treated the same way: the field cries out, not every man.
use crate::assets::Sound;
use crate::engine::{AudioEngine, Cue};
use crate::mixer::Tone;
use crate::spatial::Listener;
use bevy::prelude::*;
use game_core::session::BattleSession;
use sim_core::{Battle, BattleEvent, MissileKind, UnitClass};

/// How long events are gathered before they are played.
pub const WINDOW: f32 = 0.09;
/// Shots of one group that sound as a volley.
const VOLLEY: u32 = 5;
/// One in this many men is looked at for blows; each stands for the others.
const SAMPLE: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Blow,
    Shot,
    Bow,
    ArrowHit,
    GroundHit,
    Charge,
    /// A man struck down.
    Death,
    /// A rider, and his horse with him.
    HorseDown,
}

impl Kind {
    /// How much it matters next to other sounds as loud.
    fn importance(self) -> f32 {
        match self {
            Kind::Charge => 3.0,
            Kind::Shot => 1.5,
            Kind::HorseDown => 1.2,
            Kind::Blow | Kind::Bow | Kind::Death => 1.0,
            Kind::ArrowHit => 0.6,
            Kind::GroundHit => 0.3,
        }
    }
    /// Most groups of the kind played per window.
    pub fn most(self) -> usize {
        match self {
            Kind::Blow => 3,
            Kind::Shot => 2,
            Kind::Bow | Kind::ArrowHit | Kind::GroundHit | Kind::Charge | Kind::Death | Kind::HorseDown => 1,
        }
    }
    /// Heard from afar as well.
    fn carries(self) -> bool {
        matches!(self, Kind::Shot | Kind::Charge)
    }
}

/// Events of one kind, close together.
#[derive(Clone, Copy, Debug)]
pub struct Group {
    pub kind: Kind,
    sum: Vec2,
    pub count: u32,
}

impl Group {
    pub fn pos(&self) -> Vec2 {
        self.sum / self.count as f32
    }
    /// A crowd is louder than a man, but not by as much as it has men.
    fn loudness(&self) -> f32 {
        (0.6 + 0.12 * (self.count as f32).log2()).min(1.2)
    }

    fn voiced(&self, listener: &Listener, sound: Sound, tone: Tone, band: f32) -> Cue {
        Cue::new(sound).heard(listener, self.pos(), tone).gain(self.loudness() * band).important(self.kind.importance())
    }
    /// As it is heard from here. `band`: what the ear picks out at this zoom.
    pub fn cue(&self, listener: &Listener, sound: Sound, band: f32) -> Cue {
        self.voiced(listener, sound, listener.hear(self.pos()), band)
    }
    /// What carries far, as recorded from close by.
    pub fn cue_near(&self, listener: &Listener, sound: Sound, band: f32) -> Cue {
        self.voiced(listener, sound, listener.hear_loud(self.pos()).0, band)
    }
    /// The same, as recorded from afar.
    pub fn cue_far(&self, listener: &Listener, sound: Sound, band: f32) -> Cue {
        self.voiced(listener, sound, listener.hear_loud(self.pos()).1, band)
    }

    /// Blades and spears of men of this class.
    pub fn play_blows(&self, engine: &mut AudioEngine, listener: &Listener, class: Option<UnitClass>) {
        // Two voices for a crowd, a little apart.
        for i in 0..if self.count >= 5 { 2 } else { 1 } {
            let sound = blow(class, engine.chance(), listener.men() > 0.5);
            let delay = i as f32 * engine.chance() * WINDOW;
            engine.play(self.cue(listener, sound, listener.units()).delay(delay));
        }
    }

    pub fn play_shots(&self, engine: &mut AudioEngine, listener: &Listener) {
        let volley = self.count >= VOLLEY;
        let sound = if volley { Sound::MatchlockVolley } else { Sound::MatchlockShot };
        let weight = if volley { 2.0 } else { 1.0 };
        engine.play(self.cue_near(listener, sound, listener.volleys()).important(weight));
        engine.play(self.cue_far(listener, Sound::MatchlockFar, if volley { 1.0 } else { 0.5 }).important(weight));
        if volley {
            engine.ducker.blast(listener.hear_loud(self.pos()).0.gain * self.loudness());
        }
    }

    pub fn play_bows(&self, engine: &mut AudioEngine, listener: &Listener) {
        if self.count >= VOLLEY {
            engine.play(self.cue(listener, Sound::ArrowVolley, listener.volleys()).important(2.0));
            return;
        }
        engine.play(self.cue(listener, Sound::BowShot, listener.units()));
        if engine.chance() < 0.3 {
            engine.play(self.cue(listener, Sound::ArrowFlyby, listener.men()).delay(0.25));
        }
    }
}

#[derive(Default)]
pub struct Groups(Vec<Group>);

impl Groups {
    pub fn add(&mut self, kind: Kind, pos: Vec2, reach: f32) {
        match self.0.iter_mut().find(|g| g.kind == kind && g.pos().distance_squared(pos) < reach * reach) {
            Some(g) => {
                g.sum += pos;
                g.count += 1;
            }
            None => self.0.push(Group { kind, sum: pos, count: 1 }),
        }
    }

    /// Empties the list, best heard first.
    pub fn take_ranked(&mut self, listener: &Listener) -> Vec<Group> {
        let score = |g: &Group| {
            let gain = if g.kind.carries() {
                let (near, far) = listener.hear_loud(g.pos());
                near.gain.max(far.gain)
            } else {
                listener.hear(g.pos()).gain
            };
            gain * g.loudness() * g.kind.importance()
        };
        let mut groups = std::mem::take(&mut self.0);
        groups.sort_by(|a, b| score(b).total_cmp(&score(a)));
        groups
    }
}

/// How fierce the fighting is, from 0 to 1; ambience and music follow it.
#[derive(Resource, Default)]
pub struct Heat {
    pub level: f32,
    /// Seconds since the last shot or arrow.
    pub since_shot: f32,
    /// Cavalry has just charged home; the music marks it.
    pub cavalry_charge: bool,
}

impl Heat {
    /// Rises within a second or two, falls over ten. `fierce` counts the blows
    /// and shots of the last `seconds`.
    pub fn follow(&mut self, fierce: f32, seconds: f32) {
        let now = 1.0 - (-fierce / seconds / 60.0).exp();
        let slow = if now > self.level { 1.5 } else { 10.0 };
        self.level += (now - self.level) * (seconds / slow).min(1.0);
    }
}

#[derive(Resource, Default)]
pub(crate) struct CombatSounds {
    groups: Groups,
    timer: f32,
    since_charge: f32,
    since_death: f32,
    /// The fighting since the last window, and the tick it ended at.
    fierce: f32,
    tick: u64,
}

pub(crate) fn reset(mut commands: Commands) {
    commands.insert_resource(CombatSounds { since_charge: 10.0, since_death: 10.0, ..default() });
    commands.insert_resource(Heat { since_shot: f32::MAX, ..default() });
}

/// The class of the unit fighting nearest to a place.
fn fighter(b: &Battle, pos: Vec2) -> Option<UnitClass> {
    b.units
        .iter()
        .filter(|u| u.alive > 0 && u.in_melee)
        .map(|u| (u.centroid.distance_squared(pos), u.def))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, def)| b.defs.defs[def].class)
}

/// Whom the player has just seen fall, if he could see it.
fn fallen(session: &BattleSession, pos: Vec2, side: u8) -> Option<Kind> {
    let b = &session.battle;
    // Stragglers are far from the middle of their unit, but another is seldom nearer.
    let u = b
        .units
        .iter()
        .filter(|u| u.side == side)
        .min_by(|a, b| (a.centroid.distance(pos) - a.radius).total_cmp(&(b.centroid.distance(pos) - b.radius)))?;
    let mounted = b.defs.defs[u.def].class.is_cavalry();
    session.unit_visible(u.id).then_some(if mounted { Kind::HorseDown } else { Kind::Death })
}

/// Seconds between two cries of the dying, at least; more when few fall.
pub const CRY_GAP: f32 = 0.35;

/// Adds the blows being struck now. The simulation reports only a few of the
/// hits, and no parried blows, but every man who strikes is seen to swing.
fn gather_blows(b: &Battle, groups: &mut Groups, reach: f32) -> u32 {
    let mut blows = 0;
    for u in b.units.iter().filter(|u| u.alive > 0 && u.in_melee) {
        for &s in u.soldiers.iter().step_by(SAMPLE) {
            let s = &b.soldiers[s as usize];
            if s.alive() && s.attack_anim > 0.0 {
                groups.add(Kind::Blow, s.pos, reach);
                blows += 1;
            }
        }
    }
    blows
}

/// What the weapons at hand sound like.
fn blow(class: Option<UnitClass>, dice: f32, close: bool) -> Sound {
    let swing = close && dice > 0.8;
    match class {
        Some(UnitClass::SpearInfantry | UnitClass::Cavalry) => match dice {
            d if d < 0.5 => Sound::YariThrust,
            d if d < 0.75 => Sound::KatanaArmour,
            _ => Sound::KatanaClash,
        },
        Some(UnitClass::PolearmInfantry) if dice < 0.3 => Sound::YariThrust,
        _ if swing => Sound::KatanaSwing,
        _ if dice < 0.35 => Sound::KatanaArmour,
        _ => Sound::KatanaClash,
    }
}

pub(crate) fn play(
    time: Res<Time>,
    session: Res<BattleSession>,
    listener: Res<Listener>,
    mut engine: ResMut<AudioEngine>,
    mut sounds: ResMut<CombatSounds>,
    mut heat: ResMut<Heat>,
) {
    let dt = time.delta_secs();
    let sounds = &mut *sounds;
    // From high up, more ground is one group.
    let reach = 12.0 + listener.zoom * 0.12;
    heat.since_shot += dt;
    for e in &session.frame_events {
        let (kind, pos) = match *e {
            BattleEvent::Fired { pos, kind: MissileKind::Bullet, .. } => (Kind::Shot, pos),
            BattleEvent::Fired { pos, kind: MissileKind::Arrow, .. } => (Kind::Bow, pos),
            BattleEvent::Impact { pos, kind: MissileKind::Arrow } => (Kind::ArrowHit, pos),
            BattleEvent::Impact { pos, .. } => (Kind::GroundHit, pos),
            BattleEvent::Charge { pos, .. } => (Kind::Charge, pos),
            BattleEvent::Killed { pos, side } => match fallen(&session, pos, side) {
                Some(kind) => (kind, pos),
                None => continue,
            },
            _ => continue,
        };
        match kind {
            Kind::Charge => sounds.fierce += 2.0,
            Kind::Shot | Kind::Bow => {
                sounds.fierce += 0.5;
                heat.since_shot = 0.0;
            }
            _ => {}
        }
        sounds.groups.add(kind, pos, reach);
    }
    sounds.timer += dt;
    sounds.since_charge += dt;
    sounds.since_death += dt;
    if sounds.timer < WINDOW {
        return;
    }
    let b = &session.battle;
    // While the game is paused, swords hang in the air.
    if b.tick != sounds.tick {
        sounds.fierce += gather_blows(b, &mut sounds.groups, reach) as f32 * 0.5;
        sounds.tick = b.tick;
    }
    heat.follow(sounds.fierce, sounds.timer);
    sounds.fierce = 0.0;
    sounds.timer = 0.0;
    let mut played: Vec<Kind> = Vec::new();
    for g in sounds.groups.take_ranked(&listener) {
        if played.iter().filter(|&&k| k == g.kind).count() >= g.kind.most() {
            continue;
        }
        played.push(g.kind);
        let cue = |sound, band: f32| g.cue(&listener, sound, band);
        let near = listener.hear_loud(g.pos()).0;
        match g.kind {
            Kind::Blow => g.play_blows(&mut engine, &listener, fighter(b, g.pos())),
            Kind::Shot => g.play_shots(&mut engine, &listener),
            Kind::Bow => g.play_bows(&mut engine, &listener),
            Kind::ArrowHit => {
                // Most arrows end in the ground.
                let near_men = b.units.iter().any(|u| u.alive > 0 && u.centroid.distance(g.pos()) < u.radius);
                let sound = if near_men && engine.chance() < 0.5 { Sound::ArrowHit } else { Sound::GroundHit };
                engine.play(cue(sound, listener.units()));
            }
            Kind::GroundHit => drop(engine.play(cue(Sound::GroundHit, listener.men()))),
            Kind::Charge => {
                if sounds.since_charge < 2.0 {
                    continue;
                }
                sounds.since_charge = 0.0;
                engine.play(g.cue_near(&listener, Sound::WarCry, listener.volleys()));
                engine.play(g.cue_near(&listener, Sound::KatanaClash, listener.volleys()));
                engine.play(g.cue_far(&listener, Sound::ChargeFar, 1.0));
                engine.ducker.blast(near.gain * g.loudness());
                if fighter(b, g.pos()).is_some_and(UnitClass::is_cavalry) {
                    heat.cavalry_charge = true;
                    engine.play(cue(Sound::HorseCry, listener.units()).delay(0.4));
                }
            }
            // One man in the thick of it cries out for several who don't.
            Kind::Death | Kind::HorseDown => {
                let gap = CRY_GAP * (1.0 + 2.0 * engine.chance()) / (g.count as f32).sqrt().min(2.0);
                if sounds.since_death < gap {
                    continue;
                }
                sounds.since_death = 0.0;
                let sound = match g.kind {
                    Kind::HorseDown if engine.chance() < 0.6 => Sound::HorseFall,
                    _ => Sound::DeathCry,
                };
                engine.play(cue(sound, listener.units()));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_thousand_blows_become_a_few_groups() {
        let mut groups = Groups::default();
        for i in 0..10_000 {
            let i = i as f32;
            groups.add(Kind::Blow, Vec2::new((i * 0.37) % 100.0, (i * 0.73) % 30.0), 20.0);
        }
        let ranked = groups.take_ranked(&Listener { focus: Vec2::new(90.0, 15.0), ..default() });
        assert!(ranked.len() < 25, "{} groups", ranked.len());
        assert_eq!(ranked.iter().map(|g| g.count).sum::<u32>(), 10_000);
        let distance = |g: &Group| g.pos().distance(Vec2::new(90.0, 15.0));
        assert!(distance(&ranked[0]) < distance(ranked.last().unwrap()));
        assert!(groups.take_ranked(&Listener::default()).is_empty());
    }

    #[test]
    fn kinds_are_not_mixed_and_a_near_shot_beats_a_far_one() {
        let mut groups = Groups::default();
        groups.add(Kind::Shot, Vec2::new(150.0, 0.0), 20.0);
        groups.add(Kind::Shot, Vec2::new(5.0, 0.0), 20.0);
        groups.add(Kind::Bow, Vec2::new(5.0, 0.0), 20.0);
        let ranked = groups.take_ranked(&Listener::default());
        assert_eq!(
            ranked.iter().map(|g| (g.kind, g.pos().x as i32)).collect::<Vec<_>>(),
            [(Kind::Shot, 5), (Kind::Bow, 5), (Kind::Shot, 150)]
        );
    }

    #[test]
    fn weapons_sound_like_themselves() {
        assert_eq!(blow(Some(UnitClass::SpearInfantry), 0.1, false), Sound::YariThrust);
        assert_eq!(blow(Some(UnitClass::SwordInfantry), 0.9, false), Sound::KatanaClash);
        assert_eq!(blow(Some(UnitClass::SwordInfantry), 0.9, true), Sound::KatanaSwing);
    }
}
