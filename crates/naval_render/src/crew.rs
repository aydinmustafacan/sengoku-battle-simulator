//! The men: at the rails, leaping across, at the oars of open boats, and in the
//! water. They wear the models of the soldiers on land.
use crate::foam::Foam;
use crate::scene::Scene;
use crate::ships::Decks;
use crate::wreckage::level;
use crate::{heading, world};
use bevy::camera::visibility::NoAutoAabb;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::session::SimClock;
use game_render::effects::Effects;
use game_render::render3d::CLOSE;
use game_render::roster::{Bearing, Person, Rank, Roster, Strain, Wear};
use game_render::smoke::PuffKind;
use game_render::soldier_model::{build_of, Cause, Doing, Figure, ModelMaterial, Motion, Pace, SoldierModels, Stance, LEVELS};
use game_render::stage::{dyed, hash01, View3d};
use game_render::tuning::{RenderTuning, Soldiers};
use naval_core::math::right_of;
use naval_core::{Arm, Fate, Man, ManState, NavalBattle, NavalEvent, Season, ShipId, Weather, DT, LEAP_S};
use naval_session::NavalSession;
use std::collections::HashMap;

/// One of the battle's men.
#[derive(Component)]
pub struct Sailor {
    man: usize,
    figure: Figure,
    lod: usize,
    motion: Motion,
    stance: Stance,
    who: Person,
    wear: Wear,
    /// How he lies on his deck, once he is dead.
    laid: Option<Quat>,
    /// Seconds since he went overboard, and from how high.
    fall: Option<(f32, f32)>,
}

/// One of a boat's rowers, who are only a number to the battle.
#[derive(Component)]
pub struct Rower {
    ship: ShipId,
    /// Which bench, and how many there are.
    bench: (u32, u32),
    lod: usize,
    motion: Motion,
    who: Person,
    /// His texel in the table; the men on deck come first.
    texel: usize,
}

/// Health of a man who is not hurt.
const FULL_HEALTH: f32 = 100.0;

/// Crews with something to cheer about, and until which tick.
#[derive(Resource, Default)]
pub struct Cheers(HashMap<ShipId, u64>);

fn figure_of(b: &NavalBattle, man: &Man, i: u32) -> Figure {
    let roll = hash01(i, 95);
    // Samurai lead, and there are more of them around the admiral.
    let samurai = roll < if b.ships[man.home as usize].flagship { 0.55 } else { 0.22 };
    match (man.arm, samurai) {
        (Arm::Gun, _) => Figure::TeppoAshigaru,
        (Arm::Bow, false) => Figure::YumiAshigaru,
        (Arm::Bow, true) => Figure::YumiSamurai,
        (Arm::Blade, false) => Figure::YariAshigaru,
        (Arm::Blade, true) if roll < 0.10 => Figure::NaginataSamurai,
        (Arm::Blade, true) => Figure::KatanaSamurai,
    }
}

