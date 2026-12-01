//! Procedural low-poly meshes: soldiers, horses, trees, banners.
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
            self.idx.extend_from_slice(&[b, b + 2, b + 1]);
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
            self.quad(base + d0 * radius, base + d0 * radius + Vec3::Y * height, base + d1 * radius + Vec3::Y * height, base + d1 * radius, n, col);
        }
    }

    pub fn build(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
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
            MissileInfantry => if missile == Some(sim_core::MissileKind::Bullet) { Kind::Gun } else { Kind::Bow },
            Cavalry => Kind::CavSpear,
            MissileCavalry => Kind::CavBow,
            General => Kind::General,
        }
    }
    pub fn mounted(self) -> bool {
        matches!(self, Kind::CavSpear | Kind::CavBow | Kind::General)
    }
}

const SKIN: [f32; 3] = [0.85, 0.68, 0.52];
const DARK: [f32; 3] = [0.12, 0.11, 0.1];
const WOOD: [f32; 3] = [0.4, 0.28, 0.16];
const STEEL: [f32; 3] = [0.7, 0.72, 0.75];
const HORSE: [f32; 3] = [0.35, 0.22, 0.13];

fn darker(c: [f32; 3], f: f32) -> [f32; 3] {
    [c[0] * f, c[1] * f, c[2] * f]
}

