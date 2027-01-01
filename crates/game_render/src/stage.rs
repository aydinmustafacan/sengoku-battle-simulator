//! What any battle in 3D stands on, whatever is fought over: the camera and how
//! it is steered, the sun, the sky's light, grading, shadows, and what the
//! player's choice under Graphics does to them. It knows the weather and the
//! time of day, but no battle.
use crate::fire::FireMaterial;
use crate::rain::RainPlugin;
use crate::sky::{Sky, SkyPlugin};
use crate::smoke::{SmokeMaterial, SmokePlugin};
use crate::tuning::{follow_choice, AntiAlias, RenderTuning};
use bevy::anti_alias::fxaa::Fxaa;
use bevy::anti_alias::smaa::{Smaa, SmaaPreset};
use bevy::asset::RenderAssetUsages;
use bevy::camera::{Exposure, Hdr};
use bevy::core_pipeline::prepass::{DepthPrepass, NormalPrepass};
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::light::atmosphere::{Falloff, PhaseFunction, ScatteringMedium, ScatteringTerm};
use bevy::light::cluster::GlobalClusterSettings;
use bevy::light::{Atmosphere, AtmosphereEnvironmentMapLight, CascadeShadowConfig, CascadeShadowConfigBuilder, ShadowFilteringMethod};
use bevy::pbr::{AtmosphereSettings, ScreenSpaceAmbientOcclusion, ScreenSpaceAmbientOcclusionQualityLevel};
use bevy::post_process::bloom::Bloom;
use bevy::prelude::*;
use bevy::render::mesh::{Indices, PrimitiveTopology};
use bevy::render::view::{ColorGrading, ColorGradingGlobal, ColorGradingSection};
use bevy::window::PrimaryWindow;
use bevy_egui::input::EguiWantsInput;
use game_core::camera::*;
use game_core::input::{CursorWorld, ScriptCursor};
use game_core::state::{AppState, ViewMode};
use sim_core::{TimeOfDay, Weather};

pub struct StagePlugin;

impl Plugin for StagePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((SkyPlugin, RainPlugin, SmokePlugin, crate::sky_light::SkyLightPlugin, crate::resolution::ResolutionPlugin))
            .init_resource::<RenderTuning>()
            .add_systems(Startup, cluster_on_cpu)
            .add_systems(PreUpdate, follow_choice)
            .add_systems(OnExit(ViewMode::ThreeD), clear_view)
            .add_systems(OnExit(AppState::Battle), clear_view)
            .add_systems(OnExit(AppState::NavalBattle), clear_view);
    }
}

fn clear_view(mut commands: Commands, q: Query<Entity, With<View3d>>) {
    for e in &q {
        commands.entity(e).despawn();
    }
}

/// Everything there is only in the 3D view. Leaving a battle or the view
/// despawns whatever has it.
#[derive(Component, Clone)]
pub struct View3d;

/// Sorting a few lamps into the view is no work for the graphics card. Bevy
/// would also read their number back from it, and now and then reads rubbish,
/// asks for 4 GB to hold that many, and crashes.
fn cluster_on_cpu(clusters: Option<ResMut<GlobalClusterSettings>>) {
    if let Some(mut clusters) = clusters {
        clusters.gpu_clustering = None;
    }
}

