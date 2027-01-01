//! Ground material: the standard PBR material with a shader that paints grass,
//! roads, forest floor, rough ground and paddies per pixel.
//!
//! The simulation stores one terrain kind per 4 m cell. Drawing those directly
//! gives stair-stepped roads, so the shader works from a mask texture instead:
//! exact distances for roads (from the map's polylines) and blurred cell
//! coverage for the other areas.
use crate::bailey::{ways, WAY};
use crate::mist::Valley;
use crate::outland::Hills;
use crate::palette::Palette;
use crate::sky::Sky;
use crate::stage::hash01;
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshVertexBufferLayoutRef;
use bevy::pbr::{ExtendedMaterial, MaterialExtension, MaterialExtensionKey, MaterialExtensionPipeline};
use bevy::prelude::*;
use bevy::render::render_resource::{
    AsBindGroup, Extent3d, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError, TextureDimension, TextureFormat,
};
use bevy::shader::{load_shader_library, ShaderRef};
use game_core::relief::Land;
use sim_core::mapgen::ValueNoise;
use sim_core::math::dist_to_polyline;
use sim_core::{MapDef, Terrain, TerrainKind, Work};

pub type GroundMaterial = ExtendedMaterial<StandardMaterial, GroundExt>;
/// The same for the land around the map, where mountains and their woods are.
pub type OutlandMaterial = ExtendedMaterial<StandardMaterial, GroundExt<true>>;

pub struct GroundPlugin;

impl Plugin for GroundPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "matte_light.wesl");
        load_shader_library!(app, "contact.wesl");
        load_shader_library!(app, "valley.wesl");
        embedded_asset!(app, "ground.wesl");
        app.add_plugins((MaterialPlugin::<GroundMaterial>::default(), MaterialPlugin::<OutlandMaterial>::default()))
            .init_resource::<GroundTextures>();
    }
}

/// Bindings start at 100, clear of the standard material's.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct GroundExt<const AROUND: bool = false> {
    #[uniform(100)]
    params: GroundParams,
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
    /// R: distance to the middle of a footpath, G: gullies, B: bare rock,
    /// A: how lush (0) or dry (1) the grass is. See `lie_image`.
    #[texture(109)]
    pub(crate) lie: Handle<Image>,
    /// Where men stand, see contact.rs.
    #[texture(110)]
    pub(crate) contact: Handle<Image>,
    /// Humps too small for the mesh, see `relief_image`.
    #[texture(111)]
    #[sampler(112)]
    relief: Handle<Image>,
    /// The hills around, see `Hills::texels`.
    #[texture(113)]
    hills: Handle<Image>,
    /// Woods from above, see `canopy_image`.
    #[texture(114)]
    canopy: Handle<Image>,
}

#[derive(ShaderType, Clone, Debug)]
pub struct GroundParams {
    /// Map width and depth in metres, wetness (0 dry, 1 rain), unused.
    size: Vec4,
    /// From `Palette`: grass, and its dryness in w; dead grass, and snow; earth,
    /// and fallen leaves; rock, and how ripe the rice is; distant woods.
    grass: Vec4,
    straw: Vec4,
    earth: Vec4,
    rock: Vec4,
    canopy: Vec4,
    /// The sky at the horizon and overhead.
    skies: [Vec4; 2],
    valley: Valley,
}

/// Loaded at startup, so that the first battle doesn't wait for them.
#[derive(Resource)]
pub struct GroundTextures {
    pub colors: Handle<Image>,
    pub normals: Handle<Image>,
}

impl FromWorld for GroundTextures {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let sharp = |s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                // The ground is mostly seen at a grazing angle.
                anisotropy_clamp: 4,
                ..repeating()
            })
        };
        GroundTextures {
            colors: assets.load_builder().with_settings(sharp).load("textures/ground_color.ktx2"),
            normals: assets.load("textures/ground_normal.ktx2"),
        }
    }
}

