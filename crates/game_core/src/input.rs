//! Player input shared by both views: selection, orders, hotkeys.
use crate::camera::{commanding, MainCam};
use crate::feedback::{CommandFeedback, FenceBroken};
use crate::session::*;
use crate::state::*;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use sim_core::math::{local_to_world, right_of, safe_norm};
use sim_core::Command;
use sim_core::*;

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
    /// The gait of the orders to come; men on foot only walk and run.
    pub gait: Gait,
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
        if self.active {
            self.pos
        } else {
            win.cursor_position()
        }
    }
}

pub struct InputPlugin;

impl Plugin for InputPlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<CommandFeedback>()
            .add_message::<FenceBroken>()
            .init_resource::<CursorWorld>()
            .init_resource::<DragState>()
            .init_resource::<ScriptCursor>()
            .configure_sets(Update, CursorSet.before(InputSet))
            .add_systems(
                Update,
                (mouse_orders, hotkeys, update_hover).chain().in_set(InputSet).run_if(in_state(AppState::Battle).and_then(commanding)),
            );
    }
}

/// Alive soldier of a visible unit nearest to `p`.
pub fn unit_at(session: &BattleSession, clock: &SimClock, p: Vec2) -> Option<UnitId> {
    let mut best: Option<(f32, UnitId)> = None;
    for (i, s) in session.battle.soldiers.iter().enumerate() {
        if !s.alive() {
            continue;
        }
        let d = clock.soldier_pos(&session.battle, i).distance_squared(p);
        if d < 6.0 && best.is_none_or(|b| d < b.0) && session.unit_visible(s.unit) {
            best = Some((d, s.unit));
        }
    }
    best.map(|b| b.1)
}

/// The wall, gate, tower or keep at a point: not the ground behind a parapet.
pub fn piece_under(b: &Battle, p: Vec2) -> Option<u16> {
    let piece = b.terrain.piece_at(p)?;
    let (cx, cy) = b.terrain.cell_of(p)?;
    b.terrain.castle.as_ref()?.pieces[piece as usize].cells.has(cx, cy).then_some(piece)
}

/// The enemy whom a right-click at `p` is meant for. Men stand close behind walls
/// and in gateways: who points at the stone means the stone, if he has anybody
/// who can do something about it.
fn enemy_at(session: &BattleSession, clock: &SimClock, units: &[UnitId], p: Vec2) -> Option<UnitId> {
    let b = &session.battle;
    if piece_under(b, p).is_some_and(|i| units.iter().any(|&u| b.can_assault(u, i))) {
        return None;
    }
    unit_at(session, clock, p).filter(|&t| b.units[t as usize].side != session.player)
}

/// What a click on a piece of the castle tells each unit to do. An enemy's is
/// attacked, by those who can; side by side, if it is a wall they are to climb.
/// One's own is manned, or if it is a building burnt when asked for. None for a
/// plain march.
fn castle_orders(session: &BattleSession, units: &[UnitId], piece: u16, gait: Gait, burn: bool) -> Option<Vec<Command>> {
    let b = &session.battle;
    let castle = b.terrain.castle.as_ref()?;
    let p = &castle.pieces[piece as usize];
    let near = |at: Vec2| at.distance(p.centre());
    let run = false; // `at` says how fast
    if burn && castle.side == session.player && p.building().is_some() {
        let able: Vec<Command> =
            units.iter().filter(|&&u| b.can_assault(u, piece)).map(|&unit| Command::Assault { unit, piece, run }.at(gait)).collect();
        return (!able.is_empty()).then_some(able);
    }
    if castle.side == session.player && (p.kind != PieceKind::Gate || p.holder == session.player) {
        // The middle of each stretch, the nearest first.
        let mut posts: Vec<Post> = castle.posts().into_iter().filter(|q| q.tier == p.tier).collect();
        posts.sort_by(|x, y| near(x.at).total_cmp(&near(y.at)));
        if !matches!(p.kind, PieceKind::Wall | PieceKind::Flank | PieceKind::Gate | PieceKind::Corner) || !p.stands() {
            return None;
        }
        let orders = units.iter().zip(posts).map(|(&unit, post)| {
            let (dest, facing, files) = b.at_post(unit, &post);
            Command::Move { unit, dest, facing: Some(facing), files: Some(files), run }.at(gait)
        });
        return Some(orders.collect());
    }
    if !units.iter().any(|&u| b.can_assault(u, piece)) {
        return None;
    }
    let climbs = |u: UnitId| {
        let def = b.def_of(u);
        p.has_parapet() && def.engine.is_none() && (def.missile.is_none() || b.unit_ammo(u as usize) == 0)
    };
    let mut walls: Vec<u16> = (0..castle.pieces.len() as u16)
        .filter(|&i| {
            let q = &castle.pieces[i as usize];
            q.kind == PieceKind::Wall && q.tier == p.tier && q.facing == p.facing && q.stands()
        })
        .collect();
    walls.sort_by(|x, y| near(castle.pieces[*x as usize].centre()).total_cmp(&near(castle.pieces[*y as usize].centre())));
    let mut climbers = 0;
    let orders = units.iter().map(|&unit| {
        let piece = match walls.len() {
            n if n > 0 && climbs(unit) => {
                climbers += 1;
                walls[(climbers - 1) % n]
            }
            _ => piece,
        };
        Command::Assault { unit, piece, run }.at(gait)
    });
    Some(orders.collect())
}

