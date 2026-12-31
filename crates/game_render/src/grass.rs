//! Grass blades near the camera.
//!
//! One patch of blades is drawn on every tile around the camera, in a single
//! batch. The vertex shader puts the blades on the terrain, thins them out
//! with distance and leaves out roads, water, paddies and worn earth. Where
//! single blades get too small to see, larger patches of whole tufts take over.
use crate::ground::{matte_light, GroundExt};
use crate::palette::Palette;
use crate::stage::{hash01, View3d};
use crate::tuning::RenderTuning;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::primitives::{Frustum, Sphere};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::NotShadowCaster;
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};
use bevy::shader::ShaderRef;
use bevy::shape::ViewFrustum;
use game_core::camera::MainCam;
use game_core::session::BattleSession;
use game_core::state::AppState;
use sim_core::{Terrain, TerrainKind, Work};

pub type GrassMaterial = ExtendedMaterial<StandardMaterial, GrassExt>;

pub struct GrassPlugin;

impl Plugin for GrassPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "grass.wesl");
        app.add_plugins(MaterialPlugin::<GrassMaterial>::default());
    }
}

/// Metres from the camera at which the last blade is gone.
const REACH: f32 = 44.0;
/// Side of one patch in metres, and the blades on it.
const PATCH: f32 = 6.0;
const BLADES: u32 = 5000;
/// Shares of the blades that there are patch meshes with, most first.
const SHARES: [f32; 6] = [1.0, 0.7, 0.45, 0.25, 0.12, 0.05];

/// The same for tufts: they start where the blades thin out.
/// This far at the finest detail, see `RenderTuning::tuft_reach`.
const MIDDLE_REACH: f32 = 260.0;
const MIDDLE_PATCH: f32 = 24.0;
const TUFTS: u32 = 1120;
const TUFT_SHARES: [f32; 6] = [1.0, 0.65, 0.42, 0.24, 0.12, 0.04];
/// How far above the ground their patches are, which tells the shader.
const MIDDLE_MARK: f32 = 1.0;

