//! The page about battles at sea: a battle of one's own, the historical ones,
//! and replays. The rest of the menu is `game_ui`'s.
use crate::start::{self, launch, Terms};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_core::state::{saved_replays, AppState, ViewMode};
use game_ui::menu::{MenuSet, NavalPage};
use game_ui::theme::{heading, title, VERMILION};
use game_ui::uitarget::{track, UiExt};
use naval_ai::{compose_fleet, Difficulty};
use naval_core::*;
use naval_session::{start_replay, NavalContent};
use std::path::PathBuf;

pub struct NavalMenuPlugin;

impl Plugin for NavalMenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NavalMenu>()
            .add_systems(OnEnter(AppState::Menu), |mut m: ResMut<NavalMenu>| m.replays = saved_replays(true))
            .add_systems(EguiPrimaryContextPass, page.after(MenuSet).run_if(in_state(AppState::Menu)));
    }
}

/// What the player has chosen so far.
#[derive(Resource)]
struct NavalMenu {
    map: usize,
    /// None for the map's own.
    season: Option<Season>,
    weather: Weather,
    time: TimeOfDay,
    budget: u32,
    ships: Vec<String>,
    seed: u64,
    view: ViewMode,
    terms: Terms,
    replays: Vec<PathBuf>,
    status: String,
}

impl Default for NavalMenu {
    fn default() -> Self {
        let ships = ["atakebune", "sekibune", "sekibune", "sekibune", "sekibune", "kobaya", "kobaya", "kobaya", "kobaya", "kobaya"];
        NavalMenu {
            map: 0,
            season: None,
            weather: Weather::Clear,
            time: TimeOfDay::Day,
            budget: 3000,
            ships: ships.map(String::from).to_vec(),
            seed: 1,
            view: ViewMode::ThreeD,
            terms: Terms { difficulty: Difficulty::Normal, fog: true, spectate: false, lessons: true },
            replays: vec![],
            status: String::new(),
        }
    }
}

/// What to do once the page is drawn.
enum Choice {
    Fight(Box<NavalSetup>, String),
    Watch(PathBuf),
}

fn page(
    mut contexts: EguiContexts,
    mut commands: Commands,
    area: Res<NavalPage>,
    mut m: ResMut<NavalMenu>,
    content: Res<NavalContent>,
    mut next: ResMut<NextState<AppState>>,
    mut view: ResMut<NextState<ViewMode>>,
) {
    let (Some(area), Ok(ctx)) = (area.0, contexts.ctx_mut()) else { return };
    let builder = egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(area);
    let mut ui = egui::Ui::new(ctx.clone(), "naval page".into(), builder);
    let mut choice = None;
    ui.columns(3, |cols| {
        waters(&mut cols[0], &mut m, &content);
        fleet(&mut cols[1], &mut m, &content, &mut choice);
        others(&mut cols[2], &mut m, &content, &mut choice);
    });
    match choice {
        Some(Choice::Fight(setup, title)) => launch(&mut commands, &content, *setup, title, m.terms),
        Some(Choice::Watch(path)) => {
            if let Err(e) = start_replay(&mut commands, &path) {
                m.status = format!("Could not load replay: {e}");
                return;
            }
        }
        None => return,
    }
    view.set(m.view);
    next.set(AppState::NavalBattle);
}

