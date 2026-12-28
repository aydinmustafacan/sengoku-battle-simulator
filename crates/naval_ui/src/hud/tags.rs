//! A small plate over every ship in sight: hull and morale at a glance, and
//! more of the ships that the player looks at.
use super::{spirit_color, trouble, HULL};
use bevy::prelude::{Camera, GlobalTransform, Vec3};
use bevy_egui::egui::{self, pos2, vec2, Align2, Color32, FontId, Rect};
use game_core::session::SimClock;
use game_core::state::ViewMode;
use game_ui::common::c32;
use game_ui::theme::GOLD;
use naval_core::Phase;
use naval_session::{NavalSession, Selection};

/// Pixels.
const WIDTH: f32 = 46.0;

pub fn show(
    ctx: &egui::Context,
    free: Rect,
    session: &NavalSession,
    selection: &Selection,
    clock: &SimClock,
    (cam, at): (&Camera, &GlobalTransform),
    mode: ViewMode,
) {
    let b = &session.battle;
    let paint = ctx.layer_painter(egui::LayerId::background()).with_clip_rect(free);
    // The nearest last, over the others.
    let mut tags: Vec<_> = b
        .ships
        .iter()
        .filter(|s| s.in_the_fight() && session.ship_visible(s.id))
        .filter_map(|s| {
            let (p, _) = session.ship_pose(s.id, clock);
            let deck = b.deck_of(s.id);
            let spot = match mode {
                ViewMode::TwoD => p.extend(0.0),
                ViewMode::ThreeD => Vec3::new(p.x, deck.deck + 4.0 + deck.length * 0.35, -p.y),
            };
            let away = at.translation().distance(spot);
            cam.world_to_viewport(at, spot).ok().map(|p| (away, p, s))
        })
        .collect();
    tags.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (away, p, s) in tags {
        // With many selected, their names would only cover each other.
        let chosen = selection.ships.len() <= 3 && selection.ships.contains(&s.id);
        let looked_at = chosen || selection.hovered == Some(s.id);
        // Far away they shrink, or they would hide the battle.
        let scale = match mode {
            ViewMode::TwoD => 0.8,
            ViewMode::ThreeD => (260.0 / away).clamp(0.45, 1.0),
        };
        let below = if mode == ViewMode::TwoD { 16.0 } else { 0.0 };
        let (w, top) = (WIDTH * scale, pos2(p.x, p.y + below));
        let dim = if looked_at { 1.0 } else { 0.8 };
        let plate = Rect::from_center_size(top, vec2(w + 4.0, 11.0 * scale + 1.0));
        paint.rect_filled(plate, 1.0, Color32::from_black_alpha((150.0 * dim) as u8));
        // Whose she is.
        let dye = c32(session.side_color(s.side));
        paint.rect_filled(Rect::from_min_size(plate.min, vec2(2.5, plate.height())), 0.0, dye);
        for (k, share, color) in [(0.0, s.hull / s.hull_max, HULL), (1.0, s.morale / 100.0, spirit_color(s))] {
            let from = plate.min + vec2(4.0, 1.5 + k * 5.0 * scale);
            let bar = Rect::from_min_size(from, vec2((w - 2.0) * share.clamp(0.0, 1.0), (4.0 * scale).max(1.5)));
            paint.rect_filled(bar, 0.0, color.gamma_multiply(dim));
        }
        let mut line = plate.top() - 1.0;
        let mut write = |text: String, color: Color32, size: f32| {
            let font = FontId::proportional(size);
            // Legible over sails and smoke.
            paint.text(pos2(top.x + 1.0, line + 1.0), Align2::CENTER_BOTTOM, &text, font.clone(), Color32::from_black_alpha(200));
            line = paint.text(pos2(top.x, line), Align2::CENTER_BOTTOM, &text, font, color).top();
        };
        if looked_at {
            write(format!("{} men", s.crew), Color32::from_gray(225), 11.0);
            write(s.name.clone(), if chosen { GOLD } else { Color32::WHITE }, 13.0);
        } else if s.flagship && scale > 0.6 {
            write("Flagship".into(), dye, 11.0);
        }
        if let Some((text, color)) = trouble(b, s).filter(|_| b.phase == Phase::Battle && (looked_at || s.side == session.player)) {
            write(text.into(), color, 11.0);
        }
    }
}
