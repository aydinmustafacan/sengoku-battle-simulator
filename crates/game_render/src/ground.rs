//! Ground material: the standard PBR material with a shader that paints grass,
//! roads, forest floor, rough ground and paddies per pixel.
//!
//! The simulation stores one terrain kind per 4 m cell. Drawing those directly
//! gives stair-stepped roads, so the shader works from a mask texture instead:
//! exact distances for roads (from the map's polylines) and blurred cell
//! coverage for the other areas.
use crate::render3d::hash01;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};
use bevy::shader::{load_shader_library, ShaderRef};
use sim_core::math::dist_to_polyline;
use sim_core::{MapDef, Terrain, TerrainKind};

pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundExt>;

pub struct GroundPlugin;

impl Plugin for GroundPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "matte_light.wesl");
        embedded_asset!(app, "ground.wesl");
        app.add_plugins(MaterialPlugin::<GroundMaterial>::default()).init_resource::<GroundTextures>();
    }
}

/// Bindings start at 100, clear of the standard material's.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundExt {
    /// Map width and depth in metres, wetness (0 dry, 1 rain), unused.
    #[uniform(100)]
    params: Vec4,
    /// R: distance to the road edge (see [`encode_distance`]), G: forest,
    /// B: rough, A: paddy.
    #[texture(101)]
    #[sampler(102)]
    pub(crate) masks: Handle<Image>,
    /// Tiling noise. R: fine height, GB: its slope, A: soft blotches.
    #[texture(103)]
    #[sampler(104)]
    pub(crate) noise: Handle<Image>,
    /// Scanned materials, one per layer: colour with height in A, and normals.
    /// See `tools/textures/build_ground.py`.
    #[texture(105, dimension = "2d_array")]
    #[sampler(108)]
    colors: Handle<Image>,
    #[texture(106, dimension = "2d_array")]
    normals: Handle<Image>,
    /// What the battle did to the ground, see traces.rs.
    #[texture(107)]
    pub(crate) wear: Handle<Image>,
}

/// Loaded at startup, so that the first battle doesn't wait for them.
#[derive(Resource)]
pub struct GroundTextures {
    colors: Handle<Image>,
    normals: Handle<Image>,
}

impl FromWorld for GroundTextures {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let sharp = |s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                // The ground is mostly seen at a grazing angle.
                anisotropy_clamp: 8,
                ..repeating()
            })
        };
        GroundTextures {
            colors: assets.load_builder().with_settings(sharp).load("textures/ground_color.ktx2"),
            normals: assets.load("textures/ground_normal.ktx2"),
        }
    }
}

impl MaterialExtension for GroundExt {
    fn fragment_shader() -> ShaderRef {
        "embedded://game_render/ground.wesl".into()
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
}

/// Swaps Bevy's sky lighting for the cheaper version in `matte_light.wesl`.
pub(crate) fn matte_light(descriptor: &mut RenderPipelineDescriptor) {
    if let Some(fragment) = &mut descriptor.fragment {
        for def in &mut fragment.shader_defs {
            if *def == "ENVIRONMENT_MAP".into() {
                *def = "MATTE_SKY_LIGHT".into();
            }
        }
    }
}

pub fn ground_material(
    map: &MapDef,
    t: &Terrain,
    wetness: f32,
    textures: &GroundTextures,
    wear: Handle<Image>,
    images: &mut Assets<Image>,
) -> GroundMaterial {
    GroundMaterial {
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, reflectance: 0.15, ..default() },
        extension: GroundExt {
            params: Vec4::new(t.width(), t.depth(), wetness, 0.0),
            masks: images.add(mask_image(map, t)),
            noise: images.add(noise_image()),
            colors: textures.colors.clone(),
            normals: textures.normals.clone(),
            wear,
        },
    }
}

/// Packs a signed distance (positive inside) into 0..1 over ±`range` metres.
/// Must match the decoding in `ground.wesl`.
fn encode_distance(d: f32, range: f32) -> f32 {
    (0.5 + d / (2.0 * range)).clamp(0.0, 1.0)
}

/// Signed distance to the nearest of several polyline strips, positive inside.
fn strip_distance<'a>(p: Vec2, strips: impl Iterator<Item = (&'a [Vec2], f32)>) -> f32 {
    strips.map(|(pts, width)| width * 0.5 - dist_to_polyline(p, pts)).fold(f32::MIN, f32::max)
}

fn points(v: &[(f32, f32)]) -> Vec<Vec2> {
    v.iter().map(|&(x, y)| Vec2::new(x, y)).collect()
}

