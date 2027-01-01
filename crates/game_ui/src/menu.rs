//! Main menu: custom battles, historical scenarios, tutorial and replays;
//! plus the results screen.
use crate::theme::{graphics_settings, heading, outcome, rule, title, ThemeSet, VERMILION};
use crate::uitarget::{track, UiExt};
use ai::{army_cost, compose_army, compose_siege_army, ArmyStyle, Difficulty, Personality};
use bevy::prelude::*;
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use game_audio::AudioSettings;
use game_core::graphics::Graphics;
use game_core::session::*;
use game_core::state::*;
use game_session::{save_replay, scenario_generals, start_battle, start_replay, StartArgs};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sim_core::*;
use std::path::PathBuf;

pub struct MenuPlugin;

/// Draws the menu.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MenuSet;

/// Where the page about battles at sea goes while the player looks at it. The
/// menu leaves it empty: those who know ships fill it, after [`MenuSet`].
#[derive(Resource, Default)]
pub struct NavalPage(pub Option<egui::Rect>);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Custom,
    Naval,
    Historical,
    Replays,
    Sound,
    Graphics,
}

#[derive(Resource)]
pub struct MenuState {
    tab: Tab,
    map: usize,
    /// None for the map's own.
    season: Option<Season>,
    weather: Weather,
    time: TimeOfDay,
    difficulty: Difficulty,
    budget: u32,
    ai_style: ArmyStyle,
    /// None for whoever the seed brings.
    general: Option<Personality>,
    units: Vec<String>,
    view: ViewMode,
    seed: u64,
    replays: Vec<PathBuf>,
    status: String,
    fog: bool,
    spectate: bool,
    /// The attacking side; the player is side 0.
    attacker: u8,
}

impl Default for MenuState {
    fn default() -> Self {
        MenuState {
            tab: Tab::Custom,
            map: 0,
            season: None,
            weather: Weather::Clear,
            time: TimeOfDay::Day,
            difficulty: Difficulty::Normal,
            budget: 8000,
            ai_style: ArmyStyle::Balanced,
            general: None,
            units: vec![
                "yari_ashigaru",
                "yari_ashigaru",
                "yari_ashigaru",
                "yumi_ashigaru",
                "yumi_ashigaru",
                "teppo_ashigaru",
                "katana_samurai",
                "yari_cavalry",
                "yari_cavalry",
            ]
            .into_iter()
            .map(String::from)
            .collect(),
            view: ViewMode::TwoD,
            seed: 1,
            replays: Vec::new(),
            status: String::new(),
            fog: true,
            spectate: false,
            attacker: 0,
        }
    }
}

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuState>()
            .init_resource::<SavedReplay>()
            .init_resource::<NavalPage>()
            .add_systems(OnEnter(AppState::Menu), (refresh_replays, menu_camera))
            .add_systems(EguiPrimaryContextPass, menu_ui.in_set(MenuSet).after(ThemeSet).run_if(in_state(AppState::Menu)))
            .add_systems(OnEnter(AppState::Results), (menu_camera, |mut s: ResMut<SavedReplay>| s.0 = None))
            .add_systems(EguiPrimaryContextPass, results_ui.after(ThemeSet).run_if(in_state(AppState::Results)));
    }
}

fn menu_camera(mut commands: Commands, state: Res<State<AppState>>) {
    commands.spawn((Camera2d, DespawnOnExit(*state.get())));
}

fn refresh_replays(mut m: ResMut<MenuState>) {
    m.replays = saved_replays(false);
}

