//! Models read back from their files, to find out where a shot strikes them,
//! where flames can stand on them, and what they break into.
use crate::nature::{NatureModels, Plant, Planted};
use crate::stage::hash01;
use bevy::asset::RenderAssetUsages;
use bevy::mesh::VertexAttributeValues;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use std::sync::Arc;

/// Numbers of the textures in `LAYERS` of castle_paint.py, plus one.
pub(crate) const ISHIGAKI: i32 = 1;
pub(crate) const TILES: i32 = 2;
const STOREY: i32 = 3;
const STONE: i32 = 6;
const TRIM: i32 = 7;
/// Faces that only cast shadows, see `PASSES` in nature.py.
const SHADOW: i32 = 2;
/// Triangles of a model whose longest side is this much larger than the pieces
/// it breaks into are cut in two.
const COARSE: f32 = 1.5;

#[derive(Clone, Copy, Debug)]
struct Corner {
    pos: Vec3,
    normal: Vec3,
    uv: Vec2,
    passes: Vec2,
    color: Vec4,
}

impl Corner {
    fn between(a: &Corner, b: &Corner) -> Corner {
        Corner {
            pos: (a.pos + b.pos) * 0.5,
            normal: (a.normal + b.normal).normalize_or(a.normal),
            uv: (a.uv + b.uv) * 0.5,
            passes: a.passes,
            color: (a.color + b.color) * 0.5,
        }
    }
}

/// The triangles of a model that can be seen.
pub(crate) struct Solid(Vec<[Corner; 3]>);

/// Something that came off a model, around its own middle.
pub(crate) struct Chunk {
    pub mesh: Mesh,
    /// Where its middle was.
    pub at: Vec3,
    pub radius: f32,
}

/// Where a ray meets a model.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Struck {
    pub at: Vec3,
    /// Towards where the ray came from.
    pub normal: Vec3,
    pub layer: i32,
}

/// Where a flame can stand.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Seat {
    pub at: Vec3,
    pub normal: Vec3,
    /// It comes out of a window.
    pub window: bool,
}

fn layer_of(t: &[Corner; 3]) -> i32 {
    (t[0].passes.x + 0.5) as i32 / 4
}

fn area(t: &[Corner; 3]) -> f32 {
    (t[1].pos - t[0].pos).cross(t[2].pos - t[0].pos).length() * 0.5
}

