//! Sengoku Battle Simulator: the playable game (2D and 3D views).
//!
//! This binary only wires plugins together; the game lives in
//! `game_core`, `game_session`, `game_audio`, `game_render` and `game_ui`, in
//! `naval_session`, `naval_audio`, `naval_render` and `naval_ui` for battles at
//! sea, and (feature `devtools`) in `game_devtools`.
mod cli;
mod render_bench;

use bevy::camera::{CameraOutputMode, MsaaWriteback};
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy::render::settings::{InstanceFlags, WgpuFeatures, WgpuSettings};
use bevy::render::RenderPlugin;
use bevy::window::PresentMode;
use bevy::winit::WinitSettings;
use bevy_egui::{EguiGlobalSettings, EguiPlugin, PrimaryEguiContext};
use game_core::args::CliArgs;
use game_core::state::{AppState, Content, ViewMode};

fn main() {
    let args = CliArgs::from_env();
    #[cfg(not(feature = "devtools"))]
    if args.has("--input-script") || args.has("--record-script") {
        eprintln!("this build has no dev tools; rebuild with `--features devtools` to use --input-script / --record-script");
        std::process::exit(2);
    }
    // These measure frame cost, so don't wait for the display.
    let present_mode = if args.has("--fps") || args.has("--render-bench") { PresentMode::AutoNoVsync } else { PresentMode::AutoVsync };
    // Has wgpu check the size of every draw call in a pass of its own. Bevy
    // means to turn that off in release builds, but only does so where Direct3D,
    // which needs it, isn't even on the list.
    let mut instance_flags = WgpuSettings::default().instance_flags;
    if !cfg!(any(debug_assertions, windows)) {
        instance_flags.remove(InstanceFlags::VALIDATION_INDIRECT_CALL);
    }
    let mut app = App::new();
    app.add_plugins(
        DefaultPlugins
            .set(WindowPlugin {
                primary_window: Some(Window {
                    title: "Sengoku Battle Simulator".into(),
                    resolution: (1600, 900).into(),
                    present_mode,
                    ..default()
                }),
                ..default()
            })
            .set(AssetPlugin {
                // The same folder as the maps and unit data; it may lie outside
                // the one Bevy would pick.
                file_path: sim_core::content::find_assets_dir().canonicalize().unwrap_or_default().to_string_lossy().into_owned(),
                ..default()
            })
            .set(RenderPlugin {
                render_creation: WgpuSettings {
                    // With texture arrays Bevy searches a list of reflection probes for
                    // every pixel. We only have the sky, and the single-map path draws
                    // the same picture about 3.5 ms a frame faster (M1 Pro, 3200x1800).
                    disabled_features: Some(WgpuFeatures::TEXTURE_BINDING_ARRAY),
                    instance_flags,
                    ..default()
                }
                .into(),
                ..default()
            }),
    )
    .add_plugins(EguiPlugin::default())
    .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
    .insert_resource(EguiGlobalSettings { auto_create_primary_context: false, ..default() })
    .init_state::<AppState>()
    .init_state::<ViewMode>()
    .insert_resource(args)
    .insert_resource(Content::load())
    .insert_resource(ClearColor(Color::srgb(0.08, 0.08, 0.1)))
    .add_plugins((
        game_session::SessionPlugin,
        game_core::input::InputPlugin,
        game_core::camera::CameraPlugin,
        game_core::graphics::GraphicsPlugin,
        game_render::Render2dPlugin,
        game_render::Render3dPlugin,
        (game_ui::ThemePlugin, game_ui::HudPlugin),
        game_ui::MenuPlugin,
        game_audio::GameAudioPlugin,
        game_ui::TutorialPlugin,
        cli::CliPlugin,
        render_bench::RenderBenchPlugin,
    ))
    .add_plugins((
        naval_session::NavalSessionPlugin,
        naval_render::NavalRenderPlugin,
        naval_audio::NavalAudioPlugin,
        naval_ui::NavalUiPlugin,
    ))
    .add_systems(PreStartup, spawn_ui_camera);
    if present_mode == PresentMode::AutoNoVsync {
        // By default Bevy holds a window without focus to 60 updates a second.
        app.insert_resource(WinitSettings::continuous());
    }
    // Order matters: the script plugin appends its `launch:` flags to
    // `CliArgs`, and the recorder reads them.
    #[cfg(feature = "devtools")]
    app.add_plugins((game_devtools::ScriptPlugin, game_devtools::RecordPlugin));
    let exit = app.run();
    // Propagate the exit code (input scripts exit with 1 when a check fails).
    if let AppExit::Error(code) = exit {
        std::process::exit(code.get() as i32);
    }
}

/// A persistent overlay camera that owns the egui context; it renders only
/// the UI (an unused render layer), on top of whichever view is active.
///
/// It starts from a transparent texture and is blended over the finished view,
/// because the 3D camera (HDR, no MSAA) can't share a render texture with it.
/// Its MSAA must match the 2D camera's: Bevy shares their depth texture.
fn spawn_ui_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera {
            order: 100,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                clear_color: ClearColorConfig::Default,
            },
            msaa_writeback: MsaaWriteback::Off,
            ..default()
        },
        bevy::camera::visibility::RenderLayers::layer(31),
        PrimaryEguiContext,
    ));
}
