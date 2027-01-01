//! What a battle leaves on the ground: trampled grass, blood, arrows that
//! stick, hats and weapons that fell.
//!
//! They build up while either view is open. Trampling and blood go into a map
//! with a texel a metre, which the ground and grass shaders read.
use crate::meshes::MeshB;
use crate::nature::palisade_front;
use crate::render3d::w3;
use crate::stage::{hash01, View3d};
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::VisibilityRange;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use sim_core::{Battle, BattleEvent, MissileKind, Terrain, TerrainKind, UnitClass, UnitId, Work};

/// Seconds of battle between two looks at everybody's feet.
const STEP: f32 = 0.4;
/// Seconds between uploads of the map: it is a megabyte or two.
const UPLOAD: f32 = 1.0;
/// Most things lying about; then the oldest go.
const RELICS: usize = 1900;
/// Metres from which they are too small to see.
const REACH: f32 = 110.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Relic {
    Arrow,
    Hat,
    Sword,
    Spear,
    Gun,
    Bow,
    /// The banner a man wore on his back.
    Flag,
    /// Pieces of broken shafts.
    Splinters,
}

#[derive(Resource, Default)]
pub struct Traces {
    size: UVec2,
    /// Two bytes a texel: trampling and blood.
    wear: Vec<u8>,
    image: Handle<Image>,
    dirty: bool,
    since_step: f32,
    since_upload: f32,
    /// Who has bled already.
    fallen: Vec<bool>,
    tick: u64,
    relics: Vec<(Relic, Transform)>,
    /// Relics ever dropped; the next one goes to this, modulo `RELICS`.
    dropped: usize,
    /// Arrows looked at so far, for their random numbers.
    arrows: u32,
    /// Entities of the relics in the scene, and how many of them were spawned.
    shown: Vec<Entity>,
    drawn: usize,
}

impl Traces {
    fn begin(&mut self, b: &Battle, images: &mut Assets<Image>) {
        let t = &b.terrain;
        let size = Vec2::new(t.width(), t.depth()).as_uvec2().max(UVec2::ONE);
        let wear = vec![0; (size.x * size.y * 2) as usize];
        let extent = Extent3d { width: size.x, height: size.y, depth_or_array_layers: 1 };
        let mut image = Image::new(extent, TextureDimension::D2, wear.clone(), TextureFormat::Rg8Unorm, RenderAssetUsages::default());
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        *self = Traces { size, wear, image: images.add(image), fallen: vec![false; b.soldiers.len()], ..default() };
    }

    /// The map for the shaders.
    pub fn image(&mut self, b: &Battle, images: &mut Assets<Image>) -> Handle<Image> {
        if self.is_stale(b) {
            self.begin(b, images);
        }
        self.image.clone()
    }

    /// Whether these are from another battle.
    fn is_stale(&self, b: &Battle) -> bool {
        self.fallen.len() != b.soldiers.len() || b.tick < self.tick || self.wear.is_empty()
    }

    /// The scene is gone; the traces stay.
    pub fn leave_view(&mut self) {
        self.shown.clear();
        self.drawn = 0;
    }

    fn mark(&mut self, p: Vec2, channel: usize, amount: f32) {
        if p.x < 0.0 || p.y < 0.0 || p.x >= self.size.x as f32 || p.y >= self.size.y as f32 {
            return;
        }
        let v = &mut self.wear[((p.y as u32 * self.size.x + p.x as u32) * 2) as usize + channel];
        *v = v.saturating_add(amount as u8);
        self.dirty = true;
    }

    /// Nothing grows any more around `at`: something burnt or came down there.
    /// `much` is out of 255.
    pub(crate) fn scour(&mut self, at: Vec2, radius: f32, much: f32) {
        let n = radius.ceil() as i32;
        for (x, y) in (-n..=n).flat_map(|y| (-n..=n).map(move |x| (x, y))) {
            let off = Vec2::new(x as f32, y as f32);
            let p = at + off;
            let rough = hash01((p.x as i32 * 4099 + p.y as i32) as u32, 89);
            let f = 1.0 - off.length() / radius + 0.35 * (rough - 0.5);
            if f > 0.0 {
                self.mark(p, 0, much * (f * 2.0).min(1.0));
            }
        }
    }

    fn drop_relic(&mut self, relic: Relic, at: Transform) {
        let slot = self.dropped % RELICS;
        if slot < self.relics.len() {
            self.relics[slot] = (relic, at);
        } else {
            self.relics.push((relic, at));
        }
        self.dropped += 1;
    }

