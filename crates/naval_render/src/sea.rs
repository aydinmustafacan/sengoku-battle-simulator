//! The surface of the sea: one sheet that follows the camera, bent by its
//! shader. It is opaque; how the bottom shows through shallows is painted.
use crate::foam::FoamMap;
use crate::stains::Stains;
use crate::surf::Surf;
use crate::waves::{Waves, COUNT};
use bevy::asset::{embedded_asset, RenderAssetUsages};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::image::{ImageSampler, ImageSamplerDescriptor};
use bevy::light::NotShadowCaster;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat};
use bevy::shader::{load_shader_library, ShaderRef};
use game_core::camera::{CamRig, MainCam};
use game_render::sky::Sky;
use game_render::stage::View3d;
use naval_core::{NavalBattle, TimeOfDay, Weather};

pub type SeaMaterial = ExtendedMaterial<StandardMaterial, SeaExt>;

pub struct SeaPlugin;

impl Plugin for SeaPlugin {
    fn build(&self, app: &mut App) {
        load_shader_library!(app, "waves.wesl");
        load_shader_library!(app, "surf.wesl");
        embedded_asset!(app, "sea.wesl");
        app.add_plugins(MaterialPlugin::<SeaMaterial>::default());
    }
}

const SHADER: &str = "embedded://naval_render/sea.wesl";

/// Bindings start at 100, clear of the standard material's.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct SeaExt {
    #[uniform(100)]
    params: SeaParams,
    /// Tiling noise, as for the ground on land.
    #[texture(101)]
    #[sampler(102)]
    noise: Handle<Image>,
    /// Depth of the water, and the current in x and z at flood tide.
    #[texture(103)]
    #[sampler(104)]
    chart: Handle<Image>,
    /// Where ships have churned the water, see foam.rs.
    #[texture(105)]
    foam: Handle<Image>,
    /// Ships and fires as the water mirrors them, see mirror.rs.
    #[texture(106)]
    mirror: Option<Handle<Image>>,
    /// When waves get to a place near land, see surf.rs.
    #[texture(107)]
    surf: Handle<Image>,
    /// Depth of the water again, finer: for the edge of the sea.
    #[texture(108)]
    shore: Handle<Image>,
}

/// What sand and hulls must know of the waves that wet them, laid out as in
/// `SeaParams`.
pub struct Wash {
    pub chart: Vec4,
    pub surf: Vec4,
    pub map: Handle<Image>,
    /// See `SeaExt::shore`.
    pub shore: Handle<Image>,
}

impl SeaExt {
    /// Mirrors what is in this picture, or only the sky.
    pub fn reflect(&mut self, picture: Option<Handle<Image>>) {
        self.params.skies[0].w = f32::from(picture.is_some());
        self.mirror = picture;
    }
}

#[derive(ShaderType, Clone, Debug)]
struct SeaParams {
    waves: [Vec4; COUNT],
    /// The sky at the horizon and overhead; the first w is 1 if ships are
    /// mirrored, too.
    skies: [Vec4; 2],
    /// Which way the wind blows in x and z, how hard, and how hard it rains.
    weather: Vec4,
    /// Corner of the chart in x and z, and its size.
    chart: Vec4,
    /// x: how the tide runs, -1 to 1, y: 1 under clouds, which leave no glitter,
    /// z: how many of the lights there are, w: height of the waves.
    tide: Vec4,
    /// Waves that reach land: seconds a metre in x and z over deep water, seconds
    /// from one to the next, and their height.
    surf: Vec4,
    /// Fires and lanterns that the water mirrors: where, and how bright.
    lights: [Vec4; LIGHTS],
}

/// Most lights mirrored at once. As in sea.wesl.
const LIGHTS: usize = 16;

impl MaterialExtension for SeaExt {
    fn vertex_shader() -> ShaderRef {
        SHADER.into()
    }
    fn fragment_shader() -> ShaderRef {
        SHADER.into()
    }
    fn prepass_vertex_shader() -> ShaderRef {
        SHADER.into()
    }
}

/// Metres around the map that the chart and the coasts reach.
pub const MARGIN: f32 = 700.0;
/// Metres between the chart's depths.
pub const CELL: f32 = 8.0;
/// Into how many parts a side of a cell is cut where the sea ends, whose edge
/// would be a row of straight lines otherwise. As in surf.wesl.
pub const FINE: usize = 4;
/// Heights between which that is: as far as waves run up, and where they break.
const EDGE: (f32, f32) = (-1.5, 2.0);

