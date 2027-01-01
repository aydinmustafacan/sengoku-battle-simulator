//! `--render-bench profile|effects|presets|lods|plants|sea|gate`: what each part of the 3D view costs.
//! `gate` only measures the game as it is, and fails if that is over [`BUDGET`];
//! `tools/perf.sh` runs it from several viewpoints.
//!
//! Switches renderer settings on and off within one running battle and prints
//! the frame time of each. The cases take turns, round after round, and are
//! compared with the baseline of the same round, so the battle moving on
//! affects them all alike. Every other round runs backwards, so that no case
//! always follows the same one. Look at the fighting. Use it with `--melee --spectate --3d`:
//!
//!   battle-sim --quick --melee --budget 30000 --3d --spectate --mute --seed 7
//!              --focus 640,500 --dist 110 --pitch 0.4 --offscreen 1920x1080
//!              --render-bench lods
//!
//! It works at sea too, with `--naval` or `--naval-scenario`; `sea` is the table
//! made for that, and `tools/naval_views.sh` has places worth looking at.
use bevy::prelude::*;
use bevy::render::{Render, RenderApp, RenderSystems};
use game_core::args::CliArgs;
use game_core::graphics::Graphics;
use game_core::session::{BattleSession, SimClock};
use game_core::state::AppState;
use game_render::tuning::{AntiAlias, LodCounts, LodPlan, Reflections, RenderTuning, Soldiers, SOLDIER_LODS};
use naval_session::NavalSession;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::Instant;

/// Seconds of battle before measuring, for the armies to meet.
const WARM_UP: f32 = 4.0;
/// Game speed while measuring, so that the battle changes little and can't end.
/// Soldiers still move every frame.
const SPEED: f32 = 0.2;
/// Frames ignored after each switch, while meshes and buffers settle.
const SETTLE: u32 = 40;
const FRAMES: u32 = 45;
/// Slow cases are cut short after this many seconds.
const CASE_TIME: f32 = 1.5;
/// The first round compiles pipelines and doesn't count.
const ROUNDS: usize = 5;
/// Milliseconds a frame may take: 60 frames a second.
const BUDGET: f64 = 16.6;

/// Milliseconds: whole frame, main world, render world.
type Sample = [f64; 3];

struct Case {
    name: &'static str,
    tuning: RenderTuning,
    samples: Vec<Sample>,
    counts: LodCounts,
}

#[derive(Resource)]
struct Bench {
    cases: Vec<Case>,
    case: usize,
    round: usize,
    frame: u32,
    /// Frames measured and what they add up to.
    measured: u32,
    sum: Sample,
    case_time: f32,
    timer: f32,
}

/// Nanoseconds the render world spent on its latest frame, waiting included.
#[derive(Resource, Clone, Default)]
struct RenderTime(Arc<AtomicU64>);
#[derive(Resource)]
struct Started(Instant);
/// Nanoseconds the main world spent on its latest frame.
#[derive(Resource, Default)]
struct MainTime(u64);

pub struct RenderBenchPlugin;

impl Plugin for RenderBenchPlugin {
    fn build(&self, app: &mut App) {
        let Some(cases) = app.world().resource::<CliArgs>().get("--render-bench").map(cases) else { return };
        let render_time = RenderTime::default();
        app.insert_resource(Bench { cases, case: 0, round: 0, frame: 0, measured: 0, sum: [0.0; 3], case_time: 0.0, timer: 0.0 })
            .insert_resource(render_time.clone())
            .insert_resource(Started(Instant::now()))
            .init_resource::<MainTime>()
            .add_systems(First, |mut s: ResMut<Started>| s.0 = Instant::now())
            .add_systems(Last, |s: Res<Started>, mut t: ResMut<MainTime>| t.0 = s.0.elapsed().as_nanos() as u64)
            .add_systems(PreUpdate, bench.run_if(in_state(AppState::Battle).or_else(in_state(AppState::NavalBattle))))
            .add_systems(OnEnter(AppState::Results), battle_over)
            .add_systems(OnEnter(AppState::NavalResults), battle_over);
        if let Some(render) = app.get_sub_app_mut(RenderApp) {
            render
                .insert_resource(render_time)
                .insert_resource(Started(Instant::now()))
                .add_systems(Render, (|mut s: ResMut<Started>| s.0 = Instant::now()).before(RenderSystems::ExtractCommands))
                .add_systems(
                    Render,
                    (|s: Res<Started>, t: Res<RenderTime>| t.0.store(s.0.elapsed().as_nanos() as u64, Relaxed))
                        .after(RenderSystems::PostCleanup),
                );
        }
    }
}

