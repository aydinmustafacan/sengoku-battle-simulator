//! Portraits of the soldiers on the unit cards, in their clan's colours.
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts};
use game_core::session::BattleSession;
use game_core::symbols::Symbol;
use sim_core::UnitDef;

const COLUMNS: usize = 5;
const ROWS: usize = 3;
/// Width of a portrait compared with its height.
const ASPECT: f32 = 144.0 / 176.0;

/// The sheet from `tools/blender/portraits.py`.
#[derive(Resource)]
pub(crate) struct Sheet(Handle<Image>);

/// The same sheet dyed for each side.
#[derive(Resource)]
pub(crate) struct Portraits {
    dyed: [egui::TextureHandle; 2],
    clans: [[f32; 3]; 2],
}

pub(crate) fn load(assets: Res<AssetServer>, mut commands: Commands) {
    commands.insert_resource(Sheet(assets.load("textures/portraits.png")));
}

/// Dyes the portraits when a battle between other colours starts.
pub(crate) fn dye(
    sheet: Res<Sheet>,
    images: Res<Assets<Image>>,
    session: Res<BattleSession>,
    portraits: Option<Res<Portraits>>,
    mut contexts: EguiContexts,
    mut commands: Commands,
) {
    let clans = [0, 1].map(|side| {
        let c = session.side_color(side).to_linear();
        [c.red, c.green, c.blue]
    });
    if portraits.is_some_and(|p| p.clans == clans) {
        return;
    }
    let (Some(image), Ok(ctx)) = (images.get(&sheet.0), contexts.ctx_mut()) else { return };
    let Some(data) = &image.data else { return };
    let size = [image.width() as usize, image.height() as usize];
    let dyed = clans.map(|clan| {
        let pixels = data.as_chunks::<4>().0.iter().map(|p| dyed(p, clan)).collect();
        ctx.load_texture("portraits", egui::ColorImage::new(size, pixels), egui::TextureOptions::LINEAR)
    });
    commands.insert_resource(Portraits { dyed, clans });
}

/// A texel of the sheet with the clan's colour added where its alpha says.
fn dyed(p: &[u8], clan: [f32; 3]) -> egui::Color32 {
    let base = Color::srgb_u8(p[0], p[1], p[2]).to_linear();
    let share = p[3] as f32 / 255.0;
    let c = Color::linear_rgb(base.red + clan[0] * share, base.green + clan[1] * share, base.blue + clan[2] * share).to_srgba();
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    egui::Color32::from_rgb(byte(c.red), byte(c.green), byte(c.blue))
}

/// The units on the sheet: in the order of `MODELS` in
/// `tools/blender/soldiers.py`, but with the general where he is there.
const SHEET: [&str; 14] = [
    "yari_ashigaru",
    "yumi_ashigaru",
    "teppo_ashigaru",
    "yari_samurai",
    "katana_samurai",
    "naginata_samurai",
    "yumi_samurai",
    "yari_cavalry",
    "bow_cavalry",
    "hatamoto",
    "naginata_monk",
    "yumi_monk",
    "teppo_samurai",
    "katana_cavalry",
];

/// Where a unit is on the sheet; one that isn't there borrows a picture of
/// others with the same weapon.
fn place(def: &UnitDef) -> usize {
    SHEET.iter().position(|id| *id == def.id).unwrap_or(match Symbol::of(def) {
        Symbol::Bow => 1,
        Symbol::Gun => 2,
        Symbol::Sword => 4,
        Symbol::Naginata => 5,
        Symbol::Lancer => 7,
        Symbol::HorseArcher => 8,
        Symbol::General => 9,
        Symbol::Rider => 13,
        Symbol::Spear | Symbol::Stars | Symbol::Coins => 0,
    })
}

impl Portraits {
    pub fn show(&self, ui: &mut egui::Ui, side: u8, def: &UnitDef, width: f32, alive: bool) {
        let k = place(def);
        let cell = egui::vec2(1.0 / COLUMNS as f32, 1.0 / ROWS as f32);
        let corner = egui::pos2((k % COLUMNS) as f32 * cell.x, (k / COLUMNS) as f32 * cell.y);
        let (area, _) = ui.allocate_exact_size(egui::vec2(width, width / ASPECT), egui::Sense::hover());
        let light = if alive { egui::Color32::WHITE } else { egui::Color32::from_gray(70) };
        ui.painter().image(self.dyed[side as usize].id(), area, egui::Rect::from_min_size(corner, cell), light);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim_core::DefLibrary;

    #[test]
    fn every_unit_has_its_own_portrait() {
        // But for the crews of guns and mangonels, who look like gunners and archers.
        let mut places: Vec<usize> = DefLibrary::builtin().defs.iter().filter(|d| d.engine.is_none()).map(place).collect();
        places.sort();
        assert_eq!(places, (0..SHEET.len()).collect::<Vec<_>>());
        assert!(SHEET.len() <= COLUMNS * ROWS);
    }

    #[test]
    fn only_the_cloth_takes_the_clans_colour() {
        let red = [0.6, 0.0, 0.0];
        assert_eq!(dyed(&[90, 80, 70, 0], red), egui::Color32::from_rgb(90, 80, 70));
        let cloth = dyed(&[10, 10, 10, 255], red);
        assert!(cloth.r() > 190 && cloth.g() == 10, "{cloth:?}");
    }
}
