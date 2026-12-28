//! Minimap: ships in sight; click or drag to move the camera.
use bevy_egui::egui::{self, Color32, Stroke};
use game_ui::common::{c32, View};
use game_ui::uitarget::track;
use naval_core::math::right_of;
use naval_core::{Spirit, Vec2};
use naval_session::{NavalSession, Selection};

pub fn show(ctx: &egui::Context, map: egui::TextureId, session: &NavalSession, selection: &Selection, view: &mut View, bottom: f32) {
    let sea = session.battle.sea.size;
    let size = egui::vec2(sea.x, sea.y) * (210.0 / sea.x.max(sea.y));
    let window = egui::Window::new("Map").anchor(egui::Align2::RIGHT_BOTTOM, [-8.0, bottom]).resizable(false).title_bar(false);
    window.show(ctx, |ui| {
        let map = ui.add(egui::Image::new(egui::load::SizedTexture::new(map, size)).sense(egui::Sense::click_and_drag()));
        track(&map, "Minimap");
        let (area, paint) = (map.rect, ui.painter_at(map.rect));
        let to_screen = |p: Vec2| egui::pos2(area.min.x + p.x / sea.x * area.width(), area.max.y - p.y / sea.y * area.height());
        for s in &session.battle.ships {
            let Some(at) = session.seen_at(s.id).filter(|_| s.in_the_fight()) else { continue };
            let mut color = c32(session.side_color(s.side));
            if s.spirit == Spirit::Fleeing {
                color = Color32::from_gray(200);
            }
            if !session.ship_visible(s.id) {
                // Where she was last seen.
                paint.circle_stroke(to_screen(at), 2.6, Stroke::new(1.0, color));
                continue;
            }
            // A dart, longer for bigger ships.
            let long = 2.5 + session.battle.deck_of(s.id).length * 0.12;
            let point = |ahead: f32, side: f32| {
                let v = s.facing * ahead + right_of(s.facing) * side;
                to_screen(at) + egui::vec2(v.x, -v.y)
            };
            let dart = vec![point(long, 0.0), point(-long * 0.8, long * 0.45), point(-long * 0.8, -long * 0.45)];
            let chosen = selection.ships.contains(&s.id);
            let edge = if chosen { Stroke::new(1.5, Color32::WHITE) } else { Stroke::new(0.5, Color32::BLACK) };
            paint.add(egui::Shape::convex_polygon(dart, color, edge));
        }
        paint.circle_stroke(to_screen(view.focus()), 6.0, Stroke::new(1.5, Color32::WHITE));
        if let Some(pos) = map.interact_pointer_pos().filter(|_| map.clicked() || map.dragged()) {
            view.look_at(Vec2::new((pos.x - area.min.x) / area.width() * sea.x, (area.max.y - pos.y) / area.height() * sea.y));
        }
    });
}
