//! Ships made in Blender; see `tools/blender/ships.py`. Everything about one
//! that changes, from the stroke of her oars to the shields shot off her sides,
//! travels in her [`MeshTag`]; what doesn't is in her material.
use crate::sea::Wash;
use crate::waves::{Waves, COUNT};
use bevy::asset::{embedded_asset, LoadState};
use bevy::gltf::GltfAssetLabel;
use bevy::image::{ImageAddressMode, ImageLoaderSettings, ImageSampler, ImageSamplerDescriptor};
use bevy::mesh::MeshTag;
use bevy::pbr::{ExtendedMaterial, MaterialExtension};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use game_render::stage::hash01;
use naval_core::{DeckPlan, ShipId};

pub type ShipMaterial = ExtendedMaterial<StandardMaterial, ShipExt>;

pub struct ShipModelPlugin;

impl Plugin for ShipModelPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "ship_model.wesl");
        app.add_plugins(MaterialPlugin::<ShipMaterial>::default()).init_resource::<ShipModels>();
    }
}

const SHADER: &str = "embedded://naval_render/ship_model.wesl";

/// Bindings start at 100, clear of the standard material's.
#[derive(Asset, AsBindGroup, TypePath, Clone, Debug)]
pub struct ShipExt {
    #[uniform(100)]
    params: ShipParams,
    /// Twelve layers each: colour with the clan's share of it in alpha, then
    /// slope, roughness and metal.
    #[texture(101, dimension = "2d_array")]
    #[sampler(102)]
    color: Handle<Image>,
    #[texture(103, dimension = "2d_array")]
    surface: Handle<Image>,
    /// When waves get to a place, and how deep the water is: as the sea has them.
    #[texture(104)]
    #[sampler(105)]
    surf_map: Handle<Image>,
    #[texture(106)]
    shore: Handle<Image>,
}

#[derive(ShaderType, Clone, Debug)]
struct ShipParams {
    clans: [Vec4; 2],
    /// x: how wet everything is, y: how hard it blows, z: height of her deck,
    /// w: 1 to draw only her mast, 2 as the water mirrors her.
    weather: Vec4,
    /// rgb: the tone of her wood, w: the pattern of her sail, as in
    /// ship_model.wesl.
    paint: Vec4,
    /// Her lanterns, in her own axes, and how bright they are.
    lanterns: [Vec4; LANTERNS],
    /// The swell that washes her sides.
    waves: [Vec4; COUNT],
    /// And the surf, see `Wash`.
    chart: Vec4,
    surf: Vec4,
    /// For her mirror image, which is lit without lamps or shadows: the light
    /// in the sun, in the shade, and where it comes from.
    light: [Vec4; 3],
}

/// Most lanterns on a ship. As in ship_model.wesl.
pub const LANTERNS: usize = 4;

impl MaterialExtension for ShipExt {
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

/// Levels of detail of each model.
pub const LEVELS: usize = 4;
const NAMES: [&str; 6] = ["kobaya", "sekibune", "atakebune", "tekkosen", "wreck", "standard"];
/// What floats where a ship went down.
pub const WRECK: usize = 4;
/// What a flagship carries at her stern.
pub const STANDARD: usize = 5;

#[derive(Resource)]
pub struct ShipModels {
    meshes: [[Handle<Mesh>; LEVELS]; NAMES.len()],
    color: Handle<Image>,
    surface: Handle<Image>,
}

impl FromWorld for ShipModels {
    /// Starts loading, so that the first battle doesn't wait for it.
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        let mesh = |name: &str, level: usize| {
            assets.load(GltfAssetLabel::Primitive { mesh: 0, primitive: 0 }.from_asset(format!("models/ship_{name}_{level}.glb")))
        };
        let tiled = |s: &mut ImageLoaderSettings| {
            s.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
                address_mode_u: ImageAddressMode::Repeat,
                address_mode_v: ImageAddressMode::Repeat,
                anisotropy_clamp: 8,
                ..ImageSamplerDescriptor::linear()
            });
        };
        ShipModels {
            meshes: NAMES.map(|n| std::array::from_fn(|level| mesh(n, level))),
            color: assets.load_builder().with_settings(tiled).load("textures/ships_color.ktx2"),
            surface: assets
                .load_builder()
                .with_settings(move |s: &mut ImageLoaderSettings| {
                    s.is_srgb = false;
                    tiled(s);
                })
                .load("textures/ships_surface.ktx2"),
        }
    }
}

