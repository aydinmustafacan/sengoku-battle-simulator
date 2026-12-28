//! Top bar: clock and speed, wind and tide, balance of power, view and menu.
use bevy_egui::egui;
use game_core::session::SimClock;
use game_ui::common::{c32, speed_buttons, time_left, view_button, HudState, View};
use game_ui::theme::{title, GOLD, PARCHMENT};
use game_ui::uitarget::UiExt;
use naval_core::{NavalCommand, Phase, Vec2, TICK_HZ};
use naval_session::NavalSession;

pub fn show(root: &mut egui::Ui, session: &mut NavalSession, clock: &mut SimClock, hs: &mut HudState, view: &mut View, fps: Option<f64>) {
    let phase = session.battle.phase;
    egui::Panel::top("top").show(root, |ui| {
        ui.horizontal(|ui| {
            ui.tlabel(title(ui, &session.title, 17.0).color(GOLD));
            ui.separator();
            show_time(ui, session);
            ui.separator();
            if phase == Phase::Deployment {
                ui.label(egui::RichText::new("DEPLOYMENT").color(egui::Color32::YELLOW).strong());
                if !session.replay && ui.tbutton(egui::RichText::new("Start Battle").strong()).clicked() {
                    session.issue(NavalCommand::StartBattle);
                }
            } else {
                speed_buttons(ui, clock);
            }
            ui.separator();
            sea_and_sky(ui, session);
            ui.separator();
            balance(ui, session);
            ui.separator();
            view_button(ui, view);
            if session.replay {
                ui.tcheckbox(&mut session.fog_of_war, "Fog of war");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(fps) = fps {
                    ui.label(egui::RichText::new(format!("{fps:.0} fps")).small().weak());
                }
                if ui.tbutton("Menu (Esc)").clicked() {
                    hs.pause_menu = true;
                    clock.paused = true;
                }
                if ui.tbutton("Photo (P)").on_hover_text("Stop the battle and take pictures of it.").clicked() {
                    view.take_photos(clock);
                }
                if !session.replay && phase == Phase::Battle && ui.tbutton("Retreat").clicked() {
                    hs.confirm_retreat = true;
                }
            });
        });
    });
}

/// The time left, or the time since the start if there is no limit.
fn show_time(ui: &mut egui::Ui, session: &NavalSession) {
    let b = &session.battle;
    let Some(left) = b.ticks_left() else {
        let s = b.time_s() as u64;
        ui.label(egui::RichText::new(format!("{:02}:{:02}", s / 60, s % 60)).monospace().size(16.0));
        return;
    };
    let name = |side: u8| &b.setup.fleets[side as usize].name;
    let rule = match b.setup.attacker {
        Some(a) => format!("{} must beat {} before the time is up, or {} wins.", name(a), name(1 - a), name(1 - a)),
        None => "When the time is up, the fleet with more of its strength left wins.".into(),
    };
    time_left(ui, left / TICK_HZ as u64).on_hover_text(rule);
}

/// How hard it blows, and from where. North is up on the map.
pub fn wind_label(wind: Vec2) -> String {
    let force = match wind.length() {
        w if w < 0.12 => return "calm".into(),
        w if w < 0.4 => "light wind",
        w if w < 0.75 => "wind",
        _ => "strong wind",
    };
    const FROM: [&str; 8] = ["west", "south-west", "south", "south-east", "east", "north-east", "north", "north-west"];
    let eighth = (wind.to_angle() / std::f32::consts::FRAC_PI_4).round() as i32;
    format!("{force} from the {}", FROM[eighth.rem_euclid(8) as usize])
}

/// A small arrow that way, north up.
fn arrow(ui: &mut egui::Ui, way: Vec2, color: egui::Color32) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(18.0, 16.0), egui::Sense::hover());
    let d = way.normalize_or_zero() * 14.0;
    let d = egui::vec2(d.x, -d.y);
    ui.painter().arrow(area.center() - d * 0.5, d, egui::Stroke::new(1.8, color));
}

fn sea_and_sky(ui: &mut egui::Ui, session: &NavalSession) {
    let b = &session.battle;
    let season = b.map().season;
    ui.tlabel(format!("{}, {}", season.weather_label(b.setup.weather), b.setup.time_of_day.label()));
    if b.sea.wind.length() >= 0.12 {
        arrow(ui, b.sea.wind, PARCHMENT);
    }
    ui.tlabel(wind_label(b.sea.wind)).on_hover_text("A ship with the wind behind her is quicker under sail, but sails burn.");
    if b.sea.has_tide() {
        let now = b.sea.tide_at(b.time_s());
        let next = b.sea.tide_at(b.time_s() + 5.0);
        let state = match now {
            t if t.abs() < 0.2 => "slack tide",
            t if t > 0.0 => "flood tide",
            _ => "ebb tide",
        };
        let change = if next.abs() > now.abs() { "growing" } else { "easing" };
        ui.tlabel(state).on_hover_text(format!("It is {change}. The arrows on the 2D map show where it runs."));
    }
}

/// Of the enemy, only what the player can see.
fn balance(ui: &mut egui::Ui, session: &NavalSession) {
    let (b, player) = (&session.battle, session.player);
    let seen = b.ships.iter().filter(|s| s.side != player && s.active() && session.ship_visible(s.id));
    let (mine, theirs) = (b.strength(player), seen.map(|s| b.worth(s)).sum::<f32>());
    let share = if mine + theirs > 0.0 { mine / (mine + theirs) } else { 0.5 };
    ui.label("Balance").on_hover_text("Your fleet against the enemy ships in sight.");
    ui.add(egui::ProgressBar::new(share).desired_width(130.0).fill(c32(session.side_color(player))));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wind_is_named_after_where_it_comes_from() {
        assert_eq!(wind_label(Vec2::new(0.5, 0.0)), "wind from the west");
        assert_eq!(wind_label(Vec2::new(0.0, -1.0)), "strong wind from the north");
        assert_eq!(wind_label(Vec2::new(-0.2, -0.2)), "light wind from the north-east");
        assert_eq!(wind_label(Vec2::ZERO), "calm");
    }
}