/// Stable pseudo-random number in 0..1 for cosmetic variation. The renderer
/// must never draw from the simulation's RNG.
pub fn hash01(i: u32, salt: u32) -> f32 {
    let mut h = i.wrapping_mul(0x9E37_79B1) ^ salt.wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Earth's atmosphere with a layer of haze near the ground. On its own the air
/// only starts to show over tens of kilometres, and the view ends after five.
fn hazy_air(time: TimeOfDay) -> ScatteringMedium {
    // Evening air is heavy, and glows around a low sun.
    let thick = if time == TimeOfDay::Dusk { 1.5 } else { 0.8 };
    let mut air = ScatteringMedium::earth(1024, 256);
    air.terms.push(ScatteringTerm {
        absorption: Vec3::ZERO,
        scattering: Vec3::new(6.0e-5, 6.6e-5, 7.6e-5) * thick,
        falloff: Falloff::Exponential { scale: 0.6 / 100.0 },
        phase: PhaseFunction::Mie { asymmetry: 0.55 },
    });
    air.with_label("hazy_atmosphere")
}

/// Sun, sky and grading for a time of day and weather.
pub struct Lighting {
    /// Physically based sky, which also lights the scene. Only for clear
    /// weather: it can't draw overcast, and at night there is no sun.
    pub atmosphere: bool,
    pub sun_dir: Vec3,
    sun_color: Color,
    illuminance: f32,
    /// Gun smoke on the sunlit and shaded side. Final colours: smoke isn't lit
    /// by the scene, so it has to be told how dark it is.
    smoke_colors: (Color, Color),
    /// Light in the shade, from the sky and off the ground.
    ambient_color: Color,
    ambient: f32,
    /// Share of the sky's own light, where there is an atmosphere.
    sky_light: f32,
    ev100: f32,
    temperature: f32,
    saturation: f32,
    /// In the midtones, and in shadows and highlights. Those two must be alike:
    /// between shadows and midtones Bevy mixes in the highlights by mistake,
    /// which would draw a line around everything dark.
    contrast: [f32; 2],
}

impl Lighting {
    pub fn of(time: TimeOfDay, weather: Weather) -> Lighting {
        use bevy::light::light_consts::lux;
        let clear = weather == Weather::Clear;
        let atmosphere = clear && time != TimeOfDay::Night;
        let shade = if time == TimeOfDay::Dusk { 1150.0 } else { 4800.0 };
        let (sun_color, illuminance, ambient) = match time {
            // The atmosphere tints and dims raw sunlight itself. Its own light in
            // the shade is weakened, see `sky_light`; this lifts what would be black.
            TimeOfDay::Day if atmosphere => (Color::srgb(1.0, 0.975, 0.92), lux::RAW_SUNLIGHT, shade),
            _ if atmosphere => (Color::WHITE, lux::RAW_SUNLIGHT, shade),
            // Under rain clouds it is dim, and what light there is comes from one side.
            TimeOfDay::Day if weather == Weather::Rain => (Color::srgb(0.90, 0.96, 1.0), 6200.0, 350.0),
            TimeOfDay::Day => (Color::srgb(1.0, 0.97, 0.9), 11500.0, 560.0),
            TimeOfDay::Dusk => (Color::srgb(1.0, 0.65, 0.4), 3500.0, 420.0),
            TimeOfDay::Night => (Color::srgb(0.6, 0.7, 1.0), 1500.0, 260.0),
        };
        Lighting {
            atmosphere,
            sun_dir: match time {
                TimeOfDay::Dusk => Vec3::new(-1.0, -0.2, -0.3),
                // Low enough for shadows longer than men are tall.
                TimeOfDay::Day if clear => Vec3::new(-0.65, -0.50, -0.45),
                // The moon, or where clouds are brightest.
                _ => Vec3::new(-0.6, -0.75, -0.4),
            },
            smoke_colors: match (time, clear) {
                (TimeOfDay::Day, true) => (Color::srgb(0.95, 0.94, 0.91), Color::srgb(0.6, 0.64, 0.7)),
                (TimeOfDay::Day, false) if weather == Weather::Rain => (Color::srgb(0.60, 0.62, 0.64), Color::srgb(0.44, 0.47, 0.50)),
                (TimeOfDay::Day, false) => (Color::srgb(0.76, 0.77, 0.78), Color::srgb(0.6, 0.62, 0.65)),
                (TimeOfDay::Dusk, _) => (Color::srgb(0.86, 0.72, 0.56), Color::srgb(0.4, 0.38, 0.4)),
                (TimeOfDay::Night, _) => (Color::srgb(0.27, 0.31, 0.39), Color::srgb(0.13, 0.16, 0.22)),
            },
            sun_color,
            ambient_color: match time {
                // Blue against the warm sun, or nothing tells shade from dark paint.
                TimeOfDay::Day if clear => Color::srgb(0.78, 0.90, 1.05),
                TimeOfDay::Day => Color::srgb(0.92, 0.95, 0.93),
                TimeOfDay::Dusk => Color::srgb(0.82, 0.80, 1.0),
                TimeOfDay::Night => Color::srgb(0.70, 0.80, 1.0),
            },
            illuminance: if clear { illuminance } else { illuminance * 0.45 },
            ambient,
            sky_light: if time == TimeOfDay::Dusk { 0.8 } else { 0.55 },
            ev100: match time {
                _ if !atmosphere => Exposure::EV100_BLENDER,
                TimeOfDay::Dusk => 12.0,
                _ => 12.95,
            },
            temperature: match time {
                TimeOfDay::Dusk if clear => 0.015,
                _ => 0.0,
            },
            saturation: match (clear, time) {
                // Contrast adds enough of its own.
                (true, TimeOfDay::Day) => 1.0,
                (true, _) => 1.05,
                _ => 0.80,
            },
            // It pivots on mid-grey, so in the shadows it would crush woods and dim
            // scenes to black.
            contrast: match time {
                TimeOfDay::Day if clear => [1.15, 1.03],
                TimeOfDay::Day => [1.10, 1.01],
                TimeOfDay::Dusk if clear => [1.14, 1.01],
                _ => [1.08, 1.0],
            },
        }
    }

    fn grading(&self) -> ColorGrading {
        let [midtones, ends] = self.contrast.map(|contrast| ColorGradingSection { contrast, ..default() });
        ColorGrading {
            global: ColorGradingGlobal { temperature: self.temperature, post_saturation: self.saturation, ..default() },
            shadows: ends,
            midtones,
            highlights: ends,
        }
    }

    /// What gun smoke is made of in this light, and what hooves throw up where
    /// snow lies.
    pub fn smoke(&self, noise: Handle<Image>, snowy: bool) -> SmokeMaterial {
        SmokeMaterial {
            lit: self.smoke_colors.0.into(),
            shade: self.smoke_colors.1.into(),
            sun: (-self.sun_dir.normalize()).extend(f32::from(snowy)),
            noise,
        }
    }

    /// What the fires of castles are made of.
    pub(crate) fn flames(&self, noise: Handle<Image>, wind: Vec3) -> FireMaterial {
        FireMaterial {
            lit: self.smoke_colors.0.into(),
            shade: self.smoke_colors.1.into(),
            sun: (-self.sun_dir.normalize()).extend(0.0),
            wind: wind.extend(0.0),
            noise,
        }
    }

    /// The camera and what lights the scene.
    pub fn spawn(
        &self,
        commands: &mut Commands,
        sky: &Sky,
        (time, weather): (TimeOfDay, Weather),
        at: Transform,
        tuning: &RenderTuning,
        media: &mut Assets<ScatteringMedium>,
    ) {
        let mut cam = commands.spawn((
            Camera3d::default(),
            Camera { clear_color: ClearColorConfig::Custom(sky.horizon), ..default() },
            Projection::Perspective(PerspectiveProjection { far: 6000.0, ..default() }),
            at,
            // `apply_quality` may add ambient occlusion and bloom.
            (Hdr, Msaa::Off, SMAA),
            ShadowFilteringMethod::Hardware2x2,
            self.grading(),
            Exposure { ev100: self.ev100 },
            MainCam,
            View3d,
        ));
        if self.atmosphere {
            cam.insert((
                // The map is about a kilometre across; the default 32 km haze range wastes the LUT.
                // The sky tables are redrawn every frame. They hold smooth gradients,
                // so they can be coarser than the defaults.
                AtmosphereSettings {
                    aerial_view_lut_max_distance: 6000.0,
                    transmittance_lut_size: UVec2::new(128, 64),
                    transmittance_lut_samples: 20,
                    multiscattering_lut_size: UVec2::splat(16),
                    multiscattering_lut_dirs: 32,
                    multiscattering_lut_samples: 10,
                    sky_view_lut_size: UVec2::new(200, 100),
                    ..default()
                },
                // At its full strength it fills the shade until nothing stands out.
                AtmosphereEnvironmentMapLight { intensity: self.sky_light, size: UVec2::splat(64), ..default() },
            ));
            commands.spawn((Atmosphere::earth(media.add(hazy_air(time))), View3d));
        } else {
            cam.insert(sky.fog(weather));
        }
        commands.insert_resource(GlobalAmbientLight { color: self.ambient_color, brightness: self.ambient, ..default() });
        commands.spawn((
            DirectionalLight { illuminance: self.illuminance, color: self.sun_color, shadow_maps_enabled: true, ..default() },
            shadow_cascades(tuning, HIGH_UP),
            Transform::default().looking_to(self.sun_dir, Vec3::Y),
            View3d,
        ));
    }
}

/// A clan's colour as dyed cloth has it: less pure than on the map and in the
/// interface, where it only has to stand out.
pub fn dyed(color: [f32; 3]) -> [f32; 3] {
    let grey = color[0] * 0.2126 + color[1] * 0.7152 + color[2] * 0.0722;
    color.map(|c| (c + (grey - c) * 0.16) * 0.95)
}

/// Five metres of thin air behind a missile that flies along -z, fading out.
pub fn trail_mesh() -> Mesh {
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    for side in [Vec3::X, Vec3::Y] {
        let base = pos.len() as u32;
        for (z, half, alpha) in [(0.4, 0.016, 1.0), (5.0, 0.004, 0.0)] {
            for s in [-half, half] {
                pos.push((side * s + Vec3::Z * z).to_array());
                col.push([1.0, 1.0, 1.0, alpha]);
            }
        }
        idx.extend([0, 1, 3, 0, 3, 2].map(|k| base + k));
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

/// What the air behind a missile looks like; without it arrows are lost in the distance.
pub fn trail_material(time: TimeOfDay) -> StandardMaterial {
    let air = if time == TimeOfDay::Night { 0.35 } else { 0.95 };
    StandardMaterial {
        base_color: Color::linear_rgba(air, air, air, 0.34),
        alpha_mode: AlphaMode::Blend,
        unlit: true,
        cull_mode: None,
        ..default()
    }
}

pub fn bullet_mesh() -> Mesh {
    Cuboid::new(0.08, 0.08, 1.6).into()
}

pub fn bullet_material() -> StandardMaterial {
    // Unlit materials ignore `emissive`; this is brighter than any sunlit thing.
    StandardMaterial { base_color: Color::linear_rgb(6.0, 3.8, 1.2), unlit: true, ..default() }
}

/// Moves the camera by keys and mouse.
#[derive(SystemParam)]
pub struct Steering<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    time: Res<'w, Time>,
    egui: Res<'w, EguiWantsInput>,
    rig: ResMut<'w, CamRig>,
    photo: Res<'w, PhotoMode>,
    intro: Res<'w, Intro>,
    cams: Query<'w, 's, &'static mut Transform, With<MainCam>>,
}

impl Steering<'_, '_> {
    /// `size` of the map, and heights: of the `ground` on the map, and of what
    /// lies `beneath` any point.
    pub fn steer(&mut self, size: Vec2, ground: impl Fn(Vec2) -> f32, beneath: impl Fn(Vec2) -> f32) {
        let dt = self.time.delta_secs();
        // A photographer may lie on the ground, and go right up to a face.
        let ((low, high), (near, far), above) =
            if self.photo.on { ((-0.35, 1.5), (1.5, 900.0), 0.35) } else { (CamRig::PITCH, CamRig::DIST, 3.0) };
        if !self.egui.wants_any_keyboard_input() && !self.intro.running() {
            let mut f = 0.0;
            let mut r = 0.0;
            if self.keys.pressed(KeyCode::KeyW) || self.keys.pressed(KeyCode::ArrowUp) {
                f += 1.0;
            }
            if self.keys.pressed(KeyCode::KeyS) || self.keys.pressed(KeyCode::ArrowDown) {
                f -= 1.0;
            }
            if self.keys.pressed(KeyCode::KeyD) || self.keys.pressed(KeyCode::ArrowRight) {
                r += 1.0;
            }
            if self.keys.pressed(KeyCode::KeyA) || self.keys.pressed(KeyCode::ArrowLeft) {
                r -= 1.0;
            }
            let fwd = Vec2::new(self.rig.yaw.sin(), self.rig.yaw.cos());
            let right = Vec2::new(self.rig.yaw.cos(), -self.rig.yaw.sin());
            let speed = (self.rig.dist * 1.2).max(if self.photo.on { 3.0 } else { 25.0 });
            self.rig.focus += (fwd * f + right * r) * speed * dt;
            if self.keys.pressed(KeyCode::KeyQ) {
                self.rig.yaw -= 1.5 * dt;
            }
            if self.keys.pressed(KeyCode::KeyE) {
                self.rig.yaw += 1.5 * dt;
            }
            if self.keys.pressed(KeyCode::KeyZ) {
                self.rig.pitch = (self.rig.pitch + 0.8 * dt).min(high);
            }
            if self.keys.pressed(KeyCode::KeyX) {
                self.rig.pitch = (self.rig.pitch - 0.8 * dt).max(low);
            }
            if self.photo.on {
                let rise = self.keys.pressed(KeyCode::KeyR) as i32 - self.keys.pressed(KeyCode::KeyF) as i32;
                self.rig.lift = (self.rig.lift + rise as f32 * (self.rig.dist * 0.4).max(1.0) * dt).clamp(-1.3, 60.0);
            }
        }
        if self.mouse.pressed(MouseButton::Middle) {
            self.rig.yaw += self.motion.delta.x * 0.005;
            self.rig.pitch = (self.rig.pitch + self.motion.delta.y * 0.004).clamp(low, high);
        }
        if !self.egui.wants_any_pointer_input() && self.scroll.delta.y != 0.0 {
            self.rig.dist = (self.rig.dist * (1.0 - self.scroll.delta.y.clamp(-5.0, 5.0) * 0.1)).clamp(near, far);
        }
        self.rig.focus = self.rig.focus.clamp(Vec2::ZERO, size);
        let focus3 = Vec3::new(self.rig.focus.x, ground(self.rig.focus) + (1.5 + self.rig.lift), -self.rig.focus.y);
        let back = -Vec2::new(self.rig.yaw.sin(), self.rig.yaw.cos());
        let horiz = back * self.rig.dist * self.rig.pitch.cos();
        let cam_xy = self.rig.focus + horiz;
        let mut y = focus3.y + self.rig.dist * self.rig.pitch.sin();
        y = y.max(beneath(cam_xy) + above);
        let pos = Vec3::new(cam_xy.x, y, -cam_xy.y);
        for mut tf in &mut self.cams {
            *tf = Transform::from_translation(pos).looking_at(focus3, Vec3::Y);
        }
    }
}

/// Moves the camera over the 2D map by keys and mouse.
#[derive(SystemParam)]
pub struct Chart<'w, 's> {
    keys: Res<'w, ButtonInput<KeyCode>>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    time: Res<'w, Time>,
    egui: Res<'w, EguiWantsInput>,
    cam: ResMut<'w, Cam2d>,
    cams: Query<'w, 's, (&'static mut Transform, &'static mut Projection), With<MainCam>>,
}

impl Chart<'_, '_> {
    /// `size` of the map.
    pub fn steer(&mut self, size: Vec2) {
        let (keys, cam) = (&self.keys, &mut self.cam);
        let mut pan = Vec2::ZERO;
        if !self.egui.wants_any_keyboard_input() {
            let held = |a, b| keys.any_pressed([a, b]) as i32 as f32;
            pan.x = held(KeyCode::KeyD, KeyCode::ArrowRight) - held(KeyCode::KeyA, KeyCode::ArrowLeft);
            pan.y = held(KeyCode::KeyW, KeyCode::ArrowUp) - held(KeyCode::KeyS, KeyCode::ArrowDown);
        }
        let s = cam.scale;
        cam.center += pan * 900.0 * s * self.time.delta_secs();
        if self.mouse.pressed(MouseButton::Middle) {
            cam.center += Vec2::new(-self.motion.delta.x, self.motion.delta.y) * s;
        }
        if !self.egui.wants_any_pointer_input() && self.scroll.delta.y != 0.0 {
            cam.scale = (cam.scale * (1.0 - self.scroll.delta.y.clamp(-5.0, 5.0) * 0.1)).clamp(0.04, 2.5);
        }
        cam.center = cam.center.clamp(Vec2::ZERO, size);
        for (mut tf, mut proj) in &mut self.cams {
            tf.translation.x = cam.center.x;
            tf.translation.y = cam.center.y;
            if let Projection::Orthographic(o) = &mut *proj {
                o.scale = cam.scale;
            }
        }
    }
}

/// Finds the place on the 2D map that the cursor points at.
pub fn cursor_2d(
    windows: Query<&Window, With<PrimaryWindow>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    script: Res<ScriptCursor>,
    mut cursor: ResMut<CursorWorld>,
) {
    cursor.pos = None;
    cursor.screen = None;
    let Ok(win) = windows.single() else { return };
    let Some(sp) = script.screen(win) else { return };
    cursor.screen = Some(sp);
    if let Ok((cam, gt)) = cams.single() {
        cursor.pos = cam.viewport_to_world_2d(gt, sp).ok();
    }
}

/// Finds the place on the map that the cursor points at.
#[derive(SystemParam)]
pub struct Picking<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    cams: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MainCam>>,
    script: Res<'w, ScriptCursor>,
    cursor: ResMut<'w, CursorWorld>,
}

impl Picking<'_, '_> {
    pub fn pick(&mut self, ground: impl Fn(Vec2) -> f32, inside: impl Fn(Vec2) -> bool) {
        self.cursor.pos = None;
        self.cursor.screen = None;
        let Ok(win) = self.windows.single() else { return };
        let Some(sp) = self.script.screen(win) else { return };
        self.cursor.screen = Some(sp);
        let Ok((cam, gt)) = self.cams.single() else { return };
        let Ok(ray) = cam.viewport_to_world(gt, sp) else { return };
        let below = |p: Vec3| p.y <= ground(Vec2::new(p.x, -p.z));
        let mut prev = 0.0;
        let step = 2.0;
        let mut d = step;
        while d < 4000.0 {
            let p = ray.get_point(d);
            if below(p) {
                let (mut lo, mut hi) = (prev, d);
                for _ in 0..10 {
                    let mid = (lo + hi) * 0.5;
                    if below(ray.get_point(mid)) {
                        hi = mid
                    } else {
                        lo = mid
                    }
                }
                let hit = ray.get_point(hi);
                let sim = Vec2::new(hit.x, -hit.z);
                if inside(sim) {
                    self.cursor.pos = Some(sim);
                }
                return;
            }
            prev = d;
            d += step * (1.0 + d / 300.0);
        }
    }
}

/// Metres above the ground from which shadows reach all the way.
pub const HIGH_UP: f32 = 60.0;

/// Down among the men the nearest shadow map covers only them, and so is
/// sharp, and what is far away is too low on the horizon for its shadow to
/// show. From high up everything is far. `height`: of the camera, in metres.
///
/// Each map costs most of a millisecond there, where the most is in view, and
/// the middle one can go if the first reaches further. From above its loss
/// would show: soldiers a hundred metres off would have blurs for shadows.
fn shadow_cascades(tuning: &RenderTuning, height: f32) -> CascadeShadowConfig {
    /// Metres above the ground that still count as among the men.
    const LOW: f32 = 14.0;
    let high = (height / HIGH_UP).clamp(0.0, 1.0);
    let maps = if height < LOW { tuning.low_cascades.min(tuning.cascades) } else { tuning.cascades };
    let first = if maps < tuning.cascades { 36.0 } else { 24.0 };
    CascadeShadowConfigBuilder {
        maximum_distance: tuning.shadow_distance * (0.58 + 0.42 * high),
        first_cascade_far_bound: first + 36.0 * high,
        num_cascades: maps,
        ..default()
    }
    .build()
}

/// The lesser presets overlook most edges: they compare linear light, in which
/// dark colours hardly differ. This one costs no more that could be measured.
const SMAA: Smaa = Smaa { preset: SmaaPreset::Ultra };

/// Applies `RenderTuning` when the player or `--render-bench` changes it.
pub fn apply_tuning(
    tuning: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<Entity, With<MainCam>>,
    mut suns: Query<&mut DirectionalLight>,
) {
    if !tuning.is_changed() {
        return;
    }
    for cam in &cams {
        let mut cam = commands.entity(cam);
        cam.remove::<(Smaa, Fxaa)>().insert(if tuning.anti_alias == AntiAlias::Msaa { Msaa::Sample4 } else { Msaa::Off });
        match tuning.anti_alias {
            AntiAlias::Smaa => drop(cam.insert(SMAA)),
            AntiAlias::Fxaa => drop(cam.insert(Fxaa::default())),
            AntiAlias::None | AntiAlias::Msaa => {}
        }
    }
    for mut sun in &mut suns {
        sun.shadow_maps_enabled = tuning.shadow_distance > 0.0;
    }
}

/// Fits the shadow maps to the height of the camera. In steps, because the
/// edges of all shadows crawl whenever the maps change.
#[derive(SystemParam)]
pub struct Shadows<'w, 's> {
    tuning: Res<'w, RenderTuning>,
    cam: Single<'w, 's, &'static GlobalTransform, With<MainCam>>,
    suns: Query<'w, 's, (Ref<'static, DirectionalLight>, &'static mut CascadeShadowConfig)>,
    fitted: Local<'s, f32>,
}

impl Shadows<'_, '_> {
    /// `ground`: the height of what lies below a point.
    pub fn fit(&mut self, ground: impl Fn(Vec2) -> f32) {
        let (tuning, fitted) = (&self.tuning, &mut self.fitted);
        let eye = self.cam.translation();
        let height = (eye.y - ground(Vec2::new(eye.x, -eye.z))).clamp(4.0, HIGH_UP);
        let far_off = height > **fitted * 1.3 || height < **fitted / 1.3;
        for (sun, mut cascades) in &mut self.suns {
            if tuning.shadow_distance > 0.0 && (far_off || tuning.is_changed() || sun.is_added()) {
                **fitted = height;
                *cascades = shadow_cascades(tuning, height);
            }
        }
    }
}

/// Adds and removes what the player chose under Graphics. Everything carries
/// its own shading without them.
pub fn apply_quality(
    want: Res<RenderTuning>,
    mut commands: Commands,
    cams: Query<(Entity, Has<Bloom>, Has<ScreenSpaceAmbientOcclusion>), With<MainCam>>,
) {
    for (cam, bloom, occlusion) in &cams {
        let mut cam = commands.entity(cam);
        if want.bloom && !bloom {
            // Half the usual size: the glow is a blur anyway, and this is cheaper.
            cam.insert(Bloom { intensity: 0.12, max_mip_dimension: 256, ..Bloom::NATURAL });
        } else if !want.bloom && bloom {
            cam.remove::<Bloom>();
        }
        if want.occlusion && !occlusion {
            let quality_level = ScreenSpaceAmbientOcclusionQualityLevel::Low;
            cam.insert(ScreenSpaceAmbientOcclusion { quality_level, radius: 0.9, ..default() });
        } else if !want.occlusion && occlusion {
            cam.remove::<(ScreenSpaceAmbientOcclusion, DepthPrepass, NormalPrepass)>();
        }
    }
}
