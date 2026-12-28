//! Unit banners: nobori with the clan's crest and the unit's symbol.
//!
//! All banners share one mesh and one material; what differs travels in the
//! [`MeshTag`]. The vertex shader lets the cloth wave.
use crate::meshes::{lin, MeshB};
use crate::render3d::w3;
use crate::stage::{hash01, View3d};
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::image::{ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;
use game_core::camera::MainCam;
use game_core::session::{BattleSession, Selection};
use game_core::state::AppState;
use game_core::symbols::{self, Symbol};
use sim_core::{TimeOfDay, UnitId, Weather};

pub type BannerMaterial = ExtendedMaterial<StandardMaterial, BannerExt>;

pub struct BannerPlugin;

impl Plugin for BannerPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "banner.wesl");
        app.add_plugins(MaterialPlugin::<BannerMaterial>::default());
    }
}

const SHADER: &str = "embedded://game_render/banner.wesl";

#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct BannerExt {
    #[uniform(100)]
    params: BannerParams,
    #[texture(101)]
    #[sampler(102)]
    symbols: Handle<Image>,
}

#[derive(ShaderType, Clone, Debug)]
struct BannerParams {
    clans: [Vec4; 2],
    /// x: whether lanterns burn, y: how hard the wind blows.
    air: Vec4,
}

impl MaterialExtension for BannerExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    /// They fade by leaving out pixels, which must not hide what is behind.
    fn enable_prepass() -> bool {
        false
    }
}

#[derive(Component)]
pub struct Banner3d(UnitId);

/// Where the lantern hangs, in the banner's own space.
pub const LANTERN: Vec3 = Vec3::new(-0.34, 3.5, 0.0);

/// Bits: 0-3 symbol, 4 side, 5 selected, 6 routing, 8-15 phase of the wind.
/// Must match `banner.wesl`.
fn banner_tag(symbol: Symbol, side: u8, marked: bool, routing: bool, phase: u8) -> MeshTag {
    MeshTag::new(symbol as u32 | (side as u32) << 4 | (marked as u32) << 5 | (routing as u32) << 6 | (phase as u32) << 8)
}

pub fn spawn_banners(
    commands: &mut Commands,
    session: &BattleSession,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<BannerMaterial>,
    images: &mut Assets<Image>,
) {
    let setup = &session.battle.setup;
    let clans = [0, 1].map(|side| Vec4::from_array(lin(crate::stage::dyed(setup.armies[side].color))));
    let wind = if setup.weather == Weather::Fog { 0.55 } else { 1.0 };
    let material = materials.add(BannerMaterial {
        base: StandardMaterial { perceptual_roughness: 0.9, reflectance: 0.2, cull_mode: None, double_sided: true, ..default() },
        extension: BannerExt {
            params: BannerParams { clans, air: Vec4::new((setup.time_of_day == TimeOfDay::Night) as u32 as f32, wind, 0.0, 0.0) },
            symbols: images.add(symbol_image()),
        },
    });
    let mesh = meshes.add(banner_mesh());
    for u in &session.battle.units {
        commands.spawn((
            Mesh3d(mesh.clone()),
            MeshMaterial3d(material.clone()),
            MeshTag::default(),
            Transform::from_translation(w3(&session.land.shape, u.centroid, 0.0)),
            Banner3d(u.id),
            View3d,
            DespawnOnExit(AppState::Battle),
        ));
    }
}

pub fn sync_banners(
    session: Res<BattleSession>,
    selection: Res<Selection>,
    time: Res<Time>,
    cam: Single<&Transform, (With<MainCam>, Without<Banner3d>)>,
    mut q: Query<(&Banner3d, &mut Transform, &mut Visibility, &mut MeshTag)>,
) {
    let b = &session.battle;
    for (Banner3d(id), mut tf, mut vis, mut tag) in &mut q {
        let u = &b.units[*id as usize];
        if u.alive == 0 || !session.unit_visible(*id) {
            vis.set_if_neq(Visibility::Hidden);
            continue;
        }
        vis.set_if_neq(Visibility::Inherited);
        let def = &b.defs.defs[u.def];
        let at = w3(&session.land.shape, u.centroid - u.facing * 2.0, if def.class.is_cavalry() { 1.0 } else { 0.0 });
        // The bearer keeps the cloth in the wind so that it can be read.
        let to_eye = cam.translation - at;
        let mut rot = Quat::from_rotation_y(to_eye.x.atan2(to_eye.z));
        if u.is_routing() {
            rot *= Quat::from_rotation_z(0.35 + (time.elapsed_secs() * 3.0).sin() * 0.1);
        }
        let marked = selection.units.contains(id) || selection.hovered == Some(*id);
        tf.set_if_neq(Transform { translation: at, rotation: rot, scale: Vec3::splat(if marked { 1.3 } else { 1.0 }) });
        let phase = (hash01(*id, 60) * 255.0) as u8;
        tag.set_if_neq(banner_tag(Symbol::of(def), u.side, marked, u.is_routing(), phase));
    }
}