#[derive(Component)]
pub struct Surface;

/// Something bright enough to show in the water, and how bright it is.
#[derive(Component, Default)]
pub struct Glow(pub f32);

/// The heights the scene is built from: the map's, and on beyond its edges.
pub struct Relief {
    pub corner: Vec2,
    pub cell: f32,
    pub cols: usize,
    pub rows: usize,
    pub heights: Vec<f32>,
    /// The same with `FINE` times as many to a side. Between the heights only
    /// where the sea ends is it any better than they are. May be empty.
    pub fine: Vec<f32>,
}

impl Relief {
    pub fn of(b: &NavalBattle) -> Relief {
        let cell = CELL;
        let corner = Vec2::splat(-MARGIN);
        let size = b.sea.size + 2.0 * MARGIN;
        let (cols, rows) = ((size.x / cell).ceil() as usize, (size.y / cell).ceil() as usize);
        let at = b.map().relief();
        let heights =
            (0..(cols + 1) * (rows + 1)).map(|i| at(corner + Vec2::new((i % (cols + 1)) as f32, (i / (cols + 1)) as f32) * cell)).collect();
        let mut r = Relief { corner, cell, cols, rows, heights, fine: vec![] };
        r.refine(at);
        r
    }

    /// Whether the sea ends somewhere in a cell. There is none beyond the last.
    pub fn at_edge(&self, i: usize, j: usize) -> bool {
        if i >= self.cols || j >= self.rows {
            return false;
        }
        let corners = [self.at(i, j), self.at(i + 1, j), self.at(i, j + 1), self.at(i + 1, j + 1)];
        corners.iter().any(|&h| h > EDGE.0) && corners.iter().any(|&h| h < EDGE.1)
    }

    fn refine(&mut self, at: impl Fn(Vec2) -> f32) {
        let (w, h) = (self.cols * FINE + 1, self.rows * FINE + 1);
        let edge: Vec<bool> = (0..self.rows * self.cols).map(|k| self.at_edge(k % self.cols, k / self.cols)).collect();
        let mut fine = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (i, j) = (x / FINE, y / FINE);
                // All cells that it lies in or on the side of must be fine ones:
                // else there would be gaps between them and the others.
                let (left, below) = (if x % FINE == 0 { i.wrapping_sub(1) } else { i }, if y % FINE == 0 { j.wrapping_sub(1) } else { j });
                let inside = |i: usize, j: usize| i < self.cols && j < self.rows && edge[j * self.cols + i];
                let p = self.corner + Vec2::new(x as f32, y as f32) * (self.cell / FINE as f32);
                fine.push(match () {
                    _ if x % FINE == 0 && y % FINE == 0 => self.at(i, j),
                    _ if inside(i, j) && inside(left, j) && inside(i, below) => at(p),
                    _ => self.height(p),
                });
            }
        }
        self.fine = fine;
    }

    /// One of the fine heights. Beyond the last there are more of the same.
    pub fn fine_at(&self, x: usize, y: usize) -> f32 {
        self.fine[y.min(self.rows * FINE) * (self.cols * FINE + 1) + x.min(self.cols * FINE)]
    }
    pub fn at(&self, i: usize, j: usize) -> f32 {
        self.heights[j.min(self.rows) * (self.cols + 1) + i.min(self.cols)]
    }
    pub fn place(&self, i: usize, j: usize) -> Vec2 {
        self.corner + Vec2::new(i as f32, j as f32) * self.cell
    }
    pub fn height(&self, p: Vec2) -> f32 {
        let q = self.cells(p);
        let [h] = if self.fine.is_empty() { mixed(q, |i, j| [self.at(i, j)]) } else { mixed(q * FINE as f32, |x, y| [self.fine_at(x, y)]) };
        h
    }

    /// What lies between values at the corners of the cells.
    pub fn between<const N: usize>(&self, p: Vec2, at: impl Fn(usize, usize) -> [f32; N]) -> [f32; N] {
        mixed(self.cells(p), at)
    }

    /// Cells from the corner to a place, which stays inside.
    fn cells(&self, p: Vec2) -> Vec2 {
        ((p - self.corner) / self.cell).clamp(Vec2::ZERO, Vec2::new(self.cols as f32, self.rows as f32) - 0.001)
    }

    /// The fine depths, for the shader, laid out like the chart.
    fn shore(&self) -> Image {
        let w = self.cols * FINE + 1;
        let data = self.fine.chunks(w).rev().flatten().flat_map(|&h| half(-h).to_le_bytes()).collect();
        let size = Extent3d { width: w as u32, height: (self.rows * FINE) as u32 + 1, depth_or_array_layers: 1 };
        Image::new(size, TextureDimension::D2, data, TextureFormat::R16Float, RenderAssetUsages::RENDER_WORLD)
    }

    /// Depth and current, for the shader, and room for what stains.rs draws; its rows run north to south as z does.
    fn chart(&self, b: &NavalBattle) -> Image {
        let mut data = Vec::with_capacity((self.cols + 1) * (self.rows + 1) * 8);
        for j in (0..=self.rows).rev() {
            for i in 0..=self.cols {
                let p = self.place(i, j);
                let c = b.sea.current_at(b.sea.clamp_inside(p), 0.0);
                for v in [-self.at(i, j), c.x, -c.y, 0.0] {
                    data.extend(half(v).to_le_bytes());
                }
            }
        }
        // Kept on this side too, to draw on.
        Image { asset_usage: RenderAssetUsages::default(), ..self.image(data) }
    }

    /// The arrival of waves, for the shader, laid out like the chart.
    fn surf(&self, surf: &Surf) -> Image {
        let rows = surf.chart.chunks(self.cols + 1).rev().flatten();
        self.image(rows.flat_map(|&[late, left, x, y]| [late, left, x, -y]).flat_map(|v| half(v).to_le_bytes()).collect())
    }

    /// Four numbers at half precision for each corner.
    fn image(&self, data: Vec<u8>) -> Image {
        let size = Extent3d { width: self.cols as u32 + 1, height: self.rows as u32 + 1, depth_or_array_layers: 1 };
        let mut image = Image::new(size, TextureDimension::D2, data, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
        image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
        image
    }
}

