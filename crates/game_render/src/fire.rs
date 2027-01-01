//! Fire on castles and the buildings in them: flames that stand where the model
//! burns, one column of smoke that leans with the wind, sparks, and the light of
//! it all at dusk and by night.
//!
//! Whatever burns is a [`Hearth`]. They are gathered anew in every frame (see
//! `castle_fire.rs`), and this file makes them visible. Its shader
//! is not that of `smoke.rs`, which the sea shares and which has no kinds left.
use crate::nature::{NatureModels, Plant};
use crate::solid::{Seat, Solids};
use crate::stage::{hash01, View3d};
use bevy::asset::embedded_asset;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use game_core::camera::MainCam;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::{TimeOfDay, Weather};

pub(crate) struct FirePlugin;

impl Plugin for FirePlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "fire.wesl");
        app.add_plugins(MaterialPlugin::<FireMaterial>::default()).init_resource::<Fires>().init_resource::<Hearths>();
    }
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct FireMaterial {
    /// Colours of the sunlit and the shaded side of smoke.
    #[uniform(0)]
    pub lit: LinearRgba,
    #[uniform(0)]
    pub shade: LinearRgba,
    /// Direction towards the sun.
    #[uniform(0)]
    pub sun: Vec4,
    /// Where flames lean.
    #[uniform(0)]
    pub wind: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub noise: Handle<Image>,
}

impl Material for FireMaterial {
    fn fragment_shader() -> ShaderRef {
        "embedded://game_render/fire.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
}

/// Which way the wind blows on land, as in `effects.rs`.
const WIND: Vec3 = Vec3::new(0.93, 0.0, -0.37);

/// The wind that blows in this battle, in the scene. Smoke leans a little even
/// in a calm.
pub(crate) fn wind_over(b: &sim_core::Battle) -> Vec3 {
    if b.terrain.castle.is_none() || b.defs.rules.fire_wind <= 0.0 {
        return WIND;
    }
    Vec3::new(b.wind.x, 0.0, -b.wind.y) * 1.3 + WIND * 0.08
}
/// Most billows of smoke, most flames, and lights.
const BILLOWS: usize = 400;
const FLAMES: usize = 700;
const GLOWS: usize = 6;
/// Lumens of a large building's fire.
const GLOW: f32 = 3_200_000.0;

/// As in `fire.wesl`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Tongue,
    /// Out of a window.
    Jet,
    Billow,
    Steam,
    Sparks,
    /// The air around a large fire after dark.
    Halo,
}

/// Bits: 0-11 age, 12-19 seed, 20-23 kind, 24-31 `much`: how strong a flame is,
/// or how brightly the fire below lights a billow.
fn tag(age: f32, seed: u8, kind: Kind, much: f32) -> MeshTag {
    let byte = (much.clamp(0.0, 1.0) * 255.0) as u32;
    MeshTag::new((age.clamp(0.0, 1.0) * 4095.0) as u32 | (seed as u32) << 12 | (kind as u32) << 20 | byte << 24)
}

/// Something that burns or smoulders.
pub(crate) struct Hearth {
    /// The same from frame to frame.
    pub key: u32,
    /// The middle of its foot, how high it is, and half its size on the ground.
    pub at: Vec3,
    pub high: f32,
    pub half: Vec2,
    /// How strongly it burns and smokes, 0 to 1.
    pub flames: f32,
    pub smoke: f32,
    /// Most flames on it, and how large they are.
    pub seats: usize,
    pub size: f32,
    /// What the flames stand on.
    pub models: Vec<(Plant, usize, Transform)>,
    /// There is nothing left to save.
    pub fallen: bool,
}

impl Hearth {
    /// How much smoke and light comes from it, beside that of a barracks.
    fn weight(&self) -> f32 {
        (self.half.x * self.half.y * self.high / 130.0).clamp(0.12, 5.0).sqrt()
    }

