//! Builds the scene when a naval battle or its 3D view begins, and runs
//! everything in it.
use crate::coast::{self, CoastMaterial, CoastPlugin};
use crate::crew::{self, Cheers};
use crate::foam::{self, Foam, FoamMap};
use crate::gear::{self, Gear};
use crate::mirror;
use crate::sea::{self, Relief, SeaMaterial, SeaPlugin, Wash};
use crate::ship_model::{ShipMaterial, ShipModelPlugin, ShipModels};
use crate::ships::{self, Decks};
use crate::stains::{self, Stains};
use crate::surf::{Surf, Swell};
use crate::waves::Waves;
use crate::whitecaps::{self, Whitecaps};
use crate::wreckage::{self, Wreckage};
use crate::{chart, effects as fx, lanterns, marks, world};
use bevy::asset::RenderAssetUsages;
use bevy::camera::CameraUpdateSystems;
use bevy::ecs::system::SystemParam;
use bevy::light::{atmosphere::ScatteringMedium, SimulationLightSystems};
use bevy::prelude::*;
use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
use game_core::camera::{commanding, CamRig};
use game_core::input::CursorSet;
use game_core::session::SimSet;
use game_core::state::{AppState, ViewMode};
use game_render::effects::{move_lamps, move_puffs, spawn_lamps, Effects};
use game_render::ground::{noise_image, GroundTextures};
use game_render::nature::plant_levels;
use game_render::rain::{spawn_falling, RainMaterial};
use game_render::sky::{Sky, SkyMaterial};
use game_render::smoke::SmokeMaterial;
use game_render::soldier_model::{ModelMaterial, SoldierModels};
use game_render::stage::{apply_quality, apply_tuning, cursor_2d, Lighting, Picking, Shadows, Steering};
use game_render::tuning::RenderTuning;
use naval_core::Weather;
use naval_session::NavalSession;

/// Expects `game_render`'s 3D plugin, whose stage, models and smoke it uses.
pub struct NavalRenderPlugin;

/// What the scene is made from, and how far it is built.
#[derive(Resource, Default)]
pub struct Scene {
    pub spawned: bool,
    pub planted: bool,
    /// Ships and crews are aboard.
    manned: bool,
    pub relief: Option<Relief>,
    pub waves: Option<Waves>,
    pub surf: Option<Surf>,
    wash: Option<Wash>,
    /// How far fire has blackened each ship, 0 to 1.
    pub burnt: Vec<f32>,
    /// See `ShipParams::light`.
    light: [Vec4; 3],
}

impl Scene {
    /// How high the sea stands at a place in the rules' axes, as its shader draws it.
    pub fn water(&self, p: Vec2, time: f32) -> f32 {
        let depth = self.relief.as_ref().map_or(20.0, |r| -r.height(p));
        let swell = self.waves.as_ref().map_or(0.0, |w| w.height(p, depth, time));
        let surf = self.relief.as_ref().zip(self.surf.as_ref());
        swell + surf.map_or(0.0, |(r, s)| s.height(r, p, depth, time))
    }
}

