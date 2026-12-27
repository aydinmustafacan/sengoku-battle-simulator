//! Procedural low-poly meshes: soldiers, horses, trees, banners.
use crate::soldier_anim::Part;
use crate::terrain_tex::srgb_to_linear;
use bevy::asset::RenderAssetUsages;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};

#[derive(Default)]
pub struct MeshB {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
    /// Body part and joint height per vertex; only soldiers have them.
    parts: Vec<[f32; 2]>,
}

pub fn lin(c: [f32; 3]) -> [f32; 4] {
    [srgb_to_linear(c[0]), srgb_to_linear(c[1]), srgb_to_linear(c[2]), 1.0]
}

impl MeshB {
    pub fn vertex_count(&self) -> usize {
        self.pos.len()
    }

    fn quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, n: Vec3, col: [f32; 4]) {
        let base = self.pos.len() as u32;
        for p in [a, b, c, d] {
            self.pos.push(p.to_array());
            self.nor.push(n.to_array());
            self.col.push(col);
        }
        self.idx.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }

    /// Box centred at `c` with half extents `h`, rotated by `r`.
    pub fn add_box(&mut self, c: Vec3, h: Vec3, r: Quat, color: [f32; 3]) {
        let col = lin(color);
        let p = |x: f32, y: f32, z: f32| c + r * Vec3::new(x * h.x, y * h.y, z * h.z);
        let n = |v: Vec3| r * v;
        // +X
        self.quad(p(1., -1., -1.), p(1., 1., -1.), p(1., 1., 1.), p(1., -1., 1.), n(Vec3::X), col);
        // -X
        self.quad(p(-1., -1., 1.), p(-1., 1., 1.), p(-1., 1., -1.), p(-1., -1., -1.), n(-Vec3::X), col);
        // +Y
        self.quad(p(-1., 1., -1.), p(-1., 1., 1.), p(1., 1., 1.), p(1., 1., -1.), n(Vec3::Y), col);
        // -Y
        self.quad(p(-1., -1., 1.), p(-1., -1., -1.), p(1., -1., -1.), p(1., -1., 1.), n(-Vec3::Y), col);
        // +Z
        self.quad(p(1., -1., 1.), p(1., 1., 1.), p(-1., 1., 1.), p(-1., -1., 1.), n(Vec3::Z), col);
        // -Z
        self.quad(p(-1., -1., -1.), p(-1., 1., -1.), p(1., 1., -1.), p(1., -1., -1.), n(-Vec3::Z), col);
    }

    /// Cone standing on `base` (apex up).
    pub fn add_cone(&mut self, base: Vec3, radius: f32, height: f32, seg: u32, color: [f32; 3]) {
        let col = lin(color);
        let apex = base + Vec3::Y * height;
        let slope = radius / height;
        for i in 0..seg {
            let a0 = i as f32 / seg as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / seg as f32 * std::f32::consts::TAU;
            let p0 = base + Vec3::new(a0.cos(), 0.0, a0.sin()) * radius;
            let p1 = base + Vec3::new(a1.cos(), 0.0, a1.sin()) * radius;
            let am = (a0 + a1) * 0.5;
            let n = Vec3::new(am.cos(), slope, am.sin()).normalize();
            let b = self.pos.len() as u32;
            for p in [p0, apex, p1] {
                self.pos.push(p.to_array());
                self.nor.push(n.to_array());
                self.col.push(col);
            }
            self.idx.extend_from_slice(&[b, b + 1, b + 2]);
        }
    }

    pub fn add_cylinder(&mut self, base: Vec3, radius: f32, height: f32, seg: u32, color: [f32; 3]) {
        let col = lin(color);
        for i in 0..seg {
            let a0 = i as f32 / seg as f32 * std::f32::consts::TAU;
            let a1 = (i + 1) as f32 / seg as f32 * std::f32::consts::TAU;
            let d0 = Vec3::new(a0.cos(), 0.0, a0.sin());
            let d1 = Vec3::new(a1.cos(), 0.0, a1.sin());
            let n = ((d0 + d1) * 0.5).normalize();
            self.quad(
                base + d0 * radius,
                base + d0 * radius + Vec3::Y * height,
                base + d1 * radius + Vec3::Y * height,
                base + d1 * radius,
                n,
                col,
            );
        }
    }

    /// Faceted ellipsoid (foliage): `seg` slices around, three bands high.
    pub fn add_blob(&mut self, c: Vec3, r: Vec3, seg: u32, color: [f32; 3]) {
        use std::f32::consts::{PI, TAU};
        let col = lin(color);
        let ring = |lat: f32, i: u32| {
            let a = i as f32 / seg as f32 * TAU;
            Vec3::new(a.cos() * lat.cos(), lat.sin(), a.sin() * lat.cos())
        };
        // Latitudes of the band edges; the first and last are the poles.
        let lats = [-PI / 2.0, -PI / 6.0, PI / 6.0, PI / 2.0];
        for w in lats.windows(2) {
            for i in 0..seg {
                let (a, b) = (ring(w[0], i), ring(w[1], i));
                let (d, e) = (ring(w[0], i + 1), ring(w[1], i + 1));
                let n = ((a + b + d + e) / r).normalize();
                self.quad(c + a * r, c + b * r, c + e * r, c + d * r, n, col);
            }
        }
    }

    /// Assigns everything added since the last call to a body part that turns
    /// about a joint at height `joint`.
    fn part(&mut self, part: Part, joint: f32) {
        self.parts.resize(self.pos.len(), [part as u32 as f32, joint]);
    }

    /// A square bar from `a` to `b`, for arms.
    fn add_limb(&mut self, a: Vec3, b: Vec3, half: f32, color: [f32; 3]) {
        let d = b - a;
        self.add_box((a + b) * 0.5, Vec3::new(half, half, d.length() * 0.5), Quat::from_rotation_arc(Vec3::Z, d.normalize()), color);
    }

    /// Cuts the quads into grids until there are about `triangles` triangles.
    /// The shape stays the same; lone triangles stay whole.
    fn cut(self, triangles: u32) -> MeshB {
        // `quad` writes this index pattern; anything else is a lone triangle.
        let is_quad = |i: usize| self.idx.get(i..i + 6).is_some_and(|w| [1, 2, 0, 2, 3].iter().zip(&w[1..]).all(|(o, v)| *v == w[0] + o));
        let mut out = MeshB::default();
        let (mut quads, mut i) = (Vec::new(), 0);
        while i < self.idx.len() {
            if is_quad(i) {
                quads.push(self.idx[i] as usize);
                i += 6;
            } else {
                for k in i..i + 3 {
                    let v = self.idx[k] as usize;
                    out.idx.push(out.pos.len() as u32);
                    out.pos.push(self.pos[v]);
                    out.nor.push(self.nor[v]);
                    out.col.push(self.col[v]);
                    out.parts.extend(self.parts.get(v));
                }
                i += 3;
            }
        }
        let cells = triangles.saturating_sub(out.idx.len() as u32 / 3) as f32 / (2 * quads.len()) as f32;
        for (k, &q) in quads.iter().enumerate() {
            // Spread the remainder evenly over the quads.
            let share = (((k + 1) as f32 * cells) as u32 - (k as f32 * cells) as u32).max(1);
            let nu = (share as f32).sqrt() as u32;
            let nv = (share as f32 / nu as f32).round() as u32;
            let [a, b, c, d] = [0, 1, 2, 3].map(|o| Vec3::from(self.pos[q + o]));
            let base = out.pos.len() as u32;
            for v in 0..=nv {
                for u in 0..=nu {
                    let (s, t) = (u as f32 / nu as f32, v as f32 / nv as f32);
                    out.pos.push(a.lerp(d, s).lerp(b.lerp(c, s), t).to_array());
                    out.nor.push(self.nor[q]);
                    out.col.push(self.col[q]);
                    out.parts.extend(self.parts.get(q));
                }
            }
            for v in 0..nv {
                for u in 0..nu {
                    let a = base + v * (nu + 1) + u;
                    let (b, c, d) = (a + nu + 1, a + nu + 2, a + 1);
                    out.idx.extend_from_slice(&[a, b, c, a, c, d]);
                }
            }
        }
        out
    }

    pub fn build(self) -> Mesh {
        let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx));
        if self.parts.is_empty() {
            mesh
        } else {
            mesh.with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.parts)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Spear,
    Sword,
    Polearm,
    Bow,
    Gun,
    CavSpear,
    CavBow,
    General,
}

