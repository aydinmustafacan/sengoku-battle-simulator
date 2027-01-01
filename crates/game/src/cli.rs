//! Developer command line: quick-start battles, spectate, screenshots.
//!
//!   battle-sim --quick [--3d] [--map STEM] [--scenario STEM] [--spectate]
//!              [--season spring|summer|autumn|winter] [--weather rain|fog] [--night] [--speed N]
//!              [--defend] [--time-limit SECONDS]   0 for no limit
//!              [--screenshot out.png --after SECONDS]
//!              [--focus X,Y] [--dist M] [--pitch R]   fixed camera, in sim metres
//!              [--burn]            houses are on fire from the start
//!              [--worn F]          a castle has lost this share of its strength
//!              [--ablaze F]        a castle and what stands in it burn, this much of it (0..1)
//!              [--topple SECONDS]  a castle's buildings and parts of its walls come down then
//!              [--follow]          camera on the fighting
//!              [--unit NAME]       camera on a unit, by part of its name, such as cavalry
//!              [--offscreen WxH]   render to an image; works with the screen locked
//!              [--melee]   with --quick --spectate: armies start face to face and attack
//!              [--walk]    with --melee: they walk into the fight instead of running
//!              [--army ID,...]   with --quick: both armies have only these units, as in units.ron,
//!                                as many as --budget buys
//!              [--lod N]   every soldier at this level of detail, 0 the finest, to compare them
//!              [--render-bench profile|effects|presets|lods|plants|sea|gate]   see render_bench.rs
//!              [--mute]   no sound at all
//!              [--audio-capture out.wav]   write the sound to a file instead of playing it
//!              [--fps]   vsync off; print the mean frame time before the screenshot, and the graphics
//!                        setting it was measured with: the player's own, unless --graphics says otherwise
//!
//! `--naval [--map STEM]` and `--naval-scenario STEM` start a battle at sea
//! instead; season, weather, time, speed, view and screenshot flags are the same.
use ai::{Difficulty, Personality};
use bevy::camera::RenderTarget;
use bevy::prelude::*;
use bevy::render::render_resource::TextureFormat;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use game_core::args::CliArgs;
use game_core::camera::{Cam2d, CamRig};
use game_core::session::*;
use game_core::state::*;
use game_render::tuning::{LodPlan, RenderTuning};
use game_session::{quick_setup, scenario_generals, start_battle, StartArgs};
use naval_session::NavalSession;
use sim_core::Command;
use sim_core::*;

/// Progress of the CLI's one-shot actions (quick start, screenshot).
#[derive(Resource, Default)]
struct CliRun {
    started: bool,
    timer: f32,
    shot_taken: bool,
    /// Rounds of `--melee` attack orders given.
    attack_orders: u32,
    /// Frames and seconds measured for `--fps`.
    frames: u32,
    measured: f32,
    /// The render target of `--offscreen`.
    offscreen: Option<Handle<Image>>,
}

pub struct CliPlugin;

impl Plugin for CliPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CliRun>().add_systems(PostStartup, retarget_cameras).add_systems(PreUpdate, retarget_cameras).add_systems(
            Update,
            (
                quick_start.run_if(in_state(AppState::Menu)),
                screenshot,
                one_level.run_if(resource_changed::<RenderTuning>),
                follow.after(game_core::session::SimSet).run_if(in_state(AppState::Battle)),
                follow_ships.after(game_core::session::SimSet).run_if(in_state(AppState::NavalBattle)),
            ),
        );
    }
}

/// `--lod N`: all soldiers at one level of detail.
fn one_level(cli: Res<CliArgs>, mut tuning: ResMut<RenderTuning>) {
    if let Some(n) = cli.get("--lod").and_then(|s| s.parse().ok()) {
        let lods = LodPlan::only(n);
        if tuning.lods != lods {
            tuning.lods = lods;
        }
    }
}

