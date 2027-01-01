//! Things drawn over the battlefield that don't take clicks away from it:
//! battle log, hover tooltip, selection box and mode hints.
use super::{fatigue_label, HudState};
use crate::uitarget::UiExt;
use bevy_egui::egui;
use game_core::input::DragState;
use game_core::session::{BattleSession, Selection, SimClock};
use sim_core::{Gait, Phase, PieceKind, Vec2, HOLD_S};

pub(super) fn hover_tooltip(ctx: &egui::Context, session: &BattleSession, selection: &Selection, drag: &DragState) {
    let player = session.player;
    if let (Some(h), Some(pos)) = (selection.hovered, ctx.pointer_hover_pos()) {
        if drag.box_rect.is_none() {
            let u = &session.battle.units[h as usize];
            let def = &session.battle.defs.defs[u.def];
            egui::Area::new(egui::Id::new("hover")).fixed_pos(pos + egui::vec2(18.0, 10.0)).interactable(false).show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let side = if u.side == player { "" } else { "Enemy " };
                    ui.label(egui::RichText::new(format!("{side}{}", u.name)).strong());
                    ui.label(format!("{} men - {} - {}", u.alive, u.morale_state.label(), fatigue_label(u.fatigue)));
                    ui.label(def.class.label());
                    if u.side != player && !selection.units.is_empty() {
                        ui.label(egui::RichText::new("Right-click to attack, double-click to charge").small().italics());
                    }
                });
            });
        }
    }
}

/// What a piece of the castle is, how it fares and what a click on it does.
pub(super) fn piece_tooltip(ctx: &egui::Context, session: &BattleSession, selection: &Selection, drag: &DragState) {
    let b = &session.battle;
    let (Some(i), Some(pos), Some(castle)) = (selection.piece, ctx.pointer_hover_pos(), &b.terrain.castle) else { return };
    if selection.hovered.is_some()
        || drag.box_rect.is_some()
        || !drag.preview.is_empty()
        || ctx.egui_is_using_pointer()
        || ctx.is_pointer_over_egui()
    {
        return;
    }
    let p = &castle.pieces[i as usize];
    let state = match () {
        _ if p.lands_at.is_some() => "About to fall!".into(),
        _ if !p.stands() && p.kind == PieceKind::Wall => "Breached: it can be walked up".into(),
        _ if !p.stands() => {
            if p.burnt >= 1.0 {
                if p.glows() {
                    "Burnt down, and still too hot to cross".into()
                } else {
                    "Burnt down".into()
                }
            } else {
                "Broken".into()
            }
        }
        _ if p.alight() && p.given_up => format!("Set on fire by its garrison ({:.0}%)", p.fire * 100.0),
        _ if p.alight() => format!("On fire ({:.0}%)", p.fire * 100.0),
        _ if p.hp.is_finite() => format!("{:.0}% whole", p.hp / p.max_hp * 100.0),
        _ => "Too solid to break".into(),
    };
    let name = match p.kind {
        PieceKind::Wall => format!("Wall, {:.0} m high", p.wall),
        kind => kind.label().into(),
    };
    let own = castle.side == session.player;
    let able = |f: &dyn Fn(u32) -> bool| selection.units.iter().any(|&u| f(u) && b.can_assault(u, i));
    let engine = |u: u32| b.def_of(u).engine.is_some();
    let archer = |u: u32| b.def_of(u).missile.as_ref().is_some_and(|m| m.kind == sim_core::MissileKind::Arrow);
    let hint = match p.kind {
        _ if selection.units.is_empty() || session.replay => "",
        PieceKind::Wall | PieceKind::Flank | PieceKind::Gate | PieceKind::Corner if own && p.stands() => "Right-click to man it",
        PieceKind::Building(_) if own && able(&|_| true) => "Shift + right-click to burn it, so that the enemy cannot use it",
        _ if own => "",
        _ if able(&engine) => "Right-click to bombard it",
        _ if able(&archer) => "Right-click to shoot fire at it",
        PieceKind::Wall | PieceKind::Flank if able(&|_| true) => "Right-click to climb it",
        PieceKind::Gate if able(&|_| true) => "Right-click to ram it",
        _ if able(&|_| true) => "Right-click to break or burn it",
        _ => "",
    };
    egui::Area::new(egui::Id::new("piece")).fixed_pos(pos + egui::vec2(18.0, 10.0)).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.label(egui::RichText::new(format!("{name} - storey {}", p.tier + 1)).strong());
            ui.label(state);
            if !hint.is_empty() {
                ui.label(egui::RichText::new(hint).small().italics());
            }
        });
    });
}