/// The same, but only for the mast and sail.
pub fn mast_only(of: &ShipMaterial) -> ShipMaterial {
    let mut m = of.clone();
    m.extension.params.weather.w = 1.0;
    m
}

/// The same, as the water mirrors it.
pub fn in_the_water(of: &ShipMaterial) -> ShipMaterial {
    let mut m = of.clone();
    m.extension.params.weather.w = 2.0;
    m
}

/// Wood of ships fresh from the yard, as most are, long at sea, and tarred.
const WOODS: [Vec3; 4] = [Vec3::new(1.18, 1.08, 0.94), Vec3::ONE, Vec3::new(0.86, 0.91, 0.96), Vec3::new(0.66, 0.60, 0.55)];
/// Patterns of sails, and the one that only flagships have.
const SAILS: u32 = 4;

/// What tells a ship from others of her kind; see `ShipParams::paint`.
pub fn paint_of(ship: ShipId, flagship: bool) -> Vec4 {
    let tone = (hash01(ship, 93) * WOODS.len() as f32) as usize % WOODS.len();
    let sail = if flagship { SAILS } else { (hash01(ship, 94) * SAILS as f32) as u32 % SAILS };
    (WOODS[tone] * (0.94 + 0.12 * hash01(ship, 95))).extend(sail as f32)
}

impl ShipModels {
    pub fn ready(&self, assets: &AssetServer) -> bool {
        let loaded = |id| matches!(assets.load_state(id), LoadState::Loaded);
        self.meshes.iter().flatten().all(|m| loaded(m.id().untyped()))
            && [&self.color, &self.surface].iter().all(|t| loaded(t.id().untyped()))
    }

    /// The number of the model that ships with this id use.
    pub fn model(id: &str) -> usize {
        NAMES.iter().position(|n| *n == id).unwrap_or(1)
    }

    pub fn mesh(&self, model: usize, level: usize) -> &Handle<Mesh> {
        &self.meshes[model][level]
    }

    /// For one ship. `paint`: see `paint_of`; `lit`: how bright her lanterns are.
    #[allow(clippy::too_many_arguments)]
    pub fn material(
        &self,
        paint: Vec4,
        clans: [LinearRgba; 2],
        wetness: f32,
        wind: f32,
        (waves, wash): (&Waves, &Wash),
        deck: &DeckPlan,
        lit: f32,
        light: [Vec4; 3],
    ) -> ShipMaterial {
        let mut lanterns = [Vec4::ZERO; LANTERNS];
        for (slot, at) in lanterns.iter_mut().zip(lantern_seats(deck)) {
            *slot = at.extend(lit);
        }
        ShipMaterial {
            base: StandardMaterial { cull_mode: None, ..default() },
            extension: ShipExt {
                params: ShipParams {
                    clans: clans.map(|c| c.to_vec4()),
                    weather: Vec4::new(wetness, wind, deck.deck, 0.0),
                    paint,
                    lanterns,
                    waves: waves.0,
                    chart: wash.chart,
                    surf: wash.surf,
                    light,
                },
                color: self.color.clone(),
                surface: self.surface.clone(),
                surf_map: wash.map.clone(),
                shore: wash.shore.clone(),
            },
        }
    }
}

/// Height of a lantern's flame above the deck.
pub const LANTERN_UP: f32 = 2.5;

