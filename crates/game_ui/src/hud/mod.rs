//! In-battle HUD (egui). Each panel has its own module and takes only the
//! state it shows; this one owns the plugin and the drawing order.
mod dialogs;
mod minimap;
mod overlays;
mod top_bar;
mod unit_cards;
mod unit_details;

use crate::common::{self, c32, drop_keyboard_focus, HudState, View};
use crate::portraits::{self, Portraits};
use crate::root_ui;
use crate::theme::{Icons, ThemeSet};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::prelude::*;
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use game_audio::AudioSettings;
use game_core::camera::MapTexture;
use game_core::feedback::CommandFeedback;
use game_core::graphics::Graphics;
use game_core::input::DragState;
use game_core::session::{BattleSession, Selection, SimClock};
use game_core::state::AppState;
use game_session::Commanders;

pub struct HudPlugin;

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins(common::CommonPlugin)
            .add_systems(Startup, portraits::load)
            .add_systems(EguiPrimaryContextPass, portraits::dye.in_set(ThemeSet).run_if(in_state(AppState::Battle)))
            .add_systems(EguiPrimaryContextPass, (hud, drop_keyboard_focus).chain().after(ThemeSet).run_if(in_state(AppState::Battle)));
    }
}

fn hud(
    mut contexts: EguiContexts,
    mut session: ResMut<BattleSession>,
    mut selection: ResMut<Selection>,
    mut clock: ResMut<SimClock>,
    commanders: Res<Commanders>,
    mut hs: ResMut<HudState>,
    mut view: View,
    drag: Res<DragState>,
    map: Option<Res<MapTexture>>,
    diags: Res<DiagnosticsStore>,
    mut next_app: ResMut<NextState<AppState>>,
    mut feedback: MessageWriter<CommandFeedback>,
    mut audio: ResMut<AudioSettings>,
    mut graphics: ResMut<Graphics>,
    art: (Option<Res<Icons>>, Option<Res<Portraits>>),
) {
    let map_tex = map.map(|m| contexts.add_image(bevy_egui::EguiTextureHandle::Weak(m.0.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let fps = diags.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed());

    if view.photo.on {
        common::photo_help(ctx, &view.photo);
        return;
    }
    if let Some(time) = view.intro.time {
        let map = session.battle.map();
        common::intro(ctx, &session.title, &map.name, &map.description, time);
        return;
    }
    let (icons, portraits) = (art.0.as_deref(), art.1.as_deref());

    // Later panels are drawn over earlier ones, and input scripts click the
    // last widget with a given label, so the order matters.
    let mut root = root_ui(ctx);
    top_bar::show(&mut root, &mut session, &mut clock, &mut hs, &mut view, fps);
    feedback.write_batch(unit_cards::show(&mut root, &session, &mut selection, &mut view, icons, portraits));
    // What stands at the bottom of the screen stands on the cards.
    let bottom = root.available_rect_before_wrap().bottom() - ctx.content_rect().bottom() - 8.0;
    feedback.write_batch(unit_details::show(ctx, &mut session, &selection, bottom));
    if let Some(tex) = map_tex {
        minimap::show(ctx, tex, &session, &selection, &mut view, bottom);
    }
    common::battle_log(ctx, &session.log);
    overlays::hover_tooltip(ctx, &session, &selection, &drag);
    overlays::piece_tooltip(ctx, &session, &selection, &drag);
    overlays::siege(ctx, &session);
    common::selection_box(ctx, drag.box_rect);
    overlays::hints(ctx, &session, &clock, &hs, &drag);
    if hs.ai_debug {
        dialogs::ai_debug(ctx, &mut session, &commanders);
    }
    if hs.confirm_retreat {
        dialogs::confirm_retreat(ctx, &mut session, &mut hs);
    }
    if hs.pause_menu && common::pause_menu(ctx, &mut clock, &mut hs, &mut audio, &mut graphics, dialogs::CONTROLS) {
        next_app.set(AppState::Menu);
    }
}

fn fatigue_label(f: f32) -> &'static str {
    match f {
        f if f < 0.25 => "Fresh",
        f if f < 0.5 => "Active",
        f if f < 0.7 => "Winded",
        f if f < 0.9 => "Tired",
        _ => "Exhausted",
    }
}