fn cases(which: &str) -> Vec<Case> {
    // Not what this player chose, so that results can be compared.
    let base = RenderTuning::default;
    let lods = |lods| RenderTuning { lods, ..base() };
    let effects = |bloom, occlusion| RenderTuning { bloom, occlusion, ..base() };
    let list = match which {
        "profile" => vec![
            ("as shipped", base()),
            ("soldiers not updated", RenderTuning { soldiers: Soldiers::Frozen, ..base() }),
            ("soldiers hidden", RenderTuning { soldiers: Soldiers::Hidden, ..base() }),
            ("soldiers cast no shadows", RenderTuning { soldier_shadows: 0.0, ..base() }),
            ("soldier shadows to 100 m", RenderTuning { soldier_shadows: 100.0, ..base() }),
            ("all shadows to 200 m", RenderTuning { shadow_distance: 200.0, ..base() }),
            ("no shadows", RenderTuning { shadow_distance: 0.0, ..base() }),
            ("2 shadow cascades", RenderTuning { cascades: 2, ..base() }),
            ("far soldiers at full rate", RenderTuning { half_rate: false, ..base() }),
            ("culling on both sides", RenderTuning { gpu_culling: false, ..base() }),
            ("no anti-aliasing", RenderTuning { anti_alias: AntiAlias::None, ..base() }),
            ("FXAA", RenderTuning { anti_alias: AntiAlias::Fxaa, ..base() }),
            // Ambient occlusion doesn't work with it.
            ("MSAA, no occlusion", RenderTuning { anti_alias: AntiAlias::Msaa, occlusion: false, ..base() }),
            ("no plants", RenderTuning { plants: false, ..base() }),
            ("no grass", RenderTuning { grass: false, ..base() }),
        ],
        "effects" => vec![
            ("as shipped", base()),
            ("neither", effects(false, false)),
            ("bloom", effects(true, false)),
            ("ambient occlusion", effects(false, true)),
            ("both", effects(true, true)),
        ],
        "presets" => vec![
            ("medium, as shipped", base()),
            ("low", RenderTuning::of(Graphics::LOW)),
            ("medium without occlusion", RenderTuning { occlusion: false, ..base() }),
            ("high", RenderTuning::of(Graphics::HIGH)),
            ("ultra", RenderTuning::of(Graphics::ULTRA)),
        ],
        "gate" => vec![("as shipped", base())],
        "plants" => vec![
            ("as shipped", base()),
            ("no plants", RenderTuning { plants: false, ..base() }),
            ("simpler at half as far", RenderTuning { plant_lods: 0.5, ..base() }),
            ("simpler at twice as far", RenderTuning { plant_lods: 2.0, ..base() }),
            ("no occlusion", RenderTuning { occlusion: false, ..base() }),
        ],
        "sea" => vec![
            ("as shipped", base()),
            ("no reflections", RenderTuning { reflections: Reflections::Never, ..base() }),
            ("reflections, always", RenderTuning { reflections: Reflections::Always, ..base() }),
            ("crews not updated", RenderTuning { soldiers: Soldiers::Frozen, ..base() }),
            ("crews hidden", RenderTuning { soldiers: Soldiers::Hidden, ..base() }),
            ("no shadows", RenderTuning { shadow_distance: 0.0, ..base() }),
            ("2 shadow cascades", RenderTuning { cascades: 2, ..base() }),
            ("no anti-aliasing", RenderTuning { anti_alias: AntiAlias::None, ..base() }),
            ("neither bloom nor occlusion", effects(false, false)),
            ("no plants", RenderTuning { plants: false, ..base() }),
        ],
        "lods" => vec![
            ("as shipped", base()),
            ("everyone at level 0", lods(LodPlan::only(0))),
            ("everyone at level 1", lods(LodPlan::only(1))),
            ("everyone at level 2", lods(LodPlan::only(2))),
            ("everyone at level 3", lods(LodPlan::only(3))),
            ("everyone at level 4", lods(LodPlan::only(4))),
            ("half the distances", lods(LodPlan(SOLDIER_LODS.0.map(|d| d * 0.5)))),
            ("twice the distances", lods(LodPlan(SOLDIER_LODS.0.map(|d| d * 2.0)))),
        ],
        other => {
            eprintln!("--render-bench takes 'profile', 'effects', 'presets', 'lods', 'plants', 'sea' or 'gate', not '{other}'");
            std::process::exit(2);
        }
    };
    list.into_iter().map(|(name, tuning)| Case { name, tuning, samples: Vec::new(), counts: LodCounts::default() }).collect()
}