fn mixed<const N: usize>(q: Vec2, at: impl Fn(usize, usize) -> [f32; N]) -> [f32; N] {
    let (i, j, f) = (q.x as usize, q.y as usize, q.fract());
    let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i, j + 1), at(i + 1, j + 1)];
    std::array::from_fn(|k| a[k].lerp(b[k], f.x).lerp(c[k].lerp(d[k], f.x), f.y))
}

/// A number at half precision; what is too small for it becomes nought.
pub fn half(v: f32) -> u16 {
    let bits = v.to_bits();
    let sign = (bits >> 16 & 0x8000) as u16;
    let exponent = (bits >> 23 & 0xff) as i32 - 112;
    match exponent {
        e if e <= 0 => sign,
        e if e >= 31 => sign | 0x7bff,
        e => sign | (e as u16) << 10 | (bits >> 13 & 0x3ff) as u16,
    }
}

pub fn spawn_sea(
    commands: &mut Commands,
    b: &NavalBattle,
    relief: &Relief,
    (waves, breakers): (&Waves, &Surf),
    sky: &Sky,
    noise: &Handle<Image>,
    foam: &FoamMap,
    stains: &mut Stains,
    images: &mut Assets<Image>,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<SeaMaterial>,
) -> Wash {
    let map = b.map();
    let wind = Vec2::new(map.wind.0, -map.wind.1);
    let rain = if b.setup.weather == Weather::Rain && !map.season.snows(b.setup.weather) { 1.0 } else { 0.0 };
    let size = Vec2::new(relief.cols as f32, relief.rows as f32) * relief.cell;
    // Texels lie at the corners of the cells.
    let half = relief.cell * 0.5;
    let chart = Vec4::new(relief.corner.x - half, -(relief.corner.y + size.y) - half, size.x + 2.0 * half, size.y + 2.0 * half);
    let depths = images.add(relief.chart(b));
    stains.draw_on(depths.clone(), relief.corner - half, UVec2::new(relief.cols as u32, relief.rows as u32) + 1);
    let swell = &breakers.swell;
    let wash = Wash {
        chart,
        surf: Vec4::new(swell.undisturbed(Vec2::X), swell.undisturbed(Vec2::NEG_Y), swell.period, swell.height),
        map: images.add(relief.surf(breakers)),
        shore: images.add(relief.shore()),
    };
    let material = SeaMaterial {
        base: StandardMaterial { reflectance: 0.5, perceptual_roughness: 0.2, ..default() },
        extension: SeaExt {
            params: SeaParams {
                waves: waves.0,
                skies: sky.reflected().map(|s| s.truncate().extend(0.0)),
                weather: wind.normalize_or(Vec2::X).extend(wind.length().max(map.swell)).extend(rain),
                chart,
                tide: Vec4::new(1.0, if b.setup.weather == Weather::Clear { 0.0 } else { 1.0 }, 0.0, waves.most()),
                surf: wash.surf,
                lights: [Vec4::ZERO; LIGHTS],
            },
            noise: noise.clone(),
            chart: depths,
            foam: foam.0.clone(),
            mirror: None,
            surf: wash.map.clone(),
            shore: wash.shore.clone(),
        },
    };
    commands.spawn((
        Mesh3d(meshes.add(sheet())),
        MeshMaterial3d(materials.add(material)),
        Transform::default(),
        (NoFrustumCulling, NotShadowCaster),
        Surface,
        View3d,
    ));
    wash
}

