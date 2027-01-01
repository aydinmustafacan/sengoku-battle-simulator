//! What flies off a castle when it is hit, and how its buildings come down.
//!
//! A building that falls is broken into its own tiles, walls and beams (see
//! `solid.rs`). It sags, then goes down into itself storey by storey: whatever
//! reaches the ground breaks loose, is thrown out and comes to rest. None of it
//! is known to the simulation, to which the piece is gone at once.
use crate::castle::{hot_tint, plain_tag};
use crate::effects::Effects;
use crate::nature::{NatureModels, Plant, Planted};
use crate::smoke::PuffKind;
use crate::solid::{Chunk, Solids};
use crate::stage::{hash01, View3d};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::tasks::{block_on, AsyncComputeTaskPool, Task};
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::{Terrain, Vec2 as Flat};
use std::f32::consts::TAU;

const GRAVITY: f32 = 9.81;
/// Loose pieces at once, beyond which those that lie about go sooner. Each of a
/// building's is a draw of its own.
const MOST: usize = 500;
/// With this many about, the next building breaks into larger and fewer pieces.
const MANY: usize = 220;
const COARSER: f32 = 1.8;
/// Pieces smaller than this, in metres, throw no shadow.
const SHADY: f32 = 1.3;
/// Seconds that they lie about, and most pieces of a building, whose ruin is there.
const LIES: f32 = 110.0;
const SOON: f32 = 9.0;
/// Seconds of one step; and most steps in a frame, when time runs fast.
const STEP: f32 = 0.04;
const STEPS: u32 = 8;

/// This many buildings that fall at once still raise all their dust.
const DUSTY: f32 = 4.0;

/// Shapes of `Plant::Shard`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shard {
    Boulder,
    Stone,
    Tiles,
    Beam,
    Plaster,
    Boards,
}

/// How something comes down.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Manner {
    /// How large the pieces are, in metres.
    pub size: f32,
    /// What lies lower stays: the stones a keep stands on.
    pub floor: f32,
    /// How high in its model the ground is that it falls to.
    pub foot: f32,
    /// Which way it leans as it goes, and how far: 1 falls over.
    pub lean: Vec3,
    /// Half as wide as it is.
    pub half: f32,
    pub high: f32,
    /// How hot the pieces are, if it burnt.
    pub heat: f32,
}

/// Something that is coming down.
struct Falling {
    /// The middle of its foot.
    at: Vec3,
    how: Manner,
    age: f32,
    dust: f32,
}

impl Falling {
    /// How far the part that still hangs together has sunk.
    fn sunk(&self) -> f32 {
        // It gives slowly at first.
        let t = (self.age - 0.35).max(0.0);
        0.10 * self.age.min(1.0) + 0.5 * 0.62 * GRAVITY * t * t
    }

    fn speed(&self) -> f32 {
        0.62 * GRAVITY * (self.age - 0.35).max(0.0)
    }

    /// Where something that was at `off` from its foot is now.
    fn carries(&self, off: Vec3) -> (Vec3, Quat) {
        let lean = Vec3::new(self.how.lean.x, 0.0, self.how.lean.z);
        let much = lean.length() * 0.5 * (self.age / 1.6).min(1.0).powi(2);
        let axis = Vec3::Y.cross(lean).normalize_or(Vec3::X);
        let turn = Quat::from_axis_angle(axis, much);
        // Roofs hollow in the middle before anything else goes.
        let inner = 1.0 - (off.xz().length() / self.how.half.max(0.1)).min(1.0);
        let sag = 0.8 * inner * (off.y / self.how.high.max(0.1)).clamp(0.0, 1.0) * (self.age / 0.6).min(1.0).powi(2);
        (self.at + turn * off - Vec3::Y * (self.sunk() + sag), turn)
    }

    fn done(&self) -> bool {
        self.sunk() > self.how.high + 1.0
    }
}

enum State {
    /// Still part of a building that is coming down: which, where in it, and
    /// when it breaks loose at the latest.
    Hangs {
        of: u32,
        off: Vec3,
        until: f32,
        rest: Quat,
    },
    Flies,
    Lies,
}