/// All symbols, with the smaller copies that keep them clean far away.
fn symbol_image() -> Image {
    const CELL: usize = 128;
    const MIPS: u32 = 6;
    let mut data = Vec::new();
    for mip in 0..MIPS {
        data.extend(symbols::sheet(CELL >> mip).2);
    }
    let size = Extent3d { width: (CELL * symbols::COLUMNS) as u32, height: (CELL * symbols::ROWS) as u32, depth_or_array_layers: 1 };
    let mut image = Image::new_uninit(size, TextureDimension::D2, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    image.data = Some(data);
    image.texture_descriptor.mip_level_count = MIPS;
    image.sampler =
        ImageSampler::Descriptor(ImageSamplerDescriptor { mipmap_filter: ImageFilterMode::Linear, ..ImageSamplerDescriptor::linear() });
    image
}

/// Width and height of the cloth, and the height of its top edge.
const CLOTH: Vec2 = Vec2::new(1.2, 3.7);
const TOP: f32 = 8.9;

/// Facing +z. UV runs right and down over the cloth. Red marks the cloth, green
/// the lantern, blue gilding.
fn banner_mesh() -> Mesh {
    const ACROSS: usize = 8;
    const DOWN: usize = 14;
    // The pole, its crossbar and the lantern, with their colours as marks.
    let mut wood = MeshB::default();
    wood.add_cylinder(Vec3::ZERO, 0.045, 9.1, 6, [0.0; 3]);
    wood.add_box(Vec3::new(CLOTH.x * 0.5, TOP + 0.03, 0.0), Vec3::new(CLOTH.x * 0.5 + 0.06, 0.025, 0.025), Quat::IDENTITY, [0.0; 3]);
    wood.add_blob(Vec3::new(0.0, 9.16, 0.0), Vec3::new(0.09, 0.13, 0.09), 6, [0.0, 0.0, 1.0]);
    wood.add_blob(LANTERN, Vec3::new(0.19, 0.30, 0.19), 8, [0.0, 1.0, 0.0]);
    let (mut pos, mut nor, mut col, mut idx) = wood.parts();
    let mut uv = vec![[0.0f32; 2]; pos.len()];
    let first = pos.len() as u32;
    for y in 0..=DOWN {
        for x in 0..=ACROSS {
            let at = Vec2::new(x as f32 / ACROSS as f32, y as f32 / DOWN as f32);
            pos.push([at.x * CLOTH.x, TOP - at.y * CLOTH.y, 0.0]);
            nor.push([0.0, 0.0, 1.0]);
            col.push([1.0, 0.0, 0.0, 1.0]);
            uv.push(at.to_array());
        }
    }
    for y in 0..DOWN as u32 {
        for x in 0..ACROSS as u32 {
            let a = first + y * (ACROSS as u32 + 1) + x;
            let c = a + ACROSS as u32 + 1;
            idx.extend([a, c, c + 1, a, c + 1, a + 1]);
        }
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uv)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_do_not_overlap() {
        let all = [
            banner_tag(Symbol::Coins, 0, false, false, 0),
            banner_tag(Symbol::Spear, 1, false, false, 0),
            banner_tag(Symbol::Spear, 0, true, false, 0),
            banner_tag(Symbol::Spear, 0, false, true, 0),
            banner_tag(Symbol::Spear, 0, false, false, 255),
        ];
        assert_eq!(all.iter().map(|t| t.value).sum::<u32>(), all.iter().fold(0, |a, t| a | t.value));
        assert!(Symbol::ALL.len() <= 16);
    }

    #[test]
    fn symbols_have_every_mip() {
        let image = symbol_image();
        let texels: u32 = (0..image.texture_descriptor.mip_level_count).map(|m| (image.width() >> m) * (image.height() >> m)).sum();
        assert_eq!(image.data.unwrap().len(), texels as usize);
    }
}