    /// The feet of everybody in sight, for `STEP` seconds. A trail behind men whom
    /// the player can't see would give them away.
    fn trample(&mut self, b: &Battle, seen: impl Fn(UnitId) -> bool) {
        for (i, s) in b.soldiers.iter().enumerate() {
            let speed = s.vel.length();
            if !s.alive() || (speed < 0.3 && s.target.is_none()) || !seen(s.unit) {
                continue;
            }
            let hoofed = b.defs.defs[b.units[s.unit as usize].def].class.is_cavalry();
            let weight = 1.8 + speed.min(4.0) * 0.7 + if hoofed { 3.0 } else { 0.0 };
            // Feet land around where he is.
            let r = |salt| hash01(i as u32 ^ (b.tick as u32) << 8, salt) - 0.5;
            let p = s.pos + Vec2::new(r(80), r(81)) * 1.5;
            self.mark(p, 0, weight);
        }
    }

    /// Blood where men fell, and now and then what they held or wore.
    fn bleed(&mut self, b: &Battle, t: &Terrain) {
        for (i, s) in b.soldiers.iter().enumerate() {
            if self.fallen[i] || s.state != sim_core::SoldierState::Dead {
                continue;
            }
            self.fallen[i] = true;
            let id = i as u32;
            let lies = s.pos + s.thrown;
            let middle = lies + Vec2::from_angle(hash01(id, 82) * 6.3) * 0.5;
            for y in -2..=2 {
                for x in -2..=2 {
                    let off = Vec2::new(x as f32, y as f32);
                    let f = 1.0 - off.length() / 2.3;
                    if f > 0.0 {
                        self.mark(middle + off, 1, f * (75.0 + 60.0 * hash01(id, 83)));
                    }
                }
            }
            if matches!(b.terrain.kind_at(lies), TerrainKind::DeepWater | TerrainKind::ShallowWater) {
                continue;
            }
            let relic = match hash01(id, 84) {
                r if r < 0.17 => Relic::Hat,
                r if r < 0.25 => Relic::Sword,
                r if r < 0.33 => Relic::Flag,
                r if r < 0.39 => Relic::Splinters,
                // What he fought with.
                r if r < 0.66 => {
                    let def = &b.defs.defs[b.units[s.unit as usize].def];
                    match def.missile.as_ref().map(|m| m.kind) {
                        Some(MissileKind::Bullet) => Relic::Gun,
                        Some(MissileKind::Arrow) => Relic::Bow,
                        None if def.class == UnitClass::SwordInfantry => Relic::Sword,
                        None => Relic::Spear,
                    }
                }
                _ => continue,
            };
            let at = lies + Vec2::from_angle(hash01(id, 85) * 6.3) * (1.0 + hash01(id, 86));
            let slope = t.gradient_at(at);
            let lie = Quat::from_rotation_arc(Vec3::Y, Vec3::new(-slope.x, 1.0, slope.y).normalize());
            let turn = Quat::from_rotation_y(hash01(id, 87) * std::f32::consts::TAU);
            let tilt =
                if relic == Relic::Hat { Quat::from_rotation_x(0.12 + 2.9 * (hash01(id, 88) > 0.6) as u32 as f32) } else { Quat::IDENTITY };
            let lift = if relic == Relic::Hat { 0.10 } else { 0.035 };
            self.drop_relic(relic, Transform::from_translation(w3(t, at, lift)).with_rotation(lie * turn * tilt));
        }
    }

    /// How trodden the ground is between two points, 0..255.
    pub fn worn(&self, from: Vec2, to: Vec2) -> u8 {
        let at = |k: i32| from.lerp(to, k as f32 / 8.0);
        (0..=8).map(|k| self.trodden(at(k))).max().unwrap_or(0)
    }

    fn trodden(&self, p: Vec2) -> u8 {
        if p.x < 0.0 || p.y < 0.0 || p.x >= self.size.x as f32 || p.y >= self.size.y as f32 {
            return 0;
        }
        self.wear[((p.y as u32 * self.size.x + p.x as u32) * 2) as usize]
    }

