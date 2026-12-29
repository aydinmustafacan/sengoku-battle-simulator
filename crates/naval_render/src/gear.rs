//! What flies between the ships, and the ropes that hold them together.
use crate::lanterns;
use crate::ships::Decks;
use crate::world;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use game_core::session::SimClock;
use game_render::effects::{Effects, Flame};
use game_render::smoke::PuffKind;
use game_render::stage::{bullet_material, bullet_mesh, hash01, trail_material, trail_mesh, View3d};
use game_render::traces::{arrow_mesh, relic_material};
use naval_core::{ShotKind, TimeOfDay, DT};
use naval_session::NavalSession;

#[derive(Resource, Default)]
pub struct Gear {
    meshes: [Handle<Mesh>; 4],
    materials: [Handle<StandardMaterial>; 4],
    trail: (Handle<Mesh>, Handle<StandardMaterial>),
    rope: (Handle<Mesh>, Handle<StandardMaterial>),
    shots: usize,
    ropes: usize,
}

/// The `n`th thing in the air, and the flame of one that burns.
#[derive(Component)]
pub struct Flying(usize);
#[derive(Component)]
pub struct Burning(usize);

/// The `n`th piece of all ropes.
#[derive(Component)]
pub struct Rope(usize);

impl Gear {
    pub fn begin(&mut self, time: TimeOfDay, meshes: &mut Assets<Mesh>, materials: &mut Assets<StandardMaterial>) {
        let clay = StandardMaterial { base_color: Color::srgb(0.16, 0.10, 0.07), perceptual_roughness: 0.8, ..default() };
        let iron = StandardMaterial { base_color: Color::srgb(0.05, 0.05, 0.06), perceptual_roughness: 0.6, ..default() };
        let hemp = StandardMaterial { base_color: Color::srgb(0.40, 0.33, 0.22), perceptual_roughness: 0.95, ..default() };
        *self = Gear {
            meshes: [
                meshes.add(arrow_mesh()),
                meshes.add(bullet_mesh()),
                // A little larger than life, or nobody would see it coming.
                meshes.add(Sphere::new(0.14).mesh().ico(2).unwrap()),
                meshes.add(Sphere::new(0.13).mesh().ico(2).unwrap()),
            ],
            materials: [materials.add(relic_material()), materials.add(bullet_material()), materials.add(clay), materials.add(iron)],
            trail: (meshes.add(trail_mesh()), materials.add(trail_material(time))),
            rope: (meshes.add(Cylinder::new(0.035, 1.0).mesh().resolution(5)), materials.add(hemp)),
            ..default()
        };
    }
}

fn look_of(kind: ShotKind) -> usize {
    match kind {
        ShotKind::Arrow | ShotKind::FireArrow => 0,
        ShotKind::Bullet => 1,
        ShotKind::Bomb => 2,
        ShotKind::Ball => 3,
    }
}

/// What changes about a missile as it flies.
type Missile = (
    &'static Flying,
    &'static mut Transform,
    &'static mut Visibility,
    &'static mut Mesh3d,
    &'static mut MeshMaterial3d<StandardMaterial>,
    &'static Children,
);

