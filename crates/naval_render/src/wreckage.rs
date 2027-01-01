//! What hits do to a ship: holes in her sides, planks and shields that fly off
//! and float, and the mast that goes over the side. The battle only knows how
//! much hull is left; none of this changes it.
use crate::foam::Foam;
use crate::scene::Scene;
use crate::ship_model::{Look, ShipMaterial, ShipModels, STANDARD};
use crate::ships::{hurt, standard_size, Afloat, Decks, STANDARD_HIGH};
use crate::stains::drift;
use crate::world;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_core::camera::MainCam;
use game_core::session::SimClock;
use game_render::effects::Effects;
use game_render::smoke::PuffKind;
use game_render::stage::{dyed, hash01, View3d};
use naval_core::{DeckPlan, Fate, NavalBattle, NavalEvent, ShipId, ShotKind};
use naval_session::NavalSession;
use std::f32::consts::{FRAC_PI_2, TAU};

const GRAVITY: f32 = 9.81;

/// Most loose pieces at once.
const PIECES: usize = 320;
/// Seconds that they float.
const AFLOAT_S: f32 = 150.0;
/// Most holes a ship shows.
const HOLES: usize = 8;

#[derive(Clone, Copy)]
enum Piece {
    Plank,
    Splinter,
    Shield,
    /// A plank that burnt through.
    Charred,
    Oar,
    Cask,
    /// Of this side, on a ship with this heading.
    Banner(u8, Quat),
}

/// The damage at which a ship's mast and flags go, as in ships.py.
const MAST_GOES: f32 = 0.72;
const FLAGS_GO: f32 = 0.85;

/// A hole in a ship's side.
struct Hole {
    ship: ShipId,
    /// In the axes of her model.
    at: Vec3,
    /// Half as wide and high.
    size: Vec2,
}

#[derive(Resource, Default)]
pub struct Wreckage {
    /// They outlast the 3D view, as the ships do.
    holes: Vec<Hole>,
    /// How many of them are in the scene.
    cut: usize,
    /// What this frame's hits tear loose: where, how fast, and what.
    torn: Vec<(Vec3, Vec3, Piece)>,
    /// How hurt each ship looked in the last frame, in the steps of `Look::tag`.
    steps: Vec<Option<u32>>,
    count: u32,
    pieces: [Handle<Mesh>; 7],
    woods: [Handle<StandardMaterial>; 4],
    cloth: Handle<StandardMaterial>,
    pane: Handle<Mesh>,
    gaps: [Handle<StandardMaterial>; 3],
}

impl Wreckage {
    pub fn begin(&mut self) {
        *self = Wreckage::default();
    }

    pub fn load(
        &mut self,
        b: &NavalBattle,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        images: &mut Assets<Image>,
    ) {
        // Somewhat larger than life, to be seen from where the player looks on.
        let sizes = [Vec3::new(1.7, 0.08, 0.26), Vec3::new(0.8, 0.06, 0.08), Vec3::new(0.85, 0.05, 0.95)];
        let [plank, splinter, shield] = sizes.map(|s| meshes.add(Cuboid::from_size(s)));
        let [ours, theirs] = [0, 1].map(|side: usize| meshes.add(banner(dyed(b.setup.fleets[side].color))));
        // Lies along X, as all of them.
        let cask = meshes.add(Cylinder::new(0.34, 0.95).mesh().resolution(10).build().rotated_by(Quat::from_rotation_z(FRAC_PI_2)));
        self.pieces = [plank, splinter, shield, ours, theirs, meshes.add(oar()), cask];
        // Old planks, wood where it broke, shields, and charcoal.
        self.woods = [(0.23, 0.15, 0.09), (0.55, 0.40, 0.24), (0.34, 0.25, 0.16), (0.05, 0.045, 0.04)].map(|(r, g, b)| {
            materials.add(StandardMaterial { base_color: Color::srgb(r, g, b), perceptual_roughness: 0.9, reflectance: 0.2, ..default() })
        });
        self.cloth = materials.add(StandardMaterial {
            perceptual_roughness: 0.95,
            reflectance: 0.1,
            double_sided: true,
            cull_mode: None,
            ..default()
        });
        self.pane = meshes.add(Rectangle::new(2.0, 2.0));
        self.gaps = [0, 1, 2].map(|k| {
            materials.add(StandardMaterial {
                base_color_texture: Some(images.add(gap(k))),
                alpha_mode: AlphaMode::Mask(0.5),
                perceptual_roughness: 0.95,
                reflectance: 0.1,
                double_sided: true,
                cull_mode: None,
                ..default()
            })
        });
        (self.cut, self.steps) = (0, Vec::new());
    }