/// Share of the tufts that stand `d` metres away, if the last ends at `reach`.
/// As in grass.wesl.
fn tufts_standing(d: f32, reach: f32) -> f32 {
    let from = reach * 0.467;
    let t = ((d - from) / (reach - from)).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// Share of the blades that still stand `d` metres away. As in grass.wesl.
fn standing(d: f32) -> f32 {
    let step = |a: f32, b: f32| {
        let t = ((d - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    (1.0 - step(7.0, 31.0)).max(0.10 * (1.0 - step(REACH * 0.62, REACH)))
}

/// The mesh with the fewest blades that still has all that stand on a patch
/// whose nearest corner is `d` metres away.
fn mesh_at(d: f32, density: f32) -> usize {
    // The shader leaves out a blade from 0.95 of its number on.
    let need = standing(d) * density / 0.95;
    SHARES.iter().rposition(|&s| s >= need).unwrap_or(0)
}

/// The same for tufts.
fn tufts_at(d: f32, density: f32, reach: f32) -> usize {
    let need = tufts_standing(d, reach) * density / 0.95;
    TUFT_SHARES.iter().rposition(|&s| s >= need).unwrap_or(0)
}

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GrassExt {
    /// Map width and depth, terrain cell size, reach.
    #[uniform(100)]
    params: Vec4,
    #[texture(101)]
    #[sampler(102)]
    masks: Handle<Image>,
    #[texture(103)]
    #[sampler(104)]
    noise: Handle<Image>,
    #[texture(105, sample_type = "float", filterable = false)]
    corners: Handle<Image>,
    #[texture(106)]
    wear: Handle<Image>,
    #[texture(107)]
    lie: Handle<Image>,
    /// Colours of green and of dry blades relative to the usual ones; w of the
    /// first is the dryness. See `Palette`.
    #[uniform(108)]
    grass: Vec4,
    #[uniform(109)]
    straw: Vec4,
    /// Snow, fallen leaves, how ripe the rice is, share of blades drawn.
    #[uniform(110)]
    season: Vec4,
    /// Where men stand, see contact.rs.
    #[texture(111)]
    contact: Handle<Image>,
    /// Share of the tufts drawn, and where the last one ends.
    #[uniform(112)]
    tufts: Vec4,
}

impl MaterialExtension for GrassExt {
    fn vertex_shader() -> ShaderRef {
        "embedded://game_render/grass.wesl".into()
    }
    fn fragment_shader() -> ShaderRef {
        "embedded://game_render/grass.wesl".into()
    }
    fn specialize(
        _: &MaterialExtensionPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _: &MeshVertexBufferLayoutRef,
        _: MaterialExtensionKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        matte_light(descriptor);
        Ok(())
    }
    /// Blades are too thin to matter for ambient occlusion and shadows, and
    /// would be drawn once more for each.
    fn enable_prepass() -> bool {
        false
    }
    fn enable_shadows() -> bool {
        false
    }
}

/// A tile of grass, by its place in the square around the camera.
#[derive(Component)]
pub(crate) struct Patch {
    at: IVec2,
    /// Of tufts, not of blades.
    middle: bool,
}

/// The full patch mesh and those with fewer blades.
#[derive(Resource)]
pub(crate) struct PatchMeshes {
    blades: [Handle<Mesh>; SHARES.len()],
    tufts: [Handle<Mesh>; TUFT_SHARES.len()],
}

pub fn spawn_grass(
    commands: &mut Commands,
    t: &Terrain,
    ground: &GroundExt,
    palette: &Palette,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<GrassMaterial>,
    corners: &Handle<Image>,
) {
    let blades = SHARES.map(|s| meshes.add(patch_mesh((BLADES as f32 * s) as u32)));
    let tufts = TUFT_SHARES.map(|s| meshes.add(tuft_mesh((TUFTS as f32 * s) as u32)));
    let kinds = [(false, blades[0].clone(), REACH / PATCH), (true, tufts[0].clone(), MIDDLE_REACH / MIDDLE_PATCH)];
    commands.insert_resource(PatchMeshes { blades, tufts });
    let material = materials.add(GrassMaterial {
        base: StandardMaterial { perceptual_roughness: 0.9, reflectance: 0.2, cull_mode: None, ..default() },
        extension: GrassExt {
            params: Vec4::new(t.width(), t.depth(), t.cell, REACH),
            masks: ground.masks.clone(),
            noise: ground.noise.clone(),
            corners: corners.clone(),
            wear: ground.wear.clone(),
            lie: ground.lie.clone(),
            contact: ground.contact.clone(),
            grass: palette.grass.extend(palette.dryness),
            straw: palette.straw.extend(0.0),
            season: Vec4::new(palette.snow, palette.leaves, palette.rice, 1.0),
            tufts: Vec4::new(1.0, MIDDLE_REACH, 0.0, 0.0),
        },
    });
    for (middle, mesh, n) in kinds {
        let n = n.ceil() as i32;
        let square = (-n..=n).flat_map(|y| (-n..=n).map(move |x| IVec2::new(x, y)));
        // Corners of the square are out of reach.
        for at in square.filter(|at| at.as_vec2().length() <= n as f32 + 0.5) {
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::default(),
                Visibility::Hidden,
                // The mesh's bounds say nothing about where the shader puts it.
                (NoFrustumCulling, NotShadowCaster),
                Patch { at, middle },
                View3d,
                DespawnOnExit(AppState::Battle),
            ));
        }
    }
}

/// Keeps the patches under the camera, on a fixed grid so that no blade moves.
pub(crate) fn follow_camera(
    session: Res<BattleSession>,
    tuning: Res<RenderTuning>,
    cam: Single<(&GlobalTransform, &Camera), With<MainCam>>,
    meshes: Res<PatchMeshes>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    mut q: Query<(&Patch, &mut Transform, &mut Visibility, &mut Mesh3d, &MeshMaterial3d<GrassMaterial>)>,
) {
    let density = tuning.grass_density;
    if let Some((.., material)) = q.iter().next() {
        let tufts = Vec4::new(tuning.tufts, tuning.tuft_reach, 0.0, 0.0);
        if materials.get(&material.0).is_some_and(|m| m.extension.season.w != density || m.extension.tufts != tufts) {
            if let Some(mut m) = materials.get_mut(&material.0) {
                m.extension.season.w = density;
                m.extension.tufts = tufts;
            }
        }
    }
    let t = &session.land.shape;
    let (tf, camera) = *cam;
    let eye = tf.translation();
    let view = Frustum(ViewFrustum::from_clip_from_world(&(camera.clip_from_view() * tf.to_matrix().inverse())));
    let height = eye.y - t.height_at(t.clamp_inside(sim_core::Vec2::new(eye.x, -eye.z)));
    for (patch, mut tf, mut vis, mut mesh, _) in &mut q {
        let (size, reach) = if patch.middle { (MIDDLE_PATCH, tuning.tuft_reach.min(MIDDLE_REACH)) } else { (PATCH, REACH) };
        let corner = ((eye.xz() / size).floor() + patch.at.as_vec2()) * size;
        let centre = corner + size * 0.5;
        let to = Vec3::new(centre.x - eye.x, -height, centre.y - eye.z);
        // Slack for the patch's own size, the slopes, and how far the camera
        // turns in a frame.
        let on_land = t.height_at(t.clamp_inside(sim_core::Vec2::new(centre.x, -centre.y)));
        let around = Sphere { center: Vec3::new(centre.x, on_land, centre.y).into(), radius: size * 0.85 + 2.0 };
        let seen = tuning.grass && to.length() < reach + size && view.intersects_sphere(&around, false);
        vis.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        // Slack here too, for what slopes do to the distance.
        let near = to.length() - size;
        let right = if patch.middle {
            &meshes.tufts[tufts_at(near, tuning.tufts, tuning.tuft_reach)]
        } else {
            &meshes.blades[mesh_at(near, density)]
        };
        if mesh.0 != *right {
            mesh.0 = right.clone();
        }
        tf.set_if_neq(Transform::from_xyz(corner.x, if patch.middle { MIDDLE_MARK } else { 0.0 }, corner.y));
    }
}

/// Blades in tufts. Position: offset from the root; UV: the root; red: 0 for
/// the last blade to disappear, 1 for the first; green: a number that a whole
/// tuft shares; alpha: 0 at the root, 1 at the tip. `count` keeps only those that last longest.
fn patch_mesh(count: u32) -> Mesh {
    const PER_TUFT: u32 = 7;
    let (mut pos, mut nor, mut uv, mut col, mut idx) = (vec![], vec![], vec![], vec![], vec![]);
    for i in 0..count {
        let r = |salt| hash01(i, salt);
        // Whole tufts would vanish at once if the blades of one came in a row.
        let tuft = i % (BLADES / PER_TUFT);
        let around = r(33) * std::f32::consts::TAU;
        let spread = Vec2::from_angle(around) * r(34) * 0.17;
        let root = (Vec2::new(hash01(tuft, 31), hash01(tuft, 32)) * PATCH + spread).rem_euclid(Vec2::splat(PATCH));
        let side = Vec2::from_angle(r(35) * std::f32::consts::TAU);
        // Many short ones under a few long ones.
        let height = 0.12 + 0.22 * r(36) * r(39).sqrt();
        let lean = Vec2::from_angle(around) * height * (0.15 + 0.55 * r(37));
        let half = side * (0.009 + 0.007 * r(38));
        let base = pos.len() as u32;
        let bend = lean * 0.35;
        for (at, y, tip) in [
            (-half, 0.0, 0.0),
            (half, 0.0, 0.0),
            (bend - half * 0.75, height * 0.55, 0.55),
            (bend + half * 0.75, height * 0.55, 0.55),
            (lean, height, 1.0),
        ] {
            pos.push([at.x, y, at.y]);
            nor.push([-side.y, 0.0, side.x]);
            uv.push(root.to_array());
            col.push([i as f32 / BLADES as f32, hash01(tuft, 40), 1.0, tip]);
        }
        idx.extend([0, 1, 3, 0, 3, 2, 2, 3, 4].map(|k| base + k));
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// Tufts of a few broad blades that lean apart. The vertices hold what those of
/// `patch_mesh` do.
fn tuft_mesh(count: u32) -> Mesh {
    const PER_TUFT: u32 = 6;
    let (mut pos, mut nor, mut uv, mut col) = (vec![], vec![], vec![], vec![]);
    for i in 0..count {
        let root = Vec2::new(hash01(i, 41), hash01(i, 42)) * MIDDLE_PATCH;
        let size = 0.75 + 0.5 * hash01(i, 43);
        for k in 0..PER_TUFT {
            let r = |salt| hash01(i * PER_TUFT + k, salt);
            let out = Vec2::from_angle((k as f32 + 0.8 * r(44)) / PER_TUFT as f32 * std::f32::consts::TAU);
            let foot = out * 0.22 * r(45) * size;
            let half = Vec2::from_angle(r(46) * std::f32::consts::PI) * 0.048 * size;
            let tip = foot + out * (0.08 + 0.24 * r(47)) * size;
            let height = (0.14 + 0.18 * r(48)) * size;
            for (at, y, up) in [(foot - half, 0.0, 0.0), (foot + half, 0.0, 0.0), (tip, height, 1.0)] {
                pos.push([at.x, y, at.y]);
                nor.push([out.x, 0.0, out.y]);
                uv.push(root.to_array());
                col.push([i as f32 / TUFTS as f32, hash01(i, 40), 1.0, up]);
            }
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
}

/// Per terrain corner: height, and how much grass grows there (0..1).
pub fn corner_image(t: &Terrain) -> Image {
    let grows = |cx: usize, cy: usize| match t.ground_kind(cx, cy) {
        _ if !matches!(t.work_cell(cx, cy), Work::None | Work::Bridge { .. } | Work::Palisade) => 0.0,
        TerrainKind::ShallowWater | TerrainKind::DeepWater => 0.0,
        TerrainKind::Rough => 0.4,
        // The masks deal with the rest, more finely.
        _ => 1.0,
    };
    let mut data = Vec::with_capacity((t.cols + 1) * (t.rows + 1) * 8);
    for y in 0..=t.rows {
        for x in 0..=t.cols {
            let cells = [y.saturating_sub(1), y.min(t.rows - 1)].map(|cy| [x.saturating_sub(1), x.min(t.cols - 1)].map(|cx| grows(cx, cy)));
            let growth = cells.iter().flatten().fold(1.0f32, |a, b| a.min(*b));
            data.extend(t.vertex_h(x, y).to_le_bytes());
            data.extend(growth.to_le_bytes());
        }
    }
    let size = Extent3d { width: t.cols as u32 + 1, height: t.rows as u32 + 1, depth_or_array_layers: 1 };
    Image::new(size, TextureDimension::D2, data, TextureFormat::Rg32Float, RenderAssetUsages::RENDER_WORLD)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_patch_lacks_blades() {
        for density in [0.3, 0.55, 1.0] {
            for d in 0..70 {
                let share = SHARES[mesh_at(d as f32, density)];
                assert!(share >= (standing(d as f32) * density / 0.95).min(1.0), "{d} m at {density}");
            }
            assert!(mesh_at(45.0, density) > mesh_at(5.0, density), "fewer far away");
            for (d, reach) in (0..270).flat_map(|d| [(d as f32, 150.0), (d as f32, MIDDLE_REACH)]) {
                let share = TUFT_SHARES[tufts_at(d, density, reach)];
                assert!(share >= (tufts_standing(d, reach) * density / 0.95).min(1.0), "tufts, {d} m of {reach} at {density}");
            }
        }
    }

    #[test]
    fn no_grass_in_the_river() {
        let mut map = sim_core::MapDef::test_field();
        map.rivers = vec![sim_core::mapgen::River { points: vec![(0.0, 400.0), (800.0, 400.0)], width: 24.0, deep: false, fords: vec![] }];
        let t = map.build();
        let data = corner_image(&t).data.unwrap();
        let growth = |x: usize, y: usize| {
            let o = (y * (t.cols + 1) + x) * 8 + 4;
            f32::from_le_bytes(data[o..o + 4].try_into().unwrap())
        };
        let middle = (400.0 / t.cell) as usize;
        assert_eq!(growth(50, middle), 0.0);
        assert_eq!(growth(50, middle + 30), 1.0);
    }
}
