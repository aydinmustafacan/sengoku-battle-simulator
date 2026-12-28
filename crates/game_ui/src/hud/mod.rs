//! In-battle HUD (egui). Each panel has its own module and takes only the
//! state it shows; this one owns the plugin and the drawing order.
mod dialogs;
mod minimap;
mod overlays;
mod top_bar;
mod unit_cards;
mod unit_details;

use crate::root_ui;
use crate::theme::{Icons, ThemeSet};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_audio::AudioSettings;
use game_core::camera::{Cam2d, CamRig, MapTexture};
use game_core::feedback::CommandFeedback;
use game_core::graphics::Graphics;
use game_core::input::DragState;
use game_core::session::{BattleSession, Selection, SimClock, SimSet};
use game_core::state::{AppState, ViewMode};
use game_session::Commanders;

pub struct HudPlugin;

/// Which on-demand windows are open.
#[derive(Resource, Default)]
struct HudState {
    pause_menu: bool,
    confirm_retreat: bool,
    ai_debug: bool,
}

impl Plugin for HudPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudState>()
            .add_systems(OnEnter(AppState::Battle), |mut hs: ResMut<HudState>| *hs = HudState::default())
            .add_systems(Update, hud_hotkeys.before(SimSet).run_if(in_state(AppState::Battle)))
            .add_systems(EguiPrimaryContextPass, (hud, drop_keyboard_focus).chain().after(ThemeSet).run_if(in_state(AppState::Battle)));
    }
}

/// egui's Tab key focuses the next button, and while a widget has the focus
/// the game's own keys are off. The HUD has nothing to type into, so in battle
/// the keyboard always belongs to the game (where Tab switches the view).
fn drop_keyboard_focus(mut contexts: EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

/// The active view and both cameras, which the HUD moves together.
#[derive(SystemParam)]
struct View<'w> {
    mode: Res<'w, State<ViewMode>>,
    next_mode: ResMut<'w, NextState<ViewMode>>,
    cam2: ResMut<'w, Cam2d>,
    rig: ResMut<'w, CamRig>,
}

impl View<'_> {
    fn focus(&self) -> Vec2 {
        match self.mode.get() {
            ViewMode::TwoD => self.cam2.center,
            ViewMode::ThreeD => self.rig.focus,
        }
    }
    fn look_at(&mut self, p: Vec2) {
        self.cam2.center = p;
        self.rig.focus = p;
    }
    fn switch(&mut self) {
        self.next_mode.set(match self.mode.get() {
            ViewMode::TwoD => ViewMode::ThreeD,
            ViewMode::ThreeD => ViewMode::TwoD,
        });
    }
}

fn hud_hotkeys(keys: Res<ButtonInput<KeyCode>>, egui: Res<EguiWantsInput>, mut hs: ResMut<HudState>, mut clock: ResMut<SimClock>) {
    if keys.just_pressed(KeyCode::Escape) {
        hs.pause_menu = !hs.pause_menu;
        clock.paused = hs.pause_menu;
    }
    if keys.just_pressed(KeyCode::Backquote) && !egui.wants_any_keyboard_input() {
        hs.ai_debug = !hs.ai_debug;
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
    icons: Option<Res<Icons>>,
) {
    let map_tex = map.map(|m| contexts.add_image(bevy_egui::EguiTextureHandle::Weak(m.0.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let fps = diags.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed());

    // Later panels are drawn over earlier ones, and input scripts click the
    // last widget with a given label, so the order matters.
    let mut root = root_ui(ctx);
    top_bar::show(&mut root, &mut session, &mut clock, &mut hs, &mut view, fps);
    feedback.write_batch(unit_cards::show(&mut root, &session, &mut selection, &mut view, icons.as_deref()));
    feedback.write_batch(unit_details::show(ctx, &mut session, &selection));
    if let Some(tex) = map_tex {
        minimap::show(ctx, tex, &session, &selection, &mut view);
    }
    overlays::battle_log(ctx, &session);
    overlays::hover_tooltip(ctx, &session, &selection, &drag);
    overlays::selection_box(ctx, &drag);
    overlays::hints(ctx, &session, &clock, &hs, &drag);
    if hs.ai_debug {
        dialogs::ai_debug(ctx, &mut session, &commanders);
    }
    if hs.confirm_retreat {
        dialogs::confirm_retreat(ctx, &mut session, &mut hs);
    }
    if hs.pause_menu && dialogs::pause_menu(ctx, &mut clock, &mut hs, &mut audio, &mut graphics) {
        next_app.set(AppState::Menu);
    }
}

fn c32(c: Color) -> egui::Color32 {
    let s = c.to_srgba();
    egui::Color32::from_rgb((s.red * 255.0) as u8, (s.green * 255.0) as u8, (s.blue * 255.0) as u8)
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