/// Detailed soldier model facing -Z, feet at y = 0.
pub fn soldier_mesh(kind: Kind, team: [f32; 3]) -> Mesh {
    let mut m = MeshB::default();
    let q = Quat::IDENTITY;
    let armour = darker(team, 0.7);
    let rider_y = if kind.mounted() { 1.05 } else { 0.0 };
    if kind.mounted() {
        // Horse.
        m.add_box(Vec3::new(0.0, 1.25, 0.0), Vec3::new(0.28, 0.32, 0.85), q, HORSE);
        for (x, z) in [(-0.18, -0.6), (0.18, -0.6), (-0.18, 0.6), (0.18, 0.6)] {
            m.add_box(Vec3::new(x, 0.5, z), Vec3::new(0.07, 0.5, 0.08), q, darker(HORSE, 0.8));
        }
        m.add_box(Vec3::new(0.0, 1.65, -0.95), Vec3::new(0.12, 0.35, 0.14), Quat::from_rotation_x(0.6), HORSE);
        m.add_box(Vec3::new(0.0, 1.9, -1.2), Vec3::new(0.1, 0.12, 0.25), q, darker(HORSE, 0.9));
        m.add_box(Vec3::new(0.0, 1.35, 0.95), Vec3::new(0.05, 0.3, 0.05), Quat::from_rotation_x(-0.4), DARK);
        // Caparison in team colour.
        m.add_box(Vec3::new(0.0, 1.3, 0.05), Vec3::new(0.3, 0.2, 0.5), q, armour);
    } else {
        m.add_box(Vec3::new(-0.1, 0.42, 0.0), Vec3::new(0.08, 0.42, 0.1), q, DARK);
        m.add_box(Vec3::new(0.1, 0.42, 0.0), Vec3::new(0.08, 0.42, 0.1), q, DARK);
    }
    let y = rider_y;
    // Torso (do armour), shoulders (sode), head, helmet.
    m.add_box(Vec3::new(0.0, y + 1.08, 0.0), Vec3::new(0.21, 0.28, 0.13), q, armour);
    m.add_box(Vec3::new(-0.27, y + 1.22, 0.0), Vec3::new(0.07, 0.12, 0.12), q, team);
    m.add_box(Vec3::new(0.27, y + 1.22, 0.0), Vec3::new(0.07, 0.12, 0.12), q, team);
    m.add_box(Vec3::new(0.0, y + 1.47, 0.0), Vec3::new(0.1, 0.11, 0.1), q, SKIN);
    let is_samurai = matches!(kind, Kind::Sword | Kind::Polearm | Kind::General | Kind::CavSpear | Kind::CavBow);
    if is_samurai {
        m.add_box(Vec3::new(0.0, y + 1.6, 0.0), Vec3::new(0.15, 0.06, 0.15), q, DARK);
        m.add_box(Vec3::new(0.0, y + 1.68, -0.1), Vec3::new(0.12, 0.05, 0.01), Quat::from_rotation_x(-0.4), [0.85, 0.7, 0.2]);
    } else {
        // Jingasa (conical hat).
        m.add_cone(Vec3::new(0.0, y + 1.55, 0.0), 0.26, 0.14, 8, DARK);
    }
    // Sashimono: back banner on a pole.
    let flag = if kind == Kind::General { [0.95, 0.8, 0.15] } else { team };
    m.add_box(Vec3::new(0.0, y + 1.75, 0.16), Vec3::new(0.015, 0.6, 0.015), q, WOOD);
    m.add_box(Vec3::new(0.0, y + 2.05, 0.18), Vec3::new(0.01, 0.3, 0.16), Quat::from_rotation_y(std::f32::consts::FRAC_PI_2), flag);
    // Weapons.
    match kind {
        Kind::Spear => m.add_box(Vec3::new(0.18, y + 1.15, -0.9), Vec3::new(0.02, 0.02, 1.9), Quat::from_rotation_x(-0.1), WOOD),
        Kind::CavSpear => m.add_box(Vec3::new(0.25, y + 1.3, -0.7), Vec3::new(0.02, 0.02, 1.5), Quat::from_rotation_x(-0.15), WOOD),
        Kind::Polearm => {
            m.add_box(Vec3::new(0.25, y + 1.2, -0.3), Vec3::new(0.02, 1.0, 0.02), Quat::from_rotation_x(-0.5), WOOD);
            m.add_box(Vec3::new(0.25, y + 2.05, -0.75), Vec3::new(0.02, 0.22, 0.04), Quat::from_rotation_x(-0.5), STEEL);
        }
        Kind::Sword | Kind::General => m.add_box(Vec3::new(0.25, y + 1.1, -0.35), Vec3::new(0.015, 0.03, 0.45), Quat::from_rotation_x(0.5), STEEL),
        Kind::Bow | Kind::CavBow => m.add_box(Vec3::new(-0.28, y + 1.2, -0.15), Vec3::new(0.015, 0.95, 0.03), q, WOOD),
        Kind::Gun => m.add_box(Vec3::new(0.15, y + 1.2, -0.5), Vec3::new(0.025, 0.025, 0.6), q, DARK),
    }
    m.build()
}

/// Cheap far-LOD soldier: one or two boxes.
pub fn soldier_lod_mesh(kind: Kind, team: [f32; 3]) -> Mesh {
    let mut m = MeshB::default();
    if kind.mounted() {
        m.add_box(Vec3::new(0.0, 1.1, 0.0), Vec3::new(0.25, 0.4, 0.85), Quat::IDENTITY, HORSE);
        m.add_box(Vec3::new(0.0, 2.0, 0.0), Vec3::new(0.2, 0.45, 0.15), Quat::IDENTITY, team);
    } else {
        m.add_box(Vec3::new(0.0, 0.85, 0.0), Vec3::new(0.21, 0.85, 0.14), Quat::IDENTITY, team);
    }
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

pub fn tree(m: &mut MeshB, base: Vec3, scale: f32, hue: f32) {
    let green = [0.13 + hue * 0.05, 0.28 + hue * 0.08, 0.12];
    m.add_cylinder(base, 0.22 * scale, 2.5 * scale, 5, WOOD);
    m.add_cone(base + Vec3::Y * 1.8 * scale, 2.2 * scale, 4.0 * scale, 7, green);
    m.add_cone(base + Vec3::Y * 3.8 * scale, 1.5 * scale, 3.2 * scale, 7, darker(green, 1.15));
}
