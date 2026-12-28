//! The player's hand: selecting ships and giving orders, by mouse and keys,
//! with the same gestures as on land.
use crate::NavalSession;
use bevy::prelude::*;
use bevy_egui::input::EguiWantsInput;
use game_core::camera::{Cam2d, CamRig, MainCam};
use game_core::feedback::CommandFeedback;
use game_core::input::{ctrl_held, CursorWorld, DIGITS};
use game_core::session::SimClock;
use game_core::state::ViewMode;
use naval_core::math::{safe_norm, Vec2};
use naval_core::*;

/// The player's selected ships, control groups and the ship under the cursor.
#[derive(Resource, Default)]
pub struct Selection {
    pub ships: Vec<ShipId>,
    pub groups: [Vec<ShipId>; 10],
    pub hovered: Option<ShipId>,
}

impl Selection {
    pub fn toggle(&mut self, ship: ShipId) {
        match self.ships.iter().position(|&s| s == ship) {
            Some(i) => drop(self.ships.remove(i)),
            None => self.ships.push(ship),
        }
    }
    /// What to confirm after the player selected something.
    pub fn feedback(&self) -> Option<CommandFeedback> {
        (!self.ships.is_empty()).then_some(CommandFeedback::GroupSelected)
    }
}

#[derive(Resource, Default)]
pub struct DragState {
    left_start: Option<Vec2>,
    /// On the screen and on the water.
    right_start: Option<(Vec2, Vec2)>,
    /// Where the ships will lie, shown while a line is drawn.
    pub preview: Vec<Placement>,
    pub box_rect: Option<(Vec2, Vec2)>,
    last_right_click: f64,
    last_right_pos: Vec2,
    pub line_drawn: bool,
}

/// How far from a ship a click still means her: more from far away.
fn reach(mode: ViewMode, cam: &Cam2d, rig: &CamRig) -> f32 {
    match mode {
        ViewMode::TwoD => 1.5 + cam.scale * 8.0,
        ViewMode::ThreeD => 1.5 + rig.dist * 0.012,
    }
}

pub fn hover(
    cursor: Res<CursorWorld>,
    session: Res<NavalSession>,
    clock: Res<SimClock>,
    mode: Res<State<ViewMode>>,
    (cam, rig): (Res<Cam2d>, Res<CamRig>),
    mut selection: ResMut<Selection>,
) {
    selection.hovered = cursor.pos.and_then(|p| session.ship_at(&clock, p, reach(*mode.get(), &cam, &rig)));
    // Whoever was lost no longer listens.
    let session = &*session;
    let lost = |s: &ShipId| !session.battle.ships[*s as usize].in_the_fight();
    if selection.ships.iter().any(lost) {
        selection.ships.retain(|s| !lost(s));
    }
}

/// Where a ship will be, and looking which way, once she is done with her orders.
fn end_of_way(session: &NavalSession, ship: ShipId) -> (Vec2, Vec2) {
    let s = &session.battle.ships[ship as usize];
    let mut end = (s.pos, s.facing);
    let mut go = |dest: Vec2, facing: Option<Vec2>| end = (dest, facing.unwrap_or(safe_norm(dest - end.0, end.1)));
    if let Order::Move { dest, facing } = s.order {
        go(dest, facing);
    }
    for c in &s.queue {
        if let NavalCommand::Move { dest, facing, .. } = *c {
            go(dest, facing);
        }
    }
    end
}

/// Places for ships told to go to `dest` together.
fn go_together(session: &NavalSession, ships: &[ShipId], dest: Vec2, queued: bool) -> Vec<Placement> {
    let from = |s: ShipId| {
        if queued {
            end_of_way(session, s)
        } else {
            (session.battle.ships[s as usize].pos, session.battle.ships[s as usize].facing)
        }
    };
    let Some(&first) = ships.first() else { return vec![] };
    let middle = ships.iter().map(|&s| from(s).0).sum::<Vec2>() / ships.len() as f32;
    // While they are drawn up, they keep looking at the enemy.
    let drawing_up = session.battle.phase == Phase::Deployment && !queued;
    let facing = if drawing_up { ahead(session) } else { safe_norm(dest - middle, from(first).1) };
    session.battle.place(ships, session.formation, dest, facing)
}

fn ahead(session: &NavalSession) -> Vec2 {
    if session.player == 0 {
        Vec2::Y
    } else {
        -Vec2::Y
    }
}