/// `--offscreen WxH`: point every camera at one image instead of the window,
/// but for those that draw to a picture of their own.
fn retarget_cameras(
    cli: Res<CliArgs>,
    mut run: ResMut<CliRun>,
    mut images: ResMut<Assets<Image>>,
    mut commands: Commands,
    mut cameras: Query<(Entity, &RenderTarget, &mut Projection), Added<Camera>>,
) {
    let Some((w, h)) = cli.get("--offscreen").and_then(|s| {
        let (w, h) = s.split_once('x')?;
        Some((w.parse().ok()?, h.parse().ok()?))
    }) else {
        return;
    };
    for (e, target, mut projection) in &mut cameras {
        if !matches!(target, RenderTarget::Window(_)) {
            continue;
        }
        let image =
            run.offscreen.get_or_insert_with(|| images.add(Image::new_target_texture(w, h, TextureFormat::Rgba8UnormSrgb, None))).clone();
        commands.entity(e).insert(RenderTarget::Image(image.into()));
        // Bevy has measured the window by now, and only looks again if something
        // changes. The target alone doesn't count: it would draw at the window's
        // size and shrink the result.
        projection.set_changed();
    }
}

fn quick_start(
    cli: Res<CliArgs>,
    mut run: ResMut<CliRun>,
    mut commands: Commands,
    content: Res<Content>,
    mut next: ResMut<NextState<AppState>>,
    mut next_view: ResMut<NextState<ViewMode>>,
) {
    if run.started || !(cli.has("--quick") || cli.get("--scenario").is_some()) {
        return;
    }
    run.started = true;
    let seed = cli.get("--seed").and_then(|s| s.parse().ok()).unwrap_or(3);
    let (mut setup, title, tutorial, mut generals) =
        if let Some(sc) = cli.get("--scenario").and_then(|s| content.scenarios.iter().find(|(st, _)| st == s)) {
            let sc = &sc.1;
            let map = content.map(&sc.map).unwrap_or(&content.maps[0].1).for_attacker(sc.attacker);
            (
                BattleSetup {
                    map,
                    armies: sc.armies.clone(),
                    seed,
                    weather: sc.weather,
                    time_of_day: sc.time_of_day,
                    time_limit_s: sc.time_limit_s,
                    attacker: Some(sc.attacker),
                },
                sc.name.clone(),
                sc.tutorial,
                scenario_generals(sc),
            )
        } else {
            (
                quick_setup(
                    &content,
                    cli.get("--map"),
                    seed,
                    cli.get("--budget").and_then(|b| b.parse().ok()).unwrap_or(8000),
                    cli.has("--defend") as u8,
                ),
                "Quick battle".to_string(),
                false,
                [None; 2],
            )
        };
    if let Some(ids) = cli.get("--army") {
        only_these(&mut setup, &content, ids, cli.get("--budget").and_then(|b| b.parse().ok()).unwrap_or(8000));
    }
    match cli.get("--weather") {
        Some("rain") => setup.weather = Weather::Rain,
        Some("fog") => setup.weather = Weather::Fog,
        _ => {}
    }
    if let Some(season) = cli.get("--season").and_then(Season::parse) {
        setup.map.season = season;
    }
    if let Some(general) = cli.get("--general").and_then(Personality::parse) {
        generals[1] = Some(general);
    }
    if cli.has("--night") {
        setup.time_of_day = TimeOfDay::Night;
    }
    if cli.has("--dusk") {
        setup.time_of_day = TimeOfDay::Dusk;
    }
    if cli.has("--defend") {
        setup.attacker = Some(1);
    }
    if let Some(s) = cli.get("--time-limit").and_then(|s| s.parse().ok()) {
        setup.time_limit_s = s;
    }
    if cli.has("--melee") {
        // Let both deployment zones reach the middle, for `face_off`.
        setup.map.deploy_depth = setup.map.depth * 0.5 - 21.0;
    }
    start_battle(
        &mut commands,
        &content,
        StartArgs { setup, title, difficulty: Difficulty::Normal, generals, tutorial, fog: true, spectate: cli.has("--spectate") },
    );
    next_view.set(if cli.has("--3d") { ViewMode::ThreeD } else { ViewMode::TwoD });
    next.set(AppState::Battle);
}

