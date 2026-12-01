//! In-battle HUD (egui): top bar, unit cards, unit details with the morale
//! breakdown, minimap, battle log, AI debug and pause menu.
use game_core::input::DragState;
use game_core::camera::{Cam2d, MapTexture};
use game_core::camera::CamRig;
use game_core::state::*;
use bevy::prelude::*;
use crate::uitarget::{track, UiExt};
use bevy_egui::{egui, EguiContexts, EguiPrimaryContextPass};
use sim_core::fatigue_combat;
use sim_core::*;
use sim_core::Command;

pub struct UiPlugin;

#[derive(Resource, Default)]
struct HudState {
    pause_menu: bool,
    confirm_retreat: bool,
}

impl Plugin for UiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudState>()
            .add_systems(Update, escape_menu.before(game_core::bridge::SimSet).run_if(in_state(AppState::Battle)))
            .add_systems(EguiPrimaryContextPass, hud.run_if(in_state(AppState::Battle)));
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

fn order_label(b: &Battle, u: &Unit) -> String {
    if u.is_routing() {
        return "Fleeing".into();
    }
    if u.in_melee {
        return "Fighting in melee".into();
    }
    match &u.order {
        Order::Idle => if u.missile_target.is_some() { "Shooting".into() } else if u.braced { "Holding (braced)".into() } else { "Holding".into() },
        Order::Move { run, .. } => if *run { "Running".into() } else { "Marching".into() },
        Order::Attack { target, run } => format!("{} {}", if *run { "Charging" } else { "Attacking" }, b.units[*target as usize].name),
        Order::Flee => "Fleeing".into(),
    }
}

fn escape_menu(keys: Res<ButtonInput<KeyCode>>, mut hs: ResMut<HudState>, mut br: ResMut<BattleRes>) {
    if keys.just_pressed(KeyCode::Escape) {
        hs.pause_menu = !hs.pause_menu;
        br.paused = hs.pause_menu;
    }
}

