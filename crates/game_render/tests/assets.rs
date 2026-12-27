//! What can be checked of the art without a GPU: that every file loads, and
//! that it has the size it was budgeted for.
use bevy::asset::LoadState;
use bevy::asset::RenderAssetUsages;
use bevy::gltf::{GltfAssetLabel, GltfPlugin};
use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use bevy::mesh::{MeshPlugin, VertexAttributeValues};
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::world_serialization::WorldSerializationPlugin;
use game_render::soldier_model::{ClipTable, Weapon, LEVELS};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn texture(name: &str, is_srgb: bool) -> Image {
    let bytes = std::fs::read(assets().join("textures").join(name)).unwrap();
    let kind = ImageType::Extension("ktx2");
    Image::from_buffer(&bytes, kind, CompressedImageFormats::BC, is_srgb, ImageSampler::Default, RenderAssetUsages::MAIN_WORLD)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn ground_textures_load() {
    for (name, format) in [("ground_color.ktx2", TextureFormat::Bc3RgbaUnormSrgb), ("ground_normal.ktx2", TextureFormat::Bc5RgUnorm)] {
        let d = texture(name, format.is_srgb()).texture_descriptor;
        assert_eq!(d.format, format, "{name}");
        assert_eq!((d.size.width, d.size.height, d.size.depth_or_array_layers), (1024, 1024, 6), "{name}");
        assert_eq!(d.mip_level_count, 11, "{name}: needs every mip, or the distance shimmers");
    }
}

#[test]
fn soldier_textures_load() {
    for (name, format) in [("ashigaru_color.ktx2", TextureFormat::Bc3RgbaUnormSrgb), ("ashigaru_surface.ktx2", TextureFormat::Rgba8Unorm)] {
        let d = texture(name, format.is_srgb()).texture_descriptor;
        assert_eq!(
            (d.format, d.size.width, d.size.height, d.mip_level_count),
            (format, 1024, 1024, 6),
            "{name}: smaller mips would mix the parts of the atlas"
        );
    }
}

#[test]
fn clips_lie_inside_the_animation() {
    let table = ClipTable::load(&assets()).unwrap();
    let d = texture("ashigaru_anim.ktx2", false).texture_descriptor;
    assert_eq!(d.format, TextureFormat::Rgba16Float);
    assert_eq!(d.size.width, table.bones * 3, "three texels a bone");
    let mut clips: Vec<_> = table.clips.values().flatten().collect();
    clips.sort_by_key(|c| c.first);
    let mut next = 0;
    for c in clips {
        assert_eq!(c.first, next, "{} leaves a gap or overlaps", c.name);
        assert!(c.frames >= 2, "{}", c.name);
        assert!(!matches!(c.name.as_str(), "walk" | "run") || c.stride > 0.5, "{} has no stride", c.name);
        next += c.frames;
    }
    assert_eq!(next, d.size.height);
}

/// Most triangles per level. `tools/perf.sh` shows what they cost.
const BUDGET: [usize; LEVELS] = [4000, 1200, 300, 170];

#[test]
fn soldier_models_load_and_keep_to_their_budget() {
    let mut app = App::new();
    let root = assets().canonicalize().unwrap().to_string_lossy().into_owned();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin { file_path: root, ..default() },
        ImagePlugin::default(),
        MeshPlugin,
        WorldSerializationPlugin,
    ))
    .init_asset::<StandardMaterial>()
    .add_plugins(GltfPlugin::default());
    app.finish();
    app.cleanup();
    let bones = ClipTable::load(&assets()).unwrap().bones;
    for weapon in Weapon::ALL {
        for (level, budget) in BUDGET.into_iter().enumerate() {
            let name = format!("models/ashigaru_{}_{level}.glb", weapon.name());
            let label = GltfAssetLabel::Primitive { mesh: 0, primitive: 0 };
            let handle: Handle<Mesh> = app.world().resource::<AssetServer>().load(label.from_asset(name.clone()));
            let start = Instant::now();
            loop {
                app.update();
                match app.world().resource::<AssetServer>().load_state(&handle) {
                    LoadState::Loaded => break,
                    LoadState::Failed(e) => panic!("{name}: {e}"),
                    _ => assert!(start.elapsed() < Duration::from_secs(30), "{name} doesn't finish loading"),
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            let mesh = app.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
            let triangles = mesh.indices().unwrap().len() / 3;
            assert!((budget / 3..=budget).contains(&triangles), "{name}: {triangles} triangles, budget {budget}");
            for attribute in [Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_COLOR] {
                assert!(mesh.contains_attribute(attribute), "{name} lacks {}", attribute.name);
            }
            let Some(VertexAttributeValues::Float32x2(skin)) = mesh.attribute(Mesh::ATTRIBUTE_UV_1) else {
                panic!("{name} has no bones");
            };
            for &[pair, weight] in skin {
                let pair_id = pair.round() as u32;
                assert!((pair - pair_id as f32).abs() < 1e-3 && pair_id % 32 < bones && pair_id / 32 < bones, "{name}: bones {pair}");
                assert!((-1e-3..=1.001).contains(&weight), "{name}: weight {weight}");
            }
        }
    }
}

#[test]
fn assets_stay_small_enough_for_git() {
    fn size(dir: &Path) -> u64 {
        let entries = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap());
        entries
            .filter(|e| e.file_name() != "local")
            .map(|e| if e.path().is_dir() { size(&e.path()) } else { e.metadata().unwrap().len() })
            .sum()
    }
    let mb = size(&assets()) / 1_000_000;
    assert!(mb < 100, "assets take {mb} MB");
}
