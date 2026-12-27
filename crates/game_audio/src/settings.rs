//! The player's volume settings, kept in `saves/audio.ron`.
use crate::mixer::Channel;
use bevy::prelude::*;
use game_core::state::saves_dir;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Volumes from 0 to 1.
#[derive(Resource, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioSettings {
    pub muted: bool,
    pub master: f32,
    pub combat: f32,
    pub movement: f32,
    pub feedback: f32,
    pub environment: f32,
    pub music: f32,
    pub voices: f32,
}

impl Default for AudioSettings {
    fn default() -> Self {
        AudioSettings { muted: false, master: 1.0, combat: 0.85, movement: 0.65, feedback: 0.9, environment: 0.4, music: 0.35, voices: 0.8 }
    }
}

impl AudioSettings {
    /// What a channel's sounds are multiplied by.
    pub fn gain(&self, channel: Channel) -> f32 {
        let v = match channel {
            Channel::Combat => self.combat,
            Channel::Movement => self.movement,
            Channel::Feedback => self.feedback,
            Channel::Environment => self.environment,
            Channel::Music => self.music,
            Channel::Voices => self.voices,
        };
        if self.muted {
            0.0
        } else {
            v.clamp(0.0, 1.0) * self.master.clamp(0.0, 1.0)
        }
    }

    /// Every volume with its name, for the settings window.
    pub fn volumes(&mut self) -> [(&'static str, &mut f32); 7] {
        [
            ("Master", &mut self.master),
            ("Combat", &mut self.combat),
            ("Movement", &mut self.movement),
            ("Commands", &mut self.feedback),
            ("Environment", &mut self.environment),
            ("Music", &mut self.music),
            ("Voices", &mut self.voices),
        ]
    }
}

/// What is on disk, and how long the player has left the settings alone.
#[derive(Resource)]
pub(crate) struct Saved {
    on_disk: AudioSettings,
    pending: AudioSettings,
    quiet: f32,
}

fn path() -> PathBuf {
    PathBuf::from("saves/audio.ron")
}

pub(crate) fn load(mut commands: Commands) {
    let settings = match std::fs::read_to_string(path()) {
        Ok(text) => ron::from_str(&text).unwrap_or_else(|e| {
            warn!("{} is not readable, using the default volumes: {e}", path().display());
            AudioSettings::default()
        }),
        Err(_) => AudioSettings::default(),
    };
    commands.insert_resource(Saved { on_disk: settings.clone(), pending: settings.clone(), quiet: 0.0 });
    commands.insert_resource(settings);
}

/// Saves half a second after the last change, not at every step of a slider.
pub(crate) fn save(time: Res<Time<Real>>, settings: Res<AudioSettings>, mut saved: ResMut<Saved>) {
    if *settings != saved.pending {
        saved.pending = settings.clone();
        saved.quiet = 0.0;
        return;
    }
    if saved.pending == saved.on_disk {
        return;
    }
    saved.quiet += time.delta_secs();
    if saved.quiet > 0.5 {
        saves_dir("saves");
        if let Err(e) =
            ron::to_string(&*settings).map_err(|e| e.to_string()).and_then(|t| std::fs::write(path(), t).map_err(|e| e.to_string()))
        {
            warn!("could not save the volumes: {e}");
        }
        saved.on_disk = settings.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_survive_a_round_trip_and_new_fields() {
        let s = AudioSettings { music: 0.1, muted: true, ..default() };
        assert_eq!(ron::from_str::<AudioSettings>(&ron::to_string(&s).unwrap()).unwrap(), s);
        assert_eq!(ron::from_str::<AudioSettings>("(music: 0.1)").unwrap(), AudioSettings { music: 0.1, ..default() });
    }

    #[test]
    fn mute_silences_every_channel() {
        let s = AudioSettings { muted: true, ..default() };
        assert!(Channel::ALL.iter().all(|&c| s.gain(c) == 0.0));
    }
}