fn menu_ui(
    mut contexts: EguiContexts,
    mut commands: Commands,
    mut m: ResMut<MenuState>,
    content: Res<Content>,
    mut next: ResMut<NextState<AppState>>,
    mut next_view: ResMut<NextState<ViewMode>>,
    mut audio: ResMut<AudioSettings>,
    mut graphics: ResMut<Graphics>,
    mut naval_page: ResMut<NavalPage>,
) {
    naval_page.0 = None;
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let mut start: Option<StartArgs> = None;
    let mut replay: Option<PathBuf> = None;
    egui::CentralPanel::default().show(&mut crate::root_ui(ctx), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(title(ui, "戦国  SENGOKU BATTLE SIMULATOR", 36.0).color(VERMILION));
            ui.label(egui::RichText::new("Real-time tactical battles of the Warring States period").italics());
            rule(ui, 620.0);
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 680.0).max(0.0) * 0.5);
                ui.tselectable_value(&mut m.tab, Tab::Custom, egui::RichText::new("Custom Battle").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Naval, egui::RichText::new("Naval Battle").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Historical, egui::RichText::new("Historical & Tutorial").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Replays, egui::RichText::new("Replays").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Sound, egui::RichText::new("Sound").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Graphics, egui::RichText::new("Graphics").size(16.0));
            });
        });
        ui.separator();
        match m.tab {
            Tab::Custom => custom_tab(ui, &mut m, &content, &mut start),
            Tab::Naval => {
                naval_page.0 = Some(ui.available_rect_before_wrap());
                return;
            }
            Tab::Historical => {
                heading(ui, "Scenarios");
                for (_, sc) in &content.scenarios {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&sc.name).size(16.0).strong());
                                ui.label(&sc.description);
                                let season = content.map(&sc.map).map_or(Season::default(), |m| m.season);
                                ui.label(format!(
                                    "{} | {} | {} | your army: {} units vs {} units",
                                    season.label(),
                                    season.weather_label(sc.weather),
                                    sc.time_of_day.label(),
                                    sc.armies[0].units.len() + 1,
                                    sc.armies[1].units.len() + 1
                                ));
                                let role = if sc.attacker == 0 { "You attack" } else { "You defend" };
                                ui.label(if sc.time_limit_s > 0.0 {
                                    format!("{role} | {:.0} minutes", sc.time_limit_s / 60.0)
                                } else {
                                    format!("{role} | no time limit")
                                });
                            });
                            if ui.tbutton_named(egui::RichText::new("Play").size(16.0), &format!("Play {}", sc.name)).clicked() {
                                if let Some(map) = content.map(&sc.map) {
                                    start = Some(StartArgs {
                                        setup: BattleSetup {
                                            map: map.for_attacker(sc.attacker),
                                            armies: sc.armies.clone(),
                                            seed: m.seed,
                                            weather: sc.weather,
                                            time_of_day: sc.time_of_day,
                                            time_limit_s: sc.time_limit_s,
                                            attacker: Some(sc.attacker),
                                        },
                                        title: sc.name.clone(),
                                        difficulty: m.difficulty,
                                        generals: scenario_generals(sc),
                                        tutorial: sc.tutorial,
                                        fog: true,
                                        spectate: false,
                                    });
                                } else {
                                    m.status = format!("Map '{}' not found", sc.map);
                                }
                            }
                        });
                    });
                }
                ui.horizontal(|ui| {
                    ui.label("AI difficulty:");
                    for d in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
                        ui.tselectable_value(&mut m.difficulty, d, d.label());
                    }
                });
            }
            Tab::Replays => {
                heading(ui, "Saved replays");
                if m.replays.is_empty() {
                    ui.label("No replays yet. Save one from the results screen after a battle.");
                }
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for p in m.replays.clone() {
                        ui.horizontal(|ui| {
                            ui.label(p.file_name().unwrap_or_default().to_string_lossy());
                            if ui.tbutton_named("Watch", &format!("Watch {}", p.file_name().unwrap_or_default().to_string_lossy())).clicked() {
                                replay = Some(p.clone());
                            }
                        });
                    }
                });
            }
            Tab::Sound => {
                heading(ui, "Sound");
                crate::sound::volumes(ui, &mut audio);
            }
            Tab::Graphics => {
                heading(ui, "Graphics of the 3D view");
                graphics_settings(ui, &mut graphics);
                ui.label(egui::RichText::new("Up to Medium, large battles run smoothly on a laptop with a good graphics chip.").italics());
            }
        }
        if !m.status.is_empty() {
            ui.separator();
            ui.colored_label(egui::Color32::YELLOW, &m.status);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(
                "Controls: left-click/drag select | right-click move, on enemy attack (double-click = run) | right-drag form a line | \
                 WASD/arrows pan, wheel zoom, Q/E rotate (3D), middle-drag | hold Space to see orders | Ctrl+right-click queue an order | B pause | +/- speed | Tab 2D/3D | H halt | R run | T trot, C canter (horses) | F fire at will | G rally | Ctrl+0-9 groups",
            ).small());
        });
    });
    if let Some(a) = start {
        next_view.set(m.view);
        start_battle(&mut commands, &content, a);
        next.set(AppState::Battle);
    }
    if let Some(p) = replay {
        match start_replay(&mut commands, &p) {
            Ok(()) => {
                next_view.set(m.view);
                next.set(AppState::Battle);
            }
            Err(e) => m.status = format!("Could not load replay: {e}"),
        }
    }
}