impl Plugin for NavalRenderPlugin {
    fn build(&self, app: &mut App) {
        let at_sea = in_state(AppState::NavalBattle);
        let in_3d = at_sea.clone().and_then(in_state(ViewMode::ThreeD));
        let at_sea_3d = in_3d.clone();
        let in_2d = at_sea.clone().and_then(in_state(ViewMode::TwoD));
        app.add_plugins((SeaPlugin, CoastPlugin, ShipModelPlugin))
            .init_resource::<Scene>()
            .init_resource::<Decks>()
            .init_resource::<Cheers>()
            .init_resource::<Foam>()
            .init_resource::<FoamMap>()
            .init_resource::<Whitecaps>()
            .init_resource::<Stains>()
            .init_resource::<Gear>()
            .init_resource::<Wreckage>()
            .add_systems(OnEnter(AppState::NavalBattle), (begin, chart::make_chart))
            .add_systems(OnExit(ViewMode::ThreeD), forget)
            .add_systems(OnExit(AppState::NavalBattle), forget)
            .add_systems(OnExit(ViewMode::TwoD), chart::clear)
            .add_systems(Update, (ships::char_ships, wreckage::note, stains::spread).after(SimSet).run_if(at_sea))
            .add_systems(Update, (spawn_scene, man_ships, coast::plant).chain().run_if(in_3d.clone()))
            .add_systems(Update, game_render::photo::take_picture.run_if(in_3d.clone()))
            .add_systems(Update, (steer, pick).chain().in_set(CursorSet).run_if(in_3d.clone()))
            .add_systems(
                Update,
                (
                    (apply_tuning, fit_shadows.after(CursorSet), apply_quality).chain(),
                    sea::follow_camera.after(CursorSet),
                    sea::turn_tide,
                    stains::draw,
                    mirror::set_up,
                    plant_levels.after(CursorSet),
                    (
                        lanterns::hang,
                        (ships::sync_ships, ships::sync_aboard).chain(),
                        lanterns::sync,
                        (wreckage::cut, wreckage::lose, wreckage::topple, wreckage::fly).chain().after(wreckage::note),
                        crew::note_cheers,
                        crew::sync_crews,
                        crew::sync_rowers,
                        crew::crew_shadows,
                        gear::sync_shots,
                        gear::sync_ropes,
                        (fx::show_events, fx::burn, fx::boil, fx::spray, move_puffs, move_lamps, sea::mirror_lights).chain(),
                        (foam::stir, whitecaps::roll, foam::draw).chain(),
                        marks::draw.run_if(commanding),
                    )
                        .chain()
                        .run_if(|s: Res<Scene>| s.manned),
                )
                    .after(CursorSet)
                    .after(SimSet)
                    .run_if(in_3d),
            )
            .add_systems(
                PostUpdate,
                (
                    mirror::follow.before(TransformSystems::Propagate).before(CameraUpdateSystems),
                    mirror::without_shadows
                        .after(SimulationLightSystems::UpdateDirectionalLightCascades)
                        .before(SimulationLightSystems::UpdateLightFrusta),
                )
                    .run_if(at_sea_3d),
            )
            .add_systems(Update, (chart::steer, cursor_2d).chain().in_set(CursorSet).run_if(in_2d.clone()))
            .add_systems(Update, (chart::spawn_chart, chart::sync, chart::draw).chain().after(SimSet).run_if(in_2d));
    }
}

/// A new battle: nothing of the last one stays.
fn begin(
    mut scene: ResMut<Scene>,
    mut foam: ResMut<Foam>,
    (mut caps, mut stains): (ResMut<Whitecaps>, ResMut<Stains>),
    mut cheers: ResMut<Cheers>,
    mut wreck: ResMut<Wreckage>,
) {
    wreck.begin();
    *scene = Scene::default();
    *foam = Foam::default();
    *caps = Whitecaps::default();
    *stains = Stains::default();
    *cheers = Cheers::default();
}

/// `StagePlugin` clears the view; this is so that it can be built again.
fn forget(mut scene: ResMut<Scene>) {
    scene.spawned = false;
    scene.planted = false;
    scene.manned = false;
}

#[derive(SystemParam)]
pub struct Materials<'w> {
    seas: ResMut<'w, Assets<SeaMaterial>>,
    coasts: ResMut<'w, Assets<CoastMaterial>>,
    skies: ResMut<'w, Assets<SkyMaterial>>,
    smokes: ResMut<'w, Assets<SmokeMaterial>>,
    rains: ResMut<'w, Assets<RainMaterial>>,
    standard: ResMut<'w, Assets<StandardMaterial>>,
}

fn spawn_scene(
    mut commands: Commands,
    mut scene: ResMut<Scene>,
    session: Res<NavalSession>,
    (rig, tuning, ground, foam): (Res<CamRig>, Res<RenderTuning>, Res<GroundTextures>, Res<FoamMap>),
    (mut effects, mut gear, mut wreck, mut stains): (ResMut<Effects>, ResMut<Gear>, ResMut<Wreckage>, ResMut<Stains>),
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut media: ResMut<Assets<ScatteringMedium>>,
    mut materials: Materials,
) {
    if scene.spawned {
        return;
    }
    scene.spawned = true;
    let b = &session.battle;
    let conditions = (b.setup.time_of_day, b.setup.weather);
    let sky = Sky::of(conditions.0, conditions.1);
    let look = Lighting::of(conditions.0, conditions.1);
    let at = Transform::from_translation(world(rig.focus, 150.0)).looking_at(world(rig.focus, 0.0) + Vec3::Z, Vec3::Y);
    look.spawn(&mut commands, &sky, conditions, at, &tuning, &mut media);
    let noise = images.add(noise_image());
    sky.spawn(&mut commands, look.atmosphere, look.sun_dir, &noise, &mut meshes, &mut materials.skies);

    let relief = Relief::of(b);
    let waves = Waves::of(b.map(), b.setup.weather);
    let surf = Surf::new(&relief, Swell::new(b.sea.wind, waves.most()));
    let wash = sea::spawn_sea(
        &mut commands,
        b,
        &relief,
        (&waves, &surf),
        &sky,
        &noise,
        &foam,
        &mut stains,
        &mut images,
        &mut meshes,
        &mut materials.seas,
    );
    let season = b.map().season;
    let wetness = if b.setup.weather == Weather::Rain && !season.snows(b.setup.weather) { 1.0 } else { 0.0 };
    let horizon = sky.reflected()[0];
    let smoke = look.smoke(noise.clone(), false);
    scene.light = [smoke.lit.to_vec4(), smoke.shade.to_vec4(), smoke.sun];
    let light = (horizon, scene.light);
    coast::spawn_coast(&mut commands, b, &relief, light, wetness, &wash, &ground, &noise, &mut meshes, &mut materials.coasts);
    let smoke = materials.smokes.add(smoke);
    effects.begin(smoke, &mut meshes);
    effects.set_wind(world(b.sea.wind, 0.0));
    spawn_lamps(&mut commands, conditions.0);
    gear.begin(conditions.0, &mut meshes, &mut materials.standard);
    wreck.load(b, &mut meshes, &mut materials.standard, &mut images);
    let corners = images.add(sunken_image(b.sea.size, 40.0));
    spawn_falling(&mut commands, b.sea.size, 40.0, season, conditions.1, conditions.0, &corners, &mut meshes, &mut materials.rains);
    scene.relief = Some(relief);
    scene.waves = Some(waves);
    scene.surf = Some(surf);
    scene.wash = Some(wash);
}

