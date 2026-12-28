//! The look of every screen: black lacquer, gold trim and vermilion, with a
//! brush-cut typeface for titles.
use bevy::prelude::*;
use bevy_egui::egui::{self, Color32, CornerRadius, FontFamily, FontId, Stroke};
use bevy_egui::{EguiContexts, EguiPrimaryContextPass};
use game_core::graphics::{Detail, Graphics, Resolution};
use game_core::symbols::{self, Symbol};
use std::sync::Arc;

use crate::uitarget::UiExt;

pub const PARCHMENT: Color32 = Color32::from_rgb(228, 217, 194);
pub const GOLD: Color32 = Color32::from_rgb(214, 174, 96);
pub const VERMILION: Color32 = Color32::from_rgb(206, 66, 43);
/// Lacquer, from the deepest wells to raised buttons.
pub const WELL: Color32 = Color32::from_rgb(12, 9, 8);
pub const LACQUER: Color32 = Color32::from_rgb(25, 20, 18);
pub const RAISED: Color32 = Color32::from_rgb(52, 41, 34);
const TRIM: Color32 = Color32::from_rgb(104, 80, 44);

pub struct ThemePlugin;

impl Plugin for ThemePlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(EguiPrimaryContextPass, dress.in_set(ThemeSet));
    }
}

/// Runs before any screen is drawn.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ThemeSet;

const TITLE: &str = "title";

/// All symbols in one texture.
#[derive(Resource, Clone)]
pub struct Icons(egui::TextureHandle);

fn dress(mut contexts: EguiContexts, icons: Option<Res<Icons>>, mut commands: Commands) {
    if icons.is_some() {
        return;
    }
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let mut fonts = egui::FontDefinitions::default();
    let face = egui::FontData::from_static(include_bytes!("../../../assets/fonts/ZenAntique-subset.ttf"));
    fonts.font_data.insert(TITLE.into(), Arc::new(face));
    // It has only Latin letters; the rest comes from the usual fonts.
    let mut chain = vec![TITLE.to_string()];
    chain.extend(fonts.families[&FontFamily::Proportional].iter().cloned());
    fonts.families.insert(FontFamily::Name(TITLE.into()), chain);
    ctx.set_fonts(fonts);
    ctx.all_styles_mut(|style| style.visuals = visuals());

    let (w, h, ink) = symbols::sheet(64);
    let pixels = ink.into_iter().map(Color32::from_white_alpha).collect();
    let image = egui::ColorImage::new([w, h], pixels);
    commands.insert_resource(Icons(ctx.load_texture("symbols", image, egui::TextureOptions::LINEAR)));
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    let round = CornerRadius::same(2);
    v.panel_fill = LACQUER;
    v.window_fill = Color32::from_rgb(29, 23, 20);
    v.window_stroke = Stroke::new(1.5, TRIM);
    v.window_corner_radius = CornerRadius::same(3);
    v.menu_corner_radius = round;
    v.extreme_bg_color = WELL;
    v.faint_bg_color = Color32::from_rgb(34, 27, 24);
    v.selection.bg_fill = Color32::from_rgb(138, 43, 30);
    v.selection.stroke = Stroke::new(1.0, Color32::from_rgb(255, 238, 205));
    v.hyperlink_color = GOLD;
    let w = &mut v.widgets;
    for (look, fill, edge, text) in [
        (&mut w.noninteractive, LACQUER, Color32::from_rgb(68, 53, 34), PARCHMENT),
        (&mut w.inactive, RAISED, Color32::from_rgb(76, 60, 42), PARCHMENT),
        (&mut w.hovered, Color32::from_rgb(82, 62, 43), GOLD, Color32::from_rgb(255, 243, 218)),
        (&mut w.active, Color32::from_rgb(120, 42, 29), GOLD, Color32::WHITE),
        (&mut w.open, Color32::from_rgb(66, 51, 38), TRIM, PARCHMENT),
    ] {
        look.bg_fill = fill;
        look.weak_bg_fill = fill;
        look.bg_stroke = Stroke::new(1.0, edge);
        look.fg_stroke = Stroke::new(1.0, text);
        look.corner_radius = round;
    }
    v
}