    /// An arrow in the stakes of a palisade, which stopped it.
    fn stick_in_stakes(&mut self, t: &Terrain, pos: Vec2) {
        self.arrows += 1;
        let id = self.arrows;
        let r = |salt| hash01(id, salt);
        let (cx, cy) = ((pos.x / t.cell) as usize, (pos.y / t.cell) as usize);
        let front = palisade_front(t, cx, cy);
        let height = 0.45 + 1.1 * r(94);
        // The stakes lean forwards.
        let at = t.cell_center(cx, cy) + front.perp() * 3.7 * (r(95) - 0.5) + front * (0.34 + 0.09 * height);
        let flight = Vec3::new(-front.x + 0.3 * (r(96) - 0.5), -0.35 * r(97), front.y);
        self.drop_relic(Relic::Arrow, Transform::from_translation(w3(t, at, height)).looking_to(flight, Vec3::Y));
    }

    /// The simulation reports about one in twenty arrows that hit the ground.
    fn stick(&mut self, t: &Terrain, pos: Vec2) {
        for _ in 0..4 {
            self.arrows += 1;
            let id = self.arrows;
            let r = |salt| hash01(id, salt);
            let at = pos + Vec2::from_angle(r(90) * 6.3) * 6.0 * r(91).sqrt();
            if !t.in_bounds(at) || matches!(t.kind_at(at), TerrainKind::DeepWater | TerrainKind::ShallowWater) {
                continue;
            }
            let rot = Quat::from_rotation_y(r(92) * std::f32::consts::TAU) * Quat::from_rotation_x(-0.75 - 0.6 * r(93));
            self.drop_relic(Relic::Arrow, Transform::from_translation(w3(t, at, 0.26)).with_rotation(rot));
        }
    }
}

/// Runs in both views.
pub fn gather(
    session: Res<BattleSession>,
    clock: Res<SimClock>,
    time: Res<Time>,
    mut traces: ResMut<Traces>,
    mut images: ResMut<Assets<Image>>,
) {
    let b = &session.battle;
    if traces.is_stale(b) {
        traces.begin(b, &mut images);
    }
    traces.tick = b.tick;
    for e in &session.frame_events {
        if let BattleEvent::Impact { pos, kind: MissileKind::Arrow } = e {
            let t = &session.land.shape;
            if t.in_bounds(*pos) && t.work_at(*pos) == Work::Palisade {
                traces.stick_in_stakes(t, *pos);
            } else {
                traces.stick(t, *pos);
            }
        }
    }
    let dt = time.delta_secs();
    if !clock.paused {
        traces.since_step += dt * clock.speed;
    }
    traces.since_upload += dt;
    if traces.since_step > STEP {
        traces.since_step = 0.0;
        traces.trample(b, |u| session.unit_visible(u));
        traces.bleed(b, &session.land.shape);
    }
    if traces.dirty && traces.since_upload > UPLOAD {
        (traces.dirty, traces.since_upload) = (false, 0.0);
        if let Some(mut image) = images.get_mut(&traces.image) {
            image.data.as_mut().unwrap().copy_from_slice(&traces.wear);
        }
    }
}

#[derive(Resource)]
pub struct RelicAssets {
    meshes: [Handle<Mesh>; 8],
    material: Handle<StandardMaterial>,
}

impl FromWorld for RelicAssets {
    fn from_world(world: &mut World) -> Self {
        let mut meshes = world.resource_mut::<Assets<Mesh>>();
        let meshes = [arrow_mesh(), hat_mesh(), sword_mesh(), spear_mesh(), gun_mesh(), bow_mesh(), flag_mesh(), splinters_mesh()]
            .map(|m| meshes.add(m));
        let material = world.resource_mut::<Assets<StandardMaterial>>().add(relic_material());
        RelicAssets { meshes, material }
    }
}

/// Coloured by its vertices, visible from both sides.
pub fn relic_material() -> StandardMaterial {
    StandardMaterial { perceptual_roughness: 0.7, reflectance: 0.3, cull_mode: None, double_sided: true, ..default() }
}

/// Puts new relics into the scene.
pub fn show(mut commands: Commands, mut traces: ResMut<Traces>, assets: Res<RelicAssets>) {
    let look = |(relic, at): (Relic, Transform)| (Mesh3d(assets.meshes[relic as usize].clone()), at);
    // Those that took the place of others.
    for n in traces.drawn.max(traces.dropped.saturating_sub(RELICS))..traces.dropped {
        if let Some(&e) = traces.shown.get(n % RELICS) {
            commands.entity(e).insert(look(traces.relics[n % RELICS]));
        }
    }
    for slot in traces.shown.len()..traces.relics.len() {
        let e = commands
            .spawn((
                look(traces.relics[slot]),
                MeshMaterial3d(assets.material.clone()),
                VisibilityRange::abrupt(0.0, REACH),
                NotShadowCaster,
                View3d,
                DespawnOnExit(AppState::Battle),
            ))
            .id();
        traces.shown.push(e);
    }
    traces.drawn = traces.dropped;
}