/// Metres between the vertices in the middle of the sheet.
const STEP: f32 = 2.2;

/// Further out the gaps are this share of the way from the middle. As in
/// waves.wesl, which leaves out the waves that are too short for them.
const GROWS: f32 = 0.028;
/// Metres from the middle where no wave is left, and the gaps soon get wide.
const FLAT: f32 = 950.0;
const HORIZON: f32 = 5300.0;

/// Where the vertices lie to one side of the middle.
fn spread() -> Vec<f32> {
    let gap = |x: f32| (x * if x < FLAT { GROWS } else { 0.13 }).max(STEP);
    std::iter::successors(Some(0.0), |x| (*x < HORIZON).then(|| x + gap(*x))).collect()
}

/// A square of vertices, close together in the middle and ever further apart
/// towards the horizon.
fn sheet() -> Mesh {
    let side = spread();
    let line: Vec<f32> = side.iter().skip(1).rev().map(|x| -x).chain(side.iter().copied()).collect();
    let n = line.len() as u32;
    let pos: Vec<[f32; 3]> = line.iter().flat_map(|z| line.iter().map(|x| [*x, 0.0, *z])).collect();
    let mut idx = Vec::with_capacity(((n - 1) * (n - 1) * 6) as usize);
    for j in 0..n - 1 {
        for i in 0..n - 1 {
            let a = j * n + i;
            idx.extend([a, a + n, a + n + 1, a, a + n + 1, a + 1]);
        }
    }
    let count = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count])
        .with_inserted_indices(Indices::U32(idx))
}

/// Keeps the fine middle of the sheet where the camera looks. In whole steps,
/// so that its vertices stay where they are on the water.
pub fn follow_camera(rig: Res<CamRig>, mut q: Single<&mut Transform, With<Surface>>) {
    let at = (Vec2::new(rig.focus.x, -rig.focus.y) / STEP).round() * STEP;
    q.set_if_neq(Transform::from_xyz(at.x, 0.0, at.y));
}

/// Tells the shader how the tide runs, now and then.
pub fn turn_tide(
    session: Res<naval_session::NavalSession>,
    q: Query<&MeshMaterial3d<SeaMaterial>, With<Surface>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
    mut last: Local<f32>,
) {
    let tide = session.battle.sea.tide_at(session.battle.time_s());
    if (tide - *last).abs() < 0.02 {
        return;
    }
    for m in &q {
        if let Some(mut m) = materials.get_mut(&m.0) {
            m.extension.params.tide.x = tide;
            *last = tide;
        }
    }
}