fn update_hover(cursor: Res<CursorWorld>, session: Res<BattleSession>, clock: Res<SimClock>, mut selection: ResMut<Selection>) {
    selection.hovered = cursor.pos.and_then(|p| {
        let unit = unit_at(&session, &clock, p)?;
        let own = session.battle.units[unit as usize].side == session.player;
        if own {
            Some(unit)
        } else {
            enemy_at(&session, &clock, &selection.units, p)
        }
    });
    selection.piece = cursor.pos.and_then(|p| piece_under(&session.battle, p));
}

/// Where a unit stands when it gets to its next order.
struct Stand {
    centre: Vec2,
    anchor: Vec2,
    facing: Vec2,
}

/// Now, or if the order is queued, once the unit is done with those before it.
fn stand(session: &BattleSession, unit: UnitId, queued: bool) -> Stand {
    let u = &session.battle.units[unit as usize];
    let mut stand = Stand { centre: u.centroid, anchor: u.anchor, facing: u.facing };
    if queued {
        for step in session.battle.plan_of(unit) {
            let (at, facing) = match step {
                Command::Move { dest, facing, .. } => (Some(dest), facing),
                Command::Attack { target, .. } => (session.seen_at(target), None),
                Command::Assault { piece, .. } => {
                    (session.battle.terrain.castle.as_ref().and_then(|c| c.pieces.get(piece as usize)).map(|p| p.centre()), None)
                }
                _ => continue,
            };
            let Some(at) = at else { continue };
            let facing = facing.unwrap_or(safe_norm(at - stand.centre, stand.facing));
            stand = Stand { centre: at, anchor: at, facing };
        }
    }
    stand
}

/// The keys of the control groups.
pub const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// Ctrl, or Cmd on a Mac.
pub fn ctrl_held(keys: &ButtonInput<KeyCode>) -> bool {
    keys.any_pressed([KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight])
}

