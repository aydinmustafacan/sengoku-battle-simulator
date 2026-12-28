//! What the HUD of any battle shares, on land and at sea: its windows and keys,
//! moving the view, and panels that know nothing of who fights.
use crate::theme::{title, GOLD, PARCHMENT};
use crate::uitarget::UiExt;
use bevy::ecs::system::SystemParam;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use bevy_egui::{egui, EguiContexts};
use game_audio::AudioSettings;
use game_core::camera::{Cam2d, CamRig, Intro, PhotoMode};
use game_core::graphics::Graphics;
use game_core::session::{LogLine, SimClock, SimSet};
use game_core::state::{in_battle, AppState, ViewMode};

pub struct CommonPlugin;

impl Plugin for CommonPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudState>()
            .add_systems(OnEnter(AppState::Battle), close_windows)
            .add_systems(OnEnter(AppState::NavalBattle), close_windows)
            .add_systems(Update, hud_hotkeys.before(SimSet).run_if(in_battle));
    }
}

fn close_windows(mut hs: ResMut<HudState>) {
    *hs = HudState::default();
}

/// Which on-demand windows are open.
#[derive(Resource, Default)]
pub struct HudState {
    pub pause_menu: bool,
    pub confirm_retreat: bool,
    pub ai_debug: bool,
}

/// egui's Tab key focuses the next button, and while a widget has the focus
/// the game's own keys are off. The HUD has nothing to type into, so in battle
/// the keyboard always belongs to the game (where Tab switches the view).
pub fn drop_keyboard_focus(mut contexts: EguiContexts) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
}

/// The active view and both cameras, which the HUD moves together.
#[derive(SystemParam)]
pub struct View<'w> {
    pub mode: Res<'w, State<ViewMode>>,
    pub next_mode: ResMut<'w, NextState<ViewMode>>,
    pub cam2: ResMut<'w, Cam2d>,
    pub rig: ResMut<'w, CamRig>,
    pub photo: ResMut<'w, PhotoMode>,
    pub intro: Res<'w, Intro>,
}

impl View<'_> {
    pub fn focus(&self) -> Vec2 {
        match self.mode.get() {
            ViewMode::TwoD => self.cam2.center,
            ViewMode::ThreeD => self.rig.focus,
        }
    }
    pub fn look_at(&mut self, p: Vec2) {
        self.cam2.center = p;
        self.rig.focus = p;
    }
    pub fn switch(&mut self) {
        self.next_mode.set(match self.mode.get() {
            ViewMode::TwoD => ViewMode::ThreeD,
            ViewMode::ThreeD => ViewMode::TwoD,
        });
    }
    pub fn take_photos(&mut self, clock: &mut SimClock) {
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

pub fn c32(c: Color) -> egui::Color32 {
    let s = c.to_srgba();
    egui::Color32::from_rgb((s.red * 255.0) as u8, (s.green * 255.0) as u8, (s.blue * 255.0) as u8)
}

/// Stop or go, and how fast.
pub fn speed_buttons(ui: &mut egui::Ui, clock: &mut SimClock) {
    if ui.tselectable(clock.paused, "Pause").clicked() {
        clock.paused = !clock.paused;
    }
    for s in [0.5f32, 1.0, 2.0, 4.0] {
        if ui.tselectable(!clock.paused && (clock.speed - s).abs() < 0.01, format!("x{s}")).clicked() {
            clock.speed = s;
            clock.paused = false;
        }
    }
}

/// Minutes and seconds left, redder the fewer they are.
pub fn time_left(ui: &mut egui::Ui, seconds: u64) -> egui::Response {
    let mut text = egui::RichText::new(format!("{:02}:{:02} left", seconds / 60, seconds % 60)).monospace().size(16.0);
    if seconds <= 60 {
        text = text.color(egui::Color32::from_rgb(230, 80, 60));
    } else if seconds <= 300 {
        text = text.color(egui::Color32::YELLOW);
    }
    ui.label(text)
}

/// Switches between the views.
pub fn view_button(ui: &mut egui::Ui, view: &mut View) {
    let label = match view.mode.get() {
        ViewMode::TwoD => "Switch to 3D (Tab)",
        ViewMode::ThreeD => "Switch to 2D (Tab)",
    };
    if ui.tbutton(label).clicked() {
        view.switch();
    }
}

pub fn battle_log(ctx: &egui::Context, log: &[LogLine]) {
    egui::Window::new("Battle log")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 40.0])
        .resizable(false)
        .collapsible(true)
        .default_open(true)
        .default_width(300.0)
        .show(ctx, |ui| {
            for l in log.iter().rev().take(7) {
                let col = if l.good { egui::Color32::from_rgb(170, 230, 170) } else { egui::Color32::from_rgb(255, 160, 140) };
                ui.label(
                    egui::RichText::new(format!("[{:02}:{:02}] {}", (l.time / 60.0) as u32, (l.time % 60.0) as u32, l.text))
                        .small()
                        .color(col),
                );
            }
        });
}

