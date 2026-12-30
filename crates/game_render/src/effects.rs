//! Gun smoke, muzzle flashes, dust, splashes and flames, and the light that
//! fires throw at night.
use crate::banner::{Banner3d, LANTERN};
use crate::burning::{Blazes, House};
use crate::render3d::w3;
use crate::smoke::{puff_tag, PuffKind, SmokeMaterial};
use crate::soldier_model::Tread;
use crate::stage::{hash01, View3d};
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshTag;
use bevy::prelude::*;
use game_core::camera::MainCam;
use game_core::session::{BattleSession, SimClock};
use sim_core::{Battle, BattleEvent, MissileKind, Season, Terrain, TerrainKind, TimeOfDay, Weather};

/// Most puffs in the air at once.
const MANY: usize = 900;
/// Most banks of old smoke, which are large and cover much of the picture.
const BANKS: usize = 170;

/// Metres from the camera within which each hoof throws up earth of its own.
pub const TREADS: f32 = 48.0;

/// Where smoke drifts on land.
const USUAL_WIND: Vec3 = Vec3::new(1.0, 0.0, -0.4);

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

/// A camp fire or a burning house, for the light it gives; 1 for the former.
#[derive(Component)]
pub struct Fire(pub f32);

/// A part of a burning house: a flame of this size when it burns best, or
/// the light of it all.
#[derive(Component)]
pub struct HouseFire {
    pub house: usize,
    size: Vec2,
    /// From the middle of the house, while the roof stands.
    off: Vec3,
    /// Metres above the ground, likewise.
    seat: f32,
    /// How far the fire must have grown to get here, 0 to 1.
    late: f32,
}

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
    pub count: u32,
    dust_timer: f32,
    /// `fire_anim` of every soldier in the last frame.
    shots: Vec<f32>,
    /// Muzzle flashes that still throw light, with their age.
    flashes: Vec<(Vec3, f32)>,
    /// What horses near the camera did to the ground in this frame, where they
    /// are, and which way they look.
    pub treads: Vec<(Tread, Vec3, Quat)>,
    /// How the wind differs from the usual one: its turn, and how hard it blows.
    air: Option<(Quat, f32)>,
}

impl Effects {
    pub fn begin(&mut self, material: Handle<SmokeMaterial>, meshes: &mut Assets<Mesh>) {
        *self = Effects { mesh: meshes.add(Rectangle::new(2.0, 2.0)), material, ..default() };
    }

    /// Smoke drifts this way instead of the usual one; the length is the wind's
    /// strength, about 1 at most. Until the next `begin`.
    pub fn set_wind(&mut self, wind: Vec3) {
        let angle = |v: Vec3| (-v.z).atan2(v.x);
        self.air = Some((Quat::from_rotation_y(angle(wind) - angle(USUAL_WIND)), 0.6 + 0.8 * wind.length()));
    }