    fn roll(&mut self) -> f32 {
        self.count = self.count.wrapping_add(1);
        hash01(self.count, 301)
    }

    /// Tears `n` pieces loose at a place, thrown along `way`.
    fn tear(&mut self, n: u32, at: Vec3, way: Vec3, what: Piece) {
        for _ in 0..n {
            let r = Vec3::from_array(std::array::from_fn(|_| self.roll() - 0.5));
            let speed = way * (0.5 + self.roll()) + r * Vec3::new(5.0, 4.0, 5.0);
            self.torn.push((at + r * 0.9, speed, what));
        }
    }

    fn pierce(&mut self, b: &NavalBattle, ship: ShipId, at: Vec2, up: f32, wide: f32) {
        let much = 0.85 + 0.3 * self.roll();
        let Some((at, size)) = opening(b.deck_of(ship), at, up, wide * much) else { return };
        let others = self.holes.iter().filter(|h| h.ship == ship);
        if others.clone().count() < HOLES && others.clone().all(|h| h.at.distance(at) > 1.3) {
            self.holes.push(Hole { ship, at, size });
        }
    }
}

/// An oar: a shaft along X, and its blade.
fn oar() -> Mesh {
    let mut mesh = Cuboid::new(4.6, 0.08, 0.08).mesh().build();
    let blade = Cuboid::new(1.3, 0.05, 0.24).mesh().build().translated_by(Vec3::X * 2.6);
    mesh.merge(&blade).expect("both are cuboids");
    mesh
}

/// A flag on its pole as it falls: X along the pole, Y through the cloth.
fn banner(dye: [f32; 3]) -> Mesh {
    const PARTS: usize = 12;
    const LONG: f32 = 2.9;
    const WIDE: f32 = 0.62;
    // Darker than the clan's colour, as on the ships, whose cloth is woven.
    let dye = (Color::srgb(dye[0], dye[1], dye[2]).to_linear() * 0.5).with_alpha(1.0).to_f32_array();
    let (mut at, mut normal, mut color, mut index) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut strip = |a: Vec3, b: Vec3, across: Vec3, paint: [f32; 4]| {
        let n = across.cross(b - a).normalize().to_array();
        let first = at.len() as u32;
        at.extend([a, a + across, b, b + across].map(|p| p.to_array()));
        normal.extend([n; 4]);
        color.extend([paint; 4]);
        index.extend([0, 1, 2, 2, 1, 3].map(|k| first + k));
    };
    // The cloth hangs in folds, with two pale bands as on the ships.
    let fold = |x: f32| 0.045 * (x * 4.2).sin();
    for k in 0..PARTS {
        let [a, b] = [k, k + 1].map(|k| LONG * (k as f32 / PARTS as f32 - 0.5));
        let paint = if k == 3 || k == 5 { [0.42, 0.40, 0.35, 1.0] } else { dye };
        strip(Vec3::new(a, fold(a), 0.0), Vec3::new(b, fold(b), 0.0), Vec3::Z * WIDE, paint);
    }
    let wood = [0.05, 0.035, 0.022, 1.0];
    for across in [Vec3::Y, Vec3::Z] {
        let from = -across * 0.03;
        strip(from - Vec3::X * (LONG * 0.5 + 0.7), from + Vec3::X * LONG * 0.5, across * 0.06, wood);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normal)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, color)
        .with_inserted_indices(Indices::U32(index))
}

/// Where a hit at a place on the ship (starboard, ahead) opens her side, in the
/// axes of her model, and half the size of the hole. Only the boxes over the
/// hulls of the larger ships are flat enough; see `gallery` in ships.py.
fn opening(deck: &DeckPlan, at: Vec2, up: f32, wide: f32) -> Option<(Vec3, Vec2)> {
    if deck.deck < 1.0 {
        return None;
    }
    let large = deck.deck > 4.0;
    let (low, high) = (if large { 1.7 } else { 1.35 }, deck.deck - 0.16);
    let half = Vec2::new(wide, wide * 0.72).min(Vec2::splat((high - low) * 0.5 - 0.04));
    let up = if large {
        // Above or below the beam along her side.
        if up > 3.25 {
            3.25 + 0.14 + half.y
        } else {
            3.25 - 0.14 - half.y
        }
    } else {
        (low + high) * 0.5
    };
    let half = Vec2::new(wide, half.y.min(if large { 0.66 } else { f32::MAX }));
    let ends = (deck.stern + 2.2 + wide, deck.bow - 2.2 - wide);
    let side = if at.x < 0.0 { -1.0 } else { 1.0 };
    Some((Vec3::new(side * (deck.beam * 0.5 + 0.035), up, -at.y.clamp(ends.0, ends.1)), half))
}