pub fn selection_box(ctx: &egui::Context, corners: Option<(Vec2, Vec2)>) {
    if let Some((a, b)) = corners {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("box")));
        let r = egui::Rect::from_two_pos(egui::pos2(a.x, a.y), egui::pos2(b.x, b.y));
        painter.rect_filled(r, 0.0, egui::Color32::from_rgba_unmultiplied(255, 230, 120, 25));
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 230, 120)), egui::StrokeKind::Middle);
    }
}

/// The name of the battle and of its field, during the flight over it.
pub fn intro(ctx: &egui::Context, battle: &str, field: &str, description: &str, time: f32) {
    let shown = (time / 1.2).min((Intro::SECONDS - time) / 1.2).clamp(0.0, 1.0);
    egui::Area::new(egui::Id::new("intro")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -70.0]).interactable(false).show(ctx, |ui| {
        ui.set_max_width(640.0);
        ui.set_opacity(shown);
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.label(title(ui, battle, 34.0).color(GOLD));
                ui.label(title(ui, field, 18.0).color(PARCHMENT));
                ui.label(description);
                ui.label(egui::RichText::new("Press any key to take command").small().weak());
            });
        });
    });
}

/// True when the player quits to the menu.
pub fn pause_menu(
    ctx: &egui::Context,
    clock: &mut SimClock,
    hs: &mut HudState,
    audio: &mut AudioSettings,
    graphics: &mut ResMut<Graphics>,
    controls: &str,
) -> bool {
    let mut quit = false;
    egui::Window::new("Paused").anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
        ui.vertical_centered(|ui| {
            if ui.tbutton(egui::RichText::new("Resume").size(18.0)).clicked() {
                hs.pause_menu = false;
                clock.paused = false;
            }
            if ui.tbutton(egui::RichText::new("Quit to menu").size(18.0)).clicked() {
                hs.pause_menu = false;
                clock.paused = false;
                quit = true;
            }
            ui.add_space(6.0);
            ui.separator();
            crate::sound::volumes(ui, audio);
            ui.separator();
            crate::theme::graphics_settings(ui, graphics);
            ui.separator();
            ui.label(egui::RichText::new(controls).small());
        });
    });
    quit
}

/// The only words on the screen in photo mode.
pub fn photo_help(ctx: &egui::Context, photo: &PhotoMode) {
    if photo.shutter.is_some() {
        return;
    }
    egui::Area::new(egui::Id::new("photo")).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -14.0]).interactable(false).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.vertical_centered(|ui| {
                if let Some(path) = &photo.saved {
                    ui.label(egui::RichText::new(format!("Saved {}", path.display())).strong());
                }
                ui.label("Enter: take a picture    Space: let the battle go on    P: back to the battle");
                ui.label(egui::RichText::new("WASD move, Q E turn, Z X tilt, R F up and down, wheel or middle mouse button").small());
            });
        });
    });
}
