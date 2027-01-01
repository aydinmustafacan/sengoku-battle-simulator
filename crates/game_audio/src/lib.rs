//! Everything the player hears.
//!
//! The simulation knows nothing of this crate: it reports events, and the
//! systems here read them (and the state of the battle) once a frame, after the
//! simulation has run. So replays and the headless tools are the same with or
//! without sound.
//!
//! ```text
//! CommandFeedback -> feedback ─┐
//! BattleEvent ----> combat ────┤
//! melees, routs --> crowd ─────┤
//! small things ---> detail ────┤
//! moving units ---> movement ──┼─> engine -> mixer -> Bevy audio -> device
//! terrain, weather > ambience ─┤  (and the echo of the place)
//! state of battle -> music ────┘
//! ```
//!
//! For battles at sea, `naval_audio` takes the places of combat, crowd, movement
//! and ambience, and plays through the same engine.
pub mod ambience;
pub mod assets;
pub mod combat;
pub mod crowd;
pub mod detail;
pub mod engine;
pub mod feedback;
pub mod mixer;
pub mod movement;
pub mod music;
pub mod settings;
mod siege;
pub mod space;
pub mod spatial;
pub mod synthesis;

pub use settings::AudioSettings;

use bevy::audio::AddAudioSource;
use bevy::prelude::*;
use game_core::feedback::{BuildingFell, FenceBroken};
use game_core::session::SimSet;
use game_core::state::{in_battle, AppState};

/// Loads the sounds and plays them.
pub struct GameAudioPlugin;

impl Plugin for GameAudioPlugin {
    fn build(&self, app: &mut App) {
        app.add_audio_source::<engine::Stream>()
            .init_asset::<assets::Clip>()
            .init_asset_loader::<assets::ClipLoader>()
            .init_resource::<engine::Loading>()
            .init_resource::<AudioSettings>()
            .add_plugins(DirectorPlugin)
            .add_systems(PreStartup, settings::load)
            .add_systems(Startup, (engine::open_output, engine::load_clips.run_if(engine::is_on)).chain())
            .add_systems(Update, (engine::collect_clips.run_if(engine::is_on), settings::save))
            .add_systems(PostUpdate, (engine::set_volumes, engine::feed_output).chain().run_if(engine::is_on));
        app.configure_sets(Update, AudioSet.run_if(engine::is_on));
    }
}

/// The systems that decide what is heard.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AudioSet;

/// Decides what is heard, without files, settings or a device; tests run it
/// on its own.
pub struct DirectorPlugin;

impl Plugin for DirectorPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<engine::AudioEngine>()
            .init_resource::<spatial::Listener>()
            .init_resource::<combat::Heat>()
            .init_resource::<combat::CombatSounds>()
            .init_resource::<movement::MovementSounds>()
            .init_resource::<crowd::CrowdSounds>()
            .init_resource::<detail::DetailSounds>()
            .init_resource::<feedback::Announcer>()
            .init_resource::<ambience::AmbienceSounds>()
            .init_resource::<music::Orchestra>()
            .add_message::<FenceBroken>()
            .add_message::<BuildingFell>()
            .add_systems(OnEnter(AppState::Battle), (combat::reset, detail::reset, feedback::reset, ambience::arrive, music::arrive))
            .add_systems(OnEnter(AppState::Results), feedback::cheer)
            .configure_sets(Update, AudioSet.after(SimSet))
            .add_systems(
                Update,
                (
                    spatial::follow_camera,
                    (combat::play, siege::play, detail::handle, feedback::announce).chain().run_if(in_state(AppState::Battle)),
                    feedback::confirm.run_if(in_battle),
                    detail::wander,
                    movement::play,
                    crowd::play,
                    ambience::play,
                    music::play,
                )
                    .chain()
                    .in_set(AudioSet),
            );
    }
}