/// Ships along a line from `a` to `b`, looking away from where they are now.
fn line_up(session: &NavalSession, ships: &[ShipId], a: Vec2, b: Vec2) -> Vec<Placement> {
    let middle = ships.iter().map(|&s| session.battle.ships[s as usize].pos).sum::<Vec2>() / ships.len().max(1) as f32;
    let on = if session.battle.phase == Phase::Deployment { ahead(session) } else { (a + b) * 0.5 - middle };
    // Seen from behind, the line runs from left to right.
    if (b - a).perp().dot(on) < 0.0 {
        session.battle.place_line(ships, b, a)
    } else {
        session.battle.place_line(ships, a, b)
    }
}

/// The orders that take ships to their places. Before the battle they are put
/// there at once, where that is allowed.
fn berth(session: &NavalSession, p: Placement, queue: bool) -> NavalCommand {
    let Placement { ship, dest, facing } = p;
    let (lo, hi) = session.battle.map().deploy_zone(session.player);
    if session.battle.phase == Phase::Deployment && !queue && dest.cmpge(lo).all() && dest.cmple(hi).all() {
        return NavalCommand::Deploy { ship, pos: dest, facing };
    }
    NavalCommand::Move { ship, dest, facing: Some(facing), queue }
}

#[allow(clippy::too_many_arguments)]
pub fn mouse_orders(
    (mouse, keys, time): (Res<ButtonInput<MouseButton>>, Res<ButtonInput<KeyCode>>, Res<Time>),
    cursor: Res<CursorWorld>,
    egui: Res<EguiWantsInput>,
    mode: Res<State<ViewMode>>,
    cams: Query<(&Camera, &GlobalTransform), With<MainCam>>,
    (cam2, rig): (Res<Cam2d>, Res<CamRig>),
    mut drag: ResMut<DragState>,
    mut session: ResMut<NavalSession>,
    mut selection: ResMut<Selection>,
    clock: Res<SimClock>,
    mut feedback: MessageWriter<CommandFeedback>,
) {
    let shift = keys.any_pressed([KeyCode::ShiftLeft, KeyCode::ShiftRight]);
    let over_ui = egui.wants_any_pointer_input();
    let (Some(world), Some(screen)) = (cursor.pos, cursor.screen) else {
        if mouse.just_released(MouseButton::Left) {
            (drag.left_start, drag.box_rect) = (None, None);
        }
        return;
    };
    let reach = reach(*mode.get(), &cam2, &rig);

    // ---- Left button: select (click) or box select (drag).
    if mouse.just_pressed(MouseButton::Left) && !over_ui {
        drag.left_start = Some(screen);
    }
    if let Some(start) = drag.left_start {
        if mouse.pressed(MouseButton::Left) && start.distance(screen) > 6.0 {
            drag.box_rect = Some((start, screen));
        }
        if mouse.just_released(MouseButton::Left) {
            drag.left_start = None;
            if let Some((a, b)) = drag.box_rect.take() {
                if !shift {
                    selection.ships.clear();
                }
                let (Ok((cam, gt)), area) = (cams.single(), Rect::from_corners(a, b)) else { return };
                for s in session.battle.ships.iter().filter(|s| s.side == session.player && s.active()) {
                    let at = match mode.get() {
                        ViewMode::TwoD => s.pos.extend(0.0),
                        ViewMode::ThreeD => Vec3::new(s.pos.x, 2.0, -s.pos.y),
                    };
                    if cam.world_to_viewport(gt, at).is_ok_and(|p| area.contains(p)) && !selection.ships.contains(&s.id) {
                        selection.ships.push(s.id);
                    }
                }
                feedback.write_batch(selection.feedback());
            } else if !over_ui {
                match session.ship_at(&clock, world, reach).filter(|&s| session.battle.ships[s as usize].side == session.player) {
                    Some(s) if shift => selection.toggle(s),
                    Some(s) => selection.ships = vec![s],
                    None if !shift => selection.ships.clear(),
                    None => {}
                }
                feedback.write_batch(selection.feedback());
            }
        }
    }

    // ---- Right button: move or attack (click), or draw a line (drag).
    if session.replay {
        return;
    }
    let ordered: Vec<ShipId> = selection.ships.iter().copied().filter(|&s| session.battle.ships[s as usize].active()).collect();
    if mouse.just_pressed(MouseButton::Right) && !over_ui && !ordered.is_empty() {
        drag.right_start = Some((screen, world));
    }
    let queue = ctrl_held(&keys);
    let Some((s0, w0)) = drag.right_start else { return };
    if mouse.pressed(MouseButton::Right) {
        let drawn = s0.distance(screen) > 8.0 && w0.distance(world) > 6.0;
        drag.preview = if drawn { line_up(&session, &ordered, w0, world) } else { vec![] };
    }
    if !mouse.just_released(MouseButton::Right) {
        return;
    }
    let now = time.elapsed_secs_f64();
    // A double-click is two quick clicks in (nearly) the same place.
    let double = now - drag.last_right_click < 0.35 && drag.last_right_pos.distance(screen) < 12.0;
    (drag.last_right_click, drag.last_right_pos, drag.right_start) = (now, screen, None);
    let line = std::mem::take(&mut drag.preview);
    if !line.is_empty() {
        drag.line_drawn = true;
    }
    let foe = session.ship_at(&clock, world, reach).filter(|&t| session.battle.ships[t as usize].side != session.player);
    let answer = match foe.filter(|_| line.is_empty()) {
        Some(target) => {
            let board = double || keys.pressed(KeyCode::AltLeft);
            let done = if board { CommandFeedback::Charge } else { CommandFeedback::Attack };
            session.issue_all(ordered.iter().map(|&ship| NavalCommand::Attack { ship, target, board, queue }), done)
        }
        None => {
            let (places, done) = if line.is_empty() {
                (go_together(&session, &ordered, world, queue), CommandFeedback::Move)
            } else {
                (line, CommandFeedback::FormationChanged)
            };
            let orders: Vec<_> = places.into_iter().map(|p| berth(&session, p, queue)).collect();
            session.issue_all(orders, done)
        }
    };
    feedback.write_batch(answer);
}