#[derive(Component)]
pub(crate) struct Loose {
    state: State,
    vel: Vec3,
    /// Its axis, as long as it turns fast.
    spin: Vec3,
    radius: f32,
    age: f32,
    id: u32,
    /// How hot and how black it is.
    heat: f32,
    burnt: f32,
    /// Seconds that it lies about, more or less.
    lies: f32,
}

impl Loose {
    /// One step of a piece in the air over ground at `floor` with this slope.
    fn fly(&mut self, tf: &mut Transform, dt: f32, floor: f32, slope: Vec2) {
        self.vel.y -= GRAVITY * dt;
        tf.translation += self.vel * dt;
        let turn = self.spin * dt;
        tf.rotation = (Quat::from_scaled_axis(turn) * tf.rotation).normalize();
        let low = floor + self.radius * 0.30;
        if tf.translation.y > low || self.vel.y > 0.0 {
            return;
        }
        tf.translation.y = low;
        self.vel = Vec3::new(self.vel.x * 0.55, -self.vel.y * 0.24, self.vel.z * 0.55);
        // It rolls on down a slope.
        self.vel += Vec3::new(-slope.x, 0.0, slope.y) * 1.6;
        self.spin *= 0.55;
        if self.vel.length() < 1.3 || self.age > 9.0 {
            self.state = State::Lies;
            self.age = 0.0;
        }
    }
}

type Broken = Vec<(Handle<Mesh>, Vec3, f32)>;
/// A model and whether it is broken into larger pieces.
type Cut = (Plant, usize, bool);

#[derive(Resource, Default)]
pub(crate) struct Debris {
    falling: HashMap<u32, Falling>,
    /// What each model breaks into.
    broken: HashMap<Cut, Broken>,
    /// Models that are being broken beforehand, on another thread.
    cutting: Vec<(Cut, Task<Vec<Chunk>>)>,
    count: u32,
    /// How many pieces are loose.
    loose: usize,
}

impl Debris {
    fn next(&mut self) -> u32 {
        self.count = self.count.wrapping_add(1);
        self.count
    }

    /// Nothing of an earlier battle is left.
    pub(crate) fn clear(&mut self) {
        self.falling.clear();
        self.loose = 0;
    }

    fn keep(&mut self, cut: Cut, parts: Vec<Chunk>, meshes: &mut Assets<Mesh>) {
        self.broken.insert(cut, parts.into_iter().map(|c| (meshes.add(c.mesh), c.at, c.radius)).collect());
    }

    /// Breaks a model before it is needed, which takes too long for one frame.
    /// True if there was something to do, for the caller to go on another time.
    pub(crate) fn prepare(
        &mut self,
        (models, solids, meshes): (&NatureModels, &mut Solids, &mut Assets<Mesh>),
        (plant, shape): (Plant, usize),
        how: Manner,
    ) -> bool {
        for coarse in [false, true] {
            let cut = (plant, shape, coarse);
            if self.broken.contains_key(&cut) || self.cutting.iter().any(|c| c.0 == cut) {
                continue;
            }
            let Some(solid) = solids.get(models, meshes, plant, shape) else { continue };
            let size = how.size * if coarse { COARSER } else { 1.0 };
            let task = AsyncComputeTaskPool::get().spawn(async move { solid.chunks(size, how.floor, seed(cut)) });
            self.cutting.push((cut, task));
            return true;
        }
        false
    }