#[allow(clippy::too_many_arguments)]
fn bench(
    mut b: ResMut<Bench>,
    time: Res<Time<Real>>,
    (land, sea): (Option<Res<BattleSession>>, Option<Res<NavalSession>>),
    mut clock: ResMut<SimClock>,
    main: Res<MainTime>,
    render: Res<RenderTime>,
    counts: Res<LodCounts>,
    mut tuning: ResMut<RenderTuning>,
    mut exit: MessageWriter<AppExit>,
) {
    let b = &mut *b;
    clock.speed = SPEED;
    let current = if b.round.is_multiple_of(2) { b.case } else { b.cases.len() - 1 - b.case };
    b.timer += time.delta_secs();
    if b.timer < WARM_UP || b.round == ROUNDS {
        return;
    }
    if b.frame == 0 {
        *tuning = b.cases[current].tuning.clone();
        (b.sum, b.measured, b.case_time) = ([0.0; 3], 0, 0.0);
    } else if b.frame > SETTLE || (b.case_time > CASE_TIME && b.frame > 3) {
        b.measured += 1;
        for (sum, ms) in b.sum.iter_mut().zip([time.delta_secs_f64() * 1e3, main.0 as f64 / 1e6, render.0.load(Relaxed) as f64 / 1e6]) {
            *sum += ms;
        }
    }
    b.frame += 1;
    b.case_time += time.delta_secs();
    if b.measured < FRAMES && (b.measured < 3 || b.case_time < CASE_TIME) {
        return;
    }
    let case = &mut b.cases[current];
    case.counts = counts.clone();
    if b.round > 0 {
        case.samples.push(b.sum.map(|ms| ms / b.measured as f64));
    }
    b.frame = 0;
    b.case += 1;
    if b.case == b.cases.len() {
        b.case = 0;
        b.round += 1;
    }
    if b.round == ROUNDS {
        // Whichever kind of battle this is.
        let men = land.map_or(0, |s| s.battle.soldiers.len()).max(sea.map_or(0, |s| s.battle.men.len()));
        exit.write(judge(&b.cases, men));
    }
}

/// Reports, and fails if the game as it is takes too long.
fn judge(cases: &[Case], men: usize) -> AppExit {
    report(cases, men);
    let frame = median(cases[0].samples.iter().map(|s| s[0]).collect());
    if cases.len() == 1 && frame > BUDGET {
        eprintln!("FAIL: {frame:.2} ms a frame is over the budget of {BUDGET} ms");
        return AppExit::error();
    }
    AppExit::Success
}

fn battle_over(b: Res<Bench>, (land, sea): (Option<Res<BattleSession>>, Option<Res<NavalSession>>), mut exit: MessageWriter<AppExit>) {
    if b.round == ROUNDS {
        return;
    }
    // A castle that falls on its garrison ends the battle. What was measured counts.
    let enough = b.cases.iter().all(|c| c.samples.len() >= 2);
    eprintln!("--render-bench: the battle ended after {} of {ROUNDS} rounds", b.round);
    let men = land.map_or(0, |s| s.battle.soldiers.len()).max(sea.map_or(0, |s| s.battle.men.len()));
    exit.write(if enough { judge(&b.cases, men) } else { AppExit::error() });
}

fn median(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    let n = v.len();
    (v[(n - 1) / 2] + v[n / 2]) / 2.0
}

fn report(cases: &[Case], soldiers: usize) {
    println!("{soldiers} soldiers; medians of {} rounds of up to {FRAMES} frames, in ms", cases[0].samples.len());
    println!("'vs base' compares within each round, with its lowest and highest value");
    println!(
        "{:<27}{:>7}{:>7}{:>8}{:>9}  {:<16}{:>9}  soldiers and plants per level",
        "case", "frame", "main", "render", "vs base", "", "Mtris"
    );
    let base: Vec<f64> = cases[0].samples.iter().map(|s| s[0]).collect();
    for c in cases {
        let [frame, main, render] = [0, 1, 2].map(|k| median(c.samples.iter().map(|s| s[k]).collect()));
        let diffs: Vec<f64> = c.samples.iter().zip(&base).map(|(s, b)| s[0] - b).collect();
        let (lo, hi) = diffs.iter().fold((f64::MAX, f64::MIN), |(l, h), d| (l.min(*d), h.max(*d)));
        println!(
            "{:<27}{frame:>7.2}{main:>7.2}{render:>8.2}{:>+9.2}  {:<16}{:>9.2}  {:?} {:?}",
            c.name,
            median(diffs),
            format!("({lo:+.1} to {hi:+.1})"),
            c.counts.triangles as f64 / 1e6,
            c.counts.soldiers,
            c.counts.plants,
        );
    }
}