pub fn hotkeys(
    keys: Res<ButtonInput<KeyCode>>,
    egui: Res<EguiWantsInput>,
    mode: Res<State<ViewMode>>,
    mut next_mode: ResMut<NextState<ViewMode>>,
    mut session: ResMut<NavalSession>,
    mut selection: ResMut<Selection>,
    mut clock: ResMut<SimClock>,
    mut feedback: MessageWriter<CommandFeedback>,
) {
    use NavalCommand::*;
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
        session.issue(StartBattle);
    }
    clock.keys(&keys);
    let ctrl = ctrl_held(&keys);
    for (i, k) in DIGITS.iter().enumerate().filter(|(_, k)| keys.just_pressed(**k)) {
        let _ = k;
        if ctrl {
            selection.groups[i] = selection.ships.clone();
        } else if !selection.groups[i].is_empty() {
            let group = selection.groups[i].iter().copied().filter(|&s| session.battle.ships[s as usize].in_the_fight()).collect();
            selection.ships = group;
            feedback.write_batch(selection.feedback());
        }
    }
    if ctrl && keys.just_pressed(KeyCode::KeyA) {
        let own = session.battle.ships.iter().filter(|s| s.side == session.player && s.active());
        selection.ships = own.map(|s| s.id).collect();
        feedback.write_batch(selection.feedback());
    }
    let ships = &selection.ships;
    let pressed = |k| keys.just_pressed(k) && !ctrl;
    if pressed(KeyCode::KeyH) {
        feedback.write_batch(session.issue_all(ships.iter().map(|&ship| Halt { ship }), CommandFeedback::Halt));
    }
    if pressed(KeyCode::KeyR) {
        feedback.write_batch(session.toggle(ships, |s| s.row_hard, |ship, on| SetRowHard { ship, on }));
    }
    if pressed(KeyCode::KeyT) {
        feedback.write_batch(session.toggle(ships, |s| s.sail, |ship, on| SetSail { ship, on }));
    }
    if pressed(KeyCode::KeyF) {
        feedback.write_batch(session.toggle(ships, |s| s.fire_at_will, |ship, on| FireAtWill { ship, on }));
    }
    if pressed(KeyCode::KeyV) {
        feedback.write_batch(session.toggle(ships, |s| s.fire_arrows, |ship, on| FireArrows { ship, on }));
    }
    if pressed(KeyCode::KeyC) {
        let tied: Vec<_> = ships.iter().copied().filter(|&s| session.battle.grappled(s)).map(|ship| CutLoose { ship }).collect();
        feedback.write_batch(session.issue_all(tied, CommandFeedback::StanceChanged));
    }
    if pressed(KeyCode::KeyL) {
        let all = Formation::ALL;
        let next = all.iter().position(|&f| f == session.formation).map_or(0, |i| (i + 1) % all.len());
        session.formation = all[next];
        feedback.write(CommandFeedback::StanceChanged);
    }
    if pressed(KeyCode::KeyG) {
        if let Some(ship) = session.battle.flagship(session.player).map(|s| s.id) {
            feedback.write_batch(session.issue_all([Drum { ship }], CommandFeedback::Rally));
        }
    }
}
