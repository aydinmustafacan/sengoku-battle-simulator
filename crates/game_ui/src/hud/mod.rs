//! In-battle HUD (egui). Each panel has its own module and takes only the
//! state it shows; this one owns the plugin and the drawing order.
mod dialogs;
mod minimap;
mod overlays;
mod photo;
mod top_bar;
mod unit_cards;
mod unit_details;

use crate::portraits::{self, Portraits};
use crate::root_ui;
use crate::theme::{Icons, ThemeSet};
use bevy::diagnostic::{DiagnosticsStore, FrameTimeDiagnosticsPlugin};
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_audio::AudioSettings;
use game_core::camera::{Cam2d, CamRig, Intro, MapTexture, PhotoMode};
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
            .add_systems(Startup, portraits::load)
            .add_systems(EguiPrimaryContextPass, portraits::dye.in_set(ThemeSet).run_if(in_state(AppState::Battle)))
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
    photo: ResMut<'w, PhotoMode>,
    intro: Res<'w, Intro>,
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
    fn take_photos(&mut self, clock: &mut SimClock) {
        self.next_mode.set(ViewMode::ThreeD);
        self.photo.enter(clock);
    }
}

fn hud_hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    egui: Res<EguiWantsInput>,
    mut hs: ResMut<HudState>,
    mut clock: ResMut<SimClock>,
    mut view: View,
) {
    // The key that skips the intro does nothing else.
    if view.intro.running() {
        return;
    }
    if view.photo.on {
        if keys.any_just_pressed([KeyCode::Escape, KeyCode::KeyP]) {
            let View { photo, rig, .. } = &mut view;
            photo.leave(&mut clock, rig);
        } else if keys.just_pressed(KeyCode::Enter) && view.photo.shutter.is_none() {
            view.photo.shutter = Some(0);
        } else if keys.just_pressed(KeyCode::Space) {
            clock.paused = !clock.paused;
        }
        return;
    }
    if keys.just_pressed(KeyCode::KeyP) && !hs.pause_menu && !egui.wants_any_keyboard_input() {
        view.take_photos(&mut clock);
        return;
    }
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
    art: (Option<Res<Icons>>, Option<Res<Portraits>>),
) {
    let map_tex = map.map(|m| contexts.add_image(bevy_egui::EguiTextureHandle::Weak(m.0.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let fps = diags.get(&FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed());

    if view.photo.on {
        photo::show(ctx, &view.photo);
        return;
    }
    if let Some(time) = view.intro.time {
        overlays::intro(ctx, &session, time);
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
    overlays::battle_log(ctx, &session);
    overlays::hover_tooltip(ctx, &session, &selection, &drag);
    overlays::piece_tooltip(ctx, &session, &selection, &drag);
    overlays::siege(ctx, &session);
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