    /// A model that stood at `tf` comes down.
    pub(crate) fn bring_down(
        &mut self,
        commands: &mut Commands,
        (models, solids, meshes): (&NatureModels, &mut Solids, &mut Assets<Mesh>),
        (plant, shape): (Plant, usize),
        tf: &Transform,
        how: Manner,
    ) {
        let Some(material) = models.castle.clone() else { return };
        let cut = (plant, shape, self.loose > MANY);
        if !self.broken.contains_key(&cut) {
            let Some(solid) = solids.get(models, meshes, plant, shape) else { return };
            let parts = solid.chunks(how.size * if cut.2 { COARSER } else { 1.0 }, how.floor, seed(cut));
            self.keep(cut, parts, meshes);
        }
        let of = self.next();
        let foot = tf.translation + Vec3::Y * how.foot;
        self.falling.insert(of, Falling { at: foot, how, age: 0.0, dust: 0.0 });
        let burnt = if how.heat > 0.0 { 0.55 } else { 0.0 };
        let parts = self.broken[&cut].clone();
        self.loose += parts.len();
        for (mesh, at, radius) in parts {
            let id = self.next();
            let off = tf.transform_point(at) - foot;
            // Some tiles slide off before the rest.
            let until = if hash01(id, 420) < 0.14 { 0.15 + 0.9 * hash01(id, 421) } else { 9.0 };
            let mut piece = commands.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material.clone()),
                if burnt > 0.0 { hot_tint(burnt, how.heat) } else { plain_tag(id) },
                Transform { translation: foot + off, ..*tf },
                Loose {
                    state: State::Hangs { of, off, until, rest: tf.rotation },
                    vel: Vec3::ZERO,
                    spin: Vec3::ZERO,
                    radius,
                    age: 0.0,
                    id,
                    heat: how.heat,
                    burnt,
                    lies: if hash01(id, 422) < 0.25 { LIES } else { SOON },
                },
                View3d,
                DespawnOnExit(AppState::Battle),
            ));
            if radius < SHADY {
                piece.insert(NotShadowCaster);
            }
        }
    }

    /// `n` pieces of these kinds fly from around `at`, along `way` and apart.
    /// `wide`: how far around.
    pub(crate) fn throw(
        &mut self,
        commands: &mut Commands,
        models: &NatureModels,
        (at, wide): (Vec3, Vec3),
        way: Vec3,
        n: u32,
        kinds: &[Shard],
        heat: f32,
    ) {
        let Some(material) = models.castle.clone() else { return };
        for _ in 0..n {
            let id = self.next();
            let r = |salt| hash01(id, salt);
            let kind = kinds[(r(430) * kinds.len() as f32) as usize % kinds.len()];
            let scale = match kind {
                Shard::Boulder => 0.9 + 0.9 * r(431),
                _ => 0.6 + 0.8 * r(431),
            };
            let heavy = if matches!(kind, Shard::Boulder | Shard::Beam) { 0.6 } else { 1.0 };
            let fast = way.length();
            let apart = Vec3::new(r(432) - 0.5, 0.8 * r(433) - 0.1, r(434) - 0.5) * (1.2 + fast) * 1.1;
            let burnt = if heat > 0.0 { 0.5 } else { 0.0 };
            commands.spawn((
                Mesh3d(models.mesh(&Planted::near(Plant::Shard, kind as usize))),
                MeshMaterial3d(material.clone()),
                if burnt > 0.0 { hot_tint(burnt, heat) } else { plain_tag(id) },
                Transform::from_translation(at + wide * (Vec3::new(r(435), r(436), r(437)) * 2.0 - 1.0))
                    .with_rotation(Quat::from_euler(EulerRot::XYZ, r(438) * TAU, r(439) * TAU, 0.0))
                    .with_scale(Vec3::splat(scale)),
                Loose {
                    state: State::Flies,
                    vel: (way * (0.5 + 0.7 * r(440)) + apart) * heavy,
                    spin: (Vec3::new(r(441), r(442), r(443)) - 0.5) * 14.0,
                    radius: 0.35 * scale,
                    age: 0.0,
                    id,
                    heat,
                    burnt,
                    lies: LIES,
                },
                NotShadowCaster,
                View3d,
                DespawnOnExit(AppState::Battle),
            ));
        }
    }
}

fn seed((plant, shape, _): Cut) -> u32 {
    shape as u32 * 31 + plant as u32
}

/// Takes in the models that have been broken, one in a frame.
pub(crate) fn collect(mut debris: ResMut<Debris>, mut meshes: ResMut<Assets<Mesh>>) {
    let Some(i) = debris.cutting.iter().position(|c| c.1.is_finished()) else { return };
    let (cut, task) = debris.cutting.swap_remove(i);
    let parts = block_on(task);
    if !debris.broken.contains_key(&cut) {
        debris.keep(cut, parts, &mut meshes);
    }
}