/// Tells the shader which fires and lanterns the water mirrors: those nearest
/// the camera.
pub fn mirror_lights(
    session: Res<naval_session::NavalSession>,
    glows: Query<(&Transform, &Glow)>,
    cam: Single<&GlobalTransform, With<MainCam>>,
    q: Single<&MeshMaterial3d<SeaMaterial>, With<Surface>>,
    mut materials: ResMut<Assets<SeaMaterial>>,
    mut before: Local<usize>,
) {
    let mut lights: Vec<Vec4> = glows.iter().filter(|(_, g)| g.0 > 0.0).map(|(tf, g)| tf.translation.extend(g.0)).collect();
    if lights.is_empty() && *before == 0 {
        return;
    }
    let eye = cam.translation();
    // Not those behind the camera, nor so far off that they are a speck.
    lights.retain(|l| {
        let way = l.truncate() - eye;
        way.dot(*cam.forward()) > -5.0 && way.length_squared() < 600.0 * 600.0
    });
    lights.sort_by(|a, b| a.truncate().distance_squared(eye).total_cmp(&b.truncate().distance_squared(eye)));
    lights.truncate(LIGHTS);
    *before = lights.len();
    if let Some(mut m) = materials.get_mut(&q.0) {
        let params = &mut m.extension.params;
        params.tide.z = lights.len() as f32;
        // Daylight drowns them.
        let dim = if session.battle.setup.time_of_day == TimeOfDay::Day { 0.22 } else { 1.0 };
        lights.iter_mut().for_each(|l| l.w *= dim);
        params.lights[..lights.len()].copy_from_slice(&lights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_of_the_sea_is_finer_and_has_no_gaps() {
        // A beach that winds more than the cells can follow, and deep water.
        let at = |p: Vec2| ((p.y - 100.0) * 0.1 + 0.8 * (p.x / 4.0).sin()).clamp(-16.0, 30.0);
        let (cell, cols, rows) = (CELL, 20, 30);
        let heights = (0..21 * 31).map(|k| at(Vec2::new((k % 21) as f32, (k / 21) as f32) * cell)).collect();
        let mut r = Relief { corner: Vec2::ZERO, cell, cols, rows, heights, fine: vec![] };
        let coarse = r.height(Vec2::new(46.0, 102.0));
        r.refine(at);
        let p = Vec2::new(46.0, 102.0);
        assert!((r.height(p) - at(p)).abs() < 1e-3 && (coarse - at(p)).abs() > 0.1);
        for j in 0..rows {
            for i in 0..cols {
                // The side that a coarse cell shares with any other is straight.
                if !r.at_edge(i, j) {
                    let middle = r.fine_at(i * FINE + FINE / 2, (j + 1) * FINE);
                    let straight = (r.at(i, j + 1) + r.at(i + 1, j + 1)) * 0.5;
                    // `height` stays a hair inside the last row.
                    assert!((middle - straight).abs() < 2e-3, "{i} {j}: {middle} {straight}");
                }
            }
        }
    }

    #[test]
    fn the_shader_finds_the_fine_depths() {
        let inset = (CELL - CELL / FINE as f32) * 0.5;
        assert!(include_str!("surf.wesl").contains(&format!("const SHORE_INSET = {inset:.1};")));
    }

    #[test]
    fn halves() {
        for (v, bits) in [(0.0, 0), (1.0, 0x3c00), (-2.0, 0xc000), (0.5, 0x3800), (1e6, 0x7bff)] {
            assert_eq!(half(v), bits, "{v}");
        }
    }

    #[test]
    fn the_sheet_reaches_the_horizon() {
        let mesh = sheet();
        let Some(bevy::mesh::VertexAttributeValues::Float32x3(p)) = mesh.attribute(Mesh::ATTRIBUTE_POSITION) else { panic!() };
        assert!(p[0][0] < -4500.0, "{:?}", p[0]);
    }

    /// Or waves would be jagged far off, and jump as the camera moves.
    #[test]
    fn waves_end_before_the_sheet_gets_too_coarse_for_them() {
        let shader = include_str!("waves.wesl");
        assert!(shader.contains(&format!("const GROWS = {GROWS};")) && shader.contains("smoothstep(0.45, 0.22, coarse)"));
        let waves = Waves::of(&naval_core::SeaMap::open(800.0, 800.0), Weather::Rain);
        let longest = waves.0.iter().map(|w| std::f32::consts::TAU / w.truncate().truncate().length()).fold(0.0, f32::max);
        for pair in spread().windows(2) {
            let (from, gap) = (pair[0], pair[1] - pair[0]);
            assert!(gap <= (GROWS * from).max(STEP) + 1e-2 || GROWS * from > 0.45 * longest, "{gap} at {from}");
        }
    }
}
