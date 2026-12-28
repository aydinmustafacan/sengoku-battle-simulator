//! The HUD of a battle at sea. Each panel has its own module and takes only
//! what it shows; this one owns the plugin and the drawing order.
mod minimap;
mod overlays;
mod ship_cards;
mod ship_details;
mod tags;
mod top_bar;

pub use top_bar::wind_label;

use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_audio::AudioSettings;
use game_core::camera::{MainCam, MapTexture};
use game_core::feedback::CommandFeedback;
use game_core::graphics::Graphics;
use game_core::session::SimClock;
use game_core::state::AppState;
use game_ui::common::{self, drop_keyboard_focus, HudState, View};
use game_ui::root_ui;
use game_ui::theme::ThemeSet;
use naval_core::{NavalBattle, Order, Ship, Spirit};
use naval_session::{DragState, NavalSession, Selection};

pub struct NavalHudPlugin;

impl Plugin for NavalHudPlugin {
    fn build(&self, app: &mut App) {
        let hud = (hud, drop_keyboard_focus).chain().after(ThemeSet);
        app.add_systems(EguiPrimaryContextPass, hud.run_if(in_state(AppState::NavalBattle)));
    }
}

const CONTROLS: &str = "Left-click / drag: select   Right-click: move, or shoot at an enemy   Right-drag: form a line\n\
     Double right-click or Alt+right-click: board   C: cut loose   H: halt\n\
     R: row hard   T: sail   F: fire at will   V: fire arrows   G: admiral's drum   L: next formation\n\
     Ctrl+1-9: set group, 1-9: select group, Ctrl+A: select all\n\
     WASD/arrows: pan   wheel: zoom   Q/E or middle-drag: rotate (3D)\n\
     Ctrl+right-click or drag: queue the order   hold Space: show where ships are headed\n\
     B: pause   +/-: speed   Tab: 2D/3D   P: photo";

fn hud(
    mut contexts: EguiContexts,
    (mut session, mut selection, drag): (ResMut<NavalSession>, ResMut<Selection>, Res<DragState>),
    (mut clock, mut hs, mut view): (ResMut<SimClock>, ResMut<HudState>, View),
    map: Option<Res<MapTexture>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    diags: Res<DiagnosticsStore>,
    mut next_app: ResMut<NextState<AppState>>,
    mut feedback: MessageWriter<CommandFeedback>,
    (mut audio, mut graphics): (ResMut<AudioSettings>, ResMut<Graphics>),
) {
    let map = map.map(|m| contexts.add_image(bevy_egui::EguiTextureHandle::Weak(m.0.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    if view.photo.on {
        common::photo_help(ctx, &view.photo);
        return;
    }
    if let Some(time) = view.intro.time {
        let map = session.battle.map();
        common::intro(ctx, &session.title, &map.name, &map.description, time);
        return;
    }
    let fps = diags.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed());

    // Later panels are drawn over earlier ones, and input scripts click the
    // last widget with a given label, so the order matters.
    let mut root = root_ui(ctx);
    top_bar::show(&mut root, &mut session, &mut clock, &mut hs, &mut view, fps);
    feedback.write_batch(ship_cards::show(&mut root, &session, &mut selection, &mut view));
    let free = root.available_rect_before_wrap();
    if let Ok(cam) = cams.single() {
        tags::show(ctx, free, &session, &selection, &clock, cam, *view.mode.get());
    }
    // What stands at the bottom of the screen stands on the cards.
    let bottom = free.bottom() - ctx.content_rect().bottom() - 8.0;
    feedback.write_batch(ship_details::show(ctx, &mut session, &selection, bottom));
    if let Some(map) = map {
        minimap::show(ctx, map, &session, &selection, &mut view, bottom);
    }
    common::battle_log(ctx, &session.log);
    overlays::tooltip(ctx, &session, &selection, &drag);
    common::selection_box(ctx, drag.box_rect);
    overlays::hints(ctx, &session, &clock, &hs);
    if hs.confirm_retreat {
        overlays::confirm_retreat(ctx, &mut session, &mut hs);
    }
    if hs.pause_menu && common::pause_menu(ctx, &mut clock, &mut hs, &mut audio, &mut graphics, CONTROLS) {
        next_app.set(AppState::Menu);
    }
}

const GOOD: egui::Color32 = egui::Color32::from_rgb(110, 200, 110);
const POOR: egui::Color32 = egui::Color32::from_rgb(235, 185, 70);
const BAD: egui::Color32 = egui::Color32::from_rgb(230, 90, 65);
const HULL: egui::Color32 = egui::Color32::from_rgb(170, 128, 82);

fn spirit_color(s: &Ship) -> egui::Color32 {
    match s.spirit {
        Spirit::Steady => GOOD,
        Spirit::Wavering => POOR,
        Spirit::Fleeing => BAD,
    }
}

/// What she is about, in a few words.
fn doing(b: &NavalBattle, s: &Ship) -> String {
    let name = |id: u32| &b.ships[id as usize].name;
    if s.spirit == Spirit::Fleeing {
        return "Fleeing".into();
    }
    if s.boarded() {
        return "Fighting on her own deck".into();
    }
    match s.order {
        _ if s.aground => "Aground".into(),
        Order::Attack { target, .. } if b.grapples.iter().any(|g| g.other(s.id) == Some(target)) => format!("Boarding {}", name(target)),
        Order::Attack { target, board: true } => format!("Closing in on {}", name(target)),
        Order::Attack { target, .. } => format!("Shooting at {}", name(target)),
        Order::Move { .. } => "Under way".into(),
        Order::Idle if b.grappled(s.id) => "Tied to another ship".into(),
        Order::Idle => s.shoot_at.map_or("Holding".into(), |t| format!("Shooting at {}", name(t))),
    }
}

/// How tired the rowers are.
fn tiredness(stamina: f32) -> &'static str {
    match stamina {
        s if s > 0.75 => "fresh",
        s if s > 0.45 => "warm",
        s if s > 0.2 => "tired",
        _ => "spent",
    }
}

/// What the player has to know at once, and how bad it is.
fn trouble(b: &NavalBattle, s: &Ship) -> Option<(&'static str, egui::Color32)> {
    let badly = |bad: bool| if bad { BAD } else { POOR };
    if s.boarded() {
        Some(("Boarded!", BAD))
    } else if s.fire > 0.03 {
        Some(("On fire!", badly(s.fire > 0.25)))
    } else if s.aground {
        Some(("Aground", POOR))
    } else if s.hull < s.hull_max * 0.35 {
        Some(("Taking water", badly(s.hull < s.hull_max * 0.2)))
    } else if b.grappled(s.id) {
        Some(("Grappled", POOR))
    } else {
        None
    }
}