/// Moves everything that is loose.
pub(crate) fn tumble(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    mut debris: ResMut<Debris>,
    mut fx: ResMut<Effects>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut Loose, &mut Transform, &mut MeshTag)>,
) {
    if clock.paused || (debris.falling.is_empty() && q.is_empty()) {
        return;
    }
    let t = &session.land.shape;
    let dt = time.delta_secs() * clock.speed;
    let steps = ((dt / STEP).ceil() as u32).clamp(1, STEPS);
    let step = dt / steps as f32;
    // Large clouds cost far more than the pieces do, so many that fall share theirs.
    let share = (debris.falling.len() as f32 / DUSTY).max(1.0);
    for f in debris.falling.values_mut() {
        f.age += dt;
        f.dust -= dt;
        if f.dust <= 0.0 && f.speed() > 0.5 {
            f.dust = 0.09 * share;
            roll_out(&mut commands, &mut fx, t, f);
        }
    }
    debris.loose = q.iter().len();
    let crowd = (debris.loose as f32 / MOST as f32).max(1.0).powi(3);
    for (e, mut p, mut tf, mut tag) in &mut q {
        p.age += dt;
        let id = p.id;
        let r = |salt| hash01(id, salt);
        match p.state {
            State::Hangs { of, off, until, rest } => {
                let Some(f) = debris.falling.get(&of) else {
                    p.state = State::Flies;
                    continue;
                };
                let (at, turn) = f.carries(off);
                tf.translation = at;
                // What is left of it piles up under the rest.
                let heap = 0.3 + (0.05 + 0.05 * r(450)) * f.how.high;
                if at.y > f.at.y + heap && f.age < until {
                    // Its walls have come apart, but still go down together.
                    let loose = (Vec3::new(r(451), r(452), r(453)) - 0.5) * (f.age * f.age * 0.5).min(0.7);
                    tf.rotation = turn * Quat::from_scaled_axis(loose) * rest;
                    continue;
                }
                let early = f.age >= until;
                let out = Vec3::new(off.x, 0.0, off.z).normalize_or(Vec3::new(r(454) - 0.5, 0.0, r(455) - 0.5));
                let fast = f.speed();
                p.vel = if early {
                    out * (1.5 + 1.5 * r(456)) - Vec3::Y * fast * 0.5
                } else {
                    (out + Vec3::new(r(457) - 0.5, 0.0, r(458) - 0.5) * 1.4) * (0.8 + 0.34 * fast) * r(459).sqrt()
                        + Vec3::Y * 0.24 * fast * r(460)
                };
                p.spin = (Vec3::new(r(461), r(462), r(463)) - 0.5) * (2.0 + 0.9 * fast);
                p.state = State::Flies;
                p.age = 0.0;
            }
            State::Flies => {
                for _ in 0..steps {
                    let here = t.clamp_inside(Flat::new(tf.translation.x, -tf.translation.z));
                    p.fly(&mut tf, step, t.height_at(here), t.gradient_at(here));
                    if matches!(p.state, State::Lies) {
                        break;
                    }
                }
            }
            State::Lies => {
                let left = p.lies * (0.6 + 0.8 * r(464)) / crowd - p.age;
                if left < 0.0 {
                    tf.translation.y -= dt * 0.25;
                }
                if left < -(1.0 + 4.0 * p.radius) {
                    commands.entity(e).despawn();
                    continue;
                }
            }
        }
        if p.heat > 0.0 && !matches!(p.state, State::Hangs { .. }) {
            p.heat = (p.heat - dt * (0.035 + 0.05 * r(465))).max(0.0);
            // It cools where nobody looks that closely: few steps will do.
            tag.set_if_neq(hot_tint(p.burnt, (p.heat * 24.0).round() / 24.0));
        }
    }
    debris.falling.retain(|_, f| !f.done());
}