impl Kind {
    pub fn of(class: sim_core::UnitClass, missile: Option<sim_core::MissileKind>) -> Kind {
        use sim_core::UnitClass::*;
        match class {
            SpearInfantry => Kind::Spear,
            SwordInfantry => Kind::Sword,
            PolearmInfantry => Kind::Polearm,
            MissileInfantry => {
                if missile == Some(sim_core::MissileKind::Bullet) {
                    Kind::Gun
                } else {
                    Kind::Bow
                }
            }
            Cavalry => Kind::CavSpear,
            MissileCavalry => Kind::CavBow,
            General => Kind::General,
        }
    }
    pub fn mounted(self) -> bool {
        matches!(self, Kind::CavSpear | Kind::CavBow | Kind::General)
    }
    /// How the arms move when this soldier fights.
    fn arms(self) -> Part {
        match self {
            Kind::Spear | Kind::CavSpear => Part::Thrust,
            Kind::Sword | Kind::Polearm | Kind::General => Part::Swing,
            Kind::Gun => Part::Shoot,
            Kind::Bow | Kind::CavBow => Part::Bow,
        }
    }
}

const SKIN: [f32; 3] = [0.85, 0.68, 0.52];
const DARK: [f32; 3] = [0.12, 0.11, 0.1];
const WOOD: [f32; 3] = [0.4, 0.28, 0.16];
/// Heights of the joints above the feet (or the saddle).
const HIP: f32 = 0.84;
const SHOULDER: f32 = 1.27;
const HORSE_HIP: f32 = 1.0;
const STEEL: [f32; 3] = [0.7, 0.72, 0.75];
/// Coat colours: bay, dark bay, chestnut, grey.
const HORSES: [[f32; 3]; VARIANTS] = [[0.35, 0.22, 0.13], [0.17, 0.12, 0.09], [0.48, 0.27, 0.13], [0.58, 0.55, 0.5]];
/// Lacquered armour: black, brown-black, russet iron, dark green-black. Both
/// sides wear these; their colour is on flags, shoulder plates and cords.
const LACQUER: [[f32; 3]; VARIANTS] = [[0.15, 0.14, 0.15], [0.21, 0.155, 0.13], [0.30, 0.17, 0.12], [0.16, 0.18, 0.165]];
/// Number of looks per soldier kind.
pub const VARIANTS: usize = 4;