/// `--army yari_cavalry,bow_cavalry`: these in turn, on both sides, until the
/// budget is spent; for pictures and frame times of one kind of unit.
fn only_these(setup: &mut BattleSetup, content: &Content, ids: &str, budget: u32) {
    /// The most units in a quick battle's army, too.
    const MOST: usize = 40;
    let mut kinds = Vec::new();
    for id in ids.split(',') {
        match content.defs.get(id) {
            Some(d) => kinds.push(d),
            None => warn!("--army: no unit '{id}'"),
        }
    }
    if kinds.is_empty() {
        return;
    }
    let mut left = budget;
    let mut units: Vec<String> = Vec::new();
    for d in kinds.iter().cycle().take(MOST) {
        if d.cost > left && !units.is_empty() {
            break;
        }
        left = left.saturating_sub(d.cost);
        units.push(d.id.clone());
    }
    for army in &mut setup.armies {
        army.units = units.clone();
    }
}

/// `--worn 0.6`: a castle that has lost so much of its strength already, for
/// pictures. Every other piece has burnt as well. The men have been through
/// as much, but only by the look of them.
fn wear(b: &mut Battle, lost: f32) {
    let left = 1.0 - lost.clamp(0.0, 0.95);
    for (i, p) in b.terrain.castle.iter_mut().flat_map(|c| &mut c.pieces).enumerate() {
        p.hp *= left;
        p.parapet = left;
        p.burnt = if i % 2 == 0 { 1.0 - left } else { 0.0 };
    }
}

/// `--ablaze 0.8`: a castle on fire, for pictures and frame times. Every
/// building burns, and of the walls the parapet here and there.
fn set_ablaze(b: &mut Battle, much: f32) {
    let much = much.clamp(0.0, 1.0);
    for (i, p) in b.terrain.castle.iter_mut().flat_map(|c| &mut c.pieces).enumerate() {
        if p.kind.burns() && p.stands() && (!p.has_parapet() || i % 3 == 0) {
            p.fire = much;
            p.burnt = p.burnt.max(0.5 * much);
        }
    }
}

/// `--topple 5`: brings down the towers, the gates, the keep and some of the
/// walls. What is on fire burns down, the rest is shot to pieces.
fn topple(b: &mut Battle) {
    let falls = |k| matches!(k, PieceKind::Tower | PieceKind::Gate | PieceKind::Keep | PieceKind::Building(_));
    let mut shot = Vec::new();
    for (i, p) in b.terrain.castle.iter_mut().flat_map(|c| &mut c.pieces).enumerate() {
        match p.kind {
            PieceKind::Wall if i % 4 == 1 => shot.push(i as u16),
            _ if !falls(p.kind) => {}
            // The battle does the rest.
            _ if p.alight() => p.burnt = 0.9999,
            _ => shot.push(i as u16),
        }
    }
    shot.into_iter().for_each(|i| b.break_piece(i));
}

