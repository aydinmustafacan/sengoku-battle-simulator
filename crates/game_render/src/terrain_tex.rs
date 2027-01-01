//! Terrain colouring shared by the 2D map texture and 3D vertex colours.
use bevy::asset::RenderAssetUsages;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use sim_core::mapgen::ValueNoise;
use sim_core::{Season, Terrain, TerrainKind, Work};

/// sRGB colour of a terrain kind.
pub fn kind_color(k: TerrainKind) -> [f32; 3] {
    match k {
        TerrainKind::Grass => [0.42, 0.55, 0.28],
        TerrainKind::Forest => [0.17, 0.33, 0.16],
        TerrainKind::Road => [0.62, 0.55, 0.40],
        TerrainKind::ShallowWater => [0.33, 0.50, 0.58],
        TerrainKind::DeepWater => [0.16, 0.30, 0.48],
        TerrainKind::Rough => [0.52, 0.50, 0.38],
        TerrainKind::Paddy => [0.45, 0.58, 0.45],
    }
}

/// Lambert hillshade from the north-west.
pub fn hillshade(t: &Terrain, p: sim_core::Vec2) -> f32 {
    let g = t.gradient_at(p);
    let n = Vec3::new(-g.x * 2.0, -g.y * 2.0, 1.0).normalize();
    let l = Vec3::new(-0.45, 0.45, 0.77).normalize();
    (0.5 + 0.6 * n.dot(l)).clamp(0.35, 1.15)
}

/// sRGB colour of open grass at a point: `kind_color` with large-scale variation.
pub fn grass_color(t: &Terrain, noise: &ValueNoise, p: sim_core::Vec2) -> [f32; 3] {
    dry_tint(kind_color(TerrainKind::Grass), t.height_at(p), noise.fbm(p / 18.0, 3))
}

/// Higher ground is drier and lighter.
fn dry_tint(c: [f32; 3], h: f32, n: f32) -> [f32; 3] {
    let dry = ((h - 10.0) / 40.0).clamp(-0.2, 0.6);
    [c[0] + dry * 0.12 + n * 0.05, c[1] + dry * 0.04 + n * 0.06, c[2] + n * 0.02]
}

/// sRGB ground colour at a point (before shading), for the 2D map.
fn ground_color(t: &Terrain, noise: &ValueNoise, p: sim_core::Vec2) -> [f32; 3] {
    match t.work_at(p) {
        Work::Bridge { .. } => return [0.52, 0.38, 0.24],
        Work::House if t.castle.is_none() || t.level_at(p) == 0 => return [0.45, 0.36, 0.22],
        Work::Palisade => {
            // Stakes, with the grass showing between them.
            let middle = ((p.y / t.cell).fract() - 0.5).abs() < 0.26 || ((p.x / t.cell).fract() - 0.5).abs() < 0.16;
            if middle {
                return [0.30, 0.20, 0.12];
            }
        }
        Work::Face => return [0.50, 0.49, 0.46],
        Work::Rubble => {
            let light = 0.5 + 0.22 * noise.noise(p / 1.3);
            return [light, light * 0.97, light * 0.90];
        }
        Work::Rampart => return [0.66, 0.60, 0.48],
        // The buildings in a castle are drawn over its ground.
        Work::Bailey | Work::House | Work::Ruin => {
            let light = 1.0 + 0.10 * noise.fbm(p / 9.0, 3);
            return [0.62 * light, 0.55 * light, 0.42 * light];
        }
        Work::Ramp => return [0.70, 0.62, 0.46],
        Work::Gate => return [0.40, 0.28, 0.18],
        Work::Tower => return [0.55, 0.50, 0.46],
        Work::Keep => return [0.86, 0.85, 0.80],
        Work::None => {}
    }
    let k = t.kind_at(p);
    let mut c = kind_color(k);
    let n = noise.fbm(p / 18.0, 3);
    let h = t.height_at(p);
    match k {
        TerrainKind::Grass | TerrainKind::Rough => {
            c = dry_tint(c, h, n);
        }
        TerrainKind::Forest => {
            c[1] += n * 0.08;
        }
        TerrainKind::Paddy => {
            // Rows of flooded paddies.
            let stripe = ((p.x / 6.0).floor() as i32 + (p.y / 30.0).floor() as i32) % 2 == 0;
            if stripe {
                c = [c[0] * 0.85, c[1] * 0.9, c[2] * 1.15];
            }
        }
        _ => {}
    }
    c
}

