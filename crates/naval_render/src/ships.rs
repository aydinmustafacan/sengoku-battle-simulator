//! Ships in the scene: how they ride the swell, heel, burn and go down.
use crate::lanterns;
use crate::scene::Scene;
use crate::ship_model::{bounds, in_the_water, mast_only, paint_of, Look, ShipMaterial, ShipModels, LEVELS, STANDARD, WRECK};
use crate::waves::Waves;
use crate::{heading, mirror, world};
use bevy::camera::primitives::Aabb;
use bevy::camera::visibility::NoAutoAabb;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::session::SimClock;
use game_render::stage::{dyed, hash01, View3d};
use game_render::tuning::{LodPlan, RenderTuning};
use naval_core::math::right_of;
use naval_core::{DeckPlan, Fate, NavalBattle, Ship, ShipId, Weather, DT, SINKING_S};
use naval_session::NavalSession;

/// A ship in the scene.
#[derive(Component)]
pub struct Afloat {
    pub ship: ShipId,
    /// 0..1 through the stroke of her oars.
    pub phase: f32,
    pub model: usize,
    level: usize,
    /// For her mast alone, when it comes down.
    pub mast: Handle<ShipMaterial>,
    /// Seconds since she went under.
    under: f32,
    /// How she lies in the water, eased: height, pitch and roll.
    lie: Vec3,
}

/// Where every ship is this frame, for whatever is on board. Hidden ones too.
#[derive(Resource, Default)]
pub struct Decks {
    pub at: Vec<Transform>,
    pub shown: Vec<bool>,
    /// As `Afloat::phase`.
    pub phase: Vec<f32>,
}

impl Decks {
    /// A place on a ship (starboard, ahead, up) in the scene.
    pub fn place(&self, ship: ShipId, p: Vec2, up: f32) -> Vec3 {
        self.at[ship as usize].transform_point(Vec3::new(p.x, up, -p.y))
    }
    /// How she leans, without her heading.
    pub fn tilt(&self, ship: ShipId, facing: Vec2) -> Quat {
        self.at[ship as usize].rotation * heading(facing).inverse()
    }
}

const LODS: LodPlan<{ LEVELS - 1 }> = LodPlan([55.0, 130.0, 330.0]);

