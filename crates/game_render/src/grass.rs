//! Grass blades near the camera.
//!
//! One patch of blades is drawn on every tile around the camera, in a single
//! batch. The vertex shader puts the blades on the terrain, thins them out
//! with distance and leaves out roads, water, paddies and worn earth.
use crate::ground::{matte_light, GroundExt};
use crate::palette::Palette;
use crate::render3d::{hash01, View3d};
use crate::tuning::RenderTuning;
use bevy::asset::{embedded_asset, RenderAssetUsages};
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
const REACH: f32 = 62.0;
/// Side of one patch in metres, and the blades on it.
const PATCH: f32 = 6.0;
const BLADES: u32 = 5000;
/// Shares of the blades that there are patch meshes with, most first.
const SHARES: [f32; 6] = [1.0, 0.7, 0.45, 0.25, 0.12, 0.05];

/// Share of the blades that still stand `d` metres away. As in grass.wesl.
fn standing(d: f32) -> f32 {
    let step = |a: f32, b: f32| {
        let t = ((d - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    (1.0 - step(7.0, 34.0)).max(0.10 * (1.0 - step(REACH * 0.62, REACH)))
}

/// The mesh with the fewest blades that still has all that stand on a patch
/// whose nearest corner is `d` metres away.
fn mesh_at(d: f32, density: f32) -> usize {
    // The shader leaves out a blade from 0.95 of its number on.
    let need = standing(d) * density / 0.95;
    SHARES.iter().rposition(|&s| s >= need).unwrap_or(0)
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
pub(crate) struct Patch(IVec2);

/// The full patch mesh and those with fewer blades.
#[derive(Resource)]
pub(crate) struct PatchMeshes([Handle<Mesh>; SHARES.len()]);

pub fn spawn_grass(
    commands: &mut Commands,
    t: &Terrain,
    ground: &GroundExt,
    palette: &Palette,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<GrassMaterial>,
    corners: &Handle<Image>,
) {
    let patches = SHARES.map(|s| meshes.add(patch_mesh((BLADES as f32 * s) as u32)));
    let mesh = patches[0].clone();
    commands.insert_resource(PatchMeshes(patches));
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
        },
    });
    let n = (REACH / PATCH).ceil() as i32;
    for y in -n..=n {
        for x in -n..=n {
            // Corners of the square are out of reach.
            if Vec2::new(x as f32, y as f32).length() > n as f32 + 0.5 {
                continue;
            }
            commands.spawn((
                Mesh3d(mesh.clone()),
                MeshMaterial3d(material.clone()),
                Transform::default(),
                Visibility::Hidden,
                // The mesh's bounds say nothing about where the shader puts it.
                (NoFrustumCulling, NotShadowCaster),
                Patch(IVec2::new(x, y)),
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
    cam: Single<&GlobalTransform, With<MainCam>>,
    meshes: Res<PatchMeshes>,
    mut materials: ResMut<Assets<GrassMaterial>>,
    mut q: Query<(&Patch, &mut Transform, &mut Visibility, &mut Mesh3d, &MeshMaterial3d<GrassMaterial>)>,
) {
    let density = tuning.grass_density;
    if let Some((.., material)) = q.iter().next() {
        if materials.get(&material.0).is_some_and(|m| m.extension.season.w != density) {
            if let Some(mut m) = materials.get_mut(&material.0) {
                m.extension.season.w = density;
            }
        }
    }
    let t = &session.land.shape;
    let eye = cam.translation();
    let (ahead, center) = (cam.forward().as_vec3(), (eye.xz() / PATCH).floor());
    let height = eye.y - t.height_at(t.clamp_inside(sim_core::Vec2::new(eye.x, -eye.z)));
    for (Patch(at), mut tf, mut vis, mut mesh, _) in &mut q {
        let corner = (center + at.as_vec2()) * PATCH;
        let middle = corner + PATCH * 0.5;
        let to = Vec3::new(middle.x - eye.x, -height, middle.y - eye.z);
        // Slack for the patch's own size and the slopes.
        let seen = tuning.grass && to.length() < REACH + PATCH && to.dot(ahead) > -PATCH;
        vis.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        // Slack here too, for what slopes do to the distance.
        mesh.set_if_neq(Mesh3d(meshes.0[mesh_at(to.length() - PATCH, density)].clone()));
        tf.set_if_neq(Transform::from_xyz(corner.x, 0.0, corner.y));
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