/// Which way fire and smoke go.
fn show_wind(ui: &mut egui::Ui, wind: Vec2) {
    let name = match wind.length() {
        w if w < 0.12 => "No wind",
        w if w < 0.45 => "Light wind",
        w if w < 0.8 => "Wind",
        _ => "Strong wind",
    };
    // North is up on the map.
    let to = ["east", "north-east", "north", "north-west", "west", "south-west", "south", "south-east"];
    let turn = (wind.to_angle() / std::f32::consts::FRAC_PI_4).round() as i32;
    let way = to[turn.rem_euclid(8) as usize];
    let text = if wind.length() < 0.12 { name.to_string() } else { format!("{name} to the {way}") };
    ui.tlabel(text).on_hover_text("The wind carries sparks and smoke. What stands downwind of a fire burns next.");
}

/// How the siege stands: who is where, and for how long the top has been held.
pub(super) fn siege(ctx: &egui::Context, session: &BattleSession) {
    let b = &session.battle;
    let Some(castle) = b.terrain.castle.as_ref().filter(|_| b.phase == Phase::Battle) else { return };
    let men = |side: u8, storey: usize| -> u32 {
        let there = b.units.iter().filter(|u| u.side == side && u.is_active() && session.unit_visible(u.id));
        there.filter(|u| b.terrain.level_at(u.centroid) as usize == storey + 1).map(|u| u.alive).sum()
    };
    let name = b.setup.map.castle.as_ref().map_or("Castle", |c| c.name.as_str());
    egui::Window::new(name)
        .id(egui::Id::new("siege"))
        .anchor(egui::Align2::RIGHT_TOP, [-8.0, 40.0])
        .resizable(false)
        .collapsible(true)
        .show(ctx, |ui| {
            show_wind(ui, b.wind);
            egui::Grid::new("storeys").striped(true).show(ui, |ui| {
                for head in ["Storey", "Garrison", "Stormers", "Gates", "Breaches"] {
                    ui.label(egui::RichText::new(head).small().weak());
                }
                ui.end_row();
                for storey in (0..castle.storeys.len()).rev() {
                    let of = |kind: PieceKind| castle.pieces.iter().filter(move |p| p.tier as usize == storey && p.kind == kind);
                    let open = of(PieceKind::Gate).filter(|p| !p.stands() || p.holder != castle.side).count();
                    let breaches = of(PieceKind::Wall).filter(|p| !p.stands()).count();
                    ui.label(format!("{}", storey + 1));
                    ui.label(men(castle.side, storey).to_string());
                    ui.label(men(1 - castle.side, storey).to_string());
                    ui.label(if open > 0 { "lost" } else { "held" });
                    ui.label(breaches.to_string());
                    ui.end_row();
                }
            });
            if b.top_held > 0.0 {
                let ours = castle.side != session.player;
                let who = if ours { "We hold" } else { "The enemy holds" };
                let color = if ours { egui::Color32::LIGHT_GREEN } else { egui::Color32::from_rgb(230, 80, 60) };
                ui.label(
                    egui::RichText::new(format!("{who} the highest storey: {:.0} s to go", (HOLD_S - b.top_held).max(0.0)))
                        .color(color)
                        .strong(),
                );
                ui.add(egui::ProgressBar::new((b.top_held / HOLD_S).min(1.0)).fill(color.gamma_multiply(0.7)));
            }
        });
}

pub(super) fn hints(ctx: &egui::Context, session: &BattleSession, clock: &SimClock, hs: &HudState, drag: &DragState) {
    if session.battle.phase == Phase::Deployment && !session.replay {
        egui::Area::new(egui::Id::new("deployhint")).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new(if session.battle.terrain.castle.as_ref().is_some_and(|c| c.side == session.player) {
                    "Deployment: your men stand on the walls. Select units and right-click elsewhere in the castle to move them. Press Start Battle when ready."
                } else {
                    "Deployment: select units and right-click or right-drag inside the yellow zone to place them. Press Start Battle when ready."
                }).strong());
            });
        });
    }
    if clock.paused && session.battle.phase == Phase::Battle && !hs.pause_menu {
        egui::Area::new(egui::Id::new("paused")).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).show(ctx, |ui| {
            ui.label(egui::RichText::new("PAUSED - you can still give orders").size(20.0).strong().color(egui::Color32::YELLOW));
        });
    }
    let mode = match drag.gait {
        Gait::Walk => None,
        Gait::Trot => Some("TROT (T)"),
        Gait::Canter => Some("CANTER (C)"),
        Gait::Gallop => Some("RUN MODE (R)"),
    };
    if let Some(mode) = mode {
        egui::Area::new(egui::Id::new("runmode")).anchor(egui::Align2::CENTER_TOP, [0.0, 70.0]).show(ctx, |ui| {
            ui.add(egui::Label::new(egui::RichText::new(mode).strong().color(egui::Color32::from_rgb(255, 180, 80))).extend());
        });
    }
}
