//! Volume sliders, for the main menu and the pause menu.
use crate::uitarget::{track, UiExt};
use bevy_egui::egui;
use game_audio::AudioSettings;

pub(crate) fn volumes(ui: &mut egui::Ui, settings: &mut AudioSettings) {
    ui.tcheckbox(&mut settings.muted, "Mute all sound");
    let on = !settings.muted;
    egui::Grid::new("volumes").show(ui, |ui| {
        for (name, volume) in settings.volumes() {
            ui.label(name);
            let mut percent = *volume * 100.0;
            let slider = ui.add_enabled(on, egui::Slider::new(&mut percent, 0.0..=100.0).fixed_decimals(0).suffix("%"));
            track(&slider, &format!("{name} volume"));
            if slider.changed() {
                *volume = percent / 100.0;
            }
            ui.end_row();
        }
    });
    if ui.tbutton("Default volumes").clicked() {
        *settings = AudioSettings::default();
    }
}
