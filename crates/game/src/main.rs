//! Sengoku Battle Simulator: the playable game (2D and 3D views).
//!
//! This binary only wires plugins together; the game lives in
//! `game_core`, `game_render`, `game_ui` and (feature `devtools`)
//! `game_devtools`.
mod audio;
mod cli;

use bevy::prelude::*;
use bevy::window::PresentMode;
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
    let mut app = App::new();
    app
        .add_plugins(DefaultPlugins.set(WindowPlugin {
            primary_window: Some(Window {
                title: "Sengoku Battle Simulator".into(),
                resolution: (1600, 900).into(),
                present_mode: PresentMode::AutoVsync,
                ..default()
            }),
            ..default()
        }))
        .add_plugins(EguiPlugin::default())
        .add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default())
        .insert_resource(EguiGlobalSettings { auto_create_primary_context: false, ..default() })
        .init_state::<AppState>()
        .init_state::<ViewMode>()
        .insert_resource(args)
        .insert_resource(Content::load())
        .insert_resource(ClearColor(Color::srgb(0.08, 0.08, 0.1)))
        .add_plugins((
            game_core::bridge::BridgePlugin,
            game_core::input::InputPlugin,
            game_core::camera::CameraPlugin,
            game_render::Render2dPlugin,
            game_render::Render3dPlugin,
            game_ui::UiPlugin,
            game_ui::MenuPlugin,
            audio::AudioFxPlugin,
            game_ui::TutorialPlugin,
            cli::CliPlugin,
        ))
        .add_systems(PreStartup, spawn_ui_camera);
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
fn spawn_ui_camera(mut commands: Commands) {
    commands.spawn((
        Camera2d,
        Camera { order: 100, clear_color: ClearColorConfig::None, ..default() },
        bevy::camera::visibility::RenderLayers::layer(31),
        PrimaryEguiContext,
    ));
}