    /// Three tongues of flame over a fire.
    pub fn spawn_fire(&self, commands: &mut Commands, at: Vec3, seed: u32) {
        let scene = View3d;
        commands.spawn((Transform::from_translation(at + Vec3::Y * 0.9), Fire(1.0), scene.clone()));
        for k in 0..3 {
            let r = |salt| hash01(seed.wrapping_mul(3) + k, salt);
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

    /// Flames on the roof and out of the walls of a house, none of them lit
    /// yet. `at` is where it stands; `big` is its second shape in `farmhouse`
    /// in buildings.py.
    pub fn spawn_house_fire(&self, commands: &mut Commands, at: &Transform, big: bool, house: usize) {
        let scene = View3d;
        let light = HouseFire { house, size: Vec2::ZERO, off: Vec3::ZERO, seat: 5.0, late: 0.0 };
        commands.spawn((Transform::from_translation(at.translation + Vec3::Y * 5.0), Fire(0.0), light, scene.clone()));
        // Half the length and depth of the roof, its eaves and its ridge.
        let (w, d, eave, ridge) = if big { (6.3, 4.5, 2.75, 7.0) } else { (5.0, 4.0, 2.5, 5.9) };
        const FLAMES: u32 = 24;
        for k in 0..FLAMES {
            let r = |salt| hash01(house as u32 * 64 + k, salt);
            // On the slopes, more of them near the ridge; the last few under the eaves.
            let up = if k < 18 { 1.0 - 0.95 * r(220) * r(221).sqrt() } else { -0.25 };
            let across = if k % 2 == 0 { 1.0 } else { -1.0 } * (d + 0.25) * (1.0 - up).min(1.0);
            let along = (2.0 * r(222) - 1.0) * (w - 0.45 * w * up.max(0.0));
            let seat = eave + (ridge - eave) * up;
            let off = at.rotation * Vec3::new(along, 0.0, across);
            let size = Vec2::new(1.1 + 0.7 * r(223), 1.5 + 1.5 * r(224)) * if k < 18 { 1.0 } else { 0.75 };
            commands.spawn((
                Mesh3d(self.mesh.clone()),
                MeshMaterial3d(self.material.clone()),
                puff_tag(0.5, (r(225) * 255.0) as u8, PuffKind::Blaze),
                Transform::from_translation(at.translation + off).with_scale(Vec3::ZERO),
                Flame,
                // It starts at the ridge and eats its way down.
                HouseFire { house, size, off, seat, late: 0.75 * (1.0 - up.max(0.0)) * (0.6 + 0.4 * r(226)) },
                NotShadowCaster,
                scene.clone(),
            ));
        }
    }

    /// Mesh and material of all puffs.
    pub fn puffs(&self) -> (Handle<Mesh>, Handle<SmokeMaterial>) {
        (self.mesh.clone(), self.material.clone())
    }

    /// Another number each time.
    pub fn next_number(&mut self) -> u32 {
        self.count = self.count.wrapping_add(1);
        self.count
    }

    /// A flame for whoever moves and turns it himself; `kind` is one of the two
    /// that burn on.
    pub fn flame(&self, seed: u8, kind: PuffKind) -> impl Bundle {
        (Mesh3d(self.mesh.clone()), MeshMaterial3d(self.material.clone()), puff_tag(0.5, seed, kind), NotShadowCaster, View3d)
    }

    /// The light of a shot, for `move_lamps`.
    pub fn flash(&mut self, at: Vec3) {
        self.flashes.push((at, 0.0));
    }

    pub fn puff(&mut self, commands: &mut Commands, pos: Vec3, kind: PuffKind, drift: Vec3) {
        self.sized_puff(commands, pos, kind, drift, 1.0);
    }

    /// One that is `big` times as large as usual.
    pub fn sized_puff(&mut self, commands: &mut Commands, pos: Vec3, kind: PuffKind, drift: Vec3, big: f32) {
        self.count = self.count.wrapping_add(1);
        let seed = (hash01(self.count, 5) * 256.0) as u8;
        let (life, size) = match kind {
            PuffKind::Smoke => (9.0, (0.40, 3.9)),
            PuffKind::Dust => (2.5, (0.6, 2.3)),
            PuffKind::Splash => (0.60, (0.25, 0.70)),
            PuffKind::Flash => (0.10, (0.45, 0.35)),
            PuffKind::Flame | PuffKind::Blaze => (1.0, (0.5, 0.0)),
            PuffKind::Bank => (26.0, (1.8, 6.0)),
            PuffKind::Ring => (1.5, (0.2, 1.5)),
            PuffKind::Kick => (0.9, (0.12, 0.6)),
            PuffKind::Cloud => (6.5, (1.0, 3.6)),
            PuffKind::Soot => (17.0, (1.6, 7.5)),
            PuffKind::Ember => (2.6, (1.0, 1.6)),
            // As long as water takes to go up and come down again.
            PuffKind::Plume => (1.7 * big.sqrt(), (1.0, 0.0)),
            PuffKind::Spray => (0.95, (0.35, 0.95)),
            PuffKind::Gust => (15.0, (0.7, 4.6)),
            PuffKind::Clods => (0.75, (0.16, 0.42)),
        };
        let size = (size.0 * big, size.1 * big);
        commands.spawn((
            Mesh3d(self.mesh.clone()),
            MeshMaterial3d(self.material.clone()),
            puff_tag(0.0, seed, kind),
            Transform::from_translation(if kind == PuffKind::Plume { pos + Vec3::Y * size.0 } else { pos }).with_scale(Vec3::splat(size.0)),
            Puff { kind, age: 0.0, life, size, seed, drift },
            NotShadowCaster,
            View3d,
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
    cam: Single<&GlobalTransform, With<MainCam>>,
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
            // The shot blows a second one well clear of the barrel.
            if count < MANY / 2 {
                fx.puff(&mut commands, muzzle + ahead * 1.1, PuffKind::Smoke, drift * 1.3 + ahead * 2.2);
                count += 1;
            }
        }
        // What several guns leave behind runs together into a bank of smoke.
        if banks < BANKS && hash01(fx.count.wrapping_add(i as u32), 15) < 0.48 {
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
            if count < MANY {
                let r = |salt| hash01(fx.count, salt) - 0.5;
                let away = Vec3::new(r(11), 0.0, r(12));
                fx.puff(&mut commands, w3(t, pos, 0.3) + away * 2.0, PuffKind::Kick, away * 3.0 + Vec3::Y * 1.6);
                fx.puff(&mut commands, w3(t, pos, 1.0) + away * 3.0, PuffKind::Cloud, away * 2.0 + Vec3::Y * 0.4);
                count += 2;
            }
        }
    }
    let treads = std::mem::take(&mut fx.treads);
    let eye = cam.translation();
    for (tread, at, way) in treads {
        // The further away, the fewer show.
        let near = 1.0 - at.distance(eye) / TREADS;
        if count > MANY * 2 / 3 || hash01(fx.next_number(), 90) > 0.25 + 1.5 * near && tread != Tread::Crash {
            continue;
        }
        count += kick_up(&mut commands, &mut fx, b, t, tread, at, way);
    }
    fx.dust_timer -= time.delta_secs() * clock.speed.min(2.0);
    if fx.dust_timer > 0.0 || clock.paused || count > MANY {
        return;
    }
    fx.dust_timer = 0.25;
    let snowy = b.setup.map.season == Season::Winter;
    let dusty = |at: Vec3| {
        let ground = t.kind_at(t.clamp_inside(Vec2::new(at.x, -at.z)));
        let damp = matches!(ground, TerrainKind::ShallowWater | TerrainKind::DeepWater | TerrainKind::Paddy | TerrainKind::Forest);
        b.setup.weather != Weather::Rain && !snowy && !damp
    };
    for u in b.units.iter().filter(|u| u.alive > 0 && session.unit_visible(u.id)) {
        let mounted = b.defs.defs[u.def].class.is_cavalry();
        // A few men stand for the whole unit; more in water, where all splash.
        let wading = b.terrain.kind_at(u.centroid) == TerrainKind::ShallowWater;
        for k in 0..if mounted { 5 } else { 2 } * if wading { 4 } else { 1 } {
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
            } else if speed > if mounted { 5.0 } else { 2.2 } {
                // It hangs behind them, which may be over the water they came from.
                let (low, high) = (foot + back * 0.8 + Vec3::Y * 0.35, foot + back * 2.2 + Vec3::Y * 0.9);
                if dusty(foot) && dusty(low) {
                    fx.puff(&mut commands, low, PuffKind::Dust, back * 0.4 + Vec3::Y * 0.3);
                }
                if !mounted || k >= 3 {
                    continue;
                }
                // Galloping horses draw a cloud behind them, and throw up turf.
                if dusty(foot) && dusty(high) {
                    fx.puff(&mut commands, high, PuffKind::Cloud, back * 0.6 + Vec3::Y * 0.35);
                }
                // Near the camera the hooves see to that.
                if foot.distance(eye) > TREADS && (snowy && ground != TerrainKind::DeepWater || dusty(foot)) {
                    let kick = if snowy { PuffKind::Clods } else { PuffKind::Kick };
                    fx.puff(&mut commands, foot + back * 0.6 + Vec3::Y * 0.2, kick, back * 1.6 + Vec3::Y * 1.3);
                }
            }
        }
    }
}

/// Earth, dust or water where a hoof pushed off or a horse came down. Returns
/// how many puffs that took.
fn kick_up(commands: &mut Commands, fx: &mut Effects, b: &Battle, t: &Terrain, tread: Tread, at: Vec3, way: Quat) -> usize {
    let (off, crash) = match tread {
        Tread::Hoof(off) => (off, false),
        Tread::Crash => (Vec2::ZERO, true),
    };
    let place = at + way * Vec3::new(off.x, 0.0, -off.y);
    let p = Vec2::new(place.x, -place.z);
    if !t.in_bounds(p) {
        return 0;
    }
    let ground = t.kind_at(p);
    let water = matches!(ground, TerrainKind::ShallowWater | TerrainKind::DeepWater);
    // `spawn_puffs` does the spray of a unit that wades.
    if water && !crash {
        return 0;
    }
    let foot = w3(t, p, 0.0);
    let n = fx.next_number();
    let r = |salt| hash01(n, salt) - 0.5;
    let back = way * Vec3::Z;
    let wide = way * Vec3::X;
    // In winter these are of snow, see `IS_CLODS` in smoke.wesl.
    let wet = water || ground == TerrainKind::Paddy || b.setup.weather == Weather::Rain || b.setup.map.season == Season::Winter;
    let lumps = if water { PuffKind::Spray } else { PuffKind::Clods };
    if crash {
        for k in 0..4 {
            let out = Quat::from_rotation_y((k as f32 + r(91)) * std::f32::consts::FRAC_PI_2) * Vec3::X;
            fx.puff(commands, foot + out * 0.9 + Vec3::Y * 0.2, lumps, out * 1.8 + Vec3::Y * 2.2);
            if !wet {
                fx.puff(commands, foot + out * 1.0 + Vec3::Y * 0.4, PuffKind::Dust, out * 1.6 + Vec3::Y * 0.4);
            }
        }
        return if wet { 4 } else { 8 };
    }
    let up = 2.3 + 1.6 * r(92);
    let drift = back * (1.3 + 1.2 * r(93)) + wide * 0.9 * r(94) + Vec3::Y * up;
    fx.sized_puff(commands, foot + Vec3::Y * 0.08, lumps, drift, 0.85 + 0.5 * r(95));
    // Dry roads smoke under every hoof, grass only now and then.
    let dusty = if ground == TerrainKind::Road { 0.5 } else { -0.18 };
    if wet || r(96) > dusty {
        return 1;
    }
    fx.sized_puff(commands, foot + back * 0.2 + Vec3::Y * 0.15, PuffKind::Dust, back * 0.7 + Vec3::Y * 0.35, 0.62);
    2
}

/// Flames, sparks and black smoke of the houses that burn.
pub fn burn_houses(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    session: Res<BattleSession>,
    blazes: Res<Blazes>,
    mut fx: ResMut<Effects>,
    mut wait: Local<f32>,
    mut parts: Query<(&HouseFire, &mut Transform, Option<&mut Fire>)>,
) {
    let t = &session.land.shape;
    for (part, mut tf, light) in &mut parts {
        let Some(house) = blazes.houses.get(part.house) else { continue };
        let strength = house.flames();
        let size = ((strength - part.late) / 0.25).clamp(0.0, 1.0);
        if let Some(mut light) = light {
            light.0 = 16.0 * strength;
            continue;
        }
        let base = w3(t, house.at, 0.0);
        let seat = if house.fallen() { 0.5 + 0.14 * part.seat } else { part.seat };
        // In the ruin all of them burn, ever lower.
        let size = if house.fallen() { strength * 1.1 } else { size };
        tf.scale = Vec3::new(part.size.x, part.size.y, 1.0) * size;
        // They stand on their lower edge.
        // The roof falls inwards.
        let off = part.off * if house.fallen() { 0.62 } else { 1.0 };
        tf.translation = base + off + Vec3::Y * (seat + part.size.y * size * 0.75);
    }
    if clock.paused {
        return;
    }
    *wait -= time.delta_secs() * clock.speed.min(2.0);
    if *wait > 0.0 {
        return;
    }
    *wait = 0.30;
    let smoking: Vec<House> = blazes.houses.iter().copied().filter(|h| h.burning.is_some()).collect();
    for h in smoking {
        let r = |k: u32| hash01(fx.count, 230 + k);
        let height = if h.fallen() { 1.8 } else { 5.0 };
        let at = w3(t, h.at, height) + Vec3::new(r(0) - 0.5, 0.0, r(1) - 0.5) * 4.0;
        let (dark, sparks) = (r(2) < h.smoke(), r(3) < h.flames());
        if dark {
            fx.puff(&mut commands, at, PuffKind::Soot, Vec3::Y * 2.2);
        }
        if sparks {
            fx.puff(&mut commands, at + Vec3::Y, PuffKind::Ember, Vec3::Y * 3.0);
        }
    }
}

pub fn move_puffs(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    fx: Res<Effects>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut q: Query<(Entity, &mut Puff, &mut Transform, &mut MeshTag), Without<Flame>>,
    mut flames: Query<&mut Transform, With<Flame>>,
) {
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed.min(2.0) };
    let wind = Vec3::new(0.5, 0.25, -0.2);
    let facing = cam.rotation();
    let ahead = cam.forward();
    let upright = Quat::from_rotation_y((-ahead.x).atan2(-ahead.z));
    for (e, mut p, mut tf, mut tag) in &mut q {
        p.age += dt;
        if p.age >= p.life {
            commands.entity(e).despawn();
            continue;
        }
        let f = p.age / p.life;
        // Puffs billow out fast, then hang.
        // Water thrown up stays on its foot.
        let varied = if p.kind == PuffKind::Plume { 1.0 } else { 0.8 + p.seed as f32 / 256.0 * 0.5 };
        tf.scale = Vec3::splat((p.size.0 + f.sqrt() * p.size.1) * varied);
        tf.rotation = match p.kind {
            PuffKind::Ring => Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            PuffKind::Plume => upright,
            _ => facing,
        };
        let blown = match p.kind {
            PuffKind::Smoke | PuffKind::Dust => wind,
            // Cold smoke no longer rises.
            PuffKind::Bank => Vec3::new(0.75, 0.05, -0.30),
            PuffKind::Gust => Vec3::new(0.75, 0.16, -0.30) * f.sqrt(),
            PuffKind::Cloud => Vec3::new(0.6, 0.10, -0.24),
            // Hot smoke climbs, slower as it cools, and leans with the wind.
            PuffKind::Soot => Vec3::new(1.5 * f.sqrt() + 0.3, 2.3 * (1.0 - 0.6 * f), -0.6 * f.sqrt()),
            PuffKind::Ember => Vec3::new(0.8, 2.4, -0.3),
            _ => Vec3::ZERO,
        };
        let blown = match fx.air {
            Some((turn, hard)) => turn * (blown * Vec3::new(hard, 1.0, hard)),
            None => blown,
        };
        // The air soon stops smoke, but not water.
        let slowed = match p.kind {
            PuffKind::Spray | PuffKind::Clods => {
                p.drift.y -= 9.81 * dt;
                1.0
            }
            PuffKind::Gust => (-p.age * 2.6).exp(),
            _ => (-p.age * 1.6).exp(),
        };
        tf.translation += (p.drift * slowed + blown) * dt;
        tag.set_if_neq(puff_tag(f, p.seed, p.kind));
    }
    // Flames stand upright and turn to the camera.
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
    fires: Query<(&Transform, &Fire), Without<Lamp>>,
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
    let hot = fires.iter().filter(|(_, fire)| fire.0 > 0.0).map(|(tf, fire)| (tf.translation, fire.0));
    let mut burning: Vec<(Vec3, f32)> = hot.chain(lanterns.map(|at| (at, 1.0))).collect();
    burning.sort_by(|a, b| a.0.distance_squared(eye).total_cmp(&b.0.distance_squared(eye)));
    for (Lamp(i), mut tf, mut light) in &mut lamps {
        let spot = if *i < LAMPS { burning.get(*i).copied() } else { fx.flashes.iter().rev().nth((i - LAMPS) * 5).copied() };
        // How bright a fire is, or how old a flash.
        let Some((at, much)) = spot else {
            light.intensity = 0.0;
            continue;
        };
        tf.translation = at;
        light.intensity = if *i < LAMPS {
            // Fades with distance, so that no light pops when others come closer.
            let near = 1.0 - ((at.distance(eye) - 60.0) / 60.0).clamp(0.0, 1.0);
            let s = time.elapsed_secs() * 7.0 + at.x;
            light.range = (26.0 * much.max(1.0).sqrt()).min(70.0);
            GLOW * much * near * (0.86 + 0.09 * s.sin() + 0.05 * (s * 2.7).sin())
        } else {
            FLASH * (1.0 - much / 0.12)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smoke_drifts_with_the_wind() {
        for wind in [Vec3::X, Vec3::NEG_X, Vec3::new(0.2, 0.0, -0.55), Vec3::new(-0.3, 0.0, 0.6)] {
            let mut fx = Effects::default();
            fx.set_wind(wind);
            let (turn, _) = fx.air.unwrap();
            let way = turn * USUAL_WIND.normalize();
            assert!(way.dot(wind.normalize()) > 0.999, "{wind} gives {way}");
        }
    }
}