/// Units spread along a dragged line: frontage shared by soldier count,
/// facing perpendicular to the line, away from where they stand now.
fn line_placements(session: &BattleSession, units: &[UnitId], a: Vec2, b: Vec2, queued: bool) -> Vec<Placement> {
    let b_ = &session.battle;
    let stands_at = |u: UnitId| stand(session, u, queued).centre;
    let along = safe_norm(b - a, Vec2::X);
    let centre = units.iter().map(|&u| stands_at(u)).sum::<Vec2>() / units.len().max(1) as f32;
    let mid = (a + b) * 0.5;
    let mut fwd = Vec2::new(-along.y, along.x);
    if fwd.dot(mid - centre) < 0.0 && centre.distance(mid) > 5.0 {
        fwd = -fwd;
    }
    // Order units left-to-right relative to the new facing.
    let right = right_of(fwd);
    let mut sorted: Vec<UnitId> = units.to_vec();
    sorted.sort_by(|x, y| {
        let px = stands_at(*x).dot(right);
        let py = stands_at(*y).dot(right);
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
fn group_placements(session: &BattleSession, units: &[UnitId], dest: Vec2, queued: bool) -> Vec<Placement> {
    let stands: Vec<Stand> = units.iter().map(|&u| stand(session, u, queued)).collect();
    let Some(first) = stands.first() else { return vec![] };
    let centre = stands.iter().map(|s| s.anchor).sum::<Vec2>() / units.len() as f32;
    let facing = if units.len() == 1 { safe_norm(dest - first.centre, first.facing) } else { safe_norm(dest - centre, first.facing) };
    // Rotate the group's layout to the new facing.
    let old_f = first.facing;
    units
        .iter()
        .zip(&stands)
        .map(|(&u, stand)| {
            let off = stand.anchor - centre;
            let local = sim_core::math::world_to_local(off, old_f);
            let d = dest + local_to_world(local, facing);
            Placement { unit: u, dest: d, facing, files: session.battle.units[u as usize].files }
        })
        .collect()
}

fn mouse_orders(
    mouse: Res<ButtonInput<MouseButton>>,
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    cursor: Res<CursorWorld>,
    egui: Res<EguiWantsInput>,
    mode: Res<State<ViewMode>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    mut drag: ResMut<DragState>,
    mut session: ResMut<BattleSession>,
    mut selection: ResMut<Selection>,
    clock: Res<SimClock>,
    mut feedback: MessageWriter<CommandFeedback>,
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
                    selection.units.clear();
                }
                if let Ok((cam, gt)) = cams.single() {
                    let ids: Vec<UnitId> = session
                        .battle
                        .units
                        .iter()
                        .filter(|u| u.side == session.player && u.alive > 0 && !u.is_routing())
                        .filter(|u| {
                            let w = sim_to_world(*mode.get(), &session.land.shape, u.centroid, 1.0);
                            cam.world_to_viewport(gt, w).is_ok_and(|s| s.x >= min.x && s.y >= min.y && s.x <= max.x && s.y <= max.y)
                        })
                        .map(|u| u.id)
                        .collect();
                    for id in ids {
                        if !selection.units.contains(&id) {
                            selection.units.push(id);
                        }
                    }
                    feedback.write_batch(selection.feedback());
                }
            } else if !over_ui {
                match unit_at(&session, &clock, world) {
                    Some(u) if session.battle.units[u as usize].side == session.player => {
                        if shift {
                            selection.toggle(u);
                        } else {
                            selection.units = vec![u];
                        }
                        // Not when a shift-click took it out.
                        if selection.units.contains(&u) {
                            feedback.write(CommandFeedback::UnitSelected(u));
                        }
                    }
                    _ => {
                        if !shift {
                            selection.units.clear();
                        }
                    }
                }
            }
            drag.left_start = None;
        }
    }

    // ---- Right button: move / attack (click) or form a line (drag).
    let ordered: Vec<UnitId> = selection.units.iter().copied().filter(|&u| session.battle.units[u as usize].is_active()).collect();
    if session.replay {
        return;
    }
    if mouse.just_pressed(MouseButton::Right) && !over_ui && !ordered.is_empty() {
        drag.right_start = Some((screen, world));
    }
    // With Ctrl, after all they were told before.
    let queued = ctrl_held(&keys);
    if let Some((s0, w0)) = drag.right_start {
        if mouse.pressed(MouseButton::Right) {
            drag.preview = if s0.distance(screen) > 8.0 && w0.distance(world) > 3.0 {
                line_placements(&session, &ordered, w0, world, queued)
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
            let gait = if double || keys.pressed(KeyCode::AltLeft) { Gait::Gallop } else { drag.gait };
            let run = gait == Gait::Gallop;
            let when = |cmd: Command| {
                let cmd = cmd.at(gait);
                if queued {
                    Command::Queue(Box::new(cmd))
                } else {
                    cmd
                }
            };
            let move_to = |p: Placement, files| when(Command::Move { unit: p.unit, dest: p.dest, facing: Some(p.facing), files, run });
            let answer = if !drag.preview.is_empty() {
                drag.line_drag_used = true;
                let line = std::mem::take(&mut drag.preview);
                let orders = line.into_iter().map(|p| {
                    let files = Some(p.files);
                    move_to(p, files)
                });
                session.issue_all(orders, CommandFeedback::FormationChanged)
            } else {
                let target = enemy_at(&session, &clock, &ordered, world);
                match target {
                    Some(target) => {
                        let done = if run { CommandFeedback::Charge } else { CommandFeedback::Attack };
                        session.issue_all(ordered.iter().map(|&unit| when(Command::Attack { unit, target, run })), done)
                    }
                    None if let Some(orders) =
                        piece_under(&session.battle, world).and_then(|p| castle_orders(&session, &ordered, p, gait, shift)) =>
                    {
                        let own = matches!(orders.first().map(Command::order), Some(Command::Move { .. }));
                        let done = if own { CommandFeedback::Move } else { CommandFeedback::Attack };
                        session.issue_all(orders.into_iter().map(when), done)
                    }
                    None => {
                        let places = group_placements(&session, &ordered, world, queued);
                        session.issue_all(places.into_iter().map(|p| move_to(p, None)), CommandFeedback::Move)
                    }
                }
            };
            feedback.write_batch(answer);
            drag.right_start = None;
            drag.preview.clear();
        }
    }
}