/// Where, when and against whom.
fn waters(ui: &mut egui::Ui, m: &mut NavalMenu, content: &NavalContent) {
    heading(ui, "Waters");
    let map = &content.maps[m.map].1;
    let combo = egui::ComboBox::from_label("Sea").selected_text(&map.name).show_ui(ui, |ui| {
        for (i, (_, map)) in content.maps.iter().enumerate() {
            ui.tselectable_value(&mut m.map, i, &map.name);
        }
    });
    track(&combo.response, "Sea");
    ui.label(egui::RichText::new(&map.description).italics());
    ui.label(format!("{:.0} m x {:.0} m, {}", map.width, map.depth, crate::hud::wind_label(Vec2::from(map.wind))));
    ui.add_space(6.0);
    let named = m.season.map_or(format!("As the map ({})", map.season.label()), |s| s.label().into());
    let combo = egui::ComboBox::from_label("Season").selected_text(named).show_ui(ui, |ui| {
        ui.tselectable_value(&mut m.season, None, "As the map").on_hover_text("Seasons only change how the coast looks.");
        for s in Season::ALL {
            ui.tselectable_value(&mut m.season, Some(s), s.label());
        }
    });
    track(&combo.response, "Season");
    let season = m.season.unwrap_or(map.season);
    let combo = egui::ComboBox::from_label("Weather").selected_text(season.weather_label(m.weather)).show_ui(ui, |ui| {
        for w in [Weather::Clear, Weather::Rain, Weather::Fog] {
            ui.tselectable_value(&mut m.weather, w, season.weather_label(w));
        }
    });
    track(&combo.response, "Weather");
    let combo = egui::ComboBox::from_label("Time of day").selected_text(m.time.label()).show_ui(ui, |ui| {
        for t in [TimeOfDay::Day, TimeOfDay::Dusk, TimeOfDay::Night] {
            ui.tselectable_value(&mut m.time, t, t.label());
        }
    });
    track(&combo.response, "Time of day");
    ui.add_space(6.0);
    heading(ui, "Enemy admiral");
    ui.horizontal(|ui| {
        for d in Difficulty::ALL {
            ui.tselectable_value(&mut m.terms.difficulty, d, d.label());
        }
    });
    ui.tcheckbox(&mut m.terms.fog, "Fog of war (line of sight)");
    ui.tcheckbox(&mut m.terms.spectate, "Spectate (AI commands both fleets)");
    ui.tcheckbox(&mut m.terms.lessons, "Show how it is done")
        .on_hover_text("A list of things to try that ticks itself off during the battle.");
    ui.horizontal(|ui| {
        ui.label("View:");
        ui.tselectable_value(&mut m.view, ViewMode::TwoD, "2D map");
        ui.tselectable_value(&mut m.view, ViewMode::ThreeD, "3D");
    });
    ui.horizontal(|ui| {
        ui.label("Seed");
        track(&ui.add(egui::DragValue::new(&mut m.seed)), "Seed");
    });
}

/// The player's own fleet, ship by ship.
fn fleet(ui: &mut egui::Ui, m: &mut NavalMenu, content: &NavalContent, choice: &mut Option<Choice>) {
    let lib = &content.ships;
    heading(ui, "Your fleet");
    ui.add(egui::Slider::new(&mut m.budget, 1000..=8000).step_by(100.0).text("budget (koku)"));
    let cost = fleet_cost(lib, &m.ships);
    let (over, line) = (cost > m.budget, format!("Cost {cost} / {} | ships {} / {MAX_SHIPS}", m.budget, m.ships.len()));
    ui.tlabel(egui::RichText::new(line).color(if over { egui::Color32::RED } else { egui::Color32::LIGHT_GREEN }));
    for d in &lib.defs {
        ui.horizontal(|ui| {
            let count = m.ships.iter().filter(|s| **s == d.id).count();
            if ui.tbutton_named(" - ", &format!("- {}", d.name)).clicked() {
                if let Some(i) = m.ships.iter().rposition(|s| *s == d.id) {
                    m.ships.remove(i);
                }
            }
            ui.label(egui::RichText::new(format!("{count:>2}")).monospace().strong());
            if ui.tbutton_named(" + ", &format!("+ {}", d.name)).clicked() && m.ships.len() < MAX_SHIPS {
                m.ships.push(d.id.clone());
            }
            ui.label(egui::RichText::new(format!("{} ({})", d.name, d.cost)).strong()).on_hover_text(about(d));
        });
        ui.label(egui::RichText::new(&d.description).size(11.5).weak());
    }
    ui.add_space(4.0);
    // The biggest leads.
    m.ships.sort_by_key(|s| std::cmp::Reverse(lib.index(s).map_or(0, |i| lib.defs[i].cost)));
    if let Some(i) = m.ships.first().and_then(|s| lib.index(s)) {
        ui.label(format!("Your flagship is the first {}. If she is lost, every crew loses heart.", lib.defs[i].name.to_lowercase()));
    }
    ui.horizontal(|ui| {
        if ui.tbutton("Random fleet").clicked() {
            m.ships = compose_fleet(lib, m.budget, m.seed.wrapping_mul(7919));
            m.seed += 1;
        }
        if ui.tbutton("Clear").clicked() {
            m.ships.clear();
        }
    });
    ui.add_space(8.0);
    let label = title(ui, "SET SAIL!", 26.0).color(egui::Color32::WHITE);
    let button = egui::Button::new(label).fill(VERMILION.gamma_multiply(0.8));
    let go = ui.vertical_centered_justified(|ui| ui.add_enabled(!over && !m.ships.is_empty(), button)).inner;
    track(&go, "SET SAIL!");
    if go.clicked() {
        let mut map = content.maps[m.map].1.clone();
        map.season = m.season.unwrap_or(map.season);
        let name = map.name.clone();
        let mut setup = start::custom(content, map, [m.ships.clone(), vec![]], m.budget, m.seed);
        (setup.weather, setup.time_of_day) = (m.weather, m.time);
        *choice = Some(Choice::Fight(Box::new(setup), name));
    }
}