#[allow(clippy::too_many_arguments)]
fn hud(
    mut contexts: EguiContexts,
    mut br: ResMut<BattleRes>,
    mut hs: ResMut<HudState>,
    drag: Res<DragState>,
    map: Option<Res<MapTexture>>,
    mode: Res<State<ViewMode>>,
    mut next_mode: ResMut<NextState<ViewMode>>,
    mut next_app: ResMut<NextState<AppState>>,
    mut cam2: ResMut<Cam2d>,
    mut rig: ResMut<CamRig>,
    diags: Res<bevy::diagnostic::DiagnosticsStore>,
) {
    let map_tex = map.map(|m| contexts.add_image(bevy_egui::EguiTextureHandle::Weak(m.0.id())));
    let Ok(ctx) = contexts.ctx_mut() else { return };
    let mut root = root_ui(ctx);
    let player = br.player;
    let phase = br.battle.phase;

    // ---------------- top bar
    egui::Panel::top("top").show(&mut root, |ui| {
        ui.horizontal(|ui| {
            let t = br.battle.time_s();
            ui.label(egui::RichText::new(&br.title).strong().size(16.0));
            ui.separator();
            ui.label(egui::RichText::new(format!("{:02}:{:02}", (t / 60.0) as u32, (t % 60.0) as u32)).monospace().size(16.0));
            ui.separator();
            if phase == Phase::Deployment {
                ui.label(egui::RichText::new("DEPLOYMENT").color(egui::Color32::YELLOW).strong());
                if !br.is_replay() && ui.tbutton(egui::RichText::new("Start Battle").strong()).clicked() {
                    br.issue(Command::StartBattle);
                }
            } else {
                if ui.tselectable(br.paused, "Pause").clicked() {
                    br.paused = !br.paused;
                }
                for s in [0.5f32, 1.0, 2.0, 4.0] {
                    if ui.tselectable(!br.paused && (br.speed - s).abs() < 0.01, format!("x{s}")).clicked() {
                        br.speed = s;
                        br.paused = false;
                    }
                }
            }
            ui.separator();
            ui.label(format!("{} / {}", br.battle.setup.weather.label(), br.battle.setup.time_of_day.label()));
            ui.separator();
            // Balance of power (only what the player can see of the enemy).
            let mine = br.battle.side_strength(player);
            let theirs: f32 = br
                .battle
                .units
                .iter()
                .filter(|u| u.side != player && u.is_active() && br.unit_visible(u.id))
                .map(|u| u.alive as f32 * br.battle.defs.defs[u.def].power())
                .sum();
            let frac = if mine + theirs > 0.0 { mine / (mine + theirs) } else { 0.5 };
            ui.label("Balance");
            ui.add(egui::ProgressBar::new(frac).desired_width(160.0).fill(c32(br.side_color(player))));
            ui.separator();
            let label = match mode.get() { ViewMode::TwoD => "Switch to 3D (Tab)", ViewMode::ThreeD => "Switch to 2D (Tab)" };
            if ui.tbutton(label).clicked() {
                next_mode.set(match mode.get() { ViewMode::TwoD => ViewMode::ThreeD, ViewMode::ThreeD => ViewMode::TwoD });
            }
            if br.is_replay() {
                ui.tcheckbox(&mut br.fog_of_war, "Fog of war");
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some(fps) = diags.get(&bevy::diagnostic::FrameTimeDiagnosticsPlugin::FPS).and_then(|d| d.smoothed()) {
                    ui.label(egui::RichText::new(format!("{fps:.0} fps")).small().weak());
                }
                if ui.tbutton("Menu (Esc)").clicked() {
                    hs.pause_menu = true;
                    br.paused = true;
                }
                if !br.is_replay() && phase == Phase::Battle && ui.tbutton("Retreat").clicked() {
                    hs.confirm_retreat = true;
                }
            });
        });
    });

    // ---------------- unit cards
    egui::Panel::bottom("cards").show(&mut root, |ui| {
        egui::ScrollArea::horizontal().show(ui, |ui| {
            ui.horizontal(|ui| {
                let ids: Vec<UnitId> = br.battle.units.iter().filter(|u| u.side == player).map(|u| u.id).collect();
                for id in ids {
                    let u = &br.battle.units[id as usize];
                    let def = &br.battle.defs.defs[u.def];
                    let selected = br.selection.contains(&id);
                    let frame = egui::Frame::group(ui.style())
                        .fill(if selected { egui::Color32::from_rgb(70, 60, 30) } else { egui::Color32::from_rgb(30, 30, 34) })
                        .stroke(egui::Stroke::new(if selected { 2.0 } else { 1.0 }, if u.alive == 0 { egui::Color32::DARK_GRAY } else { c32(morale_color(u.morale_state)) }));
                    let resp = frame
                        .show(ui, |ui| {
                            ui.set_width(118.0);
                            ui.vertical(|ui| {
                                ui.label(egui::RichText::new(&u.name).small().strong());
                                ui.label(egui::RichText::new(format!("{} {}/{}", class_abbrev(def.class), u.alive, u.initial)).small());
                                let morale_f = (u.morale / 60.0).clamp(0.0, 1.0);
                                ui.add(egui::ProgressBar::new(morale_f).desired_width(110.0).desired_height(6.0).fill(c32(morale_color(u.morale_state))));
                                let mut extra = fatigue_label(u.fatigue).to_string();
                                if def.missile.is_some() {
                                    let total = (def.missile.as_ref().unwrap().ammo * u.initial).max(1);
                                    extra += &format!(" | ammo {:.0}%", br.battle.unit_ammo(id as usize) as f32 / total as f32 * 100.0);
                                }
                                ui.label(egui::RichText::new(if u.alive == 0 { "Destroyed".to_string() } else { format!("{} | {extra}", u.morale_state.label()) }).small());
                            });
                        })
                        .response
                        .interact(egui::Sense::click());
                    track(&resp, &u.name);
                    if resp.clicked() && u.alive > 0 {
                        if ui.input(|i| i.modifiers.shift) {
                            if let Some(i) = br.selection.iter().position(|&x| x == id) {
                                br.selection.remove(i);
                            } else {
                                br.selection.push(id);
                            }
                        } else {
                            br.selection = vec![id];
                        }
                    }
                    if resp.double_clicked() {
                        let c = br.battle.units[id as usize].centroid;
                        cam2.center = c;
                        rig.focus = c;
                    }
                }
            });
        });
    });

    // ---------------- selected unit details
    if let Some(&id) = br.selection.first() {
        let u = br.battle.units[id as usize].clone();
        let def = br.battle.defs.defs[u.def].clone();
        egui::Window::new(format!("{}  ", u.name))
            .id(egui::Id::new("details"))
            .anchor(egui::Align2::LEFT_BOTTOM, [8.0, -8.0])
            .resizable(false)
            .collapsible(true)
            .default_width(270.0)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new(format!("{} - {}", def.class.label(), order_label(&br.battle, &u))).italics());
                ui.label(format!("Soldiers {}/{}   kills {}", u.alive, u.initial, u.kills));
                ui.label(format!("Fatigue: {} ({:.0}%)   combat x{:.2}", fatigue_label(u.fatigue), u.fatigue * 100.0, fatigue_combat(u.fatigue)));
                if let Some(m) = &def.missile {
                    ui.label(format!("Ammo {}   range {:.0} m   fire at will: {}", br.battle.unit_ammo(id as usize), m.range, if u.fire_at_will { "on" } else { "off" }));
                }
                ui.label(format!("Attack {:.0}  Defence {:.0}  Armour {:.0}  Charge {:.0}", def.melee_attack, def.melee_defence, def.armour, def.charge_bonus));
                ui.label(format!("Terrain: {}  height {:.0} m", br.battle.terrain.kind_at(u.centroid).label(), br.battle.terrain.height_at(u.centroid)));
                ui.separator();
                ui.label(egui::RichText::new(format!("Morale: {} ({:.0})", u.morale_state.label(), u.morale)).color(c32(morale_color(u.morale_state))).strong());
                for (why, v) in &u.morale_breakdown {
                    let col = if *v >= 0.0 { egui::Color32::LIGHT_GREEN } else { egui::Color32::from_rgb(255, 140, 120) };
                    ui.label(egui::RichText::new(format!("{v:+5.0}  {why}")).monospace().small().color(col));
                }
                if !br.is_replay() && u.side == player && u.is_active() {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        let sel = br.selection.clone();
                        if ui.tbutton("Halt (H)").clicked() {
                            for &s in &sel { br.issue(Command::Halt { unit: s }); }
                        }
                        if ui.tbutton(if u.run { "Walk (R)" } else { "Run (R)" }).clicked() {
                            for &s in &sel { br.issue(Command::SetRun { unit: s, run: !u.run }); }
                        }
                        if def.missile.is_some() && ui.tbutton(if u.fire_at_will { "Hold fire (F)" } else { "Fire at will (F)" }).clicked() {
                            for &s in &sel { br.issue(Command::FireAtWill { unit: s, on: !u.fire_at_will }); }
                        }
                        if u.is_general {
                            let ready = u.rally_cooldown <= 0.0;
                            let rally = ui.add_enabled(ready, egui::Button::new(if ready { "Rally! (G)".to_string() } else { format!("Rally ({:.0}s)", u.rally_cooldown) }));
                            track(&rally, "Rally");
                            if rally.clicked() {
                                br.issue(Command::Rally { unit: id });
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        ui.label("Frontage:");
                        let mut change = 0i32;
                        if ui.tbutton("narrower").clicked() { change = -1; }
                        if ui.tbutton("wider").clicked() { change = 1; }
                        if change != 0 {
                            let files = ((u.files as i32) + change * (u.files as i32 / 5).max(2)).clamp(1, u.alive as i32) as u32;
                            br.issue(Command::Move { unit: id, dest: u.anchor, facing: Some(u.facing), files: Some(files), run: false });
                        }
                    });
                }
            });
    }

    // ---------------- minimap
    if let Some(tex) = map_tex {
        let t = &br.battle.terrain;
        let size = 210.0;
        let aspect = t.depth() / t.width();
        egui::Window::new("Map")
            .anchor(egui::Align2::RIGHT_BOTTOM, [-8.0, -8.0])
            .resizable(false)
            .collapsible(true)
            .title_bar(false)
            .show(ctx, |ui| {
                let resp = ui.add(egui::Image::new(egui::load::SizedTexture::new(tex, egui::vec2(size, size * aspect))).sense(egui::Sense::click_and_drag()));
                track(&resp, "Minimap");
                let rect = resp.rect;
                let painter = ui.painter_at(rect);
                let to_screen = |p: Vec2| egui::pos2(rect.min.x + p.x / t.width() * rect.width(), rect.max.y - p.y / t.depth() * rect.height());
                for u in br.battle.units.iter().filter(|u| u.alive > 0 && br.unit_visible(u.id)) {
                    let mut col = c32(br.side_color(u.side));
                    if u.is_routing() {
                        col = egui::Color32::from_gray(200);
                    }
                    let r = if br.selection.contains(&u.id) { 4.0 } else { 2.6 };
                    painter.circle_filled(to_screen(u.centroid), r, col);
                }
                let focus = match mode.get() { ViewMode::TwoD => cam2.center, ViewMode::ThreeD => rig.focus };
                painter.circle_stroke(to_screen(focus), 6.0, egui::Stroke::new(1.5, egui::Color32::WHITE));
                if resp.clicked() || resp.dragged() {
                    if let Some(pos) = resp.interact_pointer_pos() {
                        let p = Vec2::new((pos.x - rect.min.x) / rect.width() * t.width(), (rect.max.y - pos.y) / rect.height() * t.depth());
                        cam2.center = p;
                        rig.focus = p;
                    }
                }
            });
    }

    // ---------------- battle log
    egui::Window::new("Battle log")
        .anchor(egui::Align2::LEFT_TOP, [8.0, 40.0])
        .resizable(false)
        .collapsible(true)
        .default_open(true)
        .default_width(300.0)
        .show(ctx, |ui| {
            for l in br.log.iter().rev().take(7) {
                let col = if l.good { egui::Color32::from_rgb(170, 230, 170) } else { egui::Color32::from_rgb(255, 160, 140) };
                ui.label(egui::RichText::new(format!("[{:02}:{:02}] {}", (l.time / 60.0) as u32, (l.time % 60.0) as u32, l.text)).small().color(col));
            }
        });

    // ---------------- hover tooltip
    if let (Some(h), Some(pos)) = (br.hovered, ctx.pointer_hover_pos()) {
        if drag.box_rect.is_none() {
            let u = &br.battle.units[h as usize];
            let def = &br.battle.defs.defs[u.def];
            egui::Area::new(egui::Id::new("hover"))
                .fixed_pos(pos + egui::vec2(18.0, 10.0))
                .interactable(false)
                .show(ctx, |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        let side = if u.side == player { "" } else { "Enemy " };
                        ui.label(egui::RichText::new(format!("{side}{}", u.name)).strong());
                        ui.label(format!("{} men - {} - {}", u.alive, u.morale_state.label(), fatigue_label(u.fatigue)));
                        ui.label(def.class.label());
                        if u.side != player && !br.selection.is_empty() {
                            ui.label(egui::RichText::new("Right-click to attack, double-click to charge").small().italics());
                        }
                    });
                });
        }
    }

    // ---------------- box selection rectangle
    if let Some((a, b)) = drag.box_rect {
        let painter = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("box")));
        let r = egui::Rect::from_two_pos(egui::pos2(a.x, a.y), egui::pos2(b.x, b.y));
        painter.rect_filled(r, 0.0, egui::Color32::from_rgba_unmultiplied(255, 230, 120, 25));
        painter.rect_stroke(r, 0.0, egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 230, 120)), egui::StrokeKind::Middle);
    }

    // ---------------- deployment hint
    if phase == Phase::Deployment && !br.is_replay() {
        egui::Area::new(egui::Id::new("deployhint")).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.label(egui::RichText::new("Deployment: select units and right-click or right-drag inside the yellow zone to place them. Press Start Battle when ready.").strong());
            });
        });
    }
    if br.paused && phase == Phase::Battle && !hs.pause_menu {
        egui::Area::new(egui::Id::new("paused")).anchor(egui::Align2::CENTER_TOP, [0.0, 44.0]).show(ctx, |ui| {
            ui.label(egui::RichText::new("PAUSED - you can still give orders").size(20.0).strong().color(egui::Color32::YELLOW));
        });
    }
    if drag.run_toggle {
        egui::Area::new(egui::Id::new("runmode")).anchor(egui::Align2::CENTER_TOP, [0.0, 70.0]).show(ctx, |ui| {
            ui.label(egui::RichText::new("RUN MODE (R)").strong().color(egui::Color32::from_rgb(255, 180, 80)));
        });
    }

    // ---------------- AI debug
    if br.show_ai_debug {
        egui::Window::new("AI commander (`)").anchor(egui::Align2::RIGHT_TOP, [-8.0, 40.0]).show(ctx, |ui| {
            ui.label(format!("Difficulty: {}  Plan: {}", br.difficulty.label(), br.ai.plan.label()));
            for t in br.ai.thoughts.iter().rev() {
                ui.label(egui::RichText::new(t).small().monospace());
            }
            ui.tcheckbox(&mut br.fog_of_war, "Fog of war for you");
        });
    }

    // ---------------- dialogs
    if hs.confirm_retreat {
        egui::Window::new("Retreat?").anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.label("Sound the retreat and concede the battle?");
            ui.horizontal(|ui| {
                if ui.tbutton("Retreat").clicked() {
                    let winner = Some(1 - player);
                    let name = br.battle.setup.armies[player as usize].name.clone();
                    br.battle.finish(winner, format!("{name} retreated from the field"));
                    hs.confirm_retreat = false;
                }
                if ui.tbutton("Fight on").clicked() {
                    hs.confirm_retreat = false;
                }
            });
        });
    }
    if hs.pause_menu {
        egui::Window::new("Paused").anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]).collapsible(false).resizable(false).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                if ui.tbutton(egui::RichText::new("Resume").size(18.0)).clicked() {
                    hs.pause_menu = false;
                    br.paused = false;
                }
                if ui.tbutton(egui::RichText::new("Quit to menu").size(18.0)).clicked() {
                    hs.pause_menu = false;
                    br.paused = false;
                    next_app.set(AppState::Menu);
                }
                ui.add_space(6.0);
                ui.label(egui::RichText::new(
                    "Left-click / drag: select   Right-click: move / attack   Right-drag: form line\n\
                     Double right-click or R: run/charge   H: halt   F: fire at will   G: general's rally\n\
                     Ctrl+1-9: set group, 1-9: select group, Ctrl+A: select all\n\
                     WASD/arrows: pan   wheel: zoom   Q/E or middle-drag: rotate (3D)\n\
                     Space: pause   +/-: speed   Tab: 2D/3D   `: AI debug",
                ).small());
            });
        });
    }
}

/// Full-viewport root `Ui` for hosting panels: since egui 0.36 panels are shown
/// inside a `Ui` rather than directly on the `Context`.
pub fn root_ui(ctx: &egui::Context) -> egui::Ui {
    egui::Ui::new(
        ctx.clone(),
        "viewport".into(),
        egui::UiBuilder::new().layer_id(egui::LayerId::background()).max_rect(ctx.viewport_rect()),
    )
}