fn darker(c: [f32; 3], f: f32) -> [f32; 3] {
    [c[0] * f, c[1] * f, c[2] * f]
}

/// Detailed soldier model facing -Z, feet at y = 0.
pub fn soldier_mesh(kind: Kind, team: [f32; 3], variant: usize) -> Mesh {
    soldier(kind, team, variant).build()
}

fn is_samurai(kind: Kind) -> bool {
    matches!(kind, Kind::Sword | Kind::Polearm | Kind::General | Kind::CavSpear | Kind::CavBow)
}

fn flag_color(kind: Kind, team: [f32; 3]) -> [f32; 3] {
    if kind == Kind::General {
        [0.95, 0.8, 0.15]
    } else {
        team
    }
}

fn soldier(kind: Kind, team: [f32; 3], variant: usize) -> MeshB {
    let mut m = MeshB::default();
    let horse = HORSES[variant % VARIANTS];
    let q = Quat::IDENTITY;
    let armour = LACQUER[variant % VARIANTS];
    let rider_y = if kind.mounted() { 1.05 } else { 0.0 };
    if kind.mounted() {
        // Horse.
        m.add_box(Vec3::new(0.0, 1.25, 0.0), Vec3::new(0.28, 0.32, 0.85), q, horse);
        m.part(Part::Body, 0.0);
        for (x, z, leg) in [
            (-0.18, -0.6, Part::HorseFrontLeft),
            (0.18, -0.6, Part::HorseFrontRight),
            (-0.18, 0.6, Part::HorseBackLeft),
            (0.18, 0.6, Part::HorseBackRight),
        ] {
            m.add_box(Vec3::new(x, 0.5, z), Vec3::new(0.07, 0.5, 0.08), q, darker(horse, 0.8));
            m.part(leg, HORSE_HIP);
        }
        m.add_box(Vec3::new(0.0, 1.65, -0.95), Vec3::new(0.12, 0.35, 0.14), Quat::from_rotation_x(-0.6), horse);
        m.add_box(Vec3::new(0.0, 1.9, -1.2), Vec3::new(0.1, 0.12, 0.25), q, darker(horse, 0.9));
        m.add_box(Vec3::new(0.0, 1.35, 0.95), Vec3::new(0.05, 0.3, 0.05), Quat::from_rotation_x(-0.4), DARK);
        // Caparison in team colour.
        m.add_box(Vec3::new(0.0, 1.3, 0.05), Vec3::new(0.3, 0.2, 0.5), q, darker(team, 0.7));
        // The rider's legs, astride.
        for side in [-1.0, 1.0] {
            m.add_limb(Vec3::new(0.12 * side, 1.86, 0.0), Vec3::new(0.36 * side, 1.5, -0.22), 0.09, DARK);
            m.add_limb(Vec3::new(0.36 * side, 1.55, -0.2), Vec3::new(0.36 * side, 1.0, -0.08), 0.07, DARK);
        }
        m.part(Part::Body, 0.0);
    } else {
        m.add_box(Vec3::new(-0.1, 0.42, 0.0), Vec3::new(0.08, 0.42, 0.1), q, DARK);
        m.part(Part::LeftLeg, HIP);
        m.add_box(Vec3::new(0.1, 0.42, 0.0), Vec3::new(0.08, 0.42, 0.1), q, DARK);
        m.part(Part::RightLeg, HIP);
    }
    let y = rider_y;
    // Torso (do armour), shoulders (sode), head, helmet.
    m.add_box(Vec3::new(0.0, y + 1.08, 0.0), Vec3::new(0.21, 0.28, 0.13), q, armour);
    // Lacing: a cord round the waist and another across the chest.
    m.add_box(Vec3::new(0.0, y + 0.90, 0.0), Vec3::new(0.218, 0.025, 0.138), q, darker(team, 0.8));
    m.add_box(Vec3::new(0.0, y + 1.20, 0.0), Vec3::new(0.218, 0.015, 0.138), q, darker(team, 0.8));
    m.add_box(Vec3::new(-0.27, y + 1.22, 0.0), Vec3::new(0.07, 0.12, 0.12), q, team);
    m.add_box(Vec3::new(0.27, y + 1.22, 0.0), Vec3::new(0.07, 0.12, 0.12), q, team);
    m.add_box(Vec3::new(0.0, y + 1.47, 0.0), Vec3::new(0.1, 0.11, 0.1), q, SKIN);
    if is_samurai(kind) {
        m.add_box(Vec3::new(0.0, y + 1.6, 0.0), Vec3::new(0.15, 0.06, 0.15), q, DARK);
        m.add_box(Vec3::new(0.0, y + 1.68, -0.1), Vec3::new(0.12, 0.05, 0.01), Quat::from_rotation_x(-0.4), [0.85, 0.7, 0.2]);
    } else {
        // Jingasa (conical hat).
        m.add_cone(Vec3::new(0.0, y + 1.55, 0.0), 0.26, 0.14, 8, DARK);
    }
    // Sashimono: back banner on a pole.
    let flag = flag_color(kind, team);
    m.add_box(Vec3::new(0.0, y + 1.75, 0.16), Vec3::new(0.015, 0.6, 0.015), q, WOOD);
    m.add_box(Vec3::new(0.0, y + 2.05, 0.18), Vec3::new(0.01, 0.3, 0.16), Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), flag);
    m.part(Part::Body, y + HIP);
    // Arms: from the shoulder plates to where the hands hold the weapon.
    let reins = Vec3::new(-0.08, 0.98, -0.32);
    let (left, right) = match kind {
        Kind::Spear => (Vec3::new(0.16, 1.16, -0.5), Vec3::new(0.18, 1.19, -0.15)),
        Kind::CavSpear => (reins, Vec3::new(0.25, 1.36, -0.3)),
        Kind::Polearm => (Vec3::new(0.22, 1.36, -0.38), Vec3::new(0.25, 1.02, -0.2)),
        Kind::Sword => (Vec3::new(0.2, 0.98, -0.12), Vec3::new(0.25, 0.94, -0.06)),
        Kind::General => (reins, Vec3::new(0.25, 0.94, -0.06)),
        Kind::Bow | Kind::CavBow => (Vec3::new(-0.28, 1.2, -0.42), Vec3::new(-0.05, 1.22, -0.25)),
        Kind::Gun => (Vec3::new(0.13, 1.17, -0.55), Vec3::new(0.15, 1.16, -0.12)),
    };
    let sleeve = darker(team, 0.45);
    for (x, hand) in [(-0.27, left), (0.27, right)] {
        m.add_limb(Vec3::new(x, y + 1.2, 0.0), hand + Vec3::Y * y, 0.05, sleeve);
    }
    // Weapons.
    match kind {
        Kind::Spear => m.add_box(Vec3::new(0.18, y + 1.15, -0.9), Vec3::new(0.02, 0.02, 1.9), Quat::from_rotation_x(-0.1), WOOD),
        Kind::CavSpear => m.add_box(Vec3::new(0.25, y + 1.3, -0.7), Vec3::new(0.02, 0.02, 1.5), Quat::from_rotation_x(-0.15), WOOD),
        Kind::Polearm => {
            m.add_box(Vec3::new(0.25, y + 1.2, -0.3), Vec3::new(0.02, 1.0, 0.02), Quat::from_rotation_x(-0.5), WOOD);
            m.add_box(Vec3::new(0.25, y + 2.05, -0.75), Vec3::new(0.02, 0.22, 0.04), Quat::from_rotation_x(-0.5), STEEL);
        }
        Kind::Sword | Kind::General => {
            m.add_box(Vec3::new(0.25, y + 1.1, -0.35), Vec3::new(0.015, 0.03, 0.45), Quat::from_rotation_x(0.5), STEEL)
        }
        Kind::Bow | Kind::CavBow => m.add_box(Vec3::new(-0.28, y + 1.2, -0.45), Vec3::new(0.015, 0.95, 0.03), q, WOOD),
        Kind::Gun => m.add_box(Vec3::new(0.15, y + 1.2, -0.5), Vec3::new(0.025, 0.025, 0.6), q, DARK),
    }
    m.part(kind.arms(), y + SHOULDER);
    m
}

