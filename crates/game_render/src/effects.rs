//! Gun smoke, muzzle flashes, dust, splashes and flames, and the light that
//! fires throw at night.
use crate::banner::{Banner3d, LANTERN};
use crate::render3d::{hash01, w3, View3d};
use crate::smoke::{puff_tag, PuffKind, SmokeMaterial};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::{BattleEvent, MissileKind, TerrainKind, TimeOfDay, Weather};

/// Most puffs in the air at once.
const MANY: usize = 700;
/// Most banks of old smoke, which are large and cover much of the picture.
const BANKS: usize = 110;

#[derive(Component)]
pub struct Puff {
    kind: PuffKind,
    age: f32,
    life: f32,
    /// Size when young, and what it gains.
    size: (f32, f32),
    seed: u8,
    drift: Vec3,
}

/// A flame that burns all battle; its shader moves it.
#[derive(Component)]
pub struct Flame;

/// A camp fire, for the light it gives.
#[derive(Component)]
pub struct Fire;

/// One of a few lights that go wherever fires burn near the camera.
#[derive(Component)]
pub struct Lamp(usize);

const LAMPS: usize = 8;
const FLASH_LAMPS: usize = 4;

#[derive(Resource, Default)]
pub struct Effects {
    mesh: Handle<Mesh>,
    material: Handle<SmokeMaterial>,
    /// Puffs spawned so far, to vary their looks.
    count: u32,
    dust_timer: f32,
    /// `fire_anim` of every soldier in the last frame.
    shots: Vec<f32>,
    /// Muzzle flashes that still throw light, with their age.
    flashes: Vec<(Vec3, f32)>,
}

impl Effects {
    pub fn begin(&mut self, material: Handle<SmokeMaterial>, meshes: &mut Assets<Mesh>) {
        *self = Effects { mesh: meshes.add(Rectangle::new(2.0, 2.0)), material, ..default() };
    }

    /// Three tongues of flame over a fire.
    pub fn spawn_fire(&self, commands: &mut Commands, at: Vec3, seed: u32) {
        let scene = (View3d, DespawnOnExit(AppState::Battle));
        commands.spawn((Transform::from_translation(at + Vec3::Y * 0.9), Fire, scene.clone()));
        for k in 0..3 {
            let r = |salt| hash01(seed * 3 + k, salt);
            let off = Vec3::new(r(70) - 0.5, 0.0, r(71) - 0.5) * 0.4;
            commands.spawn((
                Mesh3d(self.mesh.clone()),
                MeshMaterial3d(self.material.clone()),
                puff_tag(0.5, (r(72) * 255.0) as u8, PuffKind::Flame),
                Transform::from_translation(at + off + Vec3::Y * 0.75).with_scale(Vec3::new(0.40, 0.75 + 0.25 * r(73), 0.4)),
                Flame,
                NotShadowCaster,
                scene.clone(),
            ));
        }
    }