fn custom_tab(ui: &mut egui::Ui, m: &mut MenuState, content: &Content, start: &mut Option<StartArgs>) {
    let defs = &content.defs;
    ui.columns(3, |cols| {
        // --- Column 1: battlefield
        let ui = &mut cols[0];
        heading(ui, "Battlefield");
        let names: Vec<String> = content.maps.iter().map(|(_, md)| md.name.clone()).collect();
        let combo = egui::ComboBox::from_label("Map").selected_text(names.get(m.map).cloned().unwrap_or_default()).show_ui(ui, |ui| {
            for (i, n) in names.iter().enumerate() {
                ui.tselectable_value(&mut m.map, i, n);
            }
        });
        track(&combo.response, "Map");
        let siege = content.maps.get(m.map).is_some_and(|(_, md)| md.castle.is_some());
        if let Some((_, md)) = content.maps.get(m.map) {
            ui.label(egui::RichText::new(&md.description).italics());
            ui.label(format!("{:.0} m x {:.0} m", md.width, md.depth));
        }
        ui.add_space(6.0);
        let own = content.maps.get(m.map).map_or(Season::default(), |(_, md)| md.season);
        let named = m.season.map_or(format!("As the map ({})", own.label()), |s| s.label().into());
        let combo = egui::ComboBox::from_label("Season").selected_text(named).show_ui(ui, |ui| {
            ui.tselectable_value(&mut m.season, None, "As the map").on_hover_text("Seasons only change how the battlefield looks.");
            for s in Season::ALL {
                ui.tselectable_value(&mut m.season, Some(s), s.label());
            }
        });
        track(&combo.response, "Season");
        let season = m.season.unwrap_or(own);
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
        ui.horizontal(|ui| {
            ui.label("Your army:");
            ui.tselectable_value(&mut m.attacker, 0, "Attacks");
            ui.tselectable_value(&mut m.attacker, 1, "Defends");
        });
        let minutes = TIME_LIMIT_S / 60.0;
        ui.label(egui::RichText::new(if siege && m.attacker == 0 {
            format!("Take the castle within {minutes:.0} minutes: rout the garrison, or hold its highest storey for {:.0} minutes. Bring guns or mangonels to break the walls; men on foot can also climb them.", HOLD_S / 60.0)
        } else if siege {
            format!("Hold the castle for {minutes:.0} minutes. Your men start on its walls; those who stand behind a parapet are hard to hit.")
        } else if m.attacker == 0 {
            format!("Destroy 80% of the enemy within {minutes:.0} minutes, or they hold the field.")
        } else {
            format!("Keep more than 20% of your army in the fight for {minutes:.0} minutes.")
        }).italics());
        ui.add_space(6.0);
        heading(ui, "Opponent");
        ui.horizontal(|ui| {
            for d in [Difficulty::Easy, Difficulty::Normal, Difficulty::Hard] {
                ui.tselectable_value(&mut m.difficulty, d, d.label());
            }
        });
        let combo = egui::ComboBox::from_label("Enemy army style").selected_text(m.ai_style.label()).show_ui(ui, |ui| {
            for s in [ArmyStyle::Balanced, ArmyStyle::Missile, ArmyStyle::Shock] {
                ui.tselectable_value(&mut m.ai_style, s, s.label());
            }
        });
        track(&combo.response, "Enemy army style");
        let named = m.general.map_or("Random", Personality::label);
        let combo = egui::ComboBox::from_label("Enemy general").selected_text(named).show_ui(ui, |ui| {
            ui.tselectable_value(&mut m.general, None, "Random").on_hover_text("Decided by the seed.");
            for p in Personality::ALL {
                ui.tselectable_value(&mut m.general, Some(p), p.label()).on_hover_text(p.description());
            }
        });
        track(&combo.response, "Enemy general");
        ui.tcheckbox(&mut m.fog, "Fog of war (line of sight)");
        ui.tcheckbox(&mut m.spectate, "Spectate (AI commands both armies)");
        ui.horizontal(|ui| {
            ui.label("View:");
            ui.tselectable_value(&mut m.view, ViewMode::TwoD, "2D map");
            ui.tselectable_value(&mut m.view, ViewMode::ThreeD, "3D");
        });
        ui.horizontal(|ui| {
            ui.label("Seed");
            track(&ui.add(egui::DragValue::new(&mut m.seed)), "Seed");
        });

        // --- Column 2: recruit
        let ui = &mut cols[1];
        heading(ui, "Recruit units");
        ui.add(egui::Slider::new(&mut m.budget, 3000..=25000).step_by(500.0).text("budget (koku)"));
        let field = &content.maps[m.map.min(content.maps.len() - 1)].1;
        let limits = |side: u8| army_limits(field, m.budget, m.attacker == side);
        let ((budget, most), (enemy_budget, _)) = (limits(0), limits(1));
        let more = if siege { STORMERS_MORE } else { ATTACKER_MORE };
        ui.label(format!("You: {budget}, enemy: {enemy_budget}. The attacker gets {more}% more."));
        egui::ScrollArea::vertical().id_salt("recruit").max_height(480.0).show(ui, |ui| {
            for d in defs.defs.iter().filter(|d| d.class != UnitClass::General) {
                ui.horizontal(|ui| {
                    if ui.tbutton_named("+", &format!("+ {}", d.name)).clicked() && m.units.len() + 1 < most {
                        m.units.push(d.id.clone());
                    }
                    ui.label(egui::RichText::new(format!("{} ({})", d.name, d.cost)).strong())
                        .on_hover_text(format!(
                            "{}\n\n{} soldiers | attack {:.0} defence {:.0} armour {:.0}\ncharge {:.0} vs cavalry +{:.0} | morale {:.0} | speed {:.1}/{:.1} m/s{}",
                            d.description, d.soldiers, d.melee_attack, d.melee_defence, d.armour, d.charge_bonus, d.bonus_vs_cavalry,
                            d.morale, d.walk_speed, d.run_speed,
                            d.missile.as_ref().map(|mm| (mm.range, mm.reload, mm.ammo)).or(d.engine.as_ref().map(|e| (e.range, e.reload, e.ammo)))
                                .map(|(range, reload, ammo)| format!("\nrange {range:.0} m, reload {reload:.0} s, ammo {ammo}")).unwrap_or_default()
                                + &d.traits().iter().map(|t| format!("\n{t}")).collect::<String>()
                        ));
                });
            }
        });

        // --- Column 3: army
        let ui = &mut cols[2];
        heading(ui, "Your army");
        let mut all = vec!["hatamoto".to_string()];
        all.extend(m.units.iter().cloned());
        let cost = army_cost(defs, &all);
        let over = cost > budget || all.len() > most;
        ui.label(egui::RichText::new(format!("Cost {cost} / {budget} | units {} / {}", all.len(), most)).color(if over { egui::Color32::RED } else { egui::Color32::LIGHT_GREEN }));
        ui.label("General's Hatamoto (always present)");
        let mut remove = None;
        egui::ScrollArea::vertical().id_salt("army").max_height(380.0).show(ui, |ui| {
            for (i, id) in m.units.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui.small_button("x").clicked() {
                        remove = Some(i);
                    }
                    ui.label(defs.get(id).map(|d| d.name.as_str()).unwrap_or(id));
                });
            }
        });
        if let Some(i) = remove {
            m.units.remove(i);
        }
        ui.horizontal(|ui| {
            if ui.tbutton("Random army").clicked() {
                let mut rng = ChaCha8Rng::seed_from_u64(m.seed.wrapping_mul(7919) + m.units.len() as u64);
                let mut v = if siege {
                    compose_siege_army(defs, budget, m.attacker == 0, &mut rng, most)
                } else {
                    compose_army(defs, budget, ArmyStyle::Balanced, &mut rng, most)
                };
                v.retain(|u| u != "hatamoto");
                m.units = v;
                m.seed += 1;
            }
            if ui.tbutton("Clear").clicked() {
                m.units.clear();
            }
        });
        ui.horizontal(|ui| {
            if ui.tbutton("Save setup").clicked() {
                let s = SavedSetup { map: m.map, units: m.units.clone(), budget: m.budget };
                let path = saves_dir("saves").join("custom_setup.ron");
                m.status = match std::fs::write(&path, ron::to_string(&s).unwrap_or_default()) {
                    Ok(()) => format!("Saved to {}", path.display()),
                    Err(e) => e.to_string(),
                };
            }
            if ui.tbutton("Load setup").clicked() {
                let path = saves_dir("saves").join("custom_setup.ron");
                match std::fs::read_to_string(&path).map_err(|e| e.to_string()).and_then(|t| ron::from_str::<SavedSetup>(&t).map_err(|e| e.to_string())) {
                    Ok(s) => {
                        m.map = s.map.min(content.maps.len().saturating_sub(1));
                        m.units = s.units;
                        m.budget = s.budget;
                        m.status = "Setup loaded".into();
                    }
                    Err(e) => m.status = format!("Load failed: {e}"),
                }
            }
        });
        ui.add_space(12.0);
        let label = title(ui, "FIGHT!", 26.0).color(egui::Color32::WHITE);
        let fight = ui
            .vertical_centered_justified(|ui| ui.add_enabled(!over && !m.units.is_empty(), egui::Button::new(label).fill(VERMILION.gamma_multiply(0.8))))
            .inner;
        track(&fight, "FIGHT!");
        if fight.clicked() {
            let mut rng = ChaCha8Rng::seed_from_u64(m.seed ^ 0xBEEF);
            let (enemy_budget, most) = army_limits(field, m.budget, m.attacker == 1);
            let enemy = if siege {
                compose_siege_army(defs, enemy_budget, m.attacker == 1, &mut rng, most)
            } else {
                compose_army(defs, enemy_budget, m.ai_style, &mut rng, most)
            };
            let mut map = field.for_attacker(m.attacker);
            map.season = m.season.unwrap_or(map.season);
            *start = Some(StartArgs {
                setup: BattleSetup {
                    map,
                    armies: [
                        ArmySetup { name: "Your army".into(), color: [0.75, 0.12, 0.1], units: m.units.clone(), no_general: false },
                        ArmySetup { name: format!("Enemy ({})", m.ai_style.label()), color: [0.12, 0.25, 0.75], units: enemy, no_general: false },
                    ],
                    seed: m.seed,
                    weather: m.weather,
                    time_of_day: m.time,
                    time_limit_s: TIME_LIMIT_S,
                    attacker: Some(m.attacker),
                },
                title: content.maps[m.map].1.name.clone(),
                difficulty: m.difficulty,
                generals: [None, m.general],
                tutorial: false,
                fog: m.fog,
                spectate: m.spectate,
            });
        }
    });
}

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedSetup {
    map: usize,
    units: Vec<String>,
    budget: u32,
}