/// Far-LOD soldier: the same silhouette (legs, armour, hat, back flag, long
/// weapons) in a handful of boxes, so massed ranks still read as men.
pub fn soldier_lod_mesh(kind: Kind, team: [f32; 3], variant: usize) -> Mesh {
    soldier_lod(kind, team, variant).build()
}

fn soldier_lod(kind: Kind, team: [f32; 3], variant: usize) -> MeshB {
    let mut m = MeshB::default();
    let q = Quat::IDENTITY;
    let armour = LACQUER[variant % VARIANTS];
    let horse = HORSES[variant % VARIANTS];
    let y = if kind.mounted() {
        m.add_box(Vec3::new(0.0, 1.25, 0.0), Vec3::new(0.28, 0.32, 0.85), q, horse);
        m.add_box(Vec3::new(0.0, 1.75, -1.05), Vec3::new(0.11, 0.3, 0.2), Quat::from_rotation_x(-0.6), horse);
        // The rider's legs, astride.
        m.add_box(Vec3::new(0.0, 1.62, -0.04), Vec3::new(0.32, 0.26, 0.1), q, DARK);
        m.part(Part::Body, 0.0);
        m.add_box(Vec3::new(0.0, 0.5, -0.6), Vec3::new(0.22, 0.5, 0.08), q, darker(horse, 0.8));
        m.part(Part::HorseFrontLeft, HORSE_HIP);
        m.add_box(Vec3::new(0.0, 0.5, 0.6), Vec3::new(0.22, 0.5, 0.08), q, darker(horse, 0.8));
        m.part(Part::HorseBackLeft, HORSE_HIP);
        1.05
    } else {
        m.add_box(Vec3::new(-0.09, 0.42, 0.0), Vec3::new(0.08, 0.42, 0.1), q, DARK);
        m.part(Part::LeftLeg, HIP);
        m.add_box(Vec3::new(0.09, 0.42, 0.0), Vec3::new(0.08, 0.42, 0.1), q, DARK);
        m.part(Part::RightLeg, HIP);
        0.0
    };
    // Torso, and both shoulder plates in one.
    m.add_box(Vec3::new(0.0, y + 0.96, 0.0), Vec3::new(0.22, 0.16, 0.13), q, armour);
    m.add_box(Vec3::new(0.0, y + 1.22, 0.0), Vec3::new(0.32, 0.12, 0.13), q, darker(team, 0.8));
    m.add_box(Vec3::new(0.0, y + 1.47, 0.0), Vec3::new(0.1, 0.11, 0.1), q, SKIN);
    if is_samurai(kind) {
        m.add_box(Vec3::new(0.0, y + 1.61, 0.0), Vec3::new(0.15, 0.07, 0.15), q, DARK);
    } else {
        m.add_cone(Vec3::new(0.0, y + 1.55, 0.0), 0.26, 0.14, 5, DARK);
    }
    m.add_box(Vec3::new(0.0, y + 2.05, 0.18), Vec3::new(0.16, 0.3, 0.01), q, flag_color(kind, team));
    m.part(Part::Body, y + HIP);
    match kind {
        Kind::Spear => m.add_box(Vec3::new(0.18, y + 1.15, -0.9), Vec3::new(0.025, 0.025, 1.9), Quat::from_rotation_x(-0.1), WOOD),
        Kind::CavSpear => m.add_box(Vec3::new(0.25, y + 1.3, -0.7), Vec3::new(0.025, 0.025, 1.5), Quat::from_rotation_x(-0.15), WOOD),
        Kind::Polearm => m.add_box(Vec3::new(0.25, y + 1.3, -0.35), Vec3::new(0.025, 1.15, 0.025), Quat::from_rotation_x(-0.5), WOOD),
        _ => {}
    }
    m.part(kind.arms(), y + SHOULDER);
    m
}

