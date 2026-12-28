//! What a battle at sea sounds like: the sea and its gulls, oars, shots, bombs,
//! colliding hulls, men fighting on decks, and the news the player must not
//! miss. It plays through `game_audio`, which also has the sounds, the answers
//! to orders and the music; this crate tells it which mood to play.
mod ambience;
mod combat;
mod crews;
mod news;

use bevy::prelude::*;
use game_audio::spatial::follow_camera;
use game_audio::{engine, music, AudioSet};
use game_core::state::AppState;

pub struct NavalAudioPlugin;

impl Plugin for NavalAudioPlugin {
    fn build(&self, app: &mut App) {
        let fighting = (combat::play, news::announce).chain().run_if(in_state(AppState::NavalBattle));
        app.init_resource::<combat::Fight>()
            .init_resource::<crews::CrewSounds>()
            .init_resource::<ambience::SeaSounds>()
            .init_resource::<news::News>()
            .add_systems(OnEnter(AppState::NavalBattle), (combat::reset, news::reset, ambience::reset))
            .add_systems(OnEnter(AppState::NavalResults), news::cheer.run_if(engine::is_on))
            .add_systems(
                Update,
                (fighting, crews::play, ambience::play, news::set_mood).chain().in_set(AudioSet).after(follow_camera).before(music::play),
            );
    }
}