/// The height of the ground at the corners of the map's cells, for the splashes of
/// rain. Deep down: they would hang still above the waves. The sea's shader has
/// rings of its own.
fn sunken_image(size: Vec2, cell: f32) -> Image {
    let (w, h) = ((size.x / cell) as u32 + 1, (size.y / cell) as u32 + 1);
    let size = Extent3d { width: w, height: h, depth_or_array_layers: 1 };
    let low = [(-50.0f32).to_le_bytes(); 2].concat();
    Image::new_fill(size, TextureDimension::D2, &low, TextureFormat::Rg32Float, RenderAssetUsages::RENDER_WORLD)
}

/// Ships and crews appear together, once all their models are there.
fn man_ships(
    mut commands: Commands,
    mut scene: ResMut<Scene>,
    session: Res<NavalSession>,
    assets: Res<AssetServer>,
    (ships, soldiers, effects, mut roster): (Res<ShipModels>, Res<SoldierModels>, Res<Effects>, ResMut<game_render::roster::Roster>),
    mut decks: ResMut<Decks>,
    mut hulls: ResMut<Assets<ShipMaterial>>,
    mut clothes: ResMut<Assets<ModelMaterial>>,
    mut images: ResMut<Assets<Image>>,
) {
    if !scene.spawned || scene.manned || !ships.ready(&assets) || !soldiers.ready(&assets) {
        return;
    }
    let (Some(waves), Some(wash)) = (scene.waves, &scene.wash) else { return };
    let b = &session.battle;
    ships::spawn_ships(&mut commands, b, &ships, (&waves, wash), scene.light, &mut hulls, &mut decks);
    scene.manned = true;
    crew::spawn_crews(&mut commands, b, &soldiers, &mut clothes, &mut images, &mut roster);
    fx::spawn_fires(&mut commands, b, &effects);
}

fn steer(session: Res<NavalSession>, scene: Res<Scene>, mut steering: Steering) {
    let ground = |p: Vec2| scene.relief.as_ref().map_or(0.0, |r| r.height(p)).max(0.0);
    steering.steer(session.battle.sea.size, ground, ground);
}

/// The cursor points at decks, land or water, whichever it meets first.
fn pick(session: Res<NavalSession>, scene: Res<Scene>, mut picking: Picking) {
    let b = &session.battle;
    let shown: Vec<_> = b.ships.iter().filter(|s| s.in_the_fight() && session.ship_visible(s.id)).map(|s| (s, b.deck_of(s.id))).collect();
    let height = |p: Vec2| {
        let deck = shown.iter().filter(|(s, d)| s.pos.distance_squared(p) < d.length * d.length * 0.3 && d.within(s.to_local(p)));
        let deck = deck.map(|(_, d)| d.bulwark).fold(0.0, f32::max);
        scene.relief.as_ref().map_or(0.0, |r| r.height(p)).max(deck)
    };
    picking.pick(height, |p| b.sea.inside(p));
}

fn fit_shadows(scene: Res<Scene>, mut shadows: Shadows) {
    shadows.fit(|p| scene.relief.as_ref().map_or(0.0, |r| r.height(p)).max(0.0));
}
