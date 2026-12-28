//! Saves the pictures that the player takes in photo mode.
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot, ScreenshotCaptured};
use game_core::camera::PhotoMode;
use game_core::state::saves_dir;

/// Frames without anything drawn over the scene before and after the picture:
/// what the HUD drew last may still be on its way to the screen.
const BEFORE: u8 = 2;
const AFTER: u8 = 4;

pub(crate) fn take_picture(mut photo: ResMut<PhotoMode>, mut commands: Commands) {
    let Some(frame) = photo.shutter else { return };
    photo.shutter = (frame < AFTER).then_some(frame + 1);
    if frame != BEFORE {
        return;
    }
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let path = saves_dir("pictures").join(format!("battle_{now}.png"));
    commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path.clone())).observe(
        move |_: On<ScreenshotCaptured>, mut photo: ResMut<PhotoMode>| {
            photo.saved = Some(path.clone());
            photo.count += 1;
        },
    );
}
