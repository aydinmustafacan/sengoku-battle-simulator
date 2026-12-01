//! Main menu: custom battles, historical scenarios, tutorial and replays;
//! plus the results screen.
use game_core::camera::MapTexture;
use game_core::state::*;
use ai::{army_cost, compose_army, AiCommander, AiConfig, ArmyStyle, Difficulty};
use bevy::prelude::*;
use crate::uitarget::{track, UiExt};
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use rand::SeedableRng;
use rand_chacha::ChaCha8Rng;
use sim_core::replay::Replay;
use sim_core::*;
use std::path::PathBuf;

pub struct MenuPlugin;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Custom,
    Historical,
    Replays,
}

#[derive(Resource)]
pub struct MenuState {
    tab: Tab,
    map: usize,
    weather: Weather,
    time: TimeOfDay,
    difficulty: Difficulty,
    budget: u32,
    ai_style: ArmyStyle,
    units: Vec<String>,
    view: ViewMode,
    seed: u64,
    replays: Vec<PathBuf>,
    status: String,
    fog: bool,
    spectate: bool,
}

impl Default for MenuState {
    fn default() -> Self {
        MenuState {
            tab: Tab::Custom,
            map: 0,
            weather: Weather::Clear,
            time: TimeOfDay::Day,
            difficulty: Difficulty::Normal,
            budget: 8000,
            ai_style: ArmyStyle::Balanced,
            units: vec![
                "yari_ashigaru", "yari_ashigaru", "yari_ashigaru", "yumi_ashigaru", "yumi_ashigaru", "teppo_ashigaru",
                "katana_samurai", "yari_cavalry", "yari_cavalry",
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
        }
    }
}

impl Plugin for MenuPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<MenuState>()
            .add_systems(OnEnter(AppState::Menu), (refresh_replays, menu_camera))
            .add_systems(EguiPrimaryContextPass, menu_ui.run_if(in_state(AppState::Menu)))
            .add_systems(OnEnter(AppState::Results), menu_camera)
            .add_systems(EguiPrimaryContextPass, results_ui.run_if(in_state(AppState::Results)));
    }
}

fn menu_camera(mut commands: Commands, state: Res<State<AppState>>) {
    commands.spawn((Camera2d, DespawnOnExit(*state.get())));
}

fn refresh_replays(mut m: ResMut<MenuState>) {
    let mut v: Vec<PathBuf> = std::fs::read_dir(saves_dir("replays"))
        .map(|rd| rd.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|e| e == "ron")).collect())
        .unwrap_or_default();
    v.sort();
    v.reverse();
    m.replays = v;
}

pub struct StartArgs {
    pub setup: BattleSetup,
    pub title: String,
    pub difficulty: Difficulty,
    pub tutorial: bool,
    pub fog: bool,
    pub spectate: bool,
}

pub fn start_battle(commands: &mut Commands, content: &Content, a: StartArgs) {
    let seed = a.setup.seed;
    let mut battle = Battle::new(a.setup, content.defs.clone());
    let mut ai = AiCommander::new(1, AiConfig { difficulty: a.difficulty, cheat_vision: false }, seed);
    ai.deploy(&mut battle);
    let mut br = BattleRes::new(battle, ai, content.units_ron.clone(), a.title, a.difficulty);
    br.tutorial = a.tutorial;
    if a.spectate {
        let mut pai = AiCommander::new(0, AiConfig { difficulty: a.difficulty, cheat_vision: false }, seed + 17);
        pai.deploy(&mut br.battle);
        br.player_ai = Some(pai);
    }
    br.fog_of_war = a.fog;
    br.push_log("Deploy your army, then press Start Battle".into(), true);
    commands.insert_resource(br);
}

fn start_replay(commands: &mut Commands, path: &PathBuf) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let r = Replay::from_ron(&text)?;
    let defs = DefLibrary::from_ron(&r.units_ron)?;
    let mut battle = Battle::new(r.setup.clone(), defs);
    let mut cursor = 0;
    while cursor < r.log.len() && battle.phase == Phase::Deployment {
        let c = &r.log[cursor];
        let _ = battle.issue(c.side, c.cmd.clone());
        cursor += 1;
    }
    let ai = AiCommander::new(1, AiConfig::default(), 0);
    let title = format!("Replay: {}", path.file_stem().unwrap_or_default().to_string_lossy());
    let mut br = BattleRes::new(battle, ai, r.units_ron.clone(), title, Difficulty::Normal);
    br.playback = Playback::Replay { log: r.log.clone(), cursor, final_tick: r.final_tick };
    br.fog_of_war = false;
    commands.insert_resource(br);
    Ok(())
}