    /// Which models it is made of: with others, flames must find new places.
    fn sign(&self) -> u32 {
        self.models.iter().fold(7, |h: u32, (p, s, _)| h.wrapping_mul(131).wrapping_add(*p as u32 * 16 + *s as u32))
    }
}

/// What burns in this frame.
#[derive(Resource, Default)]
pub(crate) struct Hearths(pub Vec<Hearth>);

#[derive(Resource, Default)]
pub(crate) struct Fires {
    mesh: Handle<Mesh>,
    material: Handle<FireMaterial>,
    /// The hearths with flames on them, and the models those stand on.
    lit: HashMap<u32, u32>,
    /// When each of them smokes again.
    waits: HashMap<u32, f32>,
    count: u32,
    dark: bool,
}

impl Fires {
    pub(crate) fn begin(&mut self, commands: &mut Commands, material: Handle<FireMaterial>, meshes: &mut Assets<Mesh>, time: TimeOfDay) {
        *self = Fires { mesh: meshes.add(Rectangle::new(2.0, 2.0)), material, dark: time != TimeOfDay::Day, ..default() };
        // By day fires don't light anything.
        for i in 0..if self.dark { GLOWS } else { 0 } {
            commands.spawn((
                PointLight { color: Color::srgb(1.0, 0.50, 0.18), intensity: 0.0, range: 60.0, shadow_maps_enabled: false, ..default() },
                Transform::default(),
                Glow(i, if time == TimeOfDay::Night { 1.0 } else { 0.55 }),
                View3d,
            ));
        }
    }

    fn next(&mut self) -> u32 {
        self.count = self.count.wrapping_add(1);
        self.count
    }