fn about(d: &ShipDef) -> String {
    let c = &d.crew;
    format!(
        "{} fighting men: {} archers, {} gunners, {} to board, {} of them with hōroku\n\
         Hull {:.0} | speed {:.1} m/s, {:.1} under sail alone | turns {:.0}° a second\n\
         Shields stop {:.0}% of low shots | fire takes hold at {:.0}% | sees {:.0} m",
        c.total(),
        c.archers,
        c.gunners,
        c.blades,
        c.bombers,
        d.hull,
        d.speed,
        d.sail_speed,
        d.turn,
        d.cover * 100.0,
        d.burns * 100.0,
        d.sight
    )
}

/// Battles that were fought, and those the player has fought.
fn others(ui: &mut egui::Ui, m: &mut NavalMenu, content: &NavalContent, choice: &mut Option<Choice>) {
    heading(ui, "Historical battles");
    for (_, sc) in &content.scenarios {
        ui.group(|ui| {
            ui.label(egui::RichText::new(format!("{} ({})", sc.name, sc.year)).size(16.0).strong());
            ui.label(&sc.description);
            let role = match sc.attacker {
                Some(0) => "You attack",
                Some(_) => "You defend",
                None => "Neither side has to attack",
            };
            let (own, foe) = (sc.fleets.0.ships.len(), sc.fleets.1.ships.len());
            ui.label(format!("{role} | {own} ships against {foe} | {:.0} minutes", sc.time_limit_s / 60.0));
            if ui.tbutton_named(egui::RichText::new("Play").size(16.0), &format!("Play {}", sc.name)).clicked() {
                match content.map(&sc.map) {
                    Some(map) => *choice = Some(Choice::Fight(Box::new(sc.setup(map.clone())), sc.name.clone())),
                    None => m.status = format!("Map '{}' not found", sc.map),
                }
            }
        });
    }
    ui.add_space(6.0);
    heading(ui, "Replays");
    if m.replays.is_empty() {
        ui.label("None yet. Save one from the results after a battle at sea.");
    }
    egui::ScrollArea::vertical().id_salt("naval replays").max_height(150.0).show(ui, |ui| {
        for path in &m.replays {
            ui.horizontal(|ui| {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                if ui.tbutton_named("Watch", &format!("Watch {name}")).clicked() {
                    *choice = Some(Choice::Watch(path.clone()));
                }
                ui.label(name);
            });
        }
    });
    if !m.status.is_empty() {
        ui.colored_label(egui::Color32::YELLOW, &m.status);
    }
}
