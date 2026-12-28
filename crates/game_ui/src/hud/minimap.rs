//! Minimap: units in sight; click or drag to move the camera.
use super::{c32, View};
use crate::uitarget::track;
use bevy_egui::egui;
use game_core::session::{BattleSession, Selection};
use sim_core::Vec2;

pub(super) fn show(
    ctx: &egui::Context,
    tex: egui::TextureId,
    session: &BattleSession,
    selection: &Selection,
    view: &mut View,
    bottom: f32,
) {
    let t = &session.battle.terrain;
    let size = 210.0;
    let aspect = t.depth() / t.width();
    egui::Window::new("Map").anchor(egui::Align2::RIGHT_BOTTOM, [-8.0, bottom]).resizable(false).collapsible(true).title_bar(false).show(
        ctx,
        |ui| {
            let resp = ui.add(
                egui::Image::new(egui::load::SizedTexture::new(tex, egui::vec2(size, size * aspect))).sense(egui::Sense::click_and_drag()),
            );
            track(&resp, "Minimap");
            let rect = resp.rect;
            let painter = ui.painter_at(rect);
            let to_screen = |p: Vec2| egui::pos2(rect.min.x + p.x / t.width() * rect.width(), rect.max.y - p.y / t.depth() * rect.height());
            for u in session.battle.units.iter().filter(|u| u.alive > 0 && session.unit_visible(u.id)) {
                let mut col = c32(session.side_color(u.side));
                if u.is_routing() {
                    col = egui::Color32::from_gray(200);
                }
                let r = if selection.units.contains(&u.id) { 4.0 } else { 2.6 };
                painter.circle_filled(to_screen(u.centroid), r, col);
            }
            let focus = view.focus();
            painter.circle_stroke(to_screen(focus), 6.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
            if resp.clicked() || resp.dragged() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    let p = Vec2::new((pos.x - rect.min.x) / rect.width() * t.width(), (rect.max.y - pos.y) / rect.height() * t.depth());
                    view.look_at(p);
                }
            }
        },
    );
}