pub fn sync_shots(
    mut commands: Commands,
    session: Res<NavalSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    mut gear: ResMut<Gear>,
    fx: Res<Effects>,
    mut q: Query<Missile>,
    mut trails: Query<&mut Visibility, (Without<Flying>, Without<Burning>)>,
    mut flames: Query<(&Burning, &mut Transform, &mut Visibility), Without<Flying>>,
) {
    let shots = &session.battle.shots;
    while gear.shots < shots.len() {
        let n = gear.shots;
        commands
            .spawn((
                Mesh3d(gear.meshes[0].clone()),
                MeshMaterial3d(gear.materials[0].clone()),
                Transform::default(),
                Visibility::Hidden,
                Flying(n),
                NotShadowCaster,
                View3d,
            ))
            .with_child((Mesh3d(gear.trail.0.clone()), MeshMaterial3d(gear.trail.1.clone()), Transform::default(), NotShadowCaster));
        commands.spawn((
            fx.flame((hash01(n as u32, 97) * 255.0) as u8, PuffKind::Flame),
            Transform::default(),
            Visibility::Hidden,
            Flame,
            Burning(n),
        ));
        gear.shots += 1;
    }
    let place = |i: usize| {
        let s = &shots[i];
        let back = s.vel * DT * (1.0 - clock.alpha);
        world((s.pos - back).truncate(), s.pos.z - back.z)
    };
    for (Flying(i), mut tf, mut vis, mut mesh, mut material, children) in &mut q {
        let Some(s) = shots.get(*i) else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        vis.set_if_neq(Visibility::Inherited);
        let look = look_of(s.kind);
        if mesh.0 != gear.meshes[look] {
            mesh.0 = gear.meshes[look].clone();
            material.0 = gear.materials[look].clone();
        }
        let way = Vec3::new(s.vel.x, s.vel.z, -s.vel.y);
        *tf = Transform::from_translation(place(*i)).looking_to(way, Vec3::Y);
        if s.kind == ShotKind::Bomb {
            tf.rotate_local_x(time.elapsed_secs() * 9.0);
        }
        for &c in children {
            if let Ok(mut v) = trails.get_mut(c) {
                v.set_if_neq(if look == 0 { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
    let dark = lanterns::brightness(session.battle.setup.time_of_day);
    for (Burning(i), mut tf, mut vis) in &mut flames {
        let kind = shots.get(*i).map(|s| s.kind);
        let size = match kind {
            // In the dark they seem larger.
            Some(ShotKind::FireArrow) => 0.26 + 0.16 * dark,
            // The burning fuse.
            Some(ShotKind::Bomb) => 0.13,
            _ => {
                vis.set_if_neq(Visibility::Hidden);
                continue;
            }
        };
        vis.set_if_neq(Visibility::Inherited);
        tf.translation = place(*i) + Vec3::Y * size * 0.6;
        tf.scale = Vec3::splat(size);
    }
}

/// Four ropes to a grapple, each of so many straight pieces.
const STRANDS: usize = 4;
const PIECES: usize = 7;
/// Metres between the rails at which a rope is taut.
const TAUT: f32 = 7.0;

pub fn sync_ropes(
    mut commands: Commands,
    session: Res<NavalSession>,
    (clock, time): (Res<SimClock>, Res<Time>),
    decks: Res<Decks>,
    mut gear: ResMut<Gear>,
    mut q: Query<(&Rope, &mut Transform, &mut Visibility)>,
) {
    let b = &session.battle;
    while gear.ropes < b.grapples.len() * STRANDS * PIECES {
        let look = (Mesh3d(gear.rope.0.clone()), MeshMaterial3d(gear.rope.1.clone()));
        commands.spawn((look, Transform::default(), Visibility::Hidden, Rope(gear.ropes), View3d));
        gear.ropes += 1;
    }
    for (Rope(k), mut tf, mut vis) in &mut q {
        let (n, k) = (k / PIECES, k % PIECES);
        let rope = b.grapples.get(n / STRANDS).filter(|g| decks.shown[g.by as usize] && decks.shown[g.to as usize]);
        let Some(g) = rope else {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        };
        vis.set_if_neq(Visibility::Inherited);
        let (by, to) = (b.deck_of(g.by), b.deck_of(g.to));
        let (at, facing) = session.ship_pose(g.by, &clock);
        let (foe, ahead) = session.ship_pose(g.to, &clock);
        // Spread along the shorter of the two.
        let share = (n % STRANDS) as f32 / (STRANDS - 1) as f32 - 0.5;
        let along = (foe - at).dot(facing) * 0.5 + share * by.length.min(to.length) * 0.6;
        let rail = |p: Vec2, deck: &naval_core::DeckPlan, other: Vec2| {
            let y = p.y.clamp(deck.stern, deck.bow);
            Vec2::new(deck.half.copysign(other.x), y)
        };
        let local = |s: naval_core::ShipId, p: Vec2| b.ships[s as usize].to_local(p);
        let from = at + facing * along;
        let a = decks.place(g.by, rail(local(g.by, from), by, local(g.by, foe)), by.bulwark - 0.2);
        // The hooks lie straight across, where the other ship is near enough.
        let c = decks.place(g.to, rail(local(g.to, from + ahead * share), to, local(g.to, at)), to.bulwark - 0.1);
        // Thrown, they fly out in half a second.
        let out = (((b.tick - g.since) as f32 + clock.alpha) * DT / 0.5).min(1.0);
        let c = a.lerp(c, out);
        // Slack ropes hang between the ships and swing; thrown ones fly in an arc.
        let long = a.distance(c);
        let slack = (1.0 - long / TAUT).clamp(0.0, 1.0);
        let swing = 1.0 + 0.10 * (time.elapsed_secs() * 1.6 + n as f32 * 2.1).sin();
        let sag = long * (0.03 + 0.24 * slack * (0.7 + 0.6 * hash01(n as u32, 331))) * swing;
        let sag = sag * out - long * 0.7 * (1.0 - out);
        let on = |k: usize| {
            let t = k as f32 / PIECES as f32;
            a.lerp(c, t) - Vec3::Y * sag * 4.0 * t * (1.0 - t)
        };
        let (a, c) = (on(k), on(k + 1));
        let way = c - a;
        *tf = Transform {
            translation: (a + c) * 0.5,
            rotation: Quat::from_rotation_arc(Vec3::Y, way.normalize_or(Vec3::Y)),
            scale: Vec3::new(1.0, way.length().max(0.01), 1.0),
        };
    }
}