/// Dust that is pressed out from under it along the ground.
fn roll_out(commands: &mut Commands, fx: &mut Effects, t: &Terrain, f: &Falling) {
    let hard = (f.speed() / 12.0).min(1.0);
    for k in 0..3 {
        let n = fx.next_number();
        let r = |salt| hash01(n, salt);
        let out = Quat::from_rotation_y(r(470) * TAU) * Vec3::X;
        let at = f.at + out * f.how.half * (0.5 + 0.7 * r(471));
        let here = t.clamp_inside(Flat::new(at.x, -at.z));
        let low = Vec3::new(at.x, t.height_at(here).max(f.at.y - 1.0) + 0.6 + 1.2 * r(472), at.z);
        let big = (0.9 + 0.10 * f.how.half) * (0.8 + 0.6 * r(473));
        let kind = if k == 0 { PuffKind::Bank } else { PuffKind::Cloud };
        fx.sized_puff(commands, low, kind, out * (4.0 + 9.0 * hard) + Vec3::Y * (0.5 + r(474)), big);
    }
    let n = fx.next_number();
    let r = |salt| hash01(n, salt) - 0.5;
    let inside = f.at + Vec3::new(r(475) * f.how.half, 1.0 + f.how.high * 0.25 * (r(476) + 0.5), r(477) * f.how.half) * 1.4;
    fx.sized_puff(commands, inside, PuffKind::Bank, Vec3::Y * (1.5 + 3.0 * hard), 1.1 + 0.06 * f.how.half);
    if f.how.heat > 0.0 {
        fx.sized_puff(commands, inside, PuffKind::Ember, Vec3::Y * 6.0, 2.2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn falling(lean: Vec3) -> Falling {
        Falling {
            at: Vec3::ZERO,
            how: Manner { size: 1.6, floor: 0.0, foot: 0.0, lean, half: 8.0, high: 20.0, heat: 0.0 },
            age: 0.0,
            dust: 0.0,
        }
    }

    #[test]
    fn it_sags_then_goes_down_storey_by_storey() {
        let mut f = falling(Vec3::ZERO);
        // When each height arrives at the ground.
        let mut landed = [None; 4];
        for k in 0..200 {
            f.age = k as f32 * 0.03;
            for (i, at) in landed.iter_mut().enumerate() {
                if at.is_none() && f.carries(Vec3::new(8.0, 4.0 + 5.0 * i as f32, 0.0)).0.y <= 0.0 {
                    *at = Some(f.age);
                }
            }
        }
        let landed = landed.map(|a| a.expect("all of it comes down"));
        assert!(landed.windows(2).all(|w| w[1] > w[0]), "{landed:?}");
        assert!(landed[0] > 0.9 && landed[3] < 4.0, "neither at once nor for ever: {landed:?}");
        f.age = 0.5;
        let (rim, middle) = (f.carries(Vec3::new(8.0, 20.0, 0.0)).0.y, f.carries(Vec3::new(0.0, 20.0, 0.0)).0.y);
        assert!(middle < rim - 0.3, "its roof hollows first");
    }

    #[test]
    fn it_leans_the_way_it_was_pushed() {
        let mut f = falling(Vec3::X);
        f.age = 1.2;
        assert!(f.carries(Vec3::Y * 15.0).0.x > 2.0);
    }

    #[test]
    fn what_flies_comes_to_rest_on_the_ground() {
        let mut p = Loose {
            state: State::Flies,
            vel: Vec3::new(5.0, 7.0, 0.0),
            spin: Vec3::ONE,
            radius: 0.5,
            age: 0.0,
            id: 1,
            heat: 0.0,
            burnt: 0.0,
            lies: LIES,
        };
        let mut tf = Transform::from_xyz(0.0, 10.0, 0.0);
        let mut t = 0.0;
        while matches!(p.state, State::Flies) {
            p.age += STEP;
            p.fly(&mut tf, STEP, 2.0, Vec2::ZERO);
            t += STEP;
            assert!(t < 12.0, "still on its way at {:?}", tf.translation);
        }
        assert!((tf.translation.y - 2.15).abs() < 0.01 && tf.translation.x > 5.0, "{:?}", tf.translation);
        assert!(tf.rotation.is_finite() && tf.rotation.is_normalized());
    }
}