fn heading(ui: &mut egui::Ui, t: &str) {
    ui.label(egui::RichText::new(t).size(18.0).strong().color(egui::Color32::from_rgb(230, 200, 140)));
}

#[allow(clippy::too_many_arguments)]
fn menu_ui(
    mut contexts: EguiContexts,
    mut commands: Commands,
    mut m: ResMut<MenuState>,
    content: Res<Content>,
    mut next: ResMut<NextState<AppState>>,
    mut next_view: ResMut<NextState<ViewMode>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let mut start: Option<StartArgs> = None;
    let mut replay: Option<PathBuf> = None;
    egui::CentralPanel::default().show(&mut crate::ui::root_ui(ctx), |ui| {
        ui.vertical_centered(|ui| {
            ui.add_space(10.0);
            ui.label(egui::RichText::new("SENGOKU BATTLE SIMULATOR").size(34.0).strong().color(egui::Color32::from_rgb(220, 60, 40)));
            ui.label(egui::RichText::new("Real-time tactical battles of the Warring States period").italics());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - 420.0).max(0.0) * 0.5);
                ui.tselectable_value(&mut m.tab, Tab::Custom, egui::RichText::new("Custom Battle").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Historical, egui::RichText::new("Historical & Tutorial").size(16.0));
                ui.tselectable_value(&mut m.tab, Tab::Replays, egui::RichText::new("Replays").size(16.0));
            });
        });
        ui.separator();
        match m.tab {
            Tab::Custom => custom_tab(ui, &mut m, &content, &mut start),
            Tab::Historical => {
                heading(ui, "Scenarios");
                for (_, sc) in &content.scenarios {
                    ui.group(|ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&sc.name).size(16.0).strong());
                                ui.label(&sc.description);
                                ui.label(format!(
                                    "{} | {} | your army: {} units vs {} units",
                                    sc.weather.label(),
                                    sc.time_of_day.label(),
                                    sc.armies[0].units.len() + 1,
                                    sc.armies[1].units.len() + 1
                                ));
                            });
                            if ui.tbutton_named(egui::RichText::new("Play").size(16.0), &format!("Play {}", sc.name)).clicked() {
                                if let Some(map) = content.map(&sc.map) {
                                    start = Some(StartArgs {
                                        setup: BattleSetup {
                                            map: map.clone(),
                                            armies: sc.armies.clone(),
                                            seed: m.seed,
                                            weather: sc.weather,
                                            time_of_day: sc.time_of_day,
                                            time_limit_s: sc.time_limit_s,
                                        },
                                        title: sc.name.clone(),
                                        difficulty: m.difficulty,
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
        }
        if !m.status.is_empty() {
            ui.separator();
            ui.colored_label(egui::Color32::YELLOW, &m.status);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
            ui.label(egui::RichText::new(
                "Controls: left-click/drag select | right-click move, on enemy attack (double-click = run) | right-drag form a line | \
                 WASD/arrows pan, wheel zoom, Q/E rotate (3D), middle-drag | Space pause | +/- speed | Tab 2D/3D | H halt | R run | F fire at will | G rally | Ctrl+0-9 groups",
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

pub fn quick_setup(content: &Content, map_stem: Option<&str>, seed: u64, budget: u32) -> BattleSetup {
    let m = MenuState::default();
    let mut rng = ChaCha8Rng::seed_from_u64(seed ^ 0xBEEF);
    let enemy = compose_army(&content.defs, budget, ArmyStyle::Balanced, &mut rng, 40);
    let mut rng2 = ChaCha8Rng::seed_from_u64(seed ^ 0xF00D);
    let mut mine = compose_army(&content.defs, budget, ArmyStyle::Balanced, &mut rng2, 40);
    mine.retain(|u| u != "hatamoto");
    let _ = m;
    let map = map_stem.and_then(|s| content.map(s)).cloned().unwrap_or_else(|| content.maps[0].1.clone());
    BattleSetup {
        map,
        armies: [
            ArmySetup { name: "Your army".into(), color: [0.75, 0.12, 0.1], units: mine, no_general: false },
            ArmySetup { name: "Enemy".into(), color: [0.12, 0.25, 0.75], units: enemy, no_general: false },
        ],
        seed,
        weather: Weather::Clear,
        time_of_day: TimeOfDay::Day,
        time_limit_s: 2400.0,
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
        if let Some((_, md)) = content.maps.get(m.map) {
            ui.label(egui::RichText::new(&md.description).italics());
            ui.label(format!("{:.0} m x {:.0} m", md.width, md.depth));
        }
        ui.add_space(6.0);
        let combo = egui::ComboBox::from_label("Weather").selected_text(m.weather.label()).show_ui(ui, |ui| {
            for w in [Weather::Clear, Weather::Rain, Weather::Fog] {
                ui.tselectable_value(&mut m.weather, w, w.label());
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
        egui::ScrollArea::vertical().id_salt("recruit").max_height(480.0).show(ui, |ui| {
            for d in defs.defs.iter().filter(|d| d.class != UnitClass::General) {
                ui.horizontal(|ui| {
                    if ui.tbutton_named("+", &format!("+ {}", d.name)).clicked() && m.units.len() < 19 {
                        m.units.push(d.id.clone());
                    }
                    ui.label(egui::RichText::new(format!("{} ({})", d.name, d.cost)).strong())
                        .on_hover_text(format!(
                            "{}\n\n{} soldiers | attack {:.0} defence {:.0} armour {:.0}\ncharge {:.0} vs cavalry +{:.0} | morale {:.0} | speed {:.1}/{:.1} m/s{}",
                            d.description, d.soldiers, d.melee_attack, d.melee_defence, d.armour, d.charge_bonus, d.bonus_vs_cavalry,
                            d.morale, d.walk_speed, d.run_speed,
                            d.missile.as_ref().map(|mm| format!("\nrange {:.0} m, reload {:.0} s, ammo {}", mm.range, mm.reload, mm.ammo)).unwrap_or_default()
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
        let over = cost > m.budget;
        ui.label(egui::RichText::new(format!("Cost {cost} / {}", m.budget)).color(if over { egui::Color32::RED } else { egui::Color32::LIGHT_GREEN }));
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
                let mut v = compose_army(defs, m.budget, ArmyStyle::Balanced, &mut rng, 20);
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
        let fight = ui.add_enabled(!over && !m.units.is_empty(), egui::Button::new(egui::RichText::new("  FIGHT!  ").size(22.0).strong()));
        track(&fight, "FIGHT!");
        if fight.clicked() {
            let mut rng = ChaCha8Rng::seed_from_u64(m.seed ^ 0xBEEF);
            let enemy = compose_army(defs, m.budget, m.ai_style, &mut rng, 20);
            let map = content.maps[m.map].1.clone();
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
                    time_limit_s: 40.0 * 60.0,
                },
                title: content.maps[m.map].1.name.clone(),
                difficulty: m.difficulty,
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


fn results_ui(
    mut contexts: EguiContexts,
    mut br: ResMut<BattleRes>,
    mut next: ResMut<NextState<AppState>>,
    mut commands: Commands,
    _map: Option<Res<MapTexture>>,
) {
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let Some(r) = br.battle.result.clone() else {
        next.set(AppState::Menu);
        return;
    };
    let player = br.player;
    let mut watch = None;
    egui::CentralPanel::default().show(&mut crate::ui::root_ui(ctx), |ui| {
        ui.vertical_centered(|ui| {
            let (title, col) = match r.winner {
                Some(w) if w == player => ("VICTORY", egui::Color32::from_rgb(120, 220, 120)),
                Some(_) => ("DEFEAT", egui::Color32::from_rgb(230, 80, 60)),
                None => ("DRAW", egui::Color32::LIGHT_GRAY),
            };
            ui.label(egui::RichText::new(title).size(40.0).strong().color(col));
            ui.label(egui::RichText::new(&br.title).size(18.0));
            ui.label(format!("{} - battle lasted {}:{:02}", r.reason, (r.duration_s / 60.0) as u32, (r.duration_s % 60.0) as u32));
        });
        ui.separator();
        ui.columns(2, |cols| {
            for side in 0..2usize {
                let ui = &mut cols[side];
                let name = &br.battle.setup.armies[side].name;
                heading(ui, name);
                ui.label(format!(
                    "Fielded {} | killed {} | fled the field {} | remaining {}",
                    r.initial[side], r.dead[side], r.escaped[side],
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
            if !br.is_replay() {
                if ui.tbutton(egui::RichText::new("Save replay").size(16.0)).clicked() {
                    let replay = Replay::from_battle(&br.battle, &br.units_ron);
                    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
                    let path = saves_dir("replays").join(format!("battle_{stamp}.ron"));
                    if std::fs::write(&path, replay.to_ron()).is_ok() {
                        br.saved_replay = Some(path);
                    }
                }
                if let Some(p) = &br.saved_replay {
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