/// Puts everybody on board. Only once the models are there.
pub fn spawn_crews(
    commands: &mut Commands,
    b: &NavalBattle,
    models: &SoldierModels,
    materials: &mut Assets<ModelMaterial>,
    images: &mut Assets<Image>,
    roster: &mut Roster,
) {
    let clans = [0, 1].map(|side: usize| {
        let [r, g, b] = dyed(b.setup.fleets[side].color);
        Color::srgb(r, g, b).to_linear()
    });
    let rain = b.setup.weather == Weather::Rain;
    let wet = rain && !b.map().season.snows(b.setup.weather);
    // On land this darkens the ground between men; decks do without.
    let mut none = Image::default();
    if let Some(data) = &mut none.data {
        data.fill(0);
    }
    let none = images.add(none);
    // Only open boats show their rowers.
    let open = |s: &&naval_core::Ship| b.deck_of(s.id).deck <= 1.0;
    let rowers: u32 = b.ships.iter().filter(open).map(|s| b.deck_of(s.id).oars).sum();
    let table = roster.begin(b.men.len() + rowers as usize, images);
    let foot = Figure::ALL.into_iter().filter(|f| !f.mounted());
    let dress: HashMap<Figure, Handle<ModelMaterial>> =
        foot.filter_map(|f| Some((f, materials.add(models.material(f, clans, wet as u32 as f32, &none, &table)?)))).collect();
    let capes = rain || b.map().season == Season::Winter;
    let man = |i: u32, texel: usize, side: u8, figure: Figure| {
        let rank = if hash01(i, 22) < 0.20 { Rank::Veteran } else { Rank::Ordinary };
        let who = Person::new(i, side, (hash01(i, 1) * 4.0) as usize, rank, figure, capes);
        let look = (
            Mesh3d(models.mesh(figure, LEVELS - 1).clone()),
            MeshMaterial3d(dress[&figure].clone()),
            MeshTag::new(texel as u32),
            Transform::from_scale(build_of(i, false)),
            (NoAutoAabb, figure.bounds()),
            Visibility::Hidden,
            View3d,
        );
        (look, Motion::new(i), who)
    };
    for (i, m) in b.men.iter().enumerate() {
        let figure = figure_of(b, m, i as u32);
        let (look, motion, who) = man(i as u32, i, m.side, figure);
        let sailor = Sailor {
            man: i,
            figure,
            lod: LEVELS - 1,
            motion,
            stance: Stance::default(),
            who,
            wear: Wear::default(),
            laid: None,
            fall: None,
        };
        commands.spawn((look, sailor));
    }
    let mut texel = b.men.len();
    for s in b.ships.iter().filter(open) {
        let deck = b.deck_of(s.id);
        for k in 0..deck.oars {
            let id = 0x4000_0000 + s.id * 64 + k;
            let (look, motion, who) = man(id, texel, s.side, Figure::YumiAshigaru);
            commands.spawn((look, Rower { ship: s.id, bench: (k, deck.oars), lod: LEVELS - 1, motion, who, texel }));
            texel += 1;
        }
    }
}

pub fn note_cheers(session: Res<NavalSession>, mut cheers: ResMut<Cheers>) {
    let b = &session.battle;
    let until = b.tick + (4.0 / DT) as u64;
    for e in &session.frame_events {
        match *e {
            NavalEvent::Taken { ship, by } => {
                let at = b.ships[ship as usize].pos;
                let near = b.ships.iter().filter(|s| s.side == by && s.pos.distance(at) < 160.0);
                cheers.0.extend(near.map(|s| (s.id, until)));
            }
            NavalEvent::Sinking { ship } => {
                let lost = &b.ships[ship as usize];
                let near = b.ships.iter().filter(|s| s.side != lost.side && s.pos.distance(lost.pos) < 160.0);
                cheers.0.extend(near.map(|s| (s.id, until)));
            }
            NavalEvent::Drum { ship } | NavalEvent::Rallied { ship } => drop(cheers.0.insert(ship, until)),
            NavalEvent::BattleEnded { winner: Some(side) } => {
                cheers.0.extend(b.ships.iter().filter(|s| s.side == side).map(|s| (s.id, u64::MAX)));
            }
            _ => {}
        }
    }
}

/// Seconds a man takes from the rail to the water.
fn drop_time(height: f32) -> f32 {
    (2.0 * height.max(0.2) / 9.81).sqrt()
}