impl Solid {
    pub(crate) fn of(mesh: &Mesh) -> Option<Solid> {
        let vec3 = |a| mesh.attribute(a).and_then(|v: &VertexAttributeValues| v.as_float3());
        let (pos, normal) = (vec3(Mesh::ATTRIBUTE_POSITION)?, vec3(Mesh::ATTRIBUTE_NORMAL)?);
        let Some(VertexAttributeValues::Float32x2(uv)) = mesh.attribute(Mesh::ATTRIBUTE_UV_0) else { return None };
        let Some(VertexAttributeValues::Float32x2(passes)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { return None };
        let Some(VertexAttributeValues::Float32x4(color)) = mesh.attribute(Mesh::ATTRIBUTE_COLOR) else { return None };
        let corner = |i: usize| Corner {
            pos: pos[i].into(),
            normal: normal[i].into(),
            uv: uv[i].into(),
            passes: passes[i].into(),
            color: color[i].into(),
        };
        let idx: Vec<usize> = mesh.indices()?.iter().collect();
        let all = idx.as_chunks::<3>().0.iter().map(|t| [corner(t[0]), corner(t[1]), corner(t[2])]);
        Some(Solid(all.filter(|t| (t[0].passes.x + 0.5) as i32 % 4 != SHADOW && area(t) > 1e-6).collect()))
    }

    /// The first thing on the way from `from` along `way`, whose length is how
    /// far to look.
    pub(crate) fn ray(&self, from: Vec3, way: Vec3) -> Option<Struck> {
        let mut best: Option<(f32, &[Corner; 3])> = None;
        for t in &self.0 {
            let (e1, e2) = (t[1].pos - t[0].pos, t[2].pos - t[0].pos);
            let p = way.cross(e2);
            let det = e1.dot(p);
            if det.abs() < 1e-9 {
                continue;
            }
            let s = from - t[0].pos;
            let u = s.dot(p) / det;
            let q = s.cross(e1);
            let (v, far) = (way.dot(q) / det, e2.dot(q) / det);
            if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && (0.0..=best.map_or(1.0, |b| b.0)).contains(&far) {
                best = Some((far, t));
            }
        }
        best.map(|(far, t)| {
            let n = (t[1].pos - t[0].pos).cross(t[2].pos - t[0].pos).normalize();
            Struck { at: from + way * far, normal: if n.dot(way) > 0.0 { -n } else { n }, layer: layer_of(t) }
        })
    }

    /// Breaks whatever lies above `floor` into pieces about `size` across.
    pub(crate) fn chunks(&self, size: f32, floor: f32, seed: u32) -> Vec<Chunk> {
        let mut todo = self.0.clone();
        let mut parts: HashMap<IVec3, Vec<[Corner; 3]>> = HashMap::default();
        while let Some(t) = todo.pop() {
            let side = |k: usize| t[k].pos.distance(t[(k + 1) % 3].pos);
            let long = (0..3).max_by(|a, b| side(*a).total_cmp(&side(*b))).unwrap();
            if side(long) > size * COARSE {
                let (a, b, c) = (t[long], t[(long + 1) % 3], t[(long + 2) % 3]);
                let m = Corner::between(&a, &b);
                todo.extend([[a, m, c], [m, b, c]]);
                continue;
            }
            let middle = (t[0].pos + t[1].pos + t[2].pos) / 3.0;
            if middle.y < floor {
                continue;
            }
            // The nearest of a lattice of points that have all been shifted.
            let cell = (middle / size).floor().as_ivec3();
            let near = (0..27).map(|k| cell + IVec3::new(k % 3 - 1, k / 3 % 3 - 1, k / 9 - 1)).min_by(|a, b| {
                let far = |c: &IVec3| {
                    let id = (c.x.wrapping_mul(73856093) ^ c.y.wrapping_mul(19349663) ^ c.z.wrapping_mul(83492791)) as u32 ^ seed;
                    let off = Vec3::new(hash01(id, 400), hash01(id, 401), hash01(id, 402));
                    ((c.as_vec3() + off) * size).distance_squared(middle)
                };
                far(a).total_cmp(&far(b))
            });
            parts.entry(near.unwrap()).or_default().push(t);
        }
        let mut parts: Vec<_> = parts.into_iter().collect();
        parts.sort_by_key(|(c, _)| c.to_array());
        parts.into_iter().map(|(_, t)| chunk(&t)).collect()
    }

    /// Places for up to `n` flames: out of windows, along eaves and ridges, and
    /// where it is made of wood or straw.
    pub(crate) fn seats(&self, n: usize, seed: u32) -> Vec<Seat> {
        let top = self.0.iter().flatten().map(|c| c.pos.y).fold(f32::MIN, f32::max).max(0.1);
        let mut sum = 0.0;
        let weights: Vec<f32> = self
            .0
            .iter()
            .map(|t| {
                let much = match layer_of(t) {
                    // Stones don't burn.
                    ISHIGAKI | STONE => 0.0,
                    TRIM => 3.0,
                    STOREY => 1.6,
                    _ => 1.0,
                };
                // Nobody sees the fire under a floor.
                let up = (t[0].normal + t[1].normal + t[2].normal).y / 3.0;
                sum += if up < -0.7 { 0.0 } else { much * area(t) };
                sum
            })
            .collect();
        let mut out = Vec::new();
        if sum <= 0.0 {
            return out;
        }
        for k in 0..n as u32 * 14 {
            if out.len() >= n {
                break;
            }
            let r = |salt| hash01(seed.wrapping_mul(977) ^ k, salt);
            let i = weights.partition_point(|w| *w < r(410) * sum).min(self.0.len() - 1);
            let t = &self.0[i];
            let (mut u, mut v) = (r(411), r(412));
            if u + v > 1.0 {
                (u, v) = (1.0 - u, 1.0 - v);
            }
            let mix = |f: fn(&Corner) -> Vec3| f(&t[0]) * (1.0 - u - v) + f(&t[1]) * u + f(&t[2]) * v;
            let (at, normal) = (mix(|c| c.pos), mix(|c| c.normal).normalize_or(Vec3::Y));
            let uv = t[0].uv * (1.0 - u - v) + t[1].uv * u + t[2].uv * v;
            let window = if layer_of(t) == STOREY {
                // As `window` in castle.wesl.
                let off = ((uv.x * 4.0).rem_euclid(1.0) - 0.5).abs().max(((1.0 - uv.y) - 0.64).abs() * 1.5);
                if off > 0.19 {
                    continue;
                }
                true
            } else {
                // Fire climbs: most of it is near the top of what burns.
                if r(413) > 0.25 + 0.75 * at.y / top {
                    continue;
                }
                false
            };
            out.push(Seat { at, normal, window });
        }
        out
    }
}

fn chunk(t: &[[Corner; 3]]) -> Chunk {
    let all = || t.iter().flatten();
    let (min, max) = all().fold((Vec3::MAX, Vec3::MIN), |(a, b), c| (a.min(c.pos), b.max(c.pos)));
    let at = (min + max) * 0.5;
    // castle.wesl paints fitted stones by where they stand, which would make them
    // swim on something that moves.
    let passes = |c: &Corner| {
        if (c.passes.x + 0.5) as i32 / 4 == ISHIGAKI {
            [c.passes.x + 4.0 * (STONE - ISHIGAKI) as f32, c.passes.y]
        } else {
            c.passes.to_array()
        }
    };
    let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, all().map(|c| (c.pos - at).to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, all().map(|c| c.normal.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, all().map(|c| c.uv.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, all().map(passes).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, all().map(|c| c.color.to_array()).collect::<Vec<_>>())
        .with_inserted_indices(Indices::U32((0..t.len() as u32 * 3).collect()));
    Chunk { mesh, at, radius: (max - min).length() * 0.5 }
}

/// The models that were needed so far.
#[derive(Resource, Default)]
pub(crate) struct Solids(HashMap<(Plant, usize), Arc<Solid>>);

impl Solids {
    /// One of a middling level of detail: fine enough, and quick to go through.
    pub(crate) fn get(&mut self, models: &NatureModels, meshes: &Assets<Mesh>, plant: Plant, shape: usize) -> Option<Arc<Solid>> {
        if let Some(s) = self.0.get(&(plant, shape)) {
            return Some(s.clone());
        }
        let solid = Arc::new(Solid::of(meshes.get(&models.mesh(&Planted::near(plant, shape)))?)?);
        self.0.insert((plant, shape), solid.clone());
        Some(solid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A closed box that shows one layer.
    fn block(half: Vec3, layer: i32) -> Solid {
        let mesh = Cuboid::from_size(half * 2.0).mesh().build();
        let n = mesh.count_vertices();
        let mesh = mesh
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, vec![[4.0 * layer as f32, 0.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, vec![[1.0f32; 4]; n]);
        Solid::of(&mesh).unwrap()
    }

    #[test]
    fn a_shot_strikes_the_side_it_comes_from() {
        let s = block(Vec3::new(4.0, 3.0, 2.0), TILES);
        let hit = s.ray(Vec3::new(0.5, 1.0, 9.0), Vec3::NEG_Z * 20.0).unwrap();
        assert!(hit.at.distance(Vec3::new(0.5, 1.0, 2.0)) < 1e-4 && hit.normal.distance(Vec3::Z) < 1e-4 && hit.layer == TILES);
        assert!(s.ray(Vec3::new(0.5, 1.0, 9.0), Vec3::NEG_Z * 5.0).is_none(), "it doesn't get there");
        assert!(s.ray(Vec3::new(0.5, 9.0, 9.0), Vec3::NEG_Z * 20.0).is_none(), "too high");
    }

    #[test]
    fn nothing_is_lost_when_it_breaks() {
        let s = block(Vec3::new(6.0, 4.0, 3.0), ISHIGAKI);
        let whole: f32 = s.0.iter().map(area).sum();
        let parts = s.chunks(2.0, -9.0, 5);
        assert!((20..200).contains(&parts.len()), "{} pieces", parts.len());
        let mut left = 0.0;
        for c in &parts {
            assert!(c.radius < 2.0 * 2.5, "a piece {} m large", c.radius);
            let Some(pos) = c.mesh.attribute(Mesh::ATTRIBUTE_POSITION).and_then(|a| a.as_float3()) else { panic!() };
            left += pos
                .chunks(3)
                .map(|t| (Vec3::from(t[1]) - Vec3::from(t[0])).cross(Vec3::from(t[2]) - Vec3::from(t[0])).length() * 0.5)
                .sum::<f32>();
            let Some(VertexAttributeValues::Float32x2(p)) = c.mesh.attribute(Mesh::ATTRIBUTE_UV_1) else { panic!() };
            assert!(p.iter().all(|p| p[0] as i32 / 4 == STONE), "fitted stones would swim");
        }
        assert!((left / whole - 1.0).abs() < 0.01, "{left} of {whole}");
        assert!(s.chunks(2.0, 0.0, 5).iter().all(|c| c.at.y > -1.5), "what is below the floor stays");
    }

    #[test]
    fn flames_stand_on_what_burns() {
        assert!(block(Vec3::ONE, STONE).seats(20, 1).is_empty(), "stones don't");
        let seats = block(Vec3::new(5.0, 3.0, 2.0), TILES).seats(30, 1);
        assert_eq!(seats.len(), 30);
        for s in &seats {
            let off = (s.at.abs() - Vec3::new(5.0, 3.0, 2.0)).max_element();
            assert!(off.abs() < 1e-3, "{s:?} is not on it");
        }
        assert!(seats.iter().filter(|s| s.at.y > 0.0).count() > 15, "most near the top");
    }
}