/// Stand-in for a detailed model: today's soldier with its faces cut into about
/// `triangles` pieces. It looks the same but costs what a real one would.
pub fn dense_soldier_mesh(kind: Kind, team: [f32; 3], variant: usize, triangles: u32) -> Mesh {
    let near = soldier(kind, team, variant);
    // Few triangles are better spent on the simpler shape.
    let m = if near.idx.len() as u32 / 3 > triangles { soldier_lod(kind, team, variant) } else { near };
    m.cut(triangles).build()
}

/// Stand-in for a picture of a soldier: an upright card, seen from both sides.
pub fn soldier_card_mesh(kind: Kind, team: [f32; 3], variant: usize) -> Mesh {
    let mut m = MeshB::default();
    let (w, h) = if kind.mounted() { (0.35, 1.5) } else { (0.28, 1.1) };
    let col = lin(darker(team, 0.5 + 0.06 * variant as f32));
    let p = |x: f32, y: f32| Vec3::new(x * w, h + y * h, 0.0);
    m.quad(p(1., -1.), p(1., 1.), p(-1., 1.), p(-1., -1.), Vec3::Z, col);
    m.quad(p(-1., -1.), p(-1., 1.), p(1., 1.), p(1., -1.), -Vec3::Z, col);
    m.part(Part::Body, 0.0);
    m.build()
}