pub fn sync_crews(
    mut commands: Commands,
    (session, scene): (Res<NavalSession>, Res<Scene>),
    clock: Res<SimClock>,
    time: Res<Time>,
    (decks, cheers, models, tuning): (Res<Decks>, Res<Cheers>, Res<SoldierModels>, Res<RenderTuning>),
    (mut fx, mut foam, mut roster, mut images): (ResMut<Effects>, ResMut<Foam>, ResMut<Roster>, ResMut<Assets<Image>>),
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut q: Query<(&mut Sailor, &mut Transform, &mut Visibility, &mut Mesh3d)>,
) {
    if tuning.soldiers == Soldiers::Frozen {
        return;
    }
    let b = &session.battle;
    let eye = cam.translation();
    let since_tick = clock.alpha * DT;
    let wet = b.setup.weather == Weather::Rain;
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    let paces = Figure::ALL.map(|f| models.pace(f));
    for (mut s, mut tf, mut vis, mut mesh) in &mut q {
        let s = &mut *s;
        let m = &b.men[s.man];
        let on = &b.ships[m.on as usize];
        let shown = tuning.soldiers != Soldiers::Hidden
            && match m.state {
                ManState::Fighting | ManState::Dead => decks.shown[m.on as usize] && on.fate != Fate::Sunk,
                // Those who drown go under before they are gone.
                ManState::Overboard(_) | ManState::Drowned => {
                    (m.state != ManState::Drowned || b.tick < m.died_at + (3.0 / DT) as u64)
                        && (decks.shown[m.home as usize] || !session.fog_of_war)
                }
                ManState::Safe => false,
            };
        vis.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        let p = session.man_place(s.man as u32, &clock);
        let mut turn = heading(m.facing) * Quat::from_rotation_y((hash01(s.man as u32, 3) - 0.5) * 0.24);
        let at;
        match m.state {
            ManState::Fighting => {
                let deck = b.deck_of(m.on);
                let mut place = decks.place(m.on, p, deck.deck);
                // On his feet he keeps upright, or nearly.
                turn = Quat::IDENTITY.slerp(decks.tilt(m.on, on.facing), 0.4) * turn;
                if m.leap > 0.0 {
                    let t = (1.0 - (m.leap - since_tick) / LEAP_S).clamp(0.0, 1.0);
                    let from = world(m.from.truncate(), m.from.z);
                    place = from.lerp(place, t) + Vec3::Y * 1.4 * (std::f32::consts::PI * t).sin();
                }
                let health = m.hp / FULL_HEALTH;
                let doing = Doing {
                    health,
                    moved: m.speed * dt,
                    speed: m.speed,
                    // Blows take a little longer here than on land.
                    attack: (m.attack_anim - since_tick) * 0.64,
                    fire: m.fire_anim - since_tick,
                    reload: m.reload - since_tick,
                    hp: m.hp,
                    fighting: m.target.is_some() || on.boarded(),
                    swing: m.swings,
                    cheering: cheers.0.get(&m.on).is_some_and(|&until| b.tick < until),
                    now: b.time_s(),
                    ..default()
                };
                s.stance = s.motion.advance(doing, paces[s.figure as usize], dt);
                let strain = Strain { health, moved: m.speed * dt, wet, ..default() };
                s.wear.advance(s.man as u32, strain, dt);
                at = place;
            }
            ManState::Dead => {
                let tilt = decks.at[m.on as usize].rotation;
                let laid = *s.laid.get_or_insert_with(|| tilt.inverse() * decks.tilt(m.on, on.facing) * turn);
                let age = b.tick.saturating_sub(m.died_at) as f32 * DT + since_tick;
                let cause = if on.boarded() { Cause::Blow } else { Cause::Shot };
                if !s.stance.is_settled() {
                    s.stance = s.motion.die(cause, None, age, dt);
                    s.wear.fall(s.man as u32);
                }
                turn = tilt * laid;
                at = decks.place(m.on, p, b.deck_of(m.on).deck);
            }
            _ => {
                let height = b.deck_of(m.home).bulwark;
                let (age, from) = s.fall.get_or_insert((0.0, height));
                let before = *age;
                *age += dt;
                let falls = drop_time(*from);
                let falling = *age < falls;
                let sea = level(&scene, world(p, 0.0), time.elapsed_secs_wrapped());
                if before < falls && !falling {
                    fx.puff(&mut commands, world(p, sea + 0.3), PuffKind::Splash, Vec3::Y * 2.0);
                    fx.puff(&mut commands, world(p, sea + 0.1), PuffKind::Ring, Vec3::ZERO);
                    foam.splash(p, 1.2);
                }
                let sunk = if m.state == ManState::Drowned { b.tick.saturating_sub(m.died_at) as f32 * DT * 0.7 } else { 0.0 };
                let bob = 0.06 * (time.elapsed_secs() * 1.9 + s.man as f32).sin();
                let y = if falling { *from - 4.905 * *age * *age + sea * *age / falls } else { sea + bob - sunk };
                s.stance = s.motion.overboard(falling, dt);
                s.wear.soaked = if falling { s.wear.soaked } else { 1.0 };
                at = world(p, y);
            }
        }
        roster.set(s.man, s.stance, s.who, Bearing { close: s.lod < CLOSE, ..default() }, s.wear);
        let scale = tf.scale;
        tf.set_if_neq(Transform { translation: at, rotation: turn, scale });
        let lod = tuning.lods.level(eye.distance(at), s.lod);
        let want = models.mesh(s.figure, lod);
        s.lod = lod;
        if mesh.0 != *want {
            mesh.0 = want.clone();
        }
    }
    roster.upload(&mut images);
}

