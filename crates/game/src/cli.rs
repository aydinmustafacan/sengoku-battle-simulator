//! Developer command line: quick-start battles, spectate, screenshots.
//!
//!   battle-sim --quick [--3d] [--map STEM] [--scenario STEM] [--spectate]
//!              [--weather rain|fog] [--night] [--speed N]
//!              [--screenshot out.png --after SECONDS]
use game_ui::menu::{quick_setup, start_battle, StartArgs};
use game_core::args::CliArgs;
use game_core::camera::{Cam2d, CamRig};
use game_core::state::*;
use ai::Difficulty;
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use sim_core::*;
use sim_core::Command;

/// Progress of the CLI's one-shot actions (quick start, screenshot).
#[derive(Resource, Default)]
struct CliRun {
    started: bool,
    timer: f32,
    shot_taken: bool,
}

pub struct CliPlugin;

impl Plugin for CliPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CliRun>()
            .add_systems(Update, (quick_start.run_if(in_state(AppState::Menu)), screenshot, follow.after(game_core::bridge::SimSet).run_if(in_state(AppState::Battle))));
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
    let (mut setup, title, tutorial) = if let Some(sc) = cli.get("--scenario").and_then(|s| content.scenarios.iter().find(|(st, _)| st == s)) {
        let sc = &sc.1;
        let map = content.map(&sc.map).cloned().unwrap_or_else(|| content.maps[0].1.clone());
        (
            BattleSetup { map, armies: sc.armies.clone(), seed, weather: sc.weather, time_of_day: sc.time_of_day, time_limit_s: sc.time_limit_s },
            sc.name.clone(),
            sc.tutorial,
        )
    } else {
        (quick_setup(&content, cli.get("--map"), seed, cli.get("--budget").and_then(|b| b.parse().ok()).unwrap_or(8000)), "Quick battle".to_string(), false)
    };
    match cli.get("--weather") {
        Some("rain") => setup.weather = Weather::Rain,
        Some("fog") => setup.weather = Weather::Fog,
        _ => {}
    }
    if cli.has("--night") {
        setup.time_of_day = TimeOfDay::Night;
    }
    if cli.has("--dusk") {
        setup.time_of_day = TimeOfDay::Dusk;
    }
    start_battle(&mut commands, &content, StartArgs { setup, title, difficulty: Difficulty::Normal, tutorial, fog: true, spectate: cli.has("--spectate") });
    next_view.set(if cli.has("--3d") { ViewMode::ThreeD } else { ViewMode::TwoD });
    next.set(AppState::Battle);
}

fn screenshot(cli: Res<CliArgs>, mut run: ResMut<CliRun>, time: Res<Time>, mut commands: Commands, br: Option<ResMut<BattleRes>>, mut exit: MessageWriter<AppExit>) {
    let Some(path) = cli.get("--screenshot").map(String::from) else { return };
    let Some(mut br) = br else { return };
    if run.timer == 0.0 {
        if let Some(sp) = cli.get("--speed").and_then(|s| s.parse().ok()) {
            br.speed = sp;
        }
        if br.battle.phase == Phase::Deployment && cli.has("--spectate") {
            let _ = br.battle.issue(0, Command::StartBattle);
        }
    }
    run.timer += time.delta_secs();
    let after: f32 = cli.get("--after").and_then(|s| s.parse().ok()).unwrap_or(5.0);
    if !run.shot_taken && run.timer >= after {
        run.shot_taken = true;
        commands.spawn(Screenshot::primary_window()).observe(save_to_disk(path));
    }
    if run.shot_taken && run.timer >= after + 2.0 {
        exit.write(AppExit::Success);
    }
}

/// `--follow`: keep the camera on the fighting (for demos and screenshots).
fn follow(
    cli: Res<CliArgs>,
    br: Res<BattleRes>,
    mut cam2: ResMut<Cam2d>,
    mut rig: ResMut<CamRig>,
) {
    if !cli.has("--follow") {
        return;
    }
    let b = &br.battle;
    let fighting: Vec<Vec2> = b.units.iter().filter(|u| u.alive > 0 && u.in_melee).map(|u| u.centroid).collect();
    let pts: Vec<Vec2> = if fighting.is_empty() {
        b.units.iter().filter(|u| u.alive > 0 && !u.is_routing()).map(|u| u.centroid).collect()
    } else {
        fighting
    };
    if pts.is_empty() {
        return;
    }
    let c = pts.iter().copied().sum::<Vec2>() / pts.len() as f32;
    let target = if let Some(i) = pts.iter().position(|p| p.distance(c) < 1e9) { pts[i].lerp(c, 0.5) } else { c };
    rig.focus = rig.focus.lerp(target, 0.05);
    cam2.center = cam2.center.lerp(target, 0.05);
    if let Some(d) = cli.get("--dist").and_then(|s| s.parse().ok()) {
        rig.dist = d;
    }
    if let Some(p) = cli.get("--pitch").and_then(|s| s.parse().ok()) {
        rig.pitch = p;
    }
    if let Some(z) = cli.get("--zoom").and_then(|s| s.parse().ok()) {
        cam2.scale = z;
    }
}