pub fn spawn_ships(
    commands: &mut Commands,
    b: &NavalBattle,
    models: &ShipModels,
    waves: &Waves,
    light: [Vec4; 3],
    materials: &mut Assets<ShipMaterial>,
    decks: &mut Decks,
) {
    let clans = [0, 1].map(|side: usize| {
        let [r, g, b] = dyed(b.setup.fleets[side].color);
        Color::srgb(r, g, b).to_linear()
    });
    let rain = b.setup.weather == Weather::Rain && !b.map().season.snows(b.setup.weather);
    let (wet, wind, lit) = (rain as u32 as f32, b.sea.wind.length().min(1.2), lanterns::brightness(b.setup.time_of_day));
    *decks = Decks::default();
    for s in &b.ships {
        let model = ShipModels::model(&b.def_of(s.id).id);
        let deck = b.deck_of(s.id);
        let whole = models.material(paint_of(s.id, s.flagship), clans, wet, wind, waves, deck, lit, light);
        let mast = materials.add(mast_only(&whole));
        let image = materials.add(in_the_water(&whole));
        let material = materials.add(whole);
        let (middle, half) = bounds(deck);
        let at = Transform::from_translation(world(s.pos, 0.0)).with_rotation(heading(s.facing));
        let phase = hash01(s.id, 90);
        decks.at.push(at);
        decks.shown.push(false);
        decks.phase.push(phase);
        let mut ship = commands.spawn((
            Mesh3d(models.mesh(model, LEVELS - 1).clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::default(),
            at,
            (NoAutoAabb, Aabb { center: middle.into(), half_extents: half.into() }),
            Afloat { ship: s.id, phase, model, level: LEVELS - 1, mast, under: 0.0, lie: Vec3::ZERO },
            View3d,
        ));
        let box_ = (NoAutoAabb, Aabb { center: middle.into(), half_extents: half.into() });
        let part = |standard: bool, mirrored: bool, material: &Handle<ShipMaterial>| {
            let mesh = Mesh3d(models.mesh(if standard { STANDARD } else { model }, LEVELS - 1).clone());
            (Aboard { standard, mirrored }, mesh, MeshMaterial3d(material.clone()), MeshTag::default())
        };
        let in_water = (mirror::only_mirrored(), NotShadowCaster);
        ship.with_child((part(false, true, &image), box_, in_water.clone()));
        if s.flagship {
            let foot = Transform::from_xyz(0.0, deck.deck, -deck.stern - 0.4).with_scale(Vec3::splat(standard_size(deck)));
            ship.with_child((part(true, false, &material), foot));
            ship.with_child((part(true, true, &image), foot, in_water));
        }
    }
}

/// Metres from the foot of a standard to the top of its fan, at full size.
pub const STANDARD_HIGH: f32 = 9.0;

/// Small ships carry smaller ones.
pub fn standard_size(deck: &DeckPlan) -> f32 {
    (deck.length / 34.0).clamp(0.6, 1.0)
}

/// What goes with a ship: the standard of a flagship, and how the water
/// mirrors both, always as the simplest model.
#[derive(Component)]
pub struct Aboard {
    standard: bool,
    mirrored: bool,
}

/// A standard burns and falls with the flags around it, and is struck when the
/// ship is taken.
pub fn sync_aboard(
    session: Res<NavalSession>,
    models: Res<ShipModels>,
    ships: Query<(&Afloat, &MeshTag), Without<Aboard>>,
    mut q: Query<(&Aboard, &ChildOf, &mut Mesh3d, &mut MeshTag, &mut Visibility)>,
) {
    for (what, on, mut mesh, mut tag, mut vis) in &mut q {
        let Ok((a, look)) = ships.get(on.parent()) else { continue };
        let fate = session.battle.ships[a.ship as usize].fate;
        let struck = what.standard && matches!(fate, Fate::Taken(_) | Fate::Sunk);
        vis.set_if_neq(if struck { Visibility::Hidden } else { Visibility::Inherited });
        tag.set_if_neq(look.clone());
        let model = match fate {
            _ if what.standard => STANDARD,
            Fate::Sunk => WRECK,
            _ => a.model,
        };
        let want = models.mesh(model, if what.mirrored { LEVELS - 1 } else { a.level });
        if mesh.0 != *want {
            mesh.0 = want.clone();
        }
    }
}

/// Seconds until the wreckage of a ship that sank has come up.
const WRECK_RISES_S: f32 = 4.0;

/// How badly a ship is damaged, 0 to 1.
pub fn hurt(s: &Ship) -> f32 {
    1.0 - (s.hull / s.hull_max).clamp(0.0, 1.0)
}

/// How the swell lifts and tilts a ship: height, pitch (bow up) and roll (to
/// port, seen from behind). Great ships feel only the long waves.
fn ride(waves: &Waves, scene: &Scene, deck: &DeckPlan, at: Vec2, facing: Vec2, time: f32) -> Vec3 {
    let depth = |p: Vec2| scene.relief.as_ref().map_or(20.0, |r| -r.height(p));
    let height = |p: Vec2| waves.height(p, depth(p), time);
    let (long, wide) = (deck.length * 0.36, deck.beam * 0.42);
    let right = right_of(facing);
    let [bow, stern] = [1.0, -1.0].map(|k| height(at + facing * k * long));
    let [starboard, port] = [1.0, -1.0].map(|k| height(at + right * k * wide));
    let lift = (bow + stern + starboard + port) * 0.25;
    Vec3::new(lift, ((bow - stern) / (2.0 * long)).atan() * 0.85, ((starboard - port) / (2.0 * wide)).atan() * 0.65)
}

pub fn sync_ships(
    session: Res<NavalSession>,
    scene: Res<Scene>,
    models: Res<ShipModels>,
    tuning: Res<RenderTuning>,
    time: Res<Time>,
    clock: Res<SimClock>,
    mut decks: ResMut<Decks>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut q: Query<(&mut Afloat, &mut Transform, &mut Visibility, &mut Mesh3d, &mut MeshTag)>,
) {
    let Some(waves) = &scene.waves else { return };
    let b = &session.battle;
    let (now, dt) = (time.elapsed_secs_wrapped(), time.delta_secs());
    let pace = if clock.paused { 0.0 } else { clock.speed };
    for (mut a, mut tf, mut vis, mut mesh, mut tag) in &mut q {
        let s = &b.ships[a.ship as usize];
        let deck = b.deck_of(a.ship);
        let i = a.ship as usize;
        let shown = session.ship_visible(a.ship) && s.fate != Fate::Escaped;
        vis.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
        decks.shown[i] = shown;
        let (at, facing) = session.ship_pose(a.ship, &clock);
        let mut lie = ride(waves, &scene, deck, at, facing, now);
        // She leans out of a turn, settles as she fills, and lists to one side.
        let hurt = hurt(s);
        let side = if hash01(a.ship, 91) < 0.5 { -1.0 } else { 1.0 };
        lie.z -= (s.yaw * s.way.x * 0.16).clamp(-0.09, 0.09) + side * 0.07 * hurt * hurt;
        lie.x -= 0.30 * hurt * hurt * deck.draught;
        if s.aground {
            lie *= 0.25;
            lie.y += 0.035;
        }
        if s.fate != Fate::Sunk {
            // The sea's own swing, less of it the heavier she is.
            let ease = 1.0 - (-dt * (7.0 - 0.13 * deck.length)).exp();
            a.lie = if a.lie == Vec3::ZERO { lie } else { a.lie + (lie - a.lie) * ease };
        }
        let mut lie = a.lie;
        if let Fate::Sinking(since) = s.fate {
            let t = ((b.tick - since) as f32 * DT + clock.alpha * DT) / SINKING_S;
            let t = t.clamp(0.0, 1.0);
            // By the bow or the stern, and over on her side.
            let end = if hash01(a.ship, 92) < 0.6 { -1.0 } else { 1.0 };
            let late = t * t * (3.0 - 2.0 * t);
            lie.y += end * 0.42 * late;
            lie.z += side * (0.25 * t.sqrt() + 0.55 * late);
            lie.x -= (deck.deck + 0.6) * t + (deck.length * 0.22 + 7.0) * t * t * t;
        }
        let model = if s.fate == Fate::Sunk { WRECK } else { a.model };
        if model == WRECK {
            // What floats comes up again after a while.
            a.under += dt * pace;
            let up = (a.under / WRECK_RISES_S).min(1.0);
            lie = ride(waves, &scene, deck, at, facing, now);
            lie.x -= 2.5 * (1.0 - up) * (1.0 - up);
        }
        let turn = heading(facing) * Quat::from_rotation_x(lie.y) * Quat::from_rotation_z(lie.z);
        *tf = Transform::from_translation(world(at, lie.x)).with_rotation(turn);
        decks.at[i] = *tf;
        // Between 20 and 32 strokes a minute.
        a.phase = (a.phase + dt * pace * (0.34 + 0.20 * s.stroke)).fract();
        decks.phase[i] = a.phase;
        let look = Look {
            side: if let Fate::Taken(by) = s.fate { by } else { s.side },
            phase: a.phase,
            stroke: s.stroke,
            sail: s.sail_up,
            damage: hurt,
            fire: s.fire * (s.fate != Fate::Sunk) as u32 as f32,
            burnt: scene.burnt.get(i).copied().unwrap_or(0.0),
        };
        tag.set_if_neq(look.tag());
        let d = cam.translation().distance(tf.translation) / tuning.plant_lods.max(0.1);
        let level = LODS.level(d, a.level);
        let want = models.mesh(model, level);
        a.level = level;
        if mesh.0 != *want {
            mesh.0 = want.clone();
        }
    }
}

/// Fires leave their marks after they are out.
pub fn char_ships(session: Res<NavalSession>, mut scene: ResMut<Scene>, time: Res<Time>, clock: Res<SimClock>) {
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    let ships = &session.battle.ships;
    scene.burnt.resize(ships.len(), 0.0);
    for (s, burnt) in ships.iter().zip(&mut scene.burnt) {
        if s.afloat() && s.fire > 0.0 {
            *burnt = (*burnt + dt * 0.012 * s.fire).max(s.fire * 0.55).min(1.0);
        }
    }
}