/// How the season colours land seen on the map: which colour, and how far.
fn seasonal(season: Season, k: TerrainKind) -> ([f32; 3], f32) {
    use TerrainKind::*;
    match (season, k) {
        (Season::Spring, Grass | Rough) => ([0.45, 0.64, 0.30], 0.35),
        (Season::Autumn, Grass | Rough) => ([0.60, 0.50, 0.26], 0.45),
        (Season::Autumn, Forest) => ([0.52, 0.27, 0.10], 0.55),
        (Season::Autumn, Paddy) => ([0.70, 0.60, 0.28], 0.60),
        (Season::Winter, Grass | Rough) => ([0.80, 0.83, 0.88], 0.72),
        (Season::Winter, Forest) => ([0.55, 0.60, 0.62], 0.45),
        (Season::Winter, Paddy) => ([0.70, 0.76, 0.82], 0.55),
        (Season::Winter, Road) => ([0.72, 0.70, 0.68], 0.45),
        _ => ([0.0; 3], 0.0),
    }
}

/// Top-down map image: one texel per `texel` metres. Row 0 is the north edge.
pub fn terrain_image(t: &Terrain, season: Season, texel: f32, contours: bool) -> Image {
    let w = (t.width() / texel) as usize;
    let h = (t.depth() / texel) as usize;
    let noise = ValueNoise::new(99);
    let mut data = vec![0u8; w * h * 4];
    for iy in 0..h {
        for ix in 0..w {
            let p = sim_core::Vec2::new((ix as f32 + 0.5) * texel, t.depth() - (iy as f32 + 0.5) * texel);
            let mut c = ground_color(t, &noise, p);
            let k = t.kind_at(p);
            if t.work_at(p) == Work::None {
                let (to, share) = seasonal(season, k);
                c = std::array::from_fn(|i| c[i] + (to[i] - c[i]) * share);
            }
            let water = matches!(k, TerrainKind::ShallowWater | TerrainKind::DeepWater);
            let s = if water { 1.0 } else { hillshade(t, p) };
            for ch in c.iter_mut() {
                *ch *= s;
            }
            if k == TerrainKind::Forest {
                // Tree canopy dots.
                let d = noise.noise(p / 2.2);
                if d > 0.35 {
                    c = [c[0] * 0.7, c[1] * 0.8, c[2] * 0.7];
                }
            }
            if contours && !water {
                let hh = t.height_at(p);
                let step = 5.0;
                let a = (hh / step).floor();
                let b = (t.height_at(p + sim_core::Vec2::new(texel, 0.0)) / step).floor();
                let cc = (t.height_at(p + sim_core::Vec2::new(0.0, texel)) / step).floor();
                if a != b || a != cc {
                    let major = (a as i32) % 4 == 0;
                    let f = if major { 0.72 } else { 0.86 };
                    c = [c[0] * f, c[1] * f, c[2] * f];
                }
            }
            let o = (iy * w + ix) * 4;
            data[o] = (c[0].clamp(0.0, 1.0) * 255.0) as u8;
            data[o + 1] = (c[1].clamp(0.0, 1.0) * 255.0) as u8;
            data[o + 2] = (c[2].clamp(0.0, 1.0) * 255.0) as u8;
            data[o + 3] = 255;
        }
    }
    let mut img = Image::new(
        Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::RENDER_WORLD | RenderAssetUsages::MAIN_WORLD,
    );
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    img
}

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