pub fn sync_rowers(
    session: Res<NavalSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    (decks, models, tuning): (Res<Decks>, Res<SoldierModels>, Res<RenderTuning>),
    mut roster: ResMut<Roster>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut q: Query<(&mut Rower, &mut Transform, &mut Visibility, &mut Mesh3d), Without<Sailor>>,
) {
    if tuning.soldiers == Soldiers::Frozen {
        return;
    }
    let b = &session.battle;
    let eye = cam.translation();
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    for (mut r, mut tf, mut vis, mut mesh) in &mut q {
        let r = &mut *r;
        let s = &b.ships[r.ship as usize];
        let (k, n) = r.bench;
        // Those lost leave gaps all over the boat.
        let here = (hash01(r.ship * 64 + k, 96) * 0.6 + 0.4 * k as f32 / n as f32) < s.rowers / s.rowers_max.max(1.0) + 0.001;
        let shown = tuning.soldiers != Soldiers::Hidden && here && decks.shown[r.ship as usize] && s.afloat();
        vis.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        if !shown {
            continue;
        }
        // As `oars` for the kobaya in ships.py: six a side.
        let side = if k % 2 == 0 { 1.0 } else { -1.0 };
        let along = -5.2 + 8.2 * ((k / 2) as f32 + 0.5) / (n / 2) as f32;
        let at = decks.place(r.ship, Vec2::new(side * 0.42, along - 0.12), b.deck_of(r.ship).deck);
        let (_, facing) = session.ship_pose(r.ship, &clock);
        let turn = decks.tilt(r.ship, facing) * heading(right_of(facing) * side);
        // The same angle as the oar's in ship_model.wesl, for him who stands
        // at its handle.
        let pull = decks.phase[r.ship as usize] - along * 0.05 / std::f32::consts::TAU + if side > 0.0 { 0.5 } else { 0.0 };
        let stance = if s.stroke > 0.06 {
            r.motion.row(pull.rem_euclid(1.0), dt)
        } else {
            r.motion.advance(Doing { hp: 1.0, now: b.time_s(), ..default() }, Pace::new([1.0; 4], false), dt)
        };
        // Goes to the graphics card with the men on deck.
        roster.set(r.texel, stance, r.who, Bearing { close: r.lod < CLOSE, ..default() }, Wear::default());
        let scale = tf.scale;
        tf.set_if_neq(Transform { translation: at, rotation: turn, scale });
        let lod = tuning.lods.level(eye.distance(at), r.lod);
        let want = models.mesh(Figure::YumiAshigaru, lod);
        r.lod = lod;
        if mesh.0 != *want {
            mesh.0 = want.clone();
        }
    }
}

/// Everyone drawn as a man, at the oars or on deck.
type Drawn = Or<(With<Sailor>, With<Rower>)>;

/// Men far away cast no shadow that anyone could see.
pub fn crew_shadows(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cam: Single<&GlobalTransform, With<MainCam>>,
    q: Query<(Entity, &Transform, Has<NotShadowCaster>), Drawn>,
) {
    let reach = tuning.soldier_shadows.min(220.0);
    for (e, tf, off) in &q {
        let d = tf.translation.distance(cam.translation());
        if !off && d > reach * 1.05 {
            commands.entity(e).insert(NotShadowCaster);
        } else if off && d < reach * 0.95 {
            commands.entity(e).remove::<NotShadowCaster>();
        }
    }
}
