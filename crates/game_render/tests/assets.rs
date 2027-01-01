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
use game_render::castle_material::LAYERS;
use game_render::nature::{self, Plant};
use game_render::soldier_model::{ClipTable, Figure, LEVELS};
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
    for (name, format) in [("soldiers_color.ktx2", TextureFormat::Bc3RgbaUnormSrgb), ("soldiers_surface.ktx2", TextureFormat::Bc3RgbaUnorm)]
    {
        let d = texture(name, format.is_srgb()).texture_descriptor;
        assert_eq!(
            (d.format, d.size.width, d.size.height, d.mip_level_count),
            (format, 4096, 2048, 7),
            "{name}: smaller mips would mix the parts of the atlas"
        );
    }
}

#[test]
fn foliage_texture_loads() {
    let d = texture("foliage.ktx2", true).texture_descriptor;
    assert_eq!((d.format, d.size.width, d.size.height, d.mip_level_count), (TextureFormat::Bc3RgbaUnormSrgb, 1024, 3072, 6));
    let n = texture("foliage_normal.ktx2", false).texture_descriptor;
    assert_eq!((n.format, n.size, n.mip_level_count), (TextureFormat::Bc5RgUnorm, d.size, d.mip_level_count), "covers the same atlas");
}

#[test]
fn castle_textures_load() {
    for (name, format) in [("castle_color.ktx2", TextureFormat::Bc3RgbaUnormSrgb), ("castle_normal.ktx2", TextureFormat::Bc5RgUnorm)] {
        let d = texture(name, format.is_srgb()).texture_descriptor;
        assert_eq!(d.format, format, "{name}");
        assert_eq!((d.size.width, d.size.height, d.size.depth_or_array_layers), (1024, 1024, LAYERS), "{name}");
        assert_eq!(d.mip_level_count, 11, "{name}: needs every mip, or the distance shimmers");
    }
}

#[test]
fn clips_lie_inside_the_animation() {
    let table = ClipTable::load(&assets()).unwrap();
    let d = texture("soldiers_anim.ktx2", false).texture_descriptor;
    assert_eq!(d.format, TextureFormat::Rgba16Float);
    assert_eq!(d.size.width, table.bones * 3, "three texels a bone");
    let mut clips: Vec<_> = table.clips.values().flatten().collect();
    // Models that move alike share their clips.
    clips.sort_by_key(|c| c.first);
    clips.dedup_by_key(|c| c.first);
    let mut next = 0;
    for c in clips {
        assert_eq!(c.first, next, "{} leaves a gap or overlaps", c.name);
        assert!(c.frames >= 2, "{}", c.name);
        assert!(!matches!(c.name.as_str(), "walk" | "trot" | "canter" | "run") || c.stride > 0.5, "{} has no stride", c.name);
        next += c.frames;
    }
    assert_eq!(next, d.size.height);
}

/// Loads models with Bevy's own loader.
struct Models(App);

impl Models {
    fn new() -> Models {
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
        Models(app)
    }

    /// Checks what all have in common, and returns the second UV channel.
    fn load(&mut self, name: &str, budget: usize) -> Vec<[f32; 2]> {
        let label = GltfAssetLabel::Primitive { mesh: 0, primitive: 0 };
        let name = format!("models/{name}.glb");
        let handle: Handle<Mesh> = self.0.world().resource::<AssetServer>().load(label.from_asset(name.clone()));
        let start = Instant::now();
        loop {
            self.0.update();
            match self.0.world().resource::<AssetServer>().load_state(&handle) {
                LoadState::Loaded => break,
                LoadState::Failed(e) => panic!("{name}: {e}"),
                _ => assert!(start.elapsed() < Duration::from_secs(30), "{name} doesn't finish loading"),
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let mesh = self.0.world().resource::<Assets<Mesh>>().get(&handle).unwrap();
        let triangles = mesh.indices().unwrap().len() / 3;
        assert!((1..=budget).contains(&triangles), "{name}: {triangles} triangles, budget {budget}");
        for attribute in [Mesh::ATTRIBUTE_NORMAL, Mesh::ATTRIBUTE_UV_0, Mesh::ATTRIBUTE_COLOR] {
            assert!(mesh.contains_attribute(attribute), "{name} lacks {}", attribute.name);
        }
        match mesh.attribute(Mesh::ATTRIBUTE_UV_1) {
            Some(VertexAttributeValues::Float32x2(uv)) => uv.clone(),
            _ => panic!("{name} has no second UV channel"),
        }
    }
}

/// Most triangles per level, on foot and on horseback. `tools/perf.sh` shows
/// what they cost.
const ON_FOOT: [usize; LEVELS] = [38000, 5600, 3200, 430, 210];
const MOUNTED: [usize; LEVELS] = [66000, 11200, 5800, 820, 380];

#[test]
fn soldier_models_load_and_keep_to_their_budget() {
    let mut models = Models::new();
    let bones = ClipTable::load(&assets()).unwrap().bones;
    for figure in Figure::ALL {
        for (level, budget) in if figure.mounted() { MOUNTED } else { ON_FOOT }.into_iter().enumerate() {
            let name = format!("{}_{level}", figure.name());
            for [pair, weight] in models.load(&name, budget) {
                let pair_id = pair.round() as u32;
                assert!((pair - pair_id as f32).abs() < 1e-3 && pair_id % 64 < bones && pair_id / 64 < bones, "{name}: bones {pair}");
                assert!((-1e-3..=1.001).contains(&weight), "{name}: weight {weight}");
            }
        }
    }
}

const PLANTS: [usize; nature::LEVELS] = [2900, 1750, 520, 430];
/// A castle has one keep, and a gate and some towers to each storey.
const CASTLE_BUILDINGS: [usize; nature::LEVELS] = [8500, 6600, 2400, 400];
/// The one keep, once its roofs are full of holes with rafters in them.
const WORN_KEEP: [usize; nature::LEVELS] = [15500, 11000, 3800, 1000];

#[test]
fn plant_models_load_and_keep_to_their_budget() {
    let mut models = Models::new();
    for plant in Plant::ALL {
        for shape in 0..plant.shapes() {
            let budgets = match plant {
                Plant::Tenshu if shape > 1 => WORN_KEEP,
                p if p.is_castle_building() => CASTLE_BUILDINGS,
                _ => PLANTS,
            };
            for (level, budget) in budgets.into_iter().enumerate() {
                let name = format!("{}_{shape}_{level}", plant.name());
                for [pass, sway] in models.load(&name, budget) {
                    // The parts of castles also say which texture they show.
                    let layers = if plant as usize >= Plant::StoneWall as usize { LAYERS } else { 0 };
                    let most = 3.0 + 4.0 * layers as f32;
                    assert!((0.0..=most).contains(&pass.round()) && (pass - pass.round()).abs() < 1e-3, "{name}: pass {pass}");
                    assert!((-1e-3..=1.001).contains(&sway), "{name}: sway {sway}");
                }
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
    assert!(mb < 350, "assets take {mb} MB");
}