    fn puff(&mut self, commands: &mut Commands, pos: Vec3, kind: PuffKind, drift: Vec3) {
        self.count = self.count.wrapping_add(1);
        let seed = (hash01(self.count, 5) * 256.0) as u8;
        let (life, size) = match kind {
            PuffKind::Smoke => (8.0, (0.35, 3.5)),
            PuffKind::Dust => (2.5, (0.6, 2.3)),
            PuffKind::Splash => (0.60, (0.25, 0.70)),
            PuffKind::Flash => (0.10, (0.45, 0.35)),
            PuffKind::Flame => (1.0, (0.5, 0.0)),
            PuffKind::Bank => (26.0, (1.8, 6.0)),
            PuffKind::Ring => (1.5, (0.2, 1.5)),
            PuffKind::Kick => (0.9, (0.12, 0.6)),
        };
        commands.spawn((
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
            puff_tag(0.0, seed, kind),
            Transform::from_translation(pos).with_scale(Vec3::splat(size.0)),
            Puff { kind, age: 0.0, life, size, seed, drift },
            NotShadowCaster,
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

/// Smoke and a flash from every gun, dust and spray from whoever moves.
pub fn spawn_puffs(
    mut commands: Commands,
    time: Res<Time>,
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    mut fx: ResMut<Effects>,
    puffs: Query<&Puff>,
) {
    let b = &session.battle;
    let t = &session.land.shape;
    let mut count = puffs.iter().count();
    let mut banks = puffs.iter().filter(|p| p.kind == PuffKind::Bank).count();
    let volley = session.frame_events.iter().any(|e| matches!(e, BattleEvent::Fired { kind: MissileKind::Bullet, .. }));
    if fx.shots.len() != b.soldiers.len() {
        fx.shots = b.soldiers.iter().map(|s| s.fire_anim).collect();
    }
    for (i, s) in b.soldiers.iter().enumerate() {
        let before = std::mem::replace(&mut fx.shots[i], s.fire_anim);
        if !volley || s.fire_anim <= before || !s.alive() || !session.unit_visible(s.unit) {
            continue;
        }
        let def = &b.defs.defs[b.units[s.unit as usize].def];
        if def.missile.as_ref().is_none_or(|m| m.kind != MissileKind::Bullet) {
            continue;
        }
        let ahead = Vec3::new(s.facing.x, 0.0, -s.facing.y);
        let muzzle = w3(t, clock.soldier_pos(b, i), 1.5) + ahead * 1.35;
        fx.flashes.push((muzzle, 0.0));
        // Once the air is full, only some of them add to it.
        if count < MANY || (count < MANY * 3 / 2 && i % 3 == 0) {
            let r = |salt| hash01(fx.count, salt) - 0.5;
            let drift = ahead * (1.5 + r(6)) + Vec3::new(r(7), 0.4 * r(8), r(9)) * 0.7;
            fx.puff(&mut commands, muzzle, PuffKind::Flash, ahead * 2.0);
            fx.puff(&mut commands, muzzle + ahead * 0.35, PuffKind::Smoke, drift);
            count += 2;
        }
        // What several guns leave behind runs together into a bank of smoke.
        if banks < BANKS && hash01(fx.count.wrapping_add(i as u32), 15) < 0.30 {
            let r = |salt| hash01(fx.count, salt) - 0.5;
            let at = muzzle + ahead * (1.5 + 2.0 * r(16)) + Vec3::new(r(17), 0.2 + 0.4 * r(18), r(19)) * 2.0;
            fx.puff(&mut commands, at, PuffKind::Bank, ahead * 1.2);
            banks += 1;
        }
    }
    // Bullets that miss kick up earth, or water.
    for e in &session.frame_events {
        let BattleEvent::Impact { pos, kind: MissileKind::Bullet } = *e else { continue };
        if count > MANY || !t.in_bounds(pos) {
            continue;
        }
        let kind = match t.kind_at(pos) {
            TerrainKind::ShallowWater | TerrainKind::DeepWater | TerrainKind::Paddy => PuffKind::Splash,
            _ => PuffKind::Kick,
        };
        fx.puff(&mut commands, w3(t, pos, 0.2), kind, Vec3::Y * 1.2);
        count += 1;
    }
    // Horses that run into a line, or into its spears, throw up a cloud.
    if !matches!(b.setup.weather, Weather::Rain) {
        for e in &session.frame_events {
            let BattleEvent::Charge { pos, .. } = *e else { continue };
            for _ in 0..if count < MANY { 3 } else { 0 } {
                let r = |salt| hash01(fx.count, salt) - 0.5;
                let away = Vec3::new(r(11), 0.0, r(12));
                let drift = away * 3.0 + Vec3::Y * 0.7;
                fx.puff(&mut commands, w3(t, pos, 0.4) + away * 1.6, PuffKind::Dust, drift);
                count += 1;
            }
        }
    }
    fx.dust_timer -= time.delta_secs() * clock.speed.min(2.0);
    if fx.dust_timer > 0.0 || clock.paused || count > MANY {
        return;
    }
    fx.dust_timer = 0.25;
    let wet = b.setup.weather == Weather::Rain;
    for u in b.units.iter().filter(|u| u.alive > 0 && session.unit_visible(u.id)) {
        let mounted = b.defs.defs[u.def].class.is_cavalry();
        // A few men stand for the whole unit; more in water, where all splash.
        let wading = b.terrain.kind_at(u.centroid) == TerrainKind::ShallowWater;
        for k in 0..if mounted { 3 } else { 2 } * if wading { 4 } else { 1 } {
            let pick = (hash01(fx.count.wrapping_add(k * 77), 61 + u.id) * u.soldiers.len() as f32) as usize;
            let Some(&sid) = u.soldiers.get(pick) else { continue };
            let s = &b.soldiers[sid as usize];
            let speed = s.vel.length();
            if !s.alive() || speed < 0.6 {
                continue;
            }
            let ground = b.terrain.kind_at(s.pos);
            let back = Vec3::new(-s.facing.x, 0.0, s.facing.y);
            let foot = w3(t, s.pos, 0.0);
            fx.count = fx.count.wrapping_add(1);
            if ground == TerrainKind::ShallowWater {
                let level = t.water[(s.pos.y / t.cell) as usize * t.cols + (s.pos.x / t.cell) as usize] - 0.5;
                let at = Vec3::new(foot.x, level.max(foot.y) + 0.15, foot.z);
                fx.puff(&mut commands, at - back * 0.3, PuffKind::Splash, Vec3::Y * if mounted { 1.4 } else { 0.5 });
                fx.puff(&mut commands, at - Vec3::Y * 0.10, PuffKind::Ring, Vec3::ZERO);
            } else if !wet && ground != TerrainKind::Paddy && ground != TerrainKind::Forest && speed > if mounted { 5.0 } else { 2.2 } {
                fx.puff(&mut commands, foot + back * 0.8 + Vec3::Y * 0.35, PuffKind::Dust, back * 0.4 + Vec3::Y * 0.3);
            }
        }
    }
}

pub fn move_puffs(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut q: Query<(Entity, &mut Puff, &mut Transform, &mut MeshTag), Without<Flame>>,
    mut flames: Query<&mut Transform, With<Flame>>,
) {
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed.min(2.0) };
    let wind = Vec3::new(0.5, 0.25, -0.2);
    let facing = cam.rotation();
    for (e, mut p, mut tf, mut tag) in &mut q {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        let f = p.age / p.life;
        // Puffs billow out fast, then hang.
        tf.scale = Vec3::splat((p.size.0 + f.sqrt() * p.size.1) * (0.8 + p.seed as f32 / 256.0 * 0.5));
        tf.rotation = if p.kind == PuffKind::Ring { Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2) } else { facing };
        let blown = match p.kind {
            PuffKind::Smoke | PuffKind::Dust => wind,
            // Cold smoke no longer rises.
            PuffKind::Bank => Vec3::new(0.75, 0.05, -0.30),
            _ => Vec3::ZERO,
        };
        tf.translation += (p.drift * (-p.age * 1.6).exp() + blown) * dt;
        tag.set_if_neq(puff_tag(f, p.seed, p.kind));
    }
    // Flames stand upright and turn to the camera.
    let ahead = cam.forward();
    let upright = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z));
    for mut tf in &mut flames {
        tf.rotation = upright;
    }
}