/// The replay saved from the current results screen.
#[derive(Resource, Default)]
struct SavedReplay(Option<PathBuf>);

fn results_ui(
    mut contexts: EguiContexts,
    session: Res<BattleSession>,
    mut saved: ResMut<SavedReplay>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let Some(r) = session.battle.result.clone() else {
        next.set(AppState::Menu);
        return;
    };
    let player = session.player;
    let mut watch = None;
    egui::CentralPanel::default().show(&mut crate::root_ui(ctx), |ui| {
        ui.vertical_centered(|ui| {
            outcome(ui, r.winner, player);
            ui.label(egui::RichText::new(&session.title).size(18.0));
            ui.tlabel(format!("{} - battle lasted {}:{:02}", r.reason, (r.duration_s / 60.0) as u32, (r.duration_s % 60.0) as u32));
        });
        ui.separator();
        ui.columns(2, |cols| {
            for side in 0..2usize {
                let ui = &mut cols[side];
                let name = &session.battle.setup.armies[side].name;
                heading(ui, name);
                ui.label(format!(
                    "Fielded {} | killed {} | fled the field {} | remaining {}",
                    r.initial[side],
                    r.dead[side],
                    r.escaped[side],
                    r.initial[side] - r.dead[side] - r.escaped[side]
                ));
                egui::Grid::new(format!("units{side}")).striped(true).show(ui, |ui| {
                    ui.strong("Unit");
                    ui.strong("Men");
                    ui.strong("Kills");
                    ui.strong("State");
                    ui.end_row();
                    for u in r.units.iter().filter(|u| u.side as usize == side) {
                        ui.label(&u.name);
                        ui.label(format!("{}/{}", u.alive, u.initial));
                        ui.label(u.kills.to_string());
                        ui.label(if u.alive == 0 { "Destroyed" } else { u.state.label() });
                        ui.end_row();
                    }
                });
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if !session.replay {
                if ui.tbutton(egui::RichText::new("Save replay").size(16.0)).clicked() {
                    if let Ok(path) = save_replay(&session) {
                        saved.0 = Some(path);
                    }
                }
                if let Some(p) = &saved.0 {
                    ui.label(format!("Saved {}", p.display()));
                    if ui.tbutton("Watch replay").clicked() {
                        watch = Some(p.clone());
                    }
                }
            }
            if ui.tbutton(egui::RichText::new("Back to menu").size(16.0)).clicked() {
                next.set(AppState::Menu);
            }
        });
    });
    if let Some(p) = watch {
        if start_replay(&mut commands, &p).is_ok() {
            next.set(AppState::Battle);
        }
    }
}