/// A picture of a hole in upright boards: each is torn off somewhere else, and
/// shows fresh wood where it broke.
fn gap(look: u32) -> Image {
    const W: usize = 128;
    const H: usize = 96;
    const BOARDS: usize = 6;
    let mut data = Vec::with_capacity(W * H * 4);
    for y in 0..H {
        for x in 0..W {
            let board = x * BOARDS / W;
            let id = look * 64 + board as u32;
            // How far the hole reaches along this board, up and down.
            let column = (board as f32 + 0.5) / BOARDS as f32 * 2.0 - 1.0;
            let fibre = hash01(x as u32 / 2 + look * 977, 310) * 0.16 + hash01(x as u32 / 5 + look * 313, 311) * 0.12;
            let v = (y as f32 + 0.5) / H as f32 * 2.0 - 1.0;
            let end = (1.0 - column * column * 0.75).sqrt() * (0.50 + 0.36 * hash01(id, if v < 0.0 { 312 } else { 313 }));
            // Positive inside.
            let deep = end - v.abs();
            let grain = 0.8 + 0.4 * hash01((x / 2) as u32 * 131 + y as u32 / 9, 314);
            let (color, alpha) = if deep > 0.02 + fibre * 0.6 {
                // The dark between decks, with a rail in it here and there.
                let rail = (v - (hash01(look, 315) - 0.5) * 0.6).abs() < 0.08;
                (if rail { Vec3::new(0.10, 0.07, 0.045) } else { Vec3::splat(0.018) }, 1.0)
            } else if deep > -fibre * 0.8 && (x * BOARDS) % W >= BOARDS {
                (Vec3::new(0.52, 0.41, 0.28) * grain * (0.62 + fibre), 1.0)
            } else {
                (Vec3::new(0.2, 0.14, 0.08), 0.0)
            };
            data.extend(color.extend(alpha).to_array().map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
        }
    }
    let size = Extent3d { width: W as u32, height: H as u32, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba8UnormSrgb, RenderAssetUsages::RENDER_WORLD)
}

/// Reads the battle's events, in 2D as well.
pub fn note(session: Res<NavalSession>, mut wreck: ResMut<Wreckage>) {
    let b = &session.battle;
    wreck.torn.clear();
    for e in &session.frame_events {
        match *e {
            NavalEvent::HullHit { ship, pos, kind: ShotKind::Ball } => {
                let s = &b.ships[ship as usize];
                let local = s.to_local(pos.truncate());
                wreck.pierce(b, ship, local, pos.z, 0.80);
                let out = (pos.truncate() - s.to_world(Vec2::new(0.0, local.y))).normalize_or(s.facing);
                let (at, way) = (world(pos.truncate(), pos.z), world(out, 0.0) * 4.0 + Vec3::Y * 4.0);
                wreck.tear(4, at, way, Piece::Plank);
                wreck.tear(6, at, way * 1.3, Piece::Splinter);
            }
            NavalEvent::Explosion { pos } => {
                wreck.tear(4, world(pos.truncate(), pos.z + 0.3), Vec3::Y * 6.0, Piece::Splinter);
            }
            NavalEvent::Rammed { by, ship, force } => {
                let (a, c) = (&b.ships[by as usize], &b.ships[ship as usize]);
                let bow = a.pos + a.facing * b.deck_of(by).length * 0.5;
                let local = c.to_local(bow);
                // Broadside on, not bow to bow or along her side.
                if force > 2.0 && a.facing.dot(c.facing).abs() < 0.8 {
                    wreck.pierce(b, ship, local, 2.0, 0.95);
                }
                let at = world(bow.lerp(c.pos, 0.1), 1.8);
                let n = (1.0 + force).min(9.0) as u32;
                wreck.tear(n, at, Vec3::Y * 4.5, Piece::Plank);
                wreck.tear(n, at, Vec3::Y * 5.5, Piece::Splinter);
                wreck.tear(n / 3, at, Vec3::Y * 3.0, Piece::Oar);
            }
            NavalEvent::Sinking { ship } => {
                let s = &b.ships[ship as usize];
                let deck = b.deck_of(ship);
                let large = deck.deck > 1.0;
                let n = if large { 20 } else { 9 };
                for k in 0..n {
                    let along = deck.stern + (deck.bow - deck.stern) * k as f32 / (n - 1) as f32;
                    let at = world(s.to_world(Vec2::new(0.0, along)), deck.deck + 0.5);
                    let what = match k % 5 {
                        1 | 3 => Piece::Oar,
                        2 if large => Piece::Cask,
                        _ if s.fire > 0.3 => Piece::Charred,
                        _ => Piece::Plank,
                    };
                    wreck.tear(1, at, Vec3::Y * 2.5, what);
                }
            }
            _ => {}
        }
    }
}

/// A hole in the scene, a child of its ship.
#[derive(Component)]
pub struct Gap(ShipId);

/// Puts new holes, and in a new scene the old ones too, on their ships.
pub fn cut(
    mut commands: Commands,
    session: Res<NavalSession>,
    mut wreck: ResMut<Wreckage>,
    ships: Query<(Entity, &Afloat)>,
    mut gaps: Query<(&Gap, &mut Visibility)>,
) {
    for (n, hole) in wreck.holes.iter().enumerate().skip(wreck.cut) {
        let Some((ship, _)) = ships.iter().find(|(_, a)| a.ship == hole.ship) else { continue };
        let n = n as u32;
        let flip = if hash01(n, 320) < 0.5 { -1.0 } else { 1.0 };
        let turn = Quat::from_rotation_y(FRAC_PI_2.copysign(hole.at.x));
        let pane = commands
            .spawn((
                Mesh3d(wreck.pane.clone()),
                MeshMaterial3d(wreck.gaps[(hash01(n, 321) * 2.99) as usize].clone()),
                Transform { translation: hole.at, rotation: turn, scale: Vec3::new(hole.size.x * flip, hole.size.y, 1.0) },
                NotShadowCaster,
                Gap(hole.ship),
            ))
            .id();
        commands.entity(ship).add_child(pane);
    }
    wreck.cut = wreck.holes.len();
    // Only planks are left of a ship that went down.
    for (Gap(ship), mut vis) in &mut gaps {
        let gone = session.battle.ships[*ship as usize].fate == Fate::Sunk;
        vis.set_if_neq(if gone { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// How high the sea stands at a place in the scene, or the land.
pub fn level(scene: &Scene, at: Vec3, time: f32) -> f32 {
    let p = Vec2::new(at.x, -at.z);
    let ground = scene.relief.as_ref().map_or(-20.0, |r| r.height(p));
    scene.waves.as_ref().map_or(0.0, |w| w.height(p, -ground, time)).max(ground)
}

/// A plank or a shield on its way, or afloat.
#[derive(Component)]
pub struct Loose {
    speed: Vec3,
    /// Large enough to throw up water.
    heavy: bool,
    /// Axis and speed of its tumbling.
    spin: Vec3,
    /// Seconds in the water.
    wet: Option<f32>,
    life: f32,
}

pub fn fly(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    (session, scene, decks): (Res<NavalSession>, Res<Scene>, Res<Decks>),
    mut wreck: ResMut<Wreckage>,
    (mut fx, mut foam): (ResMut<Effects>, ResMut<Foam>),
    cam: Single<&GlobalTransform, With<MainCam>>,
    mut q: Query<(Entity, &mut Loose, &mut Transform)>,
) {
    // Battles the player can't see throw up nothing.
    let seen = |at: Vec3| {
        let near = |i: usize| decks.shown[i] && decks.at[i].translation.xz().distance_squared(at.xz()) < 900.0;
        !session.fog_of_war || (0..decks.at.len()).any(near)
    };
    let mut torn = std::mem::take(&mut wreck.torn);
    torn.retain(|(at, ..)| seen(*at));
    // If there are too many, those farthest from the player go.
    let eye = cam.translation();
    let mut reach = f32::INFINITY;
    if !torn.is_empty() {
        let there = q.iter().map(|(_, _, tf)| tf.translation);
        let mut far: Vec<f32> = there.chain(torn.iter().map(|t| t.0)).map(|at| at.distance_squared(eye)).collect();
        if far.len() > PIECES {
            reach = *far.select_nth_unstable_by(PIECES, f32::total_cmp).1;
        }
    }
    torn.retain(|(at, ..)| at.distance_squared(eye) < reach);
    for (at, speed, what) in torn {
        let r: [f32; 7] = std::array::from_fn(|_| wreck.roll());
        let wood = wreck.woods[(r[0] < 0.45) as usize].clone();
        let (piece, paint) = match what {
            Piece::Plank => (0, wood),
            Piece::Splinter => (1, wood),
            Piece::Shield => (2, wreck.woods[2].clone()),
            Piece::Charred => (0, wreck.woods[3].clone()),
            Piece::Oar => (5, wreck.woods[2].clone()),
            Piece::Cask => (6, wood),
            Piece::Banner(side, _) => (3 + side as usize, wreck.cloth.clone()),
        };
        let mut turn = Quat::from_euler(EulerRot::YXZ, r[1] * TAU, r[2] * TAU, 0.0);
        let mut size = Vec3::new(0.6 + 0.7 * r[3], 1.0, 0.8 + 0.4 * r[4]);
        let mut spin = (Vec3::new(r[4], r[5], r[6]) - 0.5) * 14.0;
        if let Piece::Banner(_, ship) = what {
            // It stands upright yet, and topples outwards.
            turn = ship * Quat::from_rotation_z(FRAC_PI_2);
            size = Vec3::ONE;
            spin = Vec3::Y.cross(speed).normalize_or_zero() * (1.2 + r[4]);
        }
        if matches!(what, Piece::Oar | Piece::Cask) {
            size = Vec3::splat(0.85 + 0.3 * r[3]);
        }
        commands.spawn((
            Mesh3d(wreck.pieces[piece].clone()),
            MeshMaterial3d(paint),
            Transform { translation: at, rotation: turn, scale: size },
            Loose { speed, heavy: !matches!(what, Piece::Splinter) && r[6] < 0.5, spin, wet: None, life: AFLOAT_S * (0.6 + 0.8 * r[5]) },
            NotShadowCaster,
            View3d,
        ));
    }
    if reach.is_finite() {
        for (e, _, tf) in &q {
            if tf.translation.distance_squared(eye) >= reach {
                commands.entity(e).try_despawn();
            }
        }
    }
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    if dt == 0.0 {
        return;
    }
    let now = time.elapsed_secs_wrapped();
    for (e, mut l, mut tf) in &mut q {
        let sea = level(&scene, tf.translation, now);
        let Some(wet) = l.wet else {
            l.speed.y -= GRAVITY * dt;
            l.speed *= 1.0 - (0.25 * dt).min(1.0);
            tf.translation += l.speed * dt;
            tf.rotate(Quat::from_scaled_axis(l.spin * dt));
            if tf.translation.y < sea {
                l.wet = Some(0.0);
                let at = tf.translation.with_y(sea + 0.15);
                if l.heavy {
                    fx.sized_puff(&mut commands, at.with_y(sea), PuffKind::Plume, Vec3::ZERO, 0.55);
                }
                foam.splash(Vec2::new(at.x, -at.z), if l.heavy { 0.7 } else { 0.35 });
            }
            continue;
        };
        l.wet = Some(wet + dt);
        if wet > l.life + 6.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        let carried = world(drift(&session.battle, Vec2::new(tf.translation.x, -tf.translation.z)), 0.0);
        // It bobs up, comes to lie flat, and soaks until it goes under.
        let float = sea - 0.02 - (-wet * 2.5).exp() * 0.5 * (wet * 5.0).sin().abs() - (wet - l.life).max(0.0) * 0.12;
        let ease = 1.0 - (-dt * 3.0).exp();
        tf.translation += (l.speed.with_y(0.0) * (-wet * 1.6).exp() + carried) * dt;
        tf.translation.y += (float - tf.translation.y) * (1.0 - (-dt * 9.0).exp());
        let up = tf.rotation * Vec3::Y;
        let flat = Quat::from_rotation_arc(up, if up.y < 0.0 { Vec3::NEG_Y } else { Vec3::Y }) * tf.rotation;
        tf.rotation = tf.rotation.slerp(flat, ease).normalize();
    }
}

/// Where a mast stands ahead of the ship's middle, its foot and its top. As
/// `mast` is called in ships.py.
fn mast_of(deck: &DeckPlan) -> (f32, f32, f32) {
    match deck.deck {
        d if d < 1.0 => (1.0, 0.4, 7.2),
        d if d < 4.0 => (1.4, 2.7, 13.0),
        d => (6.2, d, d + 13.5),
    }
}

/// A mast that goes over the side with its sail, drawn as the whole ship with
/// everything else left out.
#[derive(Component)]
pub struct Mast {
    ship: ShipId,
    /// 1 to starboard, -1 to port.
    side: f32,
    foot: Vec3,
    long: f32,
    /// Over the rail, seen from upright.
    rest: f32,
    rail: f32,
    age: f32,
    /// Once it has struck the rail.
    struck: bool,
    adrift: Option<Adrift>,
}

struct Adrift {
    middle: Vec3,
    turn: Quat,
    sinks: f32,
    wet: Option<f32>,
}

/// Seconds that a mast lies on the rail, and takes to slide over it.
const LIES: f32 = 1.1;
const SLIDES: f32 = 1.7;

impl Mast {
    fn new(ship: ShipId, deck: &DeckPlan, side: f32) -> Mast {
        let (ahead, foot, top) = mast_of(deck);
        let rest = deck.half.atan2(deck.bulwark - foot - 0.2).max(1.25);
        let foot = Vec3::new(0.0, foot, -ahead);
        Mast { ship, side, foot, long: top - foot.y, rest, rail: deck.half, age: 0.0, struck: false, adrift: None }
    }

    /// How far it has leant, as an unstable rod falls: slowly at first.
    fn lean(&self) -> f32 {
        0.05 * ((1.5 * GRAVITY / self.long).sqrt() * self.age).cosh()
    }

    /// Seconds until it strikes the rail.
    fn falls(&self) -> f32 {
        (self.rest / 0.05).acosh() / (1.5 * GRAVITY / self.long).sqrt()
    }

    /// Its place in the axes of the ship, while it is still aboard.
    fn aboard(&self) -> Transform {
        let late = (self.age - self.falls()).max(0.0);
        let slid = ((late - LIES) / SLIDES).clamp(0.0, 1.0);
        let slid = slid * slid;
        let bounce = 0.07 * (late * 7.0).sin().abs() * (-late * 3.5).exp();
        let lean = self.lean().min(self.rest) - bounce + slid * 0.45;
        let turn = Quat::from_rotation_z(-self.side * lean);
        // It slides out along itself.
        let out = turn * Vec3::Y * slid * (self.rail + self.long * 0.15);
        Transform::from_translation(self.foot + out - turn * self.foot).with_rotation(turn)
    }

    fn middle(&self) -> Vec3 {
        self.foot + Vec3::Y * self.long * 0.5
    }
}

/// Notices what the ships have lost since the last frame.
pub fn lose(
    mut commands: Commands,
    (session, decks, models, scene): (Res<NavalSession>, Res<Decks>, Res<ShipModels>, Res<Scene>),
    mut wreck: ResMut<Wreckage>,
    (time, clock): (Res<Time>, Res<SimClock>),
    ships: Query<(&Afloat, &MeshMaterial3d<ShipMaterial>)>,
) {
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    let b = &session.battle;
    // What burns falls overboard bit by bit.
    for s in b.ships.iter().filter(|s| s.fire > 0.3 && s.afloat() && decks.shown[s.id as usize]) {
        if wreck.roll() < s.fire * 0.5 * dt {
            let (deck, side) = (b.deck_of(s.id), if wreck.roll() < 0.5 { -1.0 } else { 1.0 });
            let along = deck.stern + (deck.bow - deck.stern) * wreck.roll();
            let at = decks.place(s.id, Vec2::new(side * (deck.half + 0.6), along), deck.deck + 0.4);
            let out = decks.at[s.id as usize].rotation * Vec3::X * side;
            wreck.tear(1, at, out * 1.5 + Vec3::Y, Piece::Charred);
        }
    }
    wreck.steps.resize(b.ships.len(), None);
    for (a, paint) in &ships {
        let i = a.ship as usize;
        let s = &b.ships[i];
        let now = Look::step(hurt(s));
        let Some(before) = wreck.steps[i].replace(now) else { continue };
        // Shot away with her flags, or cut down by those who took her.
        let taken = session.frame_events.iter().any(|e| matches!(e, NavalEvent::Taken { ship, .. } if *ship == a.ship));
        let burnt = scene.burnt.get(i).copied().unwrap_or(0.0);
        let falls = !Look::gone(before, FLAGS_GO) && (taken || Look::gone(now, FLAGS_GO));
        if s.flagship && falls && decks.shown[i] && burnt < 0.4 {
            let (deck, size) = (b.deck_of(a.ship), standard_size(b.deck_of(a.ship)));
            let ship = decks.at[i].rotation;
            let side = if wreck.roll() < 0.5 { -1.0 } else { 1.0 };
            let way = ship * Vec3::new(side * (2.5 + deck.half), 1.5, 0.0);
            let middle = STANDARD_HIGH * 0.5 * size;
            // The model stands on its foot; a loose piece lies along X.
            let model =
                Transform { translation: Vec3::NEG_X * middle, rotation: Quat::from_rotation_z(-FRAC_PI_2), scale: Vec3::splat(size) };
            let side = if let Fate::Taken(by) = s.fate { 1 - by } else { s.side };
            commands
                .spawn((
                    Transform::from_translation(decks.place(a.ship, Vec2::new(0.0, deck.stern + 0.4), deck.deck + middle))
                        .with_rotation(ship * Quat::from_rotation_z(FRAC_PI_2)),
                    Visibility::default(),
                    Loose { speed: way, heavy: true, spin: Vec3::Y.cross(way).normalize_or_zero() * 1.3, wet: None, life: AFLOAT_S },
                    View3d,
                ))
                .with_child((
                    Mesh3d(models.mesh(STANDARD, 1).clone()),
                    MeshMaterial3d(paint.0.clone()),
                    Look { side, burnt, ..default() }.tag(),
                    model,
                ));
        }
        if now <= before || !decks.shown[i] || s.fate == Fate::Sunk {
            continue;
        }
        let deck = b.deck_of(a.ship);
        for _ in 0..(now - before).min(6) {
            // About as many shields as `ship_model.wesl` leaves out.
            let (x, y) = (if wreck.roll() < 0.5 { -1.0 } else { 1.0 }, wreck.roll());
            let at = decks.place(a.ship, Vec2::new(x * deck.half, deck.stern + (deck.bow - deck.stern) * y), deck.bulwark - 0.4);
            let out = decks.at[i].rotation * Vec3::X * x;
            wreck.tear(1, at, out * 2.5 + Vec3::Y * 2.5, Piece::Shield);
        }
        // Her flags stand at the stern, if they haven't burnt.
        let goes = |damage| !Look::gone(before, damage) && Look::gone(now, damage);
        if goes(FLAGS_GO) && scene.burnt.get(i).is_none_or(|b| *b < 0.4) {
            for k in 0..if deck.deck < 1.0 { 1 } else { 4 } {
                let x = if k % 2 == 0 { -1.0 } else { 1.0 } * deck.half * 0.8;
                let at = decks.place(a.ship, Vec2::new(x, deck.stern + 1.2 * (k / 2) as f32), deck.deck + 2.8);
                // Clear of the rail before it is down.
                let turn = decks.at[i].rotation;
                let way = turn * Vec3::X * x.signum() * (3.0 + wreck.roll()) + Vec3::Y * (1.0 + wreck.roll());
                wreck.torn.push((at, way, Piece::Banner(s.side, turn)));
            }
        }
        if !goes(MAST_GOES) {
            continue;
        }
        let side = if hash01(a.ship, 330) < 0.5 { -1.0 } else { 1.0 };
        let mast = Mast::new(a.ship, deck, side);
        let (ahead, foot, _) = mast_of(deck);
        wreck.tear(6, decks.place(a.ship, Vec2::new(0.0, ahead), foot + 0.8), Vec3::Y * 4.0, Piece::Splinter);
        let look = Look { side: s.side, sail: s.sail_up, burnt: scene.burnt.get(i).copied().unwrap_or(0.0), ..default() };
        commands.spawn((
            Mesh3d(models.mesh(a.model, 1).clone()),
            MeshMaterial3d(a.mast.clone()),
            look.tag(),
            decks.at[i] * mast.aboard(),
            NoFrustumCulling,
            mast,
            View3d,
        ));
    }
}

/// Lets masts fall, slide over the side and drift away.
pub fn topple(
    mut commands: Commands,
    time: Res<Time>,
    clock: Res<SimClock>,
    (session, scene, decks): (Res<NavalSession>, Res<Scene>, Res<Decks>),
    mut wreck: ResMut<Wreckage>,
    (mut fx, mut foam): (ResMut<Effects>, ResMut<Foam>),
    mut q: Query<(Entity, &mut Mast, &mut Transform, &mut Visibility)>,
) {
    let dt = if clock.paused { 0.0 } else { time.delta_secs() * clock.speed };
    let now = time.elapsed_secs_wrapped();
    for (e, mut m, mut tf, mut vis) in &mut q {
        m.age += dt;
        let i = m.ship as usize;
        let (falls, long, middle) = (m.falls(), m.long, m.middle());
        let gone = session.battle.ships[i].fate == Fate::Sunk;
        if m.adrift.is_none() {
            vis.set_if_neq(if decks.shown[i] { Visibility::Inherited } else { Visibility::Hidden });
            *tf = decks.at[i] * m.aboard();
            if m.age >= falls && !m.struck {
                m.struck = true;
                let at = decks.at[i].transform_point(Vec3::new(m.side * m.rail, m.foot.y + 0.8, m.foot.z));
                wreck.tear(5, at, Vec3::Y * 3.5, Piece::Splinter);
                wreck.tear(2, at, Vec3::Y * 3.0, Piece::Shield);
                for _ in 0..3 {
                    fx.puff(&mut commands, at, PuffKind::Kick, Vec3::Y * 2.0);
                }
            }
            if m.age > falls + LIES + SLIDES || gone {
                m.adrift = Some(Adrift { middle: tf.transform_point(middle), turn: tf.rotation, sinks: 0.0, wet: None });
            }
            continue;
        }
        let Some(a) = &mut m.adrift else { continue };
        let sea = level(&scene, a.middle, now);
        if let Some(wet) = &mut a.wet {
            *wet += dt;
            if *wet > AFLOAT_S + 10.0 {
                commands.entity(e).despawn();
                continue;
            }
            let float = sea - 0.05 - (*wet - AFLOAT_S).max(0.0) * 0.2;
            a.middle.y += (float - a.middle.y) * (1.0 - (-dt * 4.0).exp());
        } else {
            a.sinks += GRAVITY * dt;
            a.middle.y -= a.sinks * dt;
            if a.middle.y < sea {
                a.wet = Some(0.0);
                let along = a.turn * Vec3::Y;
                for k in 0..10 {
                    let aside = along.cross(Vec3::Y) * (wreck.roll() - 0.5);
                    let at = (a.middle + along * long * ((k as f32 + wreck.roll()) / 10.0 - 0.5) + aside).with_y(sea + 0.3);
                    fx.sized_puff(&mut commands, at.with_y(sea), PuffKind::Plume, Vec3::ZERO, 0.6 + 0.7 * wreck.roll());
                    fx.puff(&mut commands, at, PuffKind::Spray, Vec3::Y * 2.5 + aside * 7.0);
                    foam.splash(Vec2::new(at.x, -at.z), 1.8);
                }
            }
        }
        // It comes to lie on the water, its yard flat.
        let along = a.turn * Vec3::Y;
        let level = Quat::from_rotation_arc(along, along.with_y(0.0).normalize_or(Vec3::X)) * a.turn;
        let face = level * Vec3::Z;
        let flat = Quat::from_rotation_arc(face, if face.y < 0.0 { Vec3::NEG_Y } else { Vec3::Y }) * level;
        a.turn = a.turn.slerp(flat, 1.0 - (-dt * 1.8).exp()).normalize();
        *tf = Transform::from_translation(a.middle - a.turn * middle).with_rotation(a.turn);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naval_core::content::{find_assets_dir, load_ships};

    #[test]
    fn holes_lie_in_the_flat_part_of_a_side() {
        let lib = load_ships(&find_assets_dir()).0;
        for (name, deck) in lib.defs.iter().map(|d| d.id.as_str()).zip(&lib.decks) {
            for (at, up) in [(Vec2::new(9.0, 40.0), 0.2), (Vec2::new(-0.1, -40.0), 9.0), (Vec2::new(3.0, 0.0), 2.6)] {
                let Some((hole, half)) = opening(deck, at, up, 0.95) else {
                    assert_eq!(name, "kobaya");
                    continue;
                };
                assert!(hole.x * at.x > 0.0, "{name}: on the side that was hit");
                assert!((hole.x.abs() - deck.beam * 0.5) < 0.05);
                assert!(half.min_element() > 0.3, "{name}: {half}");
                assert!(hole.y - half.y > 1.3 && hole.y + half.y < deck.deck, "{name}: {hole} {half}");
                assert!(-hole.z - half.x > deck.stern && -hole.z + half.x < deck.bow, "{name}: {hole}");
            }
        }
    }

    #[test]
    fn masts_fall_on_the_rail_and_then_over_it() {
        let lib = load_ships(&find_assets_dir()).0;
        for (name, deck) in lib.defs.iter().map(|d| d.id.as_str()).zip(&lib.decks) {
            let mut m = Mast::new(0, deck, 1.0);
            let top = |m: &Mast| m.aboard().transform_point(m.foot + Vec3::Y * m.long);
            assert!(top(&m).x < 1.0, "{name} still stands");
            assert!((1.5..6.0).contains(&m.falls()), "{name}: {}", m.falls());
            m.age = m.falls() + LIES * 0.9;
            assert!(top(&m).x > m.long * 0.8, "{name} lies across: {}", top(&m));
            m.age += LIES + SLIDES;
            assert!(m.aboard().transform_point(m.middle()).x > deck.half, "{name} is overboard");
        }
    }
}
