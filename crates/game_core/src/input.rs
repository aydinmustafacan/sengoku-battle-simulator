//! Player input shared by both views: selection, orders, hotkeys.
use crate::camera::MainCam;
use crate::state::*;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use sim_core::math::{local_to_world, right_of, safe_norm};
use sim_core::*;
use sim_core::Command;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CursorSet;

#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InputSet;

/// Where the cursor points in sim coordinates (set by the active renderer).
#[derive(Resource, Default)]
pub struct CursorWorld {
    pub pos: Option<Vec2>,
    pub screen: Option<Vec2>,
}

/// A planned placement shown while right-dragging.
#[derive(Clone)]
pub struct Placement {
    pub unit: UnitId,
    pub dest: Vec2,
    pub facing: Vec2,
    pub files: u32,
}

#[derive(Resource, Default)]
pub struct DragState {
    pub left_start: Option<Vec2>,
    pub right_start: Option<(Vec2, Vec2)>,
    pub preview: Vec<Placement>,
    pub box_rect: Option<(Vec2, Vec2)>,
    pub last_right_click: f64,
    pub last_right_pos: Vec2,
    pub line_drag_used: bool,
    pub run_toggle: bool,
}

/// When an input script is running it owns the cursor: the renderers use
/// this position instead of the OS cursor.
#[derive(Resource, Default)]
pub struct ScriptCursor {
    pub active: bool,
    pub pos: Option<Vec2>,
}

impl ScriptCursor {
    pub fn screen(&self, win: &Window) -> Option<Vec2> {
        if self.active { self.pos } else { win.cursor_position() }
    }
}

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CursorWorld>()
            .init_resource::<DragState>()
            .init_resource::<ScriptCursor>()
            .configure_sets(Update, CursorSet.before(InputSet))
            .add_systems(Update, (mouse_orders, hotkeys, update_hover).chain().in_set(InputSet).run_if(in_state(AppState::Battle)));
    }
}

/// Alive soldier of a visible unit nearest to `p`.
pub fn unit_at(br: &BattleRes, p: Vec2) -> Option<UnitId> {
    let mut best: Option<(f32, UnitId)> = None;
    for (i, s) in br.battle.soldiers.iter().enumerate() {
        if !s.alive() {
            continue;
        }
        let d = br.soldier_pos(i).distance_squared(p);
        if d < 6.0 && best.is_none_or(|b| d < b.0) && br.unit_visible(s.unit) {
            best = Some((d, s.unit));
        }
    }
    best.map(|b| b.1)
}

fn update_hover(cursor: Res<CursorWorld>, mut br: ResMut<BattleRes>) {
    br.hovered = cursor.pos.and_then(|p| unit_at(&br, p));
}

/// Units spread along a dragged line: frontage shared by soldier count,
/// facing perpendicular to the line, away from where they stand now.
pub fn line_placements(br: &BattleRes, units: &[UnitId], a: Vec2, b: Vec2) -> Vec<Placement> {
    let b_ = &br.battle;
    let along = safe_norm(b - a, Vec2::X);
    let centre = units.iter().map(|&u| b_.units[u as usize].centroid).sum::<Vec2>() / units.len().max(1) as f32;
    let mid = (a + b) * 0.5;
    let mut fwd = Vec2::new(-along.y, along.x);
    if fwd.dot(mid - centre) < 0.0 && centre.distance(mid) > 5.0 {
        fwd = -fwd;
    }
    // Order units left-to-right relative to the new facing.
    let right = right_of(fwd);
    let mut sorted: Vec<UnitId> = units.to_vec();
    sorted.sort_by(|x, y| {
        let px = b_.units[*x as usize].centroid.dot(right);
        let py = b_.units[*y as usize].centroid.dot(right);
        px.partial_cmp(&py).unwrap()
    });
    let length = a.distance(b);
    let gap = 3.0;
    let total_soldiers: f32 = sorted.iter().map(|&u| b_.units[u as usize].alive.max(1) as f32).sum();
    let usable = (length - gap * (sorted.len().saturating_sub(1)) as f32).max(2.0);
    let start = mid - right * length * 0.5;
    let mut x = 0.0;
    let mut out = Vec::new();
    for u in sorted {
        let unit = &b_.units[u as usize];
        let def = &b_.defs.defs[unit.def];
        let w = usable * unit.alive.max(1) as f32 / total_soldiers;
        let min_files = unit.alive.div_ceil(12).max(1);
        let files = ((w / def.spacing_x).round() as u32).clamp(min_files, unit.alive.max(1));
        let real_w = files as f32 * def.spacing_x;
        let dest = start + right * (x + w * 0.5);
        out.push(Placement { unit: u, dest, facing: fwd, files });
        x += w.max(real_w.min(w * 1.5)) + gap;
    }
    out
}