/// Where a ship's lanterns burn, in the axes of her model: one or two on poles
/// at the stern, and on the larger ones as many at the bow.
pub fn lantern_seats(deck: &DeckPlan) -> Vec<Vec3> {
    let up = deck.deck + LANTERN_UP;
    let (stern, bow) = (-deck.stern - 0.3, -deck.bow + 1.0);
    let x = deck.half * 0.8;
    if deck.length < 18.0 {
        vec![Vec3::new(0.0, up, stern)]
    } else if deck.length < 30.0 {
        vec![Vec3::new(-x, up, stern), Vec3::new(x, up, bow)]
    } else {
        vec![Vec3::new(-x, up, stern), Vec3::new(x, up, stern), Vec3::new(-x, up, bow), Vec3::new(x, up, bow)]
    }
}

/// How a ship looks at the moment; all but the side from 0 to 1.
#[derive(Clone, Copy, Default, Debug)]
pub struct Look {
    pub side: u8,
    /// Where her oars are in their stroke, and how far they reach out.
    pub phase: f32,
    pub stroke: f32,
    pub sail: f32,
    pub damage: f32,
    pub burnt: f32,
    /// How hard she burns now.
    pub fire: f32,
}

impl Look {
    /// Steps between unhurt and sunk that `tag` can tell apart.
    const STEPS: u32 = (1 << 5) - 1;

    /// The step that `damage` shows as.
    pub fn step(damage: f32) -> u32 {
        (damage.clamp(0.0, 1.0) * Look::STEPS as f32).round() as u32
    }

    /// Whether `ship_model.wesl` leaves out what goes at `damage` at this step.
    pub fn gone(step: u32, damage: f32) -> bool {
        step as f32 / Look::STEPS as f32 >= damage
    }

    /// Bits: 0-7 phase, 8-10 stroke, 11-16 sail, 17-21 damage, 22-26 burnt,
    /// 27 side, 28-31 fire. Must match `ship_model.wesl`.
    pub fn tag(self) -> MeshTag {
        let steps = |v: f32, bits: u32| (v.clamp(0.0, 1.0) * ((1 << bits) - 1) as f32).round() as u32;
        MeshTag::new(
            steps(self.phase, 8)
                | steps(self.stroke, 3) << 8
                | steps(self.sail, 6) << 11
                | steps(self.damage, 5) << 17
                | steps(self.burnt, 5) << 22
                | (self.side as u32) << 27
                | steps(self.fire, 4) << 28,
        )
    }
}

/// Half the size of a box around the ship, and its middle, with mast and oars.
pub fn bounds(deck: &DeckPlan) -> (Vec3, Vec3) {
    let high = deck.deck + 15.0;
    (Vec3::new(0.0, high * 0.5 - 1.5, 0.0), Vec3::new(deck.beam * 0.5 + 4.0, high * 0.5 + 1.5, deck.length * 0.5 + 3.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_fields_do_not_overlap() {
        let one = |l: Look| l.tag().value;
        let parts = [
            one(Look { phase: 1.0, ..default() }),
            one(Look { stroke: 1.0, ..default() }),
            one(Look { sail: 1.0, ..default() }),
            one(Look { damage: 1.0, ..default() }),
            one(Look { burnt: 1.0, ..default() }),
            one(Look { side: 1, ..default() }),
            one(Look { fire: 1.0, ..default() }),
        ];
        assert_eq!(parts.iter().sum::<u32>(), parts.iter().fold(0, |a, b| a | b));
        assert_eq!(parts.iter().sum::<u32>(), u32::MAX);
    }

    #[test]
    fn every_kind_of_ship_has_a_model() {
        let (ships, _) = naval_core::content::load_ships(&naval_core::content::find_assets_dir());
        for d in &ships.defs {
            assert!(NAMES.contains(&d.id.as_str()), "{}", d.id);
        }
    }
}