const SHAFT: [f32; 3] = [0.62, 0.50, 0.33];
const STEEL: [f32; 3] = [0.60, 0.62, 0.64];
const FEATHER: [f32; 3] = [0.88, 0.85, 0.78];
const LACQUER: [f32; 3] = [0.10, 0.075, 0.07];

/// An arrow along -z, 0.95 m long, around its middle.
pub fn arrow_mesh() -> Mesh {
    let mut m = MeshB::default();
    m.add_box(Vec3::ZERO, Vec3::new(0.009, 0.009, 0.44), Quat::IDENTITY, SHAFT);
    m.add_box(Vec3::new(0.0, 0.0, -0.475), Vec3::new(0.019, 0.004, 0.045), Quat::IDENTITY, STEEL);
    for k in 0..3 {
        let turn = Quat::from_rotation_z(k as f32 * std::f32::consts::TAU / 3.0);
        m.add_box(turn * Vec3::Y * 0.024 + Vec3::Z * 0.35, Vec3::new(0.002, 0.022, 0.075), turn, FEATHER);
    }
    m.build()
}

fn hat_mesh() -> Mesh {
    let mut m = MeshB::default();
    m.add_cone(Vec3::Y * -0.08, 0.22, 0.17, 12, LACQUER);
    m.build()
}

/// Lies on its side along z.
fn sword_mesh() -> Mesh {
    let mut m = MeshB::default();
    let flat = |z: f32, turn: f32| (Vec3::new(0.018 * (z * 2.0).powi(2), 0.0, z), Quat::from_rotation_y(turn));
    for (z, turn) in [(-0.10, 0.02), (-0.30, 0.05), (-0.50, 0.09)] {
        let (c, r) = flat(z, -turn);
        m.add_box(c, Vec3::new(0.014, 0.004, 0.105), r, STEEL);
    }
    m.add_box(Vec3::Z * 0.01, Vec3::new(0.038, 0.032, 0.006), Quat::IDENTITY, [0.35, 0.27, 0.12]);
    m.add_box(Vec3::Z * 0.14, Vec3::new(0.016, 0.012, 0.125), Quat::IDENTITY, LACQUER);
    m.build()
}

/// The front half of a broken spear.
fn spear_mesh() -> Mesh {
    let mut m = MeshB::default();
    m.add_box(Vec3::ZERO, Vec3::new(0.016, 0.016, 0.95), Quat::IDENTITY, [0.30, 0.175, 0.11]);
    m.add_box(Vec3::Z * -1.08, Vec3::new(0.022, 0.006, 0.14), Quat::IDENTITY, STEEL);
    m.build()
}

/// A matchlock on its side, the muzzle towards -z.
fn gun_mesh() -> Mesh {
    let mut m = MeshB::default();
    let wood = [0.20, 0.10, 0.055];
    m.add_box(Vec3::new(0.0, 0.0, 0.05), Vec3::new(0.020, 0.018, 0.42), Quat::IDENTITY, wood);
    m.add_box(Vec3::new(0.018, 0.0, 0.52), Vec3::new(0.034, 0.018, 0.12), Quat::from_rotation_y(-0.16), wood);
    m.add_box(Vec3::new(-0.026, 0.004, -0.10), Vec3::new(0.012, 0.012, 0.56), Quat::IDENTITY, [0.12, 0.12, 0.13]);
    m.add_box(Vec3::new(-0.012, 0.022, 0.30), Vec3::new(0.022, 0.006, 0.06), Quat::IDENTITY, [0.45, 0.34, 0.13]);
    m.build()
}