impl GroundExt {
    pub fn around(self) -> GroundExt<true> {
        let GroundExt { params, masks, noise, colors, normals, wear, lie, contact, relief, hills, canopy } = self;
        GroundExt { params, masks, noise, colors, normals, wear, lie, contact, relief, hills, canopy }
    }
}

impl<const AROUND: bool> MaterialExtension for GroundExt<AROUND> {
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
        if let (true, Some(fragment)) = (AROUND, &mut descriptor.fragment) {
            fragment.shader_defs.push("AROUND_MAP".into());
        }
        Ok(())
    }
}

/// Swaps Bevy's sky lighting for the cheaper version in `matte_light.wesl`.
pub fn matte_light(descriptor: &mut RenderPipelineDescriptor) {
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
    land: &Land,
    palette: &Palette,
    sky: &Sky,
    valley: Valley,
    wetness: f32,
    textures: &GroundTextures,
    wear: Handle<Image>,
    contact: Handle<Image>,
    images: &mut Assets<Image>,
) -> GroundMaterial {
    let t = &land.shape;
    GroundMaterial {
        base: StandardMaterial { base_color: Color::WHITE, perceptual_roughness: 0.95, reflectance: 0.15, ..default() },
        extension: GroundExt {
            params: GroundParams {
                size: Vec4::new(t.width(), t.depth(), wetness, 0.0),
                grass: palette.grass.extend(palette.dryness),
                straw: palette.straw.extend(palette.snow),
                earth: palette.earth.extend(palette.leaves),
                rock: palette.rock.extend(palette.rice),
                canopy: palette.canopy.extend(0.0),
                skies: sky.reflected(),
                valley,
            },
            lie: images.add(lie_image(map, land)),
            relief: images.add(relief_image(map, t)),
            hills: images.add(hills_image(t)),
            canopy: images.add(canopy_image()),
            masks: images.add(mask_image(map, t)),
            noise: images.add(noise_image()),
            colors: textures.colors.clone(),
            normals: textures.normals.clone(),
            wear,
            contact,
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
    let mut roads: Vec<_> = map.roads.iter().map(|r| (points(&r.points), r.width)).collect();
    roads.extend(t.castle.iter().flat_map(ways).map(|way| (way, WAY)));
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

/// Metres around the middle of a footpath that `lie_image` tells apart.
const PATH_RANGE: f32 = 4.0;

/// Ways that no map mentions, because marching on them is no faster: from
/// houses to the road, and across country where people walk every day.
pub(crate) fn footpaths(map: &MapDef, t: &Terrain) -> Vec<Vec<Vec2>> {
    let size = Vec2::new(t.width(), t.depth());
    let noise = ValueNoise::new(map.seed ^ 0x5041_5448);
    // Nobody walks in a straight line.
    let wander = |a: Vec2, b: Vec2, k: f32| -> Vec<Vec2> {
        let n = (a.distance(b) / 7.0).ceil().max(1.0) as usize;
        let aside = (b - a).normalize_or_zero().perp();
        let bend = (a.distance(b) * 0.16).min(34.0);
        (0..=n)
            .map(|i| {
                let f = i as f32 / n as f32;
                let p = a.lerp(b, f);
                let off =
                    noise.noise(Vec2::new(p.length() / 85.0, k * 17.3)) + 0.35 * noise.noise(Vec2::new(p.length() / 24.0, k * 9.1 + 50.0));
                p + aside * off * bend * (4.0 * f * (1.0 - f)).min(1.0)
            })
            .collect()
    };
    let roads: Vec<Vec<Vec2>> = map.roads.iter().map(|r| points(&r.points)).collect();
    let nearest = |p: Vec2| {
        let on = roads.iter().flat_map(|v| v.windows(2)).map(|w| {
            let along = w[1] - w[0];
            w[0] + along * ((p - w[0]).dot(along) / along.length_squared()).clamp(0.0, 1.0)
        });
        on.min_by(|a, b| a.distance_squared(p).total_cmp(&b.distance_squared(p)))
    };
    let mut out = Vec::new();
    for (k, h) in map.houses.iter().enumerate() {
        let (min, max) = h.footprint(t.cell);
        let door = (min + max) * 0.5;
        if let Some(road) = nearest(door).filter(|r| r.distance(door) < 120.0) {
            out.push(wander(door, road, k as f32));
        }
        // And to the fields behind.
        let behind = door + (door - nearest(door).unwrap_or(size * 0.5)).normalize_or(Vec2::X) * 90.0;
        out.push(wander(door, behind.clamp(Vec2::ZERO, size), 40.0 + k as f32));
    }
    for f in map.rivers.iter().flat_map(|r| &r.fords) {
        let ford = Vec2::from(*f);
        out.push(wander(ford + Vec2::Y * 150.0, ford - Vec2::Y * 150.0, ford.x));
    }
    // Two across the whole map, over its hills if there are any.
    let hill = |k: usize| map.hills.get(k).map_or(size * Vec2::new(0.35 + 0.3 * k as f32, 0.5), |h| Vec2::new(h.x, h.y));
    let r = |salt| hash01(map.seed as u32, salt);
    for (k, (from, to)) in [
        (Vec2::new(0.0, size.y * (0.25 + 0.2 * r(210))), Vec2::new(size.x, size.y * (0.30 + 0.25 * r(211)))),
        (Vec2::new(size.x * (0.2 + 0.2 * r(212)), 0.0), Vec2::new(size.x * (0.55 + 0.25 * r(213)), size.y)),
    ]
    .into_iter()
    .enumerate()
    {
        out.push(wander(from, hill(k), 70.0 + k as f32));
        out.push(wander(hill(k), to, 80.0 + k as f32));
    }
    out
}

/// What the lay of the land does to the ground. Same size as the masks.
fn lie_image(map: &MapDef, land: &Land) -> Image {
    let t = &land.shape;
    let (w, h) = ((t.width() / MASK_TEXEL) as usize, (t.depth() / MASK_TEXEL) as usize);
    let paths = footpaths(map, t);
    let noise = ValueNoise::new(map.seed ^ 0x4C49_4553);
    let corners = |grid: &[f32], p: Vec2| {
        let q = (p / t.cell).clamp(Vec2::ZERO, Vec2::new(t.cols as f32 - 0.01, t.rows as f32 - 0.01));
        let (x, y, f) = (q.x as usize, q.y as usize, q.fract());
        let at = |x: usize, y: usize| grid[y * (t.cols + 1) + x];
        at(x, y).lerp(at(x + 1, y), f.x).lerp(at(x, y + 1).lerp(at(x + 1, y + 1), f.x), f.y)
    };
    let mut data = Vec::with_capacity(w * h * 4);
    for iy in 0..h {
        for ix in 0..w {
            let p = Vec2::new((ix as f32 + 0.5) * MASK_TEXEL, (iy as f32 + 0.5) * MASK_TEXEL);
            let open = !matches!(t.kind_at(p), TerrainKind::DeepWater | TerrainKind::ShallowWater | TerrainKind::Paddy)
                && matches!(t.work_at(p), Work::None | Work::House);
            // Within a castle everything is trodden.
            let trodden = in_castle(t, p);
            let path = if trodden {
                PATH_RANGE * 0.12
            } else if open {
                paths.iter().map(|v| dist_to_polyline(p, v)).fold(PATH_RANGE, f32::min)
            } else {
                PATH_RANGE
            };
            let gully = corners(&land.gullies, p);
            // Slopes over a stretch, not of a single fold.
            let rise = |d: f32| {
                let at = |q: Vec2| t.height_at(t.clamp_inside(q));
                Vec2::new(at(p + Vec2::X * d) - at(p - Vec2::X * d), at(p + Vec2::Y * d) - at(p - Vec2::Y * d)) / (2.0 * d)
            };
            let (near, wide) = (rise(3.0), rise(14.0));
            let crumbling = noise.fbm(p / 32.0, 3);
            let rock = (near.length() * 0.45 + wide.length() * 0.75 - 0.27 + crumbling * 0.30) * 2.6
                + gully * 0.35 * (wide.length() * 5.0).min(1.0);
            // The sun dries slopes that look south; water keeps hollows green.
            let level = t.height_at(p);
            let ring: f32 = [Vec2::X, Vec2::Y, Vec2::NEG_X, Vec2::NEG_Y].iter().map(|d| t.height_at(t.clamp_inside(p + *d * 12.0))).sum();
            let hollow = (ring / 4.0 - level).clamp(-1.0, 1.0);
            let sward = noise.noise(p / 150.0) * 0.38 + noise.noise(p / 52.0 + 19.0) * 0.26;
            let dry = 0.5 + sward + wide.y * 1.1 - hollow * 0.42 - gully * 0.35;
            let (gully, rock) = if trodden { (0.0, 0.0) } else { (gully, rock) };
            data.extend([path / PATH_RANGE, gully, rock, dry].map(|v| byte(v.clamp(0.0, 1.0))));
        }
    }
    image(w, h, data, 1, ImageSamplerDescriptor::linear())
}

/// Metres per texel of the relief.
const HUMP_TEXEL: f32 = 1.0;
/// The steepest slope that it can hold. As in ground.wesl.
const HUMP_SLOPE: f32 = 0.6;

/// Trodden earth and stone: the yards of a castle, and what stands on them.
fn in_castle(t: &Terrain, p: Vec2) -> bool {
    match t.work_at(p) {
        Work::Rampart | Work::Bailey | Work::Gate | Work::Ramp | Work::Tower | Work::Keep | Work::Ruin => true,
        Work::House => t.level_at(p) > 0,
        _ => false,
    }
}

/// Humps, hollows and tussocks, in metres above the mesh. Nobody walks over
/// them: they are only for the light.
fn humps(noise: &ValueNoise, t: &Terrain, p: Vec2) -> f32 {
    let rough = 0.6 + 0.8 * noise.noise(p / 70.0 + 11.0);
    // Broad swells, then tussocks, both a little longer than wide.
    let q = Vec2::new(0.88 * p.x + 0.47 * p.y, 1.3 * (0.88 * p.y - 0.47 * p.x));
    let swells = noise.noise(q / 11.0) * 0.42 + noise.noise(q / 5.3 + 7.0) * 0.20;
    // Tussocks have round tops and narrow gaps.
    let tussock = 0.5 - noise.noise(q / 2.6 + 23.0).abs();
    // Where a slope creeps it breaks into ledges that follow the contour.
    let h = t.height_at(t.clamp_inside(p));
    let steep = t.gradient_at(t.clamp_inside(p)).length();
    let ledge = (h * 5.2 + 2.4 * noise.noise(p / 9.0 + 50.0)).sin() * ((steep - 0.10) / 0.18).clamp(0.0, 1.0);
    // The yards of a castle have been levelled.
    let yard = in_castle(t, t.clamp_inside(p));
    ((swells + 0.17 * tussock) * rough.max(0.15) + 0.11 * ledge) * if yard { 0.15 } else { 1.0 }
}

/// The relief of the whole field, which unlike the noise never repeats. RG: its
/// slope to the east and north, B: height above what is around it, A: blotches
/// a few metres wide.
fn relief_image(map: &MapDef, t: &Terrain) -> Image {
    let (w, h) = ((t.width() / HUMP_TEXEL) as usize, (t.depth() / HUMP_TEXEL) as usize);
    let noise = ValueNoise::new(map.seed ^ 0x4855_4D50);
    let at = |x: i32, y: i32| Vec2::new(x as f32 + 0.5, y as f32 + 0.5) * HUMP_TEXEL;
    // Every hump is needed five times over, and a row at a time is quick to share out.
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    let rows = h.div_ceil(workers);
    let mut level = vec![[0u8; 4]; w * h];
    std::thread::scope(|s| {
        for (k, part) in level.chunks_mut(rows * w).enumerate() {
            let (noise, at) = (&noise, &at);
            s.spawn(move || {
                let first = (k * rows) as i32 - 1;
                let line = |y: i32| -> Vec<f32> { (-1..=w as i32).map(|x| humps(noise, t, at(x, y))).collect() };
                let mut lines = [line(first), line(first + 1), line(first + 2)];
                for (j, out) in part.chunks_mut(w).enumerate() {
                    if j > 0 {
                        lines.rotate_left(1);
                        lines[2] = line(first + j as i32 + 2);
                    }
                    for (x, texel) in out.iter_mut().enumerate() {
                        let [below, here, above] = &lines;
                        let slope = Vec2::new(here[x + 2] - here[x], above[x + 1] - below[x + 1]) / (2.0 * HUMP_TEXEL);
                        let p = at(x as i32, first + 1 + j as i32);
                        let blotch = 0.5 + 0.55 * noise.noise(p / 4.6 + 90.0) + 0.35 * noise.noise(p / 2.3 + 120.0);
                        let [e, n] = [slope.x, slope.y].map(|v| (0.5 + 0.5 * v / HUMP_SLOPE).clamp(0.0, 1.0));
                        *texel = [e, n, (0.5 + here[x + 1]).clamp(0.0, 1.0), blotch.clamp(0.0, 1.0)].map(byte);
                    }
                }
            });
        }
    });
    let sampler = ImageSamplerDescriptor { anisotropy_clamp: 4, ..ImageSamplerDescriptor::linear() };
    with_mips(w, h, level, sampler)
}

/// The mountains around, for the ground shader.
fn hills_image(t: &Terrain) -> Image {
    let hills = Hills::around(Vec2::new(t.width(), t.depth()));
    with_mips(Hills::N, Hills::N, hills.texels(), ImageSamplerDescriptor::linear())
}

const CANOPY_SIZE: usize = 256;

/// The crowns of a dense wood from above, 0.75 m a texel. It repeats. R: height,
/// GB: slope east and north, A: a number for each tree.
fn canopy_image() -> Image {
    const N: usize = CANOPY_SIZE;
    /// Trees along each side, on a grid that is hardly recognisable.
    const TREES: usize = 32;
    let cell = (N / TREES) as f32;
    let crowns: Vec<(f32, f32)> = (0..N * N)
        .map(|i| {
            let p = Vec2::new((i % N) as f32 + 0.5, (i / N) as f32 + 0.5) / cell;
            let mut top = (0.0f32, 0.5);
            for k in 0..25 {
                let c = p.floor() + Vec2::new((k % 5) as f32 - 2.0, (k / 5) as f32 - 2.0);
                let (x, y) = (c.x.rem_euclid(TREES as f32) as u32, c.y.rem_euclid(TREES as f32) as u32);
                let r = |salt| hash01(y * TREES as u32 + x, salt);
                let middle = c + 0.5 + (Vec2::new(r(301), r(302)) - 0.5) * 0.9;
                let far = p.distance(middle) / (0.62 + 0.42 * r(303));
                let high = (0.55 + 0.45 * r(304)) * (1.0 - far * far).max(0.0).sqrt();
                if high > top.0 {
                    top = (high, r(305));
                }
            }
            top
        })
        .collect();
    let at = |x: usize, y: usize| crowns[(y % N) * N + x % N].0;
    let texels = (0..N * N)
        .map(|i| {
            let (x, y) = (i % N, i / N);
            let east = at(x + 1, y) - at(x + N - 1, y);
            let north = at(x, y + 1) - at(x, y + N - 1);
            [crowns[i].0, 0.5 + 0.5 * east, 0.5 + 0.5 * north, crowns[i].1].map(|v| byte(v.clamp(0.0, 1.0)))
        })
        .collect();
    with_mips(N, N, texels, repeating())
}

fn with_mips(w: usize, h: usize, mut level: Vec<[u8; 4]>, sampler: ImageSamplerDescriptor) -> Image {
    let (mut data, mut size, mut mips) = (level.as_flattened().to_vec(), (w, h), 1);
    while size.0 > 1 && size.1 > 1 {
        let (pw, next) = (size.0, (size.0 / 2, size.1 / 2));
        level = (0..next.0 * next.1)
            .map(|i| {
                let a = (i / next.0) * 2 * pw + (i % next.0) * 2;
                std::array::from_fn(|c| ([a, a + 1, a + pw, a + pw + 1].iter().map(|&k| level[k][c] as u32).sum::<u32>() / 4) as u8)
            })
            .collect();
        data.extend_from_slice(level.as_flattened());
        size = next;
        mips += 1;
    }
    image(w, h, data, mips, sampler)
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
pub fn noise_image() -> Image {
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

    #[test]
    fn relief_leans_the_way_its_humps_do() {
        let map = MapDef::test_field();
        let t = map.build();
        let img = relief_image(&map, &t);
        let (w, h) = (img.width() as usize, img.height() as usize);
        let data = img.data.as_ref().unwrap();
        let at = |x: usize, y: usize, c: usize| data[(y * w + x) * 4 + c] as f32 / 255.0;
        // Heights are cut off at half a metre, which hardly any reach.
        let (mut wrong, mut lowest, mut highest) = (0, 1.0f32, 0.0f32);
        for (x, y) in (1..h - 1).flat_map(|y| (1..w - 1).map(move |x| (x, y))) {
            let rise = [at(x + 1, y, 2) - at(x - 1, y, 2), at(x, y + 1, 2) - at(x, y - 1, 2)].map(|d| d / (2.0 * HUMP_TEXEL));
            let slope = [at(x, y, 0), at(x, y, 1)].map(|v| (v * 2.0 - 1.0) * HUMP_SLOPE);
            wrong += ((rise[0] - slope[0]).abs() > 0.02 || (rise[1] - slope[1]).abs() > 0.02) as usize;
            (lowest, highest) = (lowest.min(at(x, y, 2)), highest.max(at(x, y, 2)));
        }
        assert!(wrong * 50 < w * h, "{wrong} of {} texels, also where two threads meet", w * h);
        assert!(lowest < 0.3 && highest > 0.7, "it is flat: {lowest} to {highest}");
        let texels: usize = (0..img.texture_descriptor.mip_level_count).map(|k| (w >> k).max(1) * (h >> k).max(1)).sum();
        assert_eq!(data.len(), texels * 4, "every level is there");
    }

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
    fn slopes_are_rocky_and_paths_lead_to_the_door() {
        let mut map = MapDef::test_field();
        map.hills[0].height = 45.0;
        map.roads = vec![sim_core::mapgen::Road { points: vec![(500.0, 0.0), (500.0, 800.0)], width: 8.0 }];
        map.houses = vec![sim_core::mapgen::House { x: 560.0, y: 640.0, facing: sim_core::mapgen::Facing::West }];
        let t = map.build();
        let img = lie_image(&map, &Land::new(&map, &t));
        let mean = |channel, at: Vec2| {
            (0..64).map(|k| mask(&img, at + Vec2::new((k % 8) as f32, (k / 8) as f32) * 4.0 - 16.0, channel)).sum::<f32>() / 64.0
        };
        assert!(mean(2, Vec2::new(250.0, 360.0)) > 0.3, "the hill's flank");
        assert!(mean(2, Vec2::new(620.0, 120.0)) < 0.1, "the plain");
        let paths = footpaths(&map, &t);
        let joined = paths.iter().any(|v| v[0].distance(Vec2::new(560.0, 640.0)) < 8.0 && (v[v.len() - 1].x - 500.0).abs() < 1.0);
        assert!(joined, "{paths:?}");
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