/// Nobori: a tall unit banner.
pub fn banner_mesh(team: [f32; 3], accent: [f32; 3]) -> Mesh {
    let mut m = MeshB::default();
    m.add_box(Vec3::new(0.0, 4.5, 0.0), Vec3::new(0.05, 4.5, 0.05), Quat::IDENTITY, WOOD);
    m.add_box(Vec3::new(0.0, 8.7, 0.55), Vec3::new(0.02, 0.04, 0.6), Quat::IDENTITY, WOOD);
    m.add_box(Vec3::new(0.0, 7.0, 0.55), Vec3::new(0.02, 1.7, 0.55), Quat::IDENTITY, team);
    m.add_box(Vec3::new(0.025, 7.6, 0.55), Vec3::new(0.01, 0.35, 0.35), Quat::IDENTITY, accent);
    m.build()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tree {
    /// Japanese cedar: tall and narrow.
    Cedar,
    /// Pine: a leaning trunk with flat pads of needles.
    Pine,
    /// Rounded broadleaf tree.
    Broadleaf,
    /// Undergrowth.
    Bush,
}

/// Append a tree standing on `base`. `hue` in 0..1 varies colour and shape.
pub fn tree(m: &mut MeshB, kind: Tree, base: Vec3, scale: f32, hue: f32) {
    let s = scale;
    let up = |h: f32| base + Vec3::Y * h * s;
    let turn = Quat::from_rotation_y(hue * std::f32::consts::TAU);
    match kind {
        Tree::Cedar => {
            let green = [0.13 + hue * 0.05, 0.20 + hue * 0.05, 0.11];
            m.add_cylinder(base, 0.22 * s, 2.5 * s, 5, WOOD);
            m.add_cone(up(1.6), 1.9 * s, 3.6 * s, 7, darker(green, 0.85));
            m.add_cone(up(3.4), 1.5 * s, 3.2 * s, 7, green);
            m.add_cone(up(5.2), 1.0 * s, 2.8 * s, 7, darker(green, 1.15));
        }
        Tree::Pine => {
            let green = [0.17 + hue * 0.05, 0.245 + hue * 0.05, 0.13];
            m.add_cylinder(base, 0.2 * s, 4.2 * s, 5, [0.36, 0.23, 0.15]);
            for (h, out, r) in [(2.7, 0.9, 1.3), (3.5, -0.7, 1.4), (4.4, 0.15, 1.6)] {
                m.add_blob(up(h) + turn * Vec3::X * out * s, Vec3::new(r, 0.42, r) * s, 7, darker(green, 0.7 + h * 0.09));
            }
        }
        Tree::Broadleaf => {
            let green = [0.23 + hue * 0.09, 0.29 + hue * 0.05, 0.13];
            m.add_cylinder(base, 0.24 * s, 2.4 * s, 5, WOOD);
            m.add_blob(up(3.3), Vec3::new(1.9, 1.5, 1.9) * s, 7, darker(green, 0.9));
            m.add_blob(up(4.3) + turn * Vec3::X * 0.6 * s, Vec3::new(1.3, 1.1, 1.3) * s, 6, darker(green, 1.1));
        }
        Tree::Bush => {
            let green = [0.23 + hue * 0.1, 0.29 + hue * 0.05, 0.14];
            m.add_blob(up(0.35), Vec3::new(0.9, 0.6, 0.75) * s, 6, green);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Triangles are back-face culled, so each one's winding must agree with
    /// its normals; otherwise the model renders inside out.
    fn assert_outward(name: &str, m: &MeshB) {
        assert!(!m.idx.is_empty(), "{name}: empty");
        for t in m.idx.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| Vec3::from(m.pos[i as usize]));
            let face = (b - a).cross(c - a);
            // Quads collapse to triangles at the poles of a blob.
            if face.length() < 1e-6 {
                continue;
            }
            assert!(face.dot(Vec3::from(m.nor[t[0] as usize])) > 0.0, "{name}: inside-out triangle {t:?}");
        }
    }

    #[test]
    fn meshes_face_outward() {
        for kind in [Kind::Spear, Kind::Sword, Kind::Polearm, Kind::Bow, Kind::Gun, Kind::CavSpear, Kind::CavBow, Kind::General] {
            assert_outward(&format!("{kind:?}"), &soldier(kind, [0.7, 0.1, 0.1], 0));
            assert_outward(&format!("{kind:?} far"), &soldier_lod(kind, [0.7, 0.1, 0.1], 0));
            for m in [soldier(kind, [0.7, 0.1, 0.1], 0), soldier_lod(kind, [0.7, 0.1, 0.1], 0)] {
                assert_eq!(m.parts.len(), m.pos.len(), "{kind:?}: vertices without a body part");
            }
        }
        for kind in [Kind::Spear, Kind::General] {
            for triangles in [800, 4000] {
                let m = soldier(kind, [0.7, 0.1, 0.1], 0).cut(triangles);
                assert_outward(&format!("{kind:?} cut"), &m);
                assert_eq!(m.parts.len(), m.pos.len());
                let got = m.idx.len() as f32 / 3.0;
                assert!((got / triangles as f32 - 1.0).abs() < 0.2, "{kind:?}: {got} triangles, not {triangles}");
            }
        }
        for kind in [Tree::Cedar, Tree::Pine, Tree::Broadleaf, Tree::Bush] {
            let mut m = MeshB::default();
            tree(&mut m, kind, Vec3::ZERO, 1.0, 0.3);
            assert_outward(&format!("{kind:?}"), &m);
        }
    }
}