fn screenshot(
    cli: Res<CliArgs>,
    mut run: ResMut<CliRun>,
    time: Res<Time<Real>>,
    mut commands: Commands,
    mut land: Option<ResMut<BattleSession>>,
    mut sea: Option<ResMut<NavalSession>>,
    clock: Option<ResMut<SimClock>>,
    mut roster: ResMut<game_render::roster::Roster>,
    graphics: Res<game_core::graphics::Graphics>,
    mut exit: MessageWriter<AppExit>,
) {
    let path = cli.get("--screenshot").map(String::from);
    if path.is_none() && !cli.has("--render-bench") {
        return;
    }
    let Some(mut clock) = clock.filter(|_| land.is_some() || sea.is_some()) else { return };
    if run.timer == 0.0 {
        if let Some(sp) = cli.get("--speed").and_then(|s| s.parse().ok()) {
            clock.speed = sp;
        }
        if let Some((lost, s)) = cli.get("--worn").and_then(|s| s.parse().ok()).zip(land.as_mut()) {
            wear(&mut s.battle, lost);
            roster.worn = lost.clamp(0.0, 1.0);
        }
        if let Some((much, s)) = cli.get("--ablaze").and_then(|s| s.parse().ok()).zip(land.as_mut()) {
            set_ablaze(&mut s.battle, much);
        }
        if cli.has("--spectate") {
            if let Some(b) = land.as_mut().map(|s| &mut s.battle).filter(|b| b.phase == Phase::Deployment) {
                if cli.has("--melee") {
                    face_off(b);
                }
                let _ = b.issue(0, Command::StartBattle);
            }
            if let Some(s) = &mut sea {
                let _ = s.battle.issue(0, naval_core::NavalCommand::StartBattle);
            }
        }
    }
    // Every second, so the AIs' own plans don't pull the armies apart.
    if cli.has("--melee") && run.timer as u32 >= run.attack_orders {
        run.attack_orders += 1;
        if let Some(s) = &mut land {
            attack_nearest(&mut s.battle, !cli.has("--walk"));
        }
    }
    let before = run.timer;
    run.timer += time.delta_secs();
    if let Some((_, s)) = cli.get("--topple").and_then(|s| s.parse().ok()).filter(|at| (before..run.timer).contains(at)).zip(land.as_mut())
    {
        topple(&mut s.battle);
    }
    let Some(path) = path else { return };
    let after: f32 = cli.get("--after").and_then(|s| s.parse().ok()).unwrap_or(5.0);
    // Skip the first half: pipelines are still compiling.
    if !run.shot_taken && run.timer > after * 0.5 {
        run.frames += 1;
        run.measured += time.delta_secs();
    }
    if !run.shot_taken && run.timer >= after {
        run.shot_taken = true;
        if cli.has("--fps") {
            let ms = run.measured * 1000.0 / run.frames.max(1) as f32;
            // The player's own choice unless `--graphics` says otherwise, and that changes everything.
            println!("frame time: {ms:.2} ms ({:.0} fps) over {} frames, graphics {}", 1000.0 / ms, run.frames, *graphics);
        }
        // An old picture must not pass for the new one, see below.
        let _ = std::fs::remove_file(&path);
        let shot = match &run.offscreen {
            Some(image) => Screenshot::image(image.clone()),
            None => Screenshot::primary_window(),
        };
        commands.spawn(shot).observe(save_to_disk(path.clone()));
    }
    // Quitting before the picture has arrived from the graphics card loses it.
    let saved = || std::fs::metadata(&path).is_ok_and(|f| f.len() > 0);
    if run.shot_taken && (run.timer >= after + 30.0 || run.timer >= after + 1.0 && saved()) {
        exit.write(AppExit::Success);
    }
}

/// `--melee`: line both armies up at the middle of the map, so a worst-case
/// fight starts within seconds.
fn face_off(b: &mut Battle) {
    const GAP: f32 = 24.0;
    let middle = b.map().depth * 0.5;
    for side in 0..2u8 {
        // Plain lines; the AI may have split its army up.
        b.default_deployment(side);
        let ahead = if side == 0 { 1.0 } else { -1.0 };
        let front = b.units.iter().filter(|u| u.side == side).map(|u| u.anchor.y * ahead).fold(f32::MIN, f32::max);
        let shift = (middle * ahead - GAP * 0.5) - front;
        let moves: Vec<_> =
            b.units.iter().filter(|u| u.side == side).map(|u| (u.id, u.anchor + Vec2::Y * shift * ahead, u.facing)).collect();
        for (unit, pos, facing) in moves {
            if let Err(e) = b.issue(side, Command::Deploy { unit, pos, facing, files: None }) {
                warn!("--melee: unit {unit} stays where it was: {e:?}");
            }
        }
    }
}

fn attack_nearest(b: &mut Battle, run: bool) {
    let orders: Vec<_> = b
        .units
        .iter()
        .filter(|u| u.alive > 0 && !u.in_melee)
        .filter_map(|u| {
            let foe = b
                .units
                .iter()
                .filter(|e| e.side != u.side && e.alive > 0 && !e.is_routing())
                .min_by(|a, c| a.centroid.distance_squared(u.centroid).total_cmp(&c.centroid.distance_squared(u.centroid)))?;
            Some((u.side, Command::Attack { unit: u.id, target: foe.id, run }))
        })
        .collect();
    for (side, order) in orders {
        let _ = b.issue(side, order);
    }
}