/// Moves a group keeping its relative layout.
pub fn group_placements(br: &BattleRes, units: &[UnitId], dest: Vec2) -> Vec<Placement> {
    let b = &br.battle;
    if units.is_empty() {
        return vec![];
    }
    let centre = units.iter().map(|&u| b.units[u as usize].anchor).sum::<Vec2>() / units.len() as f32;
    let facing = if units.len() == 1 {
        safe_norm(dest - b.units[units[0] as usize].centroid, b.units[units[0] as usize].facing)
    } else {
        safe_norm(dest - centre, b.units[units[0] as usize].facing)
    };
    // Rotate the group's layout to the new facing.
    let old_f = b.units[units[0] as usize].facing;
    units
        .iter()
        .map(|&u| {
            let unit = &b.units[u as usize];
            let off = unit.anchor - centre;
            let local = sim_core::math::world_to_local(off, old_f);
            let d = dest + local_to_world(local, facing);
            Placement { unit: u, dest: d, facing, files: unit.files }
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
fn mouse_orders(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    cursor: Res<CursorWorld>,
    egui: Res<EguiWantsInput>,
    mode: Res<State<ViewMode>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    mut drag: ResMut<DragState>,
    mut br: ResMut<BattleRes>,
) {
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    let over_ui = egui.wants_any_pointer_input();
    let (Some(world), Some(screen)) = (cursor.pos, cursor.screen) else {
        if mouse.just_released(MouseButton::Left) {
            drag.left_start = None;
            drag.box_rect = None;
        }
        return;
    };

    // ---- Left button: select (click) or box select (drag).
    if mouse.just_pressed(MouseButton::Left) && !over_ui {
        drag.left_start = Some(screen);
    }
    if let Some(start) = drag.left_start {
        if mouse.pressed(MouseButton::Left) && start.distance(screen) > 6.0 {
            drag.box_rect = Some((start, screen));
        }
        if mouse.just_released(MouseButton::Left) {
            if let Some((a, b)) = drag.box_rect.take() {
                let min = a.min(b);
                let max = a.max(b);
                if !shift {
                    br.selection.clear();
                }
                if let Ok((cam, gt)) = cams.single() {
                    let ids: Vec<UnitId> = br
                        .battle
                        .units
                        .iter()
                        .filter(|u| u.side == br.player && u.alive > 0 && !u.is_routing())
                        .filter(|u| {
                            let w = sim_to_world(*mode.get(), &br.battle.terrain, u.centroid, 1.0);
                            cam.world_to_viewport(gt, w).is_ok_and(|s| s.x >= min.x && s.y >= min.y && s.x <= max.x && s.y <= max.y)
                        })
                        .map(|u| u.id)
                        .collect();
                    for id in ids {
                        if !br.selection.contains(&id) {
                            br.selection.push(id);
                        }
                    }
                }
            } else if !over_ui {
                match unit_at(&br, world) {
                    Some(u) if br.battle.units[u as usize].side == br.player => {
                        if shift {
                            if let Some(i) = br.selection.iter().position(|&x| x == u) {
                                br.selection.remove(i);
                            } else {
                                br.selection.push(u);
                            }
                        } else {
                            br.selection = vec![u];
                        }
                    }
                    _ => {
                        if !shift {
                            br.selection.clear();
                        }
                    }
                }
            }
            drag.left_start = None;
        }
    }

    // ---- Right button: move / attack (click) or form a line (drag).
    let selection: Vec<UnitId> = br
        .selection
        .iter()
        .copied()
        .filter(|&u| br.battle.units[u as usize].is_active())
        .collect();
    if br.is_replay() {
        return;
    }
    if mouse.just_pressed(MouseButton::Right) && !over_ui && !selection.is_empty() {
        drag.right_start = Some((screen, world));
    }
    if let Some((s0, w0)) = drag.right_start {
        if mouse.pressed(MouseButton::Right) {
            drag.preview = if s0.distance(screen) > 8.0 && w0.distance(world) > 3.0 {
                line_placements(&br, &selection, w0, world)
            } else {
                vec![]
            };
        }
        if mouse.just_released(MouseButton::Right) {
            let now = time.elapsed_secs_f64();
            // A double-click is two quick clicks in (nearly) the same place.
            let double = now - drag.last_right_click < 0.35 && drag.last_right_pos.distance(screen) < 12.0;
            drag.last_right_click = now;
            drag.last_right_pos = screen;
            let run = double || drag.run_toggle || keys.pressed(KeyCode::AltLeft);
            if !drag.preview.is_empty() {
                drag.line_drag_used = true;
                for p in std::mem::take(&mut drag.preview) {
                    br.issue(Command::Move { unit: p.unit, dest: p.dest, facing: Some(p.facing), files: Some(p.files), run });
                }
            } else {
                let target = unit_at(&br, world).filter(|&t| br.battle.units[t as usize].side != br.player);
                match target {
                    Some(t) => {
                        for &u in &selection {
                            br.issue(Command::Attack { unit: u, target: t, run });
                        }
                    }
                    None => {
                        for p in group_placements(&br, &selection, world) {
                            br.issue(Command::Move { unit: p.unit, dest: p.dest, facing: Some(p.facing), files: None, run });
                        }
                    }
                }
            }
            drag.right_start = None;
            drag.preview.clear();
        }
    }
}

fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    egui: Res<EguiWantsInput>,
    mode: Res<State<ViewMode>>,
    mut next_mode: ResMut<NextState<ViewMode>>,
    mut drag: ResMut<DragState>,
    mut br: ResMut<BattleRes>,
) {
    if egui.wants_any_keyboard_input() {
        return;
    }
    if keys.just_pressed(KeyCode::Tab) {
        next_mode.set(match mode.get() {
            ViewMode::TwoD => ViewMode::ThreeD,
            ViewMode::ThreeD => ViewMode::TwoD,
        });
    }
    if (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)) && br.battle.phase == Phase::Deployment {
        br.issue(Command::StartBattle);
    }
    if keys.just_pressed(KeyCode::Space) {
        br.paused = !br.paused;
    }
    if keys.just_pressed(KeyCode::Equal) || keys.just_pressed(KeyCode::NumpadAdd) {
        br.speed = (br.speed * 2.0).min(8.0);
    }
    if keys.just_pressed(KeyCode::Minus) || keys.just_pressed(KeyCode::NumpadSubtract) {
        br.speed = (br.speed * 0.5).max(0.25);
    }
    if keys.just_pressed(KeyCode::Backquote) {
        br.show_ai_debug = !br.show_ai_debug;
    }
    let ctrl = keys.pressed(KeyCode::ControlLeft) || keys.pressed(KeyCode::SuperLeft) || keys.pressed(KeyCode::ControlRight);
    let digits = [
        KeyCode::Digit0, KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4,
        KeyCode::Digit5, KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
    ];
    for (i, k) in digits.iter().enumerate() {
        if keys.just_pressed(*k) {
            if ctrl {
                br.groups[i] = br.selection.clone();
            } else if !br.groups[i].is_empty() {
                br.selection = br.groups[i].clone();
            }
        }
    }
    if ctrl && keys.just_pressed(KeyCode::KeyA) {
        let p = br.player;
        br.selection = br.battle.units.iter().filter(|u| u.side == p && u.is_active()).map(|u| u.id).collect();
    }
    let sel = br.selection.clone();
    if keys.just_pressed(KeyCode::KeyH) {
        for &u in &sel {
            br.issue(Command::Halt { unit: u });
        }
    }
    if keys.just_pressed(KeyCode::KeyR) {
        drag.run_toggle = !drag.run_toggle;
        let run = drag.run_toggle;
        for &u in &sel {
            br.issue(Command::SetRun { unit: u, run });
        }
    }
    if keys.just_pressed(KeyCode::KeyF) {
        for &u in &sel {
            let on = !br.battle.units[u as usize].fire_at_will;
            br.issue(Command::FireAtWill { unit: u, on });
        }
    }
    if keys.just_pressed(KeyCode::KeyG) {
        if let Some(g) = br.battle.general_unit(br.player).map(|g| g.id) {
            br.issue(Command::Rally { unit: g });
        }
    }
}
