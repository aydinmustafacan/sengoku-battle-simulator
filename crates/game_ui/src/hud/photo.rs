//! The only words on the screen in photo mode.
use bevy_egui::egui;
use game_core::camera::PhotoMode;

pub(super) fn show(ctx: &egui::Context, photo: &PhotoMode) {
    if photo.shutter.is_some() {
        return;
    }
    egui::Area::new(egui::Id::new("photo")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -14.0]).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                if let Some(path) = &photo.saved {
                    ui.label(egui::RichText::new(format!("Saved {}", path.display())).strong());
                }
                ui.label("Enter: take a picture    Space: let the battle go on    P: back to the battle");
                ui.label(egui::RichText::new("WASD move, Q E turn, Z X tilt, R F up and down, wheel or middle mouse button").small());
            });
        });
    });
}