/// `--follow`: keep the camera on the fighting (for demos and screenshots).
fn follow(cli: Res<CliArgs>, session: Res<BattleSession>, mut cam2: ResMut<Cam2d>, mut rig: ResMut<CamRig>) {
    if fixed_view(&cli, &mut cam2, &mut rig) {
        return;
    }
    let b = &session.battle;
    // A kind of unit by part of its name: the camera stays on its front rank.
    let named =
        cli.get("--unit").and_then(|name| b.units.iter().find(|u| u.alive > 0 && u.name.to_lowercase().contains(&name.to_lowercase())));
    if let Some(u) = named {
        rig.focus = u.centroid;
        cam2.center = u.centroid;
        view_args(&cli, &mut cam2, &mut rig);
        return;
    }
    if !cli.has("--follow") {
        return;
    }
    let fighting: Vec<Vec2> = b.units.iter().filter(|u| u.alive > 0 && u.in_melee).map(|u| u.centroid).collect();
    let pts: Vec<Vec2> = if fighting.is_empty() {
        b.units.iter().filter(|u| u.alive > 0 && !u.is_routing()).map(|u| u.centroid).collect()
    } else {
        fighting
    };
    keep_on(&pts, &cli, &mut cam2, &mut rig);
}

/// `--unit` and `--follow` at sea; ships go by type, name or number.
fn follow_ships(cli: Res<CliArgs>, session: Res<NavalSession>, mut cam2: ResMut<Cam2d>, mut rig: ResMut<CamRig>) {
    if fixed_view(&cli, &mut cam2, &mut rig) {
        return;
    }
    let b = &session.battle;
    if let Some(name) = cli.get("--unit").map(str::to_lowercase) {
        let is_it = |s: &&naval_core::Ship| {
            s.id.to_string() == name || s.name.to_lowercase().contains(&name) || b.def_of(s.id).id == name && s.in_the_fight()
        };
        if let Some(s) = b.ships.iter().find(is_it) {
            (rig.focus, cam2.center) = (s.pos, s.pos);
            view_args(&cli, &mut cam2, &mut rig);
            return;
        }
    }
    if !cli.has("--follow") {
        return;
    }
    let of = |f: &dyn Fn(&naval_core::Ship) -> bool| b.ships.iter().filter(|s| s.in_the_fight() && f(s)).map(|s| s.pos).collect::<Vec<_>>();
    let boarding = of(&|s| b.grappled(s.id));
    keep_on(if boarding.is_empty() { of(&|_| true) } else { boarding }.as_slice(), &cli, &mut cam2, &mut rig);
}

/// A fixed viewpoint, `--focus`, makes screenshots and frame times comparable.
fn fixed_view(cli: &CliArgs, cam2: &mut Cam2d, rig: &mut CamRig) -> bool {
    let fixed = cli.get("--focus").and_then(|s| {
        let (x, y) = s.split_once(',')?;
        Some(Vec2::new(x.parse().ok()?, y.parse().ok()?))
    });
    if let Some(p) = fixed {
        (rig.focus, cam2.center) = (p, p);
        view_args(cli, cam2, rig);
    }
    fixed.is_some()
}

/// Moves the camera to the middle of these places.
fn keep_on(pts: &[Vec2], cli: &CliArgs, cam2: &mut Cam2d, rig: &mut CamRig) {
    if pts.is_empty() {
        return;
    }
    let c = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
    // The one nearest the middle: the middle itself may be empty ground.
    let target = pts.iter().copied().min_by(|a, b| a.distance_squared(c).total_cmp(&b.distance_squared(c))).unwrap_or(c);
    rig.focus = rig.focus.lerp(target, 0.05);
    cam2.center = cam2.center.lerp(target, 0.05);
    view_args(cli, cam2, rig);
}

/// `--dist`, `--pitch`, `--yaw` (3D) and `--zoom` (2D).
fn view_args(cli: &CliArgs, cam2: &mut Cam2d, rig: &mut CamRig) {
    if let Some(d) = cli.get("--dist").and_then(|s| s.parse().ok()) {
        rig.dist = d;
    }
    if let Some(p) = cli.get("--pitch").and_then(|s| s.parse().ok()) {
        rig.pitch = p;
    }
    if let Some(y) = cli.get("--yaw").and_then(|s| s.parse().ok()) {
        rig.yaw = y;
    }
    if let Some(z) = cli.get("--zoom").and_then(|s| s.parse().ok()) {
        cam2.scale = z;
    }
}