/// Text in the title face. In the first frame that isn't there yet.
pub fn title(ui: &egui::Ui, text: impl Into<String>, size: f32) -> egui::RichText {
    let family = FontFamily::Name(TITLE.into());
    let there = ui.ctx().fonts(|f| f.definitions().families.contains_key(&family));
    egui::RichText::new(text).font(FontId::new(size, if there { family } else { FontFamily::Proportional }))
}

/// The title of a part of a screen.
pub fn heading(ui: &mut egui::Ui, text: &str) {
    ui.label(title(ui, text, 19.0).color(GOLD));
}

/// Who won, at the top of the results.
pub fn outcome(ui: &mut egui::Ui, winner: Option<u8>, player: u8) {
    let (text, color) = match winner {
        Some(w) if w == player => ("VICTORY", Color32::from_rgb(120, 220, 120)),
        Some(_) => ("DEFEAT", Color32::from_rgb(230, 80, 60)),
        None => ("DRAW", Color32::LIGHT_GRAY),
    };
    ui.label(title(ui, text, 44.0).color(color));
    rule(ui, 420.0);
}

/// A line of gold that fades towards both ends.
pub fn rule(ui: &mut egui::Ui, width: f32) {
    let (area, _) = ui.allocate_exact_size(egui::vec2(width, 7.0), egui::Sense::hover());
    let (y, x) = (area.center().y, area.x_range());
    let mut mesh = egui::Mesh::default();
    for (at, color) in [(x.min, Color32::TRANSPARENT), (x.center(), GOLD), (x.max, Color32::TRANSPARENT)] {
        mesh.colored_vertex(egui::pos2(at, y - 0.75), color);
        mesh.colored_vertex(egui::pos2(at, y + 0.75), color);
    }
    for k in [0, 2] {
        mesh.add_triangle(k, k + 1, k + 2);
        mesh.add_triangle(k + 1, k + 2, k + 3);
    }
    ui.painter().add(mesh);
}

/// A symbol as an icon, `size` points wide.
pub fn icon(ui: &mut egui::Ui, icons: &Icons, symbol: Symbol, size: f32, color: Color32) {
    let (area, _) = ui.allocate_exact_size(egui::Vec2::splat(size), egui::Sense::hover());
    let cell = egui::vec2(1.0 / symbols::COLUMNS as f32, 1.0 / symbols::ROWS as f32);
    let k = symbol as usize;
    let corner = egui::pos2((k % symbols::COLUMNS) as f32 * cell.x, (k / symbols::COLUMNS) as f32 * cell.y);
    ui.painter().image(icons.0.id(), area, egui::Rect::from_min_size(corner, cell), color);
}

/// The graphics settings, for the main menu and the pause menu.
pub fn graphics_settings(ui: &mut egui::Ui, graphics: &mut ResMut<Graphics>) {
    let mut picked = **graphics;
    ui.horizontal(|ui| {
        ui.label("Quality:");
        for (name, preset) in Graphics::PRESETS {
            ui.tselectable_value(&mut picked, preset, name);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Resolution:").on_hover_text("Of the 3D view. The interface is always sharp.");
        for (r, hint) in [
            (Resolution::Fast, "Half as wide and high on a large screen."),
            (Resolution::Balanced, "Three quarters on a large screen, everything on a small one."),
            (Resolution::Full, "Every pixel of the window."),
        ] {
            ui.tselectable_value(&mut picked.resolution, r, r.label()).on_hover_text(hint);
        }
    });
    ui.horizontal(|ui| {
        ui.label("Models and shadows:").on_hover_text("How far away they are still drawn finely.");
        for d in Detail::ALL {
            ui.tselectable_value(&mut picked.detail, d, d.label());
        }
    });
    ui.tcheckbox(&mut picked.bloom, "Bloom").on_hover_text("Glow around the sun, fires and polished iron.");
    ui.tcheckbox(&mut picked.occlusion, "Ambient occlusion")
        .on_hover_text("Soft shade in corners and under things. The first thing to do without if the game stutters.");
    graphics.set_if_neq(picked);
}