pub fn spawn_lamps(commands: &mut Commands, time: TimeOfDay) {
    // By day fires don't light anything.
    if time != TimeOfDay::Night {
        return;
    }
    for i in 0..LAMPS + FLASH_LAMPS {
        let color = if i < LAMPS { Color::srgb(1.0, 0.62, 0.28) } else { Color::srgb(1.0, 0.78, 0.48) };
        commands.spawn((
            PointLight { color, intensity: 0.0, range: 26.0, shadow_maps_enabled: false, ..default() },
            Transform::default(),
            Lamp(i),
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

/// Lumens of a lantern or fire next to the camera, and of a shot.
const GLOW: f32 = 260_000.0;
const FLASH: f32 = 1_500_000.0;

pub fn move_lamps(
    time: Res<Time>,
    mut fx: ResMut<Effects>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    fires: Query<&Transform, (With<Fire>, Without<Lamp>)>,
    banners: Query<(&GlobalTransform, &Visibility), With<Banner3d>>,
    mut lamps: Query<(&Lamp, &mut Transform, &mut PointLight)>,
) {
    let dt = time.delta_secs();
    fx.flashes.iter_mut().for_each(|f| f.1 += dt);
    fx.flashes.retain(|f| f.1 < 0.12);
    if lamps.is_empty() {
        return;
    }
    let eye = cam.translation();
    let lanterns = banners.iter().filter(|(_, v)| **v != Visibility::Hidden).map(|(tf, _)| tf.transform_point(LANTERN));
    let mut burning: Vec<Vec3> = fires.iter().map(|tf| tf.translation).chain(lanterns).collect();
    burning.sort_by(|a, b| a.distance_squared(eye).total_cmp(&b.distance_squared(eye)));
    for (Lamp(i), mut tf, mut light) in &mut lamps {
        let spot = if *i < LAMPS { burning.get(*i).map(|&p| (p, 0.0)) } else { fx.flashes.iter().rev().nth((i - LAMPS) * 5).copied() };
        let Some((at, age)) = spot else {
            light.intensity = 0.0;
            continue;
        };
        tf.translation = at;
        light.intensity = if *i < LAMPS {
            // Fades with distance, so that no light pops when others come closer.
            let near = 1.0 - ((at.distance(eye) - 60.0) / 60.0).clamp(0.0, 1.0);
            let s = time.elapsed_secs() * 7.0 + at.x;
            GLOW * near * (0.86 + 0.09 * s.sin() + 0.05 * (s * 2.7).sin())
        } else {
            FLASH * (1.0 - age / 0.12)
        };
    }
}