/// Encoded distance to the river edge for every terrain corner, for the mesh's
/// vertex alpha. ±16 m; 0 everywhere on maps without a river.
pub fn river_alpha(map: &MapDef, t: &Terrain) -> Vec<f32> {
    let rivers: Vec<_> = map.rivers.iter().map(|r| (points(&r.points), r.width)).collect();
    (0..=t.rows)
        .flat_map(|y| (0..=t.cols).map(move |x| Vec2::new(x as f32, y as f32) * t.cell))
        .map(|p| encode_distance(strip_distance(p, rivers.iter().map(|(v, w)| (&v[..], *w))), 16.0))
        .collect()
}

const MASK_TEXEL: f32 = 2.0;

/// Row 0 is y = 0 (the south edge).
fn mask_image(map: &MapDef, t: &Terrain) -> Image {
    let (w, h) = ((t.width() / MASK_TEXEL) as usize, (t.depth() / MASK_TEXEL) as usize);
    let roads: Vec<_> = map.roads.iter().map(|r| (points(&r.points), r.width)).collect();
    let soft = [TerrainKind::Forest, TerrainKind::Rough, TerrainKind::Paddy].map(|k| coverage(t, k));
    let mut data = Vec::with_capacity(w * h * 4);
    for iy in 0..h {
        for ix in 0..w {
            let p = Vec2::new((ix as f32 + 0.5) * MASK_TEXEL, (iy as f32 + 0.5) * MASK_TEXEL);
            let road = strip_distance(p, roads.iter().map(|(v, w)| (&v[..], *w)));
            data.push(byte(encode_distance(road, 8.0)));
            data.extend(soft.iter().map(|m| byte(sample(m, t, p))));
        }
    }
    image(w, h, data, 1, ImageSamplerDescriptor::linear())
}

/// Per cell: how much of its neighbourhood is `kind`. Half-way is the edge.
fn coverage(t: &Terrain, kind: TerrainKind) -> Vec<f32> {
    let (cols, rows) = (t.cols as i32, t.rows as i32);
    // Roads and rivers cut through areas; the shader draws them on top, so they
    // must not open a gap underneath.
    let has = |x: i32, y: i32| {
        let k = t.ground_kind(x.clamp(0, cols - 1) as usize, y.clamp(0, rows - 1) as usize);
        match k {
            _ if k == kind => Some(1.0),
            TerrainKind::Road | TerrainKind::ShallowWater | TerrainKind::DeepWater => None,
            _ => Some(0.0),
        }
    };
    let mut out = Vec::with_capacity(t.kinds.len());
    for y in 0..rows {
        for x in 0..cols {
            let (mut sum, mut total) = (0.0, 0.0);
            for dy in -2..=2i32 {
                for dx in -2..=2i32 {
                    if let Some(v) = has(x + dx, y + dy) {
                        let weight = (-(dx * dx + dy * dy) as f32 / 2.0).exp();
                        sum += v * weight;
                        total += weight;
                    }
                }
            }
            out.push(if total > 0.0 { sum / total } else { 0.0 });
        }
    }
    out
}

/// Bilinear sample of a per-cell grid at a point in metres.
fn sample(grid: &[f32], t: &Terrain, p: Vec2) -> f32 {
    let q = (p / t.cell - 0.5).clamp(Vec2::ZERO, Vec2::new(t.cols as f32 - 1.0, t.rows as f32 - 1.0));
    let (x, y) = (q.x as usize, q.y as usize);
    let at = |x: usize, y: usize| grid[y.min(t.rows - 1) * t.cols + x.min(t.cols - 1)];
    let f = q.fract();
    let a = at(x, y).lerp(at(x + 1, y), f.x);
    let b = at(x, y + 1).lerp(at(x + 1, y + 1), f.x);
    a.lerp(b, f.y)
}

const NOISE_SIZE: usize = 256;