/// A longbow on its side, with its string broken.
fn bow_mesh() -> Mesh {
    let mut m = MeshB::default();
    let at = |k: i32| {
        let s = k as f32 / 6.0;
        Vec3::new(0.26 * (1.0 - s * s) - if s.abs() > 0.8 { -0.03 } else { 0.0 }, 0.0, s * 1.08)
    };
    for k in -6..6 {
        let (a, b) = (at(k), at(k + 1));
        let turn = Quat::from_rotation_arc(Vec3::Z, (b - a).normalize());
        m.add_box((a + b) * 0.5, Vec3::new(0.012, 0.009, a.distance(b) * 0.52), turn, if k.rem_euclid(3) == 0 { SHAFT } else { LACQUER });
    }
    m.add_box(Vec3::new(0.09, -0.01, -0.62), Vec3::new(0.002, 0.002, 0.46), Quat::from_rotation_y(0.22), FEATHER);
    m.build()
}

/// A small banner on its pole, crumpled and trodden on.
fn flag_mesh() -> Mesh {
    let mut m = MeshB::default();
    m.add_box(Vec3::ZERO, Vec3::new(0.011, 0.011, 0.72), Quat::IDENTITY, SHAFT);
    for k in 0..7 {
        let up = [0.0, 0.05, 0.015, 0.07, 0.03, 0.055, 0.0][k];
        let tilt = Quat::from_rotation_x([0.5, -0.5, 0.6, -0.4, 0.3, -0.6, 0.4][k]);
        let color = if k == 2 || k == 3 { [0.16, 0.12, 0.11] } else { [0.62, 0.57, 0.47] };
        m.add_box(Vec3::new(0.17 + 0.01 * k as f32, up, -0.62 + 0.125 * k as f32), Vec3::new(0.155, 0.003, 0.068), tilt, color);
    }
    m.build()
}

fn splinters_mesh() -> Mesh {
    let mut m = MeshB::default();
    for (x, z, turn, half) in [(-0.35, 0.10, 0.4, 0.42), (0.20, -0.25, 1.9, 0.27), (0.42, 0.38, -0.7, 0.16), (-0.05, 0.55, 1.2, 0.09)] {
        m.add_box(Vec3::new(x, 0.0, z), Vec3::new(0.016, 0.014, half), Quat::from_rotation_y(turn), [0.34, 0.21, 0.13]);
    }
    m.build()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::mapgen::MapDef;
    use sim_core::{ArmySetup, BattleSetup, DefLibrary, TimeOfDay, Weather};

    #[test]
    fn hidden_men_leave_no_trail() {
        let army = || ArmySetup { name: "Test".into(), color: [1.0; 3], units: vec!["yari_ashigaru".into()], no_general: true };
        let setup = BattleSetup {
            map: MapDef::test_field(),
            armies: [army(), army()],
            seed: 1,
            weather: Weather::Clear,
            time_of_day: TimeOfDay::Day,
            time_limit_s: 0.0,
            attacker: None,
        };
        let mut b = Battle::new(setup, DefLibrary::builtin());
        b.soldiers.iter_mut().for_each(|s| s.vel = Vec2::X);
        let mut traces = Traces::default();
        traces.begin(&b, &mut Assets::default());
        traces.trample(&b, |_| false);
        assert!(!traces.dirty);
        traces.trample(&b, |_| true);
        assert!(traces.dirty);
    }

    #[test]
    fn old_relics_make_room_for_new_ones() {
        let mut traces = Traces::default();
        for n in 0..RELICS + 10 {
            traces.drop_relic(Relic::Arrow, Transform::from_xyz(n as f32, 0.0, 0.0));
        }
        assert_eq!(traces.relics.len(), RELICS);
        assert_eq!(traces.relics[3].1.translation.x, (RELICS + 3) as f32);
    }

    #[test]
    fn marks_stay_on_the_map_and_saturate() {
        let mut traces = Traces { size: UVec2::new(4, 3), wear: vec![0; 24], ..default() };
        for p in [Vec2::new(-0.5, 1.0), Vec2::new(4.0, 1.0), Vec2::new(1.0, 3.2)] {
            traces.mark(p, 0, 50.0);
        }
        assert!(!traces.dirty && traces.wear.iter().all(|&v| v == 0));
        for _ in 0..9 {
            traces.mark(Vec2::new(3.9, 2.9), 1, 50.0);
        }
        assert_eq!(traces.wear[23], 255);
        traces.mark(Vec2::new(1.5, 1.5), 0, 40.0);
        assert_eq!(traces.worn(Vec2::new(-3.0, 1.5), Vec2::new(3.5, 1.5)), 40, "somebody walked across");
        assert_eq!(traces.worn(Vec2::new(0.5, 0.5), Vec2::new(3.5, 0.5)), 0);
    }
}