    /// Something that flies off and is gone after `life` seconds.
    fn puff(&mut self, commands: &mut Commands, kind: Kind, at: Vec3, vel: Vec3, life: f32, size: (f32, f32), much: f32) {
        let seed = (hash01(self.next(), 500) * 256.0) as u8;
        commands.spawn((
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
            tag(0.0, seed, kind, much),
            Transform::from_translation(at).with_scale(Vec3::splat(size.0)),
            Flying { kind, age: 0.0, life, size, seed, vel, much },
            NotShadowCaster,
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }

    /// Water on hot timber.
    pub(crate) fn steam(&mut self, commands: &mut Commands, at: Vec3) {
        self.puff(commands, Kind::Steam, at, Vec3::Y * 1.6, 3.2, (0.5, 2.0), 0.0);
    }
}

/// A flame: whose it is, where it stands, how large it gets, and how far the
/// fire must have grown to reach it.
#[derive(Component)]
pub(crate) struct FlameAt {
    key: u32,
    seat: Seat,
    size: Vec2,
    late: f32,
    seed: u8,
}

#[derive(Component)]
pub(crate) struct Flying {
    kind: Kind,
    age: f32,
    life: f32,
    /// Size when young, and what it gains.
    size: (f32, f32),
    seed: u8,
    vel: Vec3,
    much: f32,
}

/// One of a few lights that go to the largest fires, and how bright they are
/// at this time of day.
#[derive(Component)]
pub(crate) struct Glow(usize, f32);

/// How far a fire that began at `from` must have grown to reach each of these
/// places, 0 to 0.75. It climbs faster than it goes down.
fn reached(seats: &[Seat], from: Vec3) -> Vec<f32> {
    let far = |s: &Seat| {
        let d = s.at - from;
        let up = if d.y > 0.0 { 0.55 * d.y } else { -1.5 * d.y };
        d.xz().length() + up
    };
    let most = seats.iter().map(far).fold(0.1, f32::max);
    seats.iter().map(|s| 0.75 * far(s) / most).collect()
}

/// How large a flame is that fire reaches at `late`.
fn grown(flames: f32, late: f32) -> f32 {
    ((flames - late) / 0.22).clamp(0.0, 1.0).sqrt() * (0.45 + 0.55 * flames)
}

/// Puts flames on what burns and takes them away again.
pub(crate) fn burn(
    session: Res<BattleSession>,
    models: Res<NatureModels>,
    meshes: Res<Assets<Mesh>>,
    hearths: Res<Hearths>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    (mut fires, mut solids): (ResMut<Fires>, ResMut<Solids>),
    mut commands: Commands,
    mut flames: Query<(Entity, &FlameAt, &mut Transform, &mut MeshTag)>,
) {
    if hearths.0.is_empty() && flames.is_empty() {
        fires.lit.clear();
        return;
    }
    let by_key: HashMap<u32, &Hearth> = hearths.0.iter().map(|h| (h.key, h)).collect();
    let fires = &mut *fires;
    // Those that are out, and those whose models have changed.
    fires.lit.retain(|k, sign| by_key.get(k).is_some_and(|h| h.flames > 0.0 && h.sign() == *sign));
    let turn = towards(&cam);
    let mut count = 0;
    for (e, f, mut tf, mut mark) in &mut flames {
        let Some(h) = by_key.get(&f.key).filter(|_| fires.lit.contains_key(&f.key)) else {
            commands.entity(e).despawn();
            continue;
        };
        count += 1;
        let big = grown(h.flames, f.late);
        let size = f.size * big;
        // They stand on their lower edge, those from windows before it.
        let out = f.seat.normal * if f.seat.window { 0.35 + 0.5 * size.x } else { 0.10 };
        tf.translation = f.seat.at + out + Vec3::Y * size.y * 0.78;
        tf.rotation = turn;
        tf.scale = size.extend(1.0);
        mark.set_if_neq(tag(0.5, f.seed, if f.seat.window { Kind::Jet } else { Kind::Tongue }, (big * 16.0).round() / 16.0));
    }
    let wet = if session.battle.setup.weather == Weather::Rain { 0.7 } else { 1.0 };
    for h in hearths.0.iter().filter(|h| h.flames > 0.0) {
        if fires.lit.contains_key(&h.key) || h.models.is_empty() {
            continue;
        }
        let many = (h.seats as f32 * (1.0 - count as f32 / FLAMES as f32).clamp(0.25, 1.0)) as usize;
        let mut seats = Vec::new();
        let mut ready = true;
        for (k, (plant, shape, tf)) in h.models.iter().enumerate() {
            let Some(solid) = solids.get(&models, &meshes, *plant, *shape) else {
                ready = false;
                break;
            };
            let share = many * (k + 1) / h.models.len() - many * k / h.models.len();
            let found = solid.seats(share, h.key * 64 + k as u32);
            seats.extend(found.into_iter().map(|s| Seat { at: tf.transform_point(s.at), normal: tf.rotation * s.normal, ..s }));
        }
        if !ready {
            continue;
        }
        fires.lit.insert(h.key, h.sign());
        let from = seats.get((hash01(h.key, 501) * seats.len() as f32) as usize).map_or(h.at, |s| s.at);
        let late = reached(&seats, from);
        for (k, (seat, late)) in seats.into_iter().zip(late).enumerate() {
            let r = |salt| hash01(h.key * 1024 + k as u32, salt);
            let shape = if seat.window { Vec2::new(0.85, 1.6) } else { Vec2::new(1.3 + 1.1 * r(502), 1.3 + 2.0 * r(503) * r(504).sqrt()) };
            let f = FlameAt { key: h.key, seat, size: shape * h.size * wet, late, seed: (r(505) * 255.0) as u8 };
            count += 1;
            commands.spawn((
                Mesh3d(fires.mesh.clone()),
                MeshMaterial3d(fires.material.clone()),
                tag(0.5, f.seed, Kind::Tongue, 0.0),
                Transform::from_translation(f.seat.at).with_scale(Vec3::ZERO),
                f,
                NotShadowCaster,
                View3d,
                DespawnOnExit(AppState::Battle),
            ));
        }
    }
}

/// Upright, and half-way towards a camera that looks down.
fn towards(cam: &GlobalTransform) -> Quat {
    let ahead = cam.forward();
    let down = (-ahead.y).clamp(-1.0, 1.0).asin();
    Quat::from_rotation_y((-ahead.x).atan2(-ahead.z)) * Quat::from_rotation_x(-down * 0.5)
}

/// Smoke, sparks and steam from what burns, and where they go.
pub(crate) fn smoke(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    hearths: Res<Hearths>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut fires: ResMut<Fires>,
    mut commands: Commands,
    mut q: Query<(Entity, &mut Flying, &mut Transform, &mut MeshTag), Without<FlameAt>>,
) {
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed.min(3.0) };
    let facing = cam.rotation();
    let wind = wind_over(&session.battle);
    let mut billows = 0;
    for (e, mut p, mut tf, mut mark) in &mut q {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        billows += usize::from(p.kind == Kind::Billow);
        let f = p.age / p.life;
        // It climbs, slower as it cools, and the higher the more the wind takes it.
        let blown = match p.kind {
            Kind::Billow => Vec3::Y * (3.6 - 2.5 * f.sqrt()) + wind * (0.35 + 3.0 * f.sqrt()),
            Kind::Steam => wind * 0.7,
            Kind::Sparks => Vec3::Y * 2.6 + wind * (0.6 + 2.0 * f),
            _ => Vec3::ZERO,
        };
        tf.translation += (blown + p.vel * (-p.age * 0.5).exp()) * dt;
        let size = p.size.0 + p.size.1 * f.powf(0.65);
        tf.scale = Vec3::splat(size * (0.85 + 0.3 * p.seed as f32 / 255.0));
        tf.rotation = facing;
        mark.set_if_neq(tag(f, p.seed, p.kind, p.much));
    }
    if dt == 0.0 {
        return;
    }
    let fires = &mut *fires;
    fires.waits.retain(|k, _| hearths.0.iter().any(|h| h.key == *k));
    let wet = session.battle.setup.weather == Weather::Rain;
    for h in hearths.0.iter().filter(|h| h.smoke > 0.02) {
        let wait = fires.waits.entry(h.key).or_default();
        *wait -= dt;
        if *wait > 0.0 {
            continue;
        }
        let weight = h.weight();
        // The fuller the air, the less is added to it.
        let room = (1.0 - billows as f32 / BILLOWS as f32).max(0.0);
        *wait = (0.50 / (weight * h.smoke.max(0.15) * room.max(0.05))).clamp(0.12, 6.0);
        let n = fires.next();
        let r = |salt| hash01(n, salt);
        let top =
            h.at + Vec3::new((r(510) * 2.0 - 1.0) * h.half.x * 0.6, h.high * (0.75 + 0.3 * r(511)), (r(512) * 2.0 - 1.0) * h.half.y * 0.6);
        // A burning parapet by itself gives off little.
        if room > 0.0 && r(521) < weight * 1.6 {
            // What burns side by side sends up one column.
            let (sum, all) = hearths.0.iter().filter(|o| o.at.distance(h.at) < 45.0).fold((Vec3::ZERO, 0.0), |(s, w), o| {
                let much = o.weight() * o.smoke;
                (s + o.at * much, w + much)
            });
            let middle = if all > 0.0 { sum / all } else { h.at };
            let inward = (middle - top).with_y(0.0) * 0.10;
            let big = (1.1 + 1.9 * weight) * (0.75 + 0.25 * h.smoke);
            let vel = inward + Vec3::new(r(513) - 0.5, 0.0, r(514) - 0.5) * 0.8;
            fires.puff(&mut commands, Kind::Billow, top, vel, 20.0 + 9.0 * r(515), (big, big * 3.6), h.flames);
            billows += 1;
        }
        if r(516) < h.flames * 0.8 {
            let vel = Vec3::new(r(517) - 0.5, 1.0, r(518) - 0.5) * 1.6;
            fires.puff(&mut commands, Kind::Sparks, top, vel, 2.0 + 1.6 * r(519), (1.2, 2.2), 1.0);
        }
        if wet && r(520) < 0.5 {
            fires.steam(&mut commands, top);
        }
    }
}

/// The light that the largest fires throw.
pub(crate) fn glow(
    time: Res<Time>,
    hearths: Res<Hearths>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    fires: Res<Fires>,
    mut commands: Commands,
    mut lights: Query<(&Glow, &mut Transform, &mut PointLight), Without<Halo>>,
    mut halos: Query<(Entity, &Halo, &mut Transform, &mut MeshTag), Without<Glow>>,
) {
    if !fires.dark {
        return;
    }
    let eye = cam.translation();
    let mut all: Vec<&Hearth> = hearths.0.iter().filter(|h| h.flames > 0.05).collect();
    let bright = |h: &Hearth| h.weight() * h.flames / (1.0 + h.at.distance(eye) / 120.0);
    all.sort_by(|a, b| bright(b).total_cmp(&bright(a)));
    let middle = |h: &Hearth| h.at + Vec3::Y * (h.high * 0.8 + 1.5);
    for (Glow(i, much), mut tf, mut light) in &mut lights {
        let Some(h) = all.get(*i) else {
            light.intensity = 0.0;
            continue;
        };
        tf.translation = middle(h);
        let s = time.elapsed_secs() * 6.0 + h.key as f32;
        let flicker = 0.84 + 0.10 * s.sin() + 0.06 * (s * 2.3).sin();
        light.range = 34.0 + 26.0 * h.weight();
        light.intensity = GLOW * much * h.weight() * h.flames * flicker;
    }
    for (e, Halo(key), mut tf, mut mark) in &mut halos {
        let Some(h) = all.iter().find(|h| h.key == *key) else {
            commands.entity(e).despawn();
            continue;
        };
        tf.translation = middle(h);
        tf.rotation = cam.rotation();
        tf.scale = Vec3::splat((5.0 + 7.0 * h.weight()) * (0.5 + 0.5 * h.flames));
        mark.set_if_neq(tag(0.5, 0, Kind::Halo, (h.flames * 32.0).round() / 32.0));
    }
    for h in all.iter().take(GLOWS * 3).filter(|h| !halos.iter().any(|(_, k, ..)| k.0 == h.key)) {
        commands.spawn((
            Mesh3d(fires.mesh.clone()),
            MeshMaterial3d(fires.material.clone()),
            tag(0.5, 0, Kind::Halo, 0.0),
            Transform::from_translation(middle(h)).with_scale(Vec3::ZERO),
            Halo(h.key),
            NotShadowCaster,
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

/// The lit air around a hearth.
#[derive(Component)]
pub(crate) struct Halo(u32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_do_not_overlap() {
        assert_eq!(tag(2.0, 0, Kind::Tongue, 0.0).value, 0xfff);
        assert_eq!(tag(0.0, 255, Kind::Tongue, 0.0).value, 0xff000);
        assert_eq!(tag(0.0, 0, Kind::Halo, 0.0).value, 0x500000);
        assert_eq!(tag(0.0, 0, Kind::Tongue, 1.0).value, 0xff00_0000);
    }

    #[test]
    fn fire_climbs_before_it_goes_down_and_gets_everywhere() {
        let seat = |y: f32| Seat { at: Vec3::new(0.0, y, 0.0), normal: Vec3::Y, window: false };
        let late = reached(&[seat(0.0), seat(5.0), seat(10.0)], Vec3::Y * 5.0);
        assert!(late[1] == 0.0 && late[2] < late[0], "{late:?}");
        for l in late {
            assert!(grown(0.02, 0.0) > 0.0, "it begins at once");
            assert!(grown(1.0, l) > 0.9, "all of it burns in the end");
            let sizes: Vec<f32> = (0..=20).map(|k| grown(k as f32 / 20.0, l)).collect();
            assert!(sizes.windows(2).all(|w| w[1] >= w[0]), "{sizes:?}");
        }
    }
}