/// Noise that repeats every `NOISE_SIZE` texels, with mipmaps so that detail
/// fades out in the distance instead of shimmering.
fn noise_image() -> Image {
    let n = NOISE_SIZE;
    let fbm = |x: usize, y: usize, base: usize, octaves: usize, salt: u32| {
        let (mut sum, mut total, mut amp) = (0.0, 0.0, 1.0);
        for o in 0..octaves {
            sum += tiling_noise(x, y, base << o, salt + o as u32) * amp;
            total += amp;
            amp *= 0.65;
        }
        sum / total
    };
    let height: Vec<f32> = (0..n * n).map(|i| fbm(i % n, i / n, 16, 4, 20)).collect();
    let h = |x: usize, y: usize| height[(y % n) * n + x % n];
    let mut level: Vec<[f32; 4]> = (0..n * n)
        .map(|i| {
            let (x, y) = (i % n, i / n);
            let dx = h(x + 1, y) - h(x + n - 1, y);
            let dy = h(x, y + 1) - h(x, y + n - 1);
            // Stretch the contrast: averaged octaves bunch up around one half.
            let stretch = |v: f32| ((v - 0.5) * 1.8 + 0.5).clamp(0.0, 1.0);
            [stretch(h(x, y)), (0.5 + dx).clamp(0.0, 1.0), (0.5 + dy).clamp(0.0, 1.0), stretch(fbm(x, y, 4, 4, 40))]
        })
        .collect();
    let (mut data, mut size, mut mips) = (Vec::new(), n, 0);
    loop {
        data.extend(level.iter().flatten().map(|&v| byte(v)));
        mips += 1;
        if size == 1 {
            break;
        }
        let prev = size;
        size /= 2;
        level = (0..size * size)
            .map(|i| {
                let a = (i / size) * 2 * prev + (i % size) * 2;
                std::array::from_fn(|c| [a, a + 1, a + prev, a + prev + 1].iter().map(|&k| level[k][c]).sum::<f32>() / 4.0)
            })
            .collect();
    }
    image(n, n, data, mips, ImageSamplerDescriptor { anisotropy_clamp: 2, ..repeating() })
}

fn repeating() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mipmap_filter: ImageFilterMode::Linear,
        ..ImageSamplerDescriptor::linear()
    }
}

/// Value noise in 0..1 with `cells` lattice cells across the image, wrapping.
fn tiling_noise(x: usize, y: usize, cells: usize, salt: u32) -> f32 {
    let at = |v: usize| {
        let f = v as f32 * cells as f32 / NOISE_SIZE as f32;
        let t = f.fract();
        (f as usize, t * t * (3.0 - 2.0 * t))
    };
    let ((x0, tx), (y0, ty)) = (at(x), at(y));
    let v = |x: usize, y: usize| hash01(((y % cells) * cells + x % cells) as u32, salt);
    v(x0, y0).lerp(v(x0 + 1, y0), tx).lerp(v(x0, y0 + 1).lerp(v(x0 + 1, y0 + 1), tx), ty)
}

fn byte(v: f32) -> u8 {
    (v * 255.0).round() as u8
}

fn image(w: usize, h: usize, data: Vec<u8>, mips: u32, sampler: ImageSamplerDescriptor) -> Image {
    // `Image::new` insists on exactly one mip level of data.
    let mut img = Image::new_uninit(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    img.data = Some(data);
    img.texture_descriptor.mip_level_count = mips;
    img.sampler = ImageSampler::Descriptor(sampler);
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mask value (0..1) of one channel at a point in metres.
    fn mask(img: &Image, p: Vec2, channel: usize) -> f32 {
        let (x, y) = ((p.x / MASK_TEXEL) as usize, (p.y / MASK_TEXEL) as usize);
        img.data.as_ref().unwrap()[(y * img.width() as usize + x) * 4 + channel] as f32 / 255.0
    }

    #[test]
    fn masks_follow_the_map() {
        let mut map = MapDef::test_field();
        map.roads = vec![sim_core::mapgen::Road { points: vec![(100.0, 0.0), (100.0, 800.0)], width: 8.0 }];
        // The road crosses this paddy.
        map.paddies = vec![sim_core::mapgen::RectArea { x: 60.0, y: 100.0, w: 80.0, h: 60.0 }];
        let t = map.build();
        let img = mask_image(&map, &t);
        assert_eq!(img.data.as_ref().unwrap().len(), 400 * 400 * 4);
        assert!(mask(&img, Vec2::new(100.0, 400.0), 0) > 0.65);
        assert!(mask(&img, Vec2::new(107.0, 400.0), 0) < 0.4);
        assert!(mask(&img, Vec2::new(600.0, 400.0), 1) > 0.95, "forest centre");
        assert!(mask(&img, Vec2::new(400.0, 400.0), 1) < 0.05, "open grass");
        assert!(mask(&img, Vec2::new(100.0, 130.0), 3) > 0.95, "no paddy gap under the road");
    }

    #[test]
    fn noise_tiles_and_has_a_full_mip_chain() {
        let img = noise_image();
        let texels: usize = (0..=8).map(|m| (NOISE_SIZE >> m).pow(2)).sum();
        assert_eq!(img.texture_descriptor.mip_level_count, 9);
        assert_eq!(img.data.unwrap().len(), texels * 4);
        for y in [0, 77, 200] {
            assert_eq!(tiling_noise(0, y, 16, 1), tiling_noise(NOISE_SIZE, y, 16, 1));
            assert_eq!(tiling_noise(y, 0, 16, 1), tiling_noise(y, NOISE_SIZE, 16, 1));
        }
    }
}