/// What a gait's key does: the second time it is back to a walk.
fn toggled(now: Gait, key: Gait) -> Gait {
    if now == key {
        Gait::Walk
    } else {
        key
    }
}

fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    egui: Res<EguiWantsInput>,
    mode: Res<State<ViewMode>>,
    mut next_mode: ResMut<NextState<ViewMode>>,
    mut drag: ResMut<DragState>,
    mut session: ResMut<BattleSession>,
    mut selection: ResMut<Selection>,
    mut clock: ResMut<SimClock>,
    mut feedback: MessageWriter<CommandFeedback>,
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
    if (keys.just_pressed(KeyCode::Enter) || keys.just_pressed(KeyCode::NumpadEnter)) && session.battle.phase == Phase::Deployment {
        session.issue(Command::StartBattle);
    }
    clock.keys(&keys);
    let ctrl = ctrl_held(&keys);
    for (i, k) in DIGITS.iter().enumerate() {
        if keys.just_pressed(*k) {
            if ctrl {
                selection.groups[i] = selection.units.clone();
            } else if !selection.groups[i].is_empty() {
                selection.units = selection.groups[i].clone();
                feedback.write_batch(selection.feedback());
            }
        }
    }
    if ctrl && keys.just_pressed(KeyCode::KeyA) {
        let p = session.player;
        selection.units = session.battle.units.iter().filter(|u| u.side == p && u.is_active()).map(|u| u.id).collect();
        feedback.write_batch(selection.feedback());
    }
    let sel = selection.units.clone();
    if keys.just_pressed(KeyCode::KeyH) {
        feedback.write_batch(session.issue_all(sel.iter().map(|&unit| Command::Halt { unit }), CommandFeedback::Halt));
    }
    if keys.just_pressed(KeyCode::KeyR) {
        drag.gait = toggled(drag.gait, Gait::Gallop);
        let run = drag.gait == Gait::Gallop;
        feedback.write_batch(session.issue_all(sel.iter().map(|&unit| Command::SetRun { unit, run }), CommandFeedback::StanceChanged));
    }
    for (key, gait) in [(KeyCode::KeyT, Gait::Trot), (KeyCode::KeyC, Gait::Canter)] {
        let horses: Vec<UnitId> = sel.iter().copied().filter(|&u| session.battle.def_of(u).class.is_cavalry()).collect();
        // Men on foot can't, and go on as they were.
        if keys.just_pressed(key) && (!horses.is_empty() || sel.is_empty()) {
            drag.gait = toggled(drag.gait, gait);
            let gait = drag.gait;
            let orders = horses.into_iter().map(|unit| Command::SetGait { unit, gait });
            feedback.write_batch(session.issue_all(orders, CommandFeedback::StanceChanged));
        }
    }
    if keys.just_pressed(KeyCode::KeyF) {
        let orders: Vec<Command> =
            sel.iter().map(|&unit| Command::FireAtWill { unit, on: !session.battle.units[unit as usize].fire_at_will }).collect();
        feedback.write_batch(session.issue_all(orders, CommandFeedback::StanceChanged));
    }
    if keys.just_pressed(KeyCode::KeyG) {
        if let Some(g) = session.battle.general_unit(session.player).map(|g| g.id) {
            feedback.write_batch(session.issue_all([Command::Rally { unit: g }], CommandFeedback::Rally));
        }
    }
}
