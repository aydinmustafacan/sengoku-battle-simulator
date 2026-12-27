//! What can be checked of the art without a GPU: that every file loads, and
//! that it has the size it was budgeted for.
use bevy::asset::RenderAssetUsages;
use bevy::image::{CompressedImageFormats, Image, ImageSampler, ImageType};
use bevy::render::render_resource::TextureFormat;
use std::path::{Path, PathBuf};

fn assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")
}

fn texture(name: &str) -> Image {
    let bytes = std::fs::read(assets().join("textures").join(name)).unwrap();
    let kind = ImageType::Extension("ktx2");
    Image::from_buffer(&bytes, kind, CompressedImageFormats::BC, true, ImageSampler::Default, RenderAssetUsages::MAIN_WORLD)
        .unwrap_or_else(|e| panic!("{name}: {e}"))
}

#[test]
fn ground_textures_load() {
    for (name, format) in [("ground_color.ktx2", TextureFormat::Bc3RgbaUnormSrgb), ("ground_normal.ktx2", TextureFormat::Bc5RgUnorm)] {
        let d = texture(name).texture_descriptor;
        assert_eq!(d.format, format, "{name}");
        assert_eq!((d.size.width, d.size.height, d.size.depth_or_array_layers), (1024, 1024, 6), "{name}");
        assert_eq!(d.mip_level_count, 11, "{name}: needs every mip, or the distance shimmers");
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
