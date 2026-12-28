//! Bottom strip: one card per ship; click selects, double-click looks there.
use super::{spirit_color, tiredness, trouble, HULL};
use bevy_egui::egui::{self, pos2, vec2, Color32, RichText, Stroke};
use game_core::feedback::CommandFeedback;
use game_ui::common::{c32, View};
use game_ui::theme::{GOLD, WELL};
use game_ui::uitarget::track;
use naval_core::{DeckPlan, Fate, ShipId};
use naval_session::{NavalSession, Selection};

/// Returns what to confirm if the player clicked a card.
pub fn show(root: &mut egui::Ui, session: &NavalSession, selection: &mut Selection, view: &mut View) -> Option<CommandFeedback> {
    let mut answer = None;
    egui::Panel::bottom("cards").show(root, |ui| {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let own: Vec<ShipId> = session.battle.ships.iter().filter(|s| s.side == session.player).map(|s| s.id).collect();
                for id in own {
                    let card = card(ui, session, id, selection.ships.contains(&id));
                    let s = &session.battle.ships[id as usize];
                    track(&card, &s.name);
                    if card.clicked() && s.in_the_fight() {
                        if ui.input(|i| i.modifiers.shift) {
                            selection.toggle(id);
                        } else {
                            selection.ships = vec![id];
                        }
                        answer = selection.feedback();
                    }
                    if card.double_clicked() {
                        view.look_at(s.pos);
                    }
                }
            });
        });
    });
    answer
}

fn card(ui: &mut egui::Ui, session: &NavalSession, id: ShipId, selected: bool) -> egui::Response {
    let b = &session.battle;
    let s = &b.ships[id as usize];
    let here = s.in_the_fight();
    let edge = match (selected, here) {
        (true, _) => Stroke::new(2.0, GOLD),
        (_, true) => Stroke::new(1.0, spirit_color(s)),
        _ => Stroke::new(1.0, Color32::DARK_GRAY),
    };
    let frame = egui::Frame::group(ui.style()).fill(if selected { Color32::from_rgb(92, 34, 24) } else { WELL }).stroke(edge);
    let drawn = frame.inner_margin(5.0).show(ui, |ui| ui.vertical(|ui| contents(ui, session, id)));
    drawn.response.interact(egui::Sense::click()).on_hover_text("Click to select, double-click to look at her.")
}

fn contents(ui: &mut egui::Ui, session: &NavalSession, id: ShipId) {
    let b = &session.battle;
    let s = &b.ships[id as usize];
    let here = s.in_the_fight();
    ui.set_width(104.0);
    ui.spacing_mut().item_spacing.y = 2.0;
    let small = |text: String, color: Option<Color32>| {
        let text = RichText::new(text).small();
        egui::Label::new(if let Some(c) = color { text.color(c) } else { text }).truncate()
    };
    let name = if s.flagship { format!("{} *", s.name) } else { s.name.clone() };
    ui.add(egui::Label::new(RichText::new(name).small().strong()).truncate());
    let dye = if here { c32(session.side_color(s.side)) } else { Color32::DARK_GRAY };
    silhouette(ui, b.deck_of(id), dye);
    ui.add(small(format!("{} {}/{}", b.def_of(id).name, s.crew, s.crew_max), None));
    if !here {
        let fate = match s.fate {
            Fate::Taken(_) => "Taken",
            Fate::Escaped => "Fled",
            Fate::Adrift => "Adrift",
            _ => "Sunk",
        };
        ui.add(small(fate.into(), Some(Color32::GRAY)));
        ui.allocate_space(vec2(1.0, 21.0));
        return;
    }
    for (share, color) in [(s.hull / s.hull_max, HULL), (s.morale / 100.0, spirit_color(s))] {
        ui.add(egui::ProgressBar::new(share.clamp(0.0, 1.0)).desired_width(104.0).desired_height(4.0).fill(color));
    }
    match trouble(b, s) {
        Some((text, color)) => ui.add(small(text.into(), Some(color))),
        None => ui.add(small(format!("{}, {}", s.spirit.label(), tiredness(s.stamina)), None)),
    };
}

/// The ship from above, bow to the right, all to one scale.
fn silhouette(ui: &mut egui::Ui, deck: &DeckPlan, dye: Color32) {
    let (area, _) = ui.allocate_exact_size(vec2(104.0, 24.0), egui::Sense::hover());
    let scale = 2.5;
    let at = |x: f32, y: f32| pos2(area.center().x + y * scale, area.center().y + x * scale);
    let (l, w) = (deck.length * 0.5, deck.beam * 0.5);
    let side = [(-1.0, 0.62), (-0.72, 0.95), (0.35, 0.94), (0.72, 0.62), (1.0, 0.0)];
    let right = side.iter().map(|&(y, x)| at(x * w, y * l));
    let left = side.iter().rev().skip(1).map(|&(y, x)| at(-x * w, y * l));
    let paint = ui.painter_at(area.expand(1.0));
    paint.add(egui::Shape::convex_polygon(right.chain(left).collect(), HULL.gamma_multiply(0.75), Stroke::new(1.0, dye)));
    for &(left, aft, right, fore) in &deck.blocks {
        paint.rect_filled(egui::Rect::from_two_pos(at(left, aft), at(right, fore)), 0.0, dye);
    }
}
