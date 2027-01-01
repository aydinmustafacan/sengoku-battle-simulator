//! Scripted input for automated play-testing.
//!
//!   battle-sim --input-script assets/scripts/smoke.ron [--script-out DIR] [--script-report FILE]
//!
//! A script is a list of steps that move a virtual mouse, press buttons and
//! keys, click UI widgets by label, and check the results. The events are
//! written as ordinary window events (`CursorMoved`, `MouseButtonInput`,
//! `KeyboardInput`, `MouseWheel`, `MouseMotion`) before Bevy's input systems
//! run, so the game and the egui UI handle them exactly like real input.
//!
//! While a script runs it owns the input: real mouse and keyboard events are
//! dropped, and the game advances a fixed 1/60 s per frame, so a script run
//! is repeatable. The header can launch a battle (`launch: ["--quick", ...]`)
//! and fix the window size.
//!
//! The whole script is checked before it starts (see `validate.rs`): unknown
//! fields, flags, keys and unit types are reported with their line, and the
//! game exits with code 2.
//!
//! Output goes to `--script-out` (default `target/script-runs/<script name>`):
//! `report.txt`, the script's screenshots, and a screenshot plus a unit dump
//! for every failed check. The game exits with code 0 if every check passed,
//! 1 otherwise (unless `keep_open: true`).
use crate::naval::{self, ShipCond, ShipRef};
use crate::validate::{cond_units, Loaded};
use bevy::camera::RenderTarget;
use bevy::input::keyboard::{Key, KeyboardFocusLost, KeyboardInput};
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::render::view::screenshot::{save_to_disk, Screenshot};
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorMoved, PrimaryWindow, WindowEvent};
use bevy_egui::{EguiContext, PrimaryEguiContext};
use game_core::camera::Cam2d;
use game_core::camera::CamRig;
use game_core::camera::*;
use game_core::input::ScriptCursor;
use game_core::session::*;
use game_core::state::*;
use game_ui::uitarget::{self, UiTarget};
use naval_session::NavalSession;
use serde::{Deserialize, Serialize};
use sim_core::{MoraleState, Order, Phase, UnitId, DT};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const FRAME_DT: f64 = 1.0 / 60.0;

// ------------------------------------------------------------------ format

/// A unit, found by name or by its place in its army's list (generals excluded).
#[derive(Deserialize, Clone, Debug)]
pub enum UnitRef {
    /// The player's unit with this name, as on its card: "Katana Samurai I".
    OwnNamed(String),
    /// The enemy unit with this name.
    EnemyNamed(String),
    /// n-th non-general unit of the player's army.
    Own(u32),
    /// n-th non-general unit of the enemy army.
    Enemy(u32),
    /// The player's general.
    General,
    /// Raw unit id.
    Id(u32),
    /// The visible enemy unit nearest the player's army.
    SeenEnemy,
}

/// A place on screen or on the battlefield.
#[derive(Deserialize, Clone, Debug)]
pub enum Point {
    /// Logical window pixels from the top-left corner.
    Screen(f32, f32),
    /// Fractions of the window size (0.5, 0.5 = centre).
    ScreenFrac(f32, f32),
    /// Sim coordinates in metres (y grows to the north).
    World(f32, f32),
    /// The soldier of the unit nearest its centre.
    At(UnitRef),
    /// Offset from the unit's anchor, in metres: (right, forward) relative to its facing.
    Rel(UnitRef, f32, f32),
    /// The middle of a ship, and a place off her: metres (to starboard, ahead).
    Ship(ShipRef),
    OffShip(ShipRef, f32, f32),
    /// The centre of a UI widget, by label.
    Ui(String),
    /// A place on a UI widget, as fractions of its size (0, 0 = top left).
    UiAt(String, f32, f32),
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Btn {
    Left,
    Right,
    Middle,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum OrderKind {
    Idle,
    Move,
    Attack,
    /// Against a piece of a castle.
    Assault,
    Flee,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum View {
    TwoD,
    ThreeD,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum BattlePhase {
    Deployment,
    Battle,
    Ended,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Screen {
    Menu,
    Battle,
    Results,
    NavalBattle,
    NavalResults,
}

#[derive(Deserialize, Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// The player's side won.
    Player,
    Enemy,
    Draw,
}

#[derive(Deserialize, Clone, Debug)]
pub enum Cond {
    SelectionCount(usize),
    Selected(UnitRef),
    Hovered(UnitRef),
    Order(UnitRef, OrderKind),
    Attacking(UnitRef, UnitRef),
    /// The unit's move order (or its anchor when idle) is within `r` metres of the point.
    DestNear(UnitRef, Point, f32),
    AnchorNear(UnitRef, Point, f32),
    /// Facing within `deg` degrees of the direction (x, y).
    Facing(UnitRef, f32, f32, f32),
    FilesBetween(UnitRef, u32, u32),
    Running(UnitRef, bool),
    /// What it was told: `Walk`, `Trot`, `Canter` or `Gallop` (a run on foot).
    Gait(UnitRef, sim_core::Gait),
    /// This many orders wait for the unit to finish its present one.
    Queued(UnitRef, usize),
    FireAtWill(UnitRef, bool),
    /// Soldiers still fighting in the unit, inclusive.
    AliveBetween(UnitRef, u32, u32),
    /// Morale points, inclusive (steady units have roughly 30 to 80).
    MoraleBetween(UnitRef, f32, f32),
    /// `Steady`, `Wavering`, `Routing` or `Shattered`.
    Morale(UnitRef, MoraleState),
    /// Running away: `Routing` or `Shattered`.
    Routing(UnitRef, bool),
    GroupSize(usize, usize),
    Paused(bool),
    Speed(f32),
    View(View),
    /// Photo mode is on, and how many pictures it has saved.
    PhotoMode(bool),
    Pictures(usize),
    /// The flight before a battle is on.
    Intro(bool),
    Phase(BattlePhase),
    /// The battle is over with this result.
    Winner(Outcome),
    /// Which screen the app is on.
    Screen(Screen),
    /// No player command has been rejected since the last `ClearErrors`.
    NoCommandErrors,
    /// The cursor is over an egui panel.
    OverUi(bool),
    /// A UI widget with this label was drawn last frame.
    UiVisible(String),
    UiEnabled(String),
    /// A toggle widget (selectable label, checkbox) is on/off.
    UiSelected(String, bool),
    /// At least this many pieces of the castle have been broken or burnt down.
    PiecesFallen(usize),
    /// So many pieces of the castle are on fire.
    PiecesAlight(usize),
    /// The unit is on this storey, 0 outside the castle.
    Storey(UnitRef, u8),
    /// Something about a ship, in a battle at sea. Of the checks above and below,
    /// those that name no unit work there too.
    Ship(ShipRef, ShipCond),
    /// The unit reference resolves (e.g. an enemy is in sight).
    Exists(UnitRef),
    /// Exact sim state, as written at the end of a recording.
    BattleTick(u64),
    BattleHash(String),
    /// The condition fails. It still has to make sense: a named unit that is
    /// not in the battle is an error, not a success.
    Not(Box<Cond>),
    All(Vec<Cond>),
    Any(Vec<Cond>),
}

/// One frame of recorded raw input (see `record.rs`).
#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(deny_unknown_fields)]
pub struct RawFrame {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub motion: Option<(f32, f32)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buttons: Vec<(Btn, bool)>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<(String, bool)>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<f32>,
    /// Trackpad scrolling, in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel_px: Option<f32>,
}

#[derive(Deserialize, Clone, Debug)]
pub enum Step {
    Wait(f32),
    WaitFrames(u32),
    /// Print a heading; failures below it quote it.
    Log(String),
    MoveMouse(Point),
    Click(Btn, Point),
    DoubleClick(Btn, Point),
    /// Press at the first point, move to the second over `secs`, release.
    Drag(Btn, Point, Point, f32),
    Press(Btn),
    Release(Btn),
    /// Left-click a UI widget by label (shortcut for `Click(Left, Ui(label))`
    /// that also checks the widget is enabled).
    ClickUi(String),
    /// Tap a key; `Chord` holds the earlier keys while tapping the last.
    Key(String),
    Chord(Vec<String>),
    KeyDown(String),
    KeyUp(String),
    /// Hold a key for some seconds (camera panning).
    Hold(String, f32),
    /// Mouse wheel, in lines (positive = away from the user = zoom in).
    Scroll(f32),
    /// Camera helper (not player input): centre the view on a point.
    Focus(Point),
    /// Check now, retrying for up to 1 s (orders take effect on the next sim tick).
    Expect(Cond),
    /// Like `Expect`, but a failure ends the script: for things the following
    /// steps can't do without.
    Require(Cond),
    /// Check exactly now, without retrying (for recorded end states).
    ExpectNow(Cond),
    /// Wait until the condition holds, failing after the timeout.
    WaitUntil(Cond, f32),
    ClearErrors,
    /// Set the game speed directly (not player input), beyond the HUD's limits
    /// if need be. Doesn't pause or unpause.
    SetSpeed(f32),
    /// Simulate exactly this many ticks (20 per game second) as fast as
    /// possible, whatever the speed. Fails if the battle isn't running or ends.
    RunTicks(u32),
    /// Do the steps this many times.
    Repeat(u32, Vec<Step>),
    /// Do the steps of another file, `(steps: [...])`, found relative to this one.
    Include(String),
    /// Print both armies or fleets (index, name, position, facing, order and more).
    DumpUnits,
    /// Print every UI widget drawn last frame.
    DumpUi,
    /// Relative paths go into the output directory. `{}` in one becomes the
    /// number of the picture, so that `Repeat` makes a sequence.
    Screenshot(String),
    /// One frame of recorded input.
    Raw(RawFrame),
    Quit,
}

#[derive(Deserialize, Debug)]
#[serde(deny_unknown_fields)]
pub struct Script {
    #[serde(default)]
    pub name: String,
    /// Command-line arguments applied before the script starts, e.g.
    /// `["--quick", "--map", "open_plains", "--seed", "3"]`.
    #[serde(default)]
    pub launch: Vec<String>,
    /// Logical window size to use.
    #[serde(default)]
    pub window: Option<(f32, f32)>,
    /// Advance the game a fixed 1/60 s per frame (repeatable runs).
    #[serde(default = "yes")]
    pub fixed_time: bool,
    /// Also cap the frame rate at 60 so game time matches wall time.
    #[serde(default)]
    pub realtime: bool,
    /// Start on the very first frame (recordings) instead of waiting for
    /// the battle (or menu) to settle.
    #[serde(default)]
    pub immediate: bool,
    /// Let real mouse/keyboard input through as well.
    #[serde(default)]
    pub allow_real_input: bool,
    /// Log the screen position of every click.
    #[serde(default)]
    pub verbose: bool,
    #[serde(default)]
    pub keep_open: bool,
    pub steps: Vec<Step>,
}

fn yes() -> bool {
    true
}

pub fn ron_options() -> ron::Options {
    ron::Options::default().with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
}

// ------------------------------------------------------------------ runner

#[derive(Resource)]
pub struct ScriptRunner {
    script: Script,
    path: String,
    /// Where each step stands in the source, as `file:line`.
    places: Vec<String>,
    /// The latest `Log` heading.
    section: String,
    out_dir: PathBuf,
    report: PathBuf,
    wait_for_battle: bool,
    idx: usize,
    /// Frame counter / timer inside the current step.
    frame: u32,
    t: f32,
    frames_total: u64,
    drag: Option<(Vec2, Vec2)>,
    drag_at_end: bool,
    /// UI clicks: the target's rect last frame (it must hold still), and the
    /// frame at which the cursor was moved onto it.
    ui_last: Option<bevy_egui::egui::Rect>,
    click_at: Option<u32>,
    /// `RunTicks`: the tick to reach, and the speed to restore.
    run_ticks: Option<(u64, f32)>,
    started: Option<f32>,
    passed: u32,
    failed: u32,
    fail_shots: u32,
    /// Pictures that the script asked for.
    shots: u32,
    lines: Vec<String>,
    done: Option<f32>,
}

impl ScriptRunner {
    /// `file:line` of the current step.
    fn place(&self) -> &str {
        self.places.get(self.idx).map_or("end", String::as_str)
    }
}

pub struct ScriptPlugin;

/// The script driver (it writes synthetic input before `InputSystems`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScriptSet;

impl Plugin for ScriptPlugin {
    fn build(&self, app: &mut App) {
        let args: Vec<String> = std::env::args().collect();
        let get = |k: &str| args.iter().position(|a| a == k).and_then(|i| args.get(i + 1)).cloned();
        let Some(path) = get("--input-script") else { return };
        let Loaded { script, places } =
            crate::validate::load(Path::new(&path), app.world().resource::<Content>()).unwrap_or_else(|problems| {
                for p in problems {
                    println!("[script] FAIL {p}");
                }
                std::process::exit(2);
            });
        let stem = Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "script".into());
        let out_dir = get("--script-out").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("target/script-runs").join(&stem));
        let _ = std::fs::create_dir_all(&out_dir);
        // Old failure screenshots would be mistaken for this run's.
        if let Ok(rd) = std::fs::read_dir(&out_dir) {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with("fail_step") && n.ends_with(".png") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let report = get("--script-report").map(PathBuf::from).unwrap_or_else(|| out_dir.join("report.txt"));

        // The script's launch arguments act like extra command-line flags.
        let mut cli = app.world_mut().resource_mut::<game_core::args::CliArgs>();
        cli.args.extend(script.launch.iter().cloned());
        let wait_for_battle = cli.args.iter().any(|a| matches!(a.as_str(), "--quick" | "--scenario" | "--naval" | "--naval-scenario"));

        println!("[script] running '{}' ({} steps) from {path}, output in {}", script.name, script.steps.len(), out_dir.display());
        if script.fixed_time {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(FRAME_DT)));
        }
        if script.realtime {
            app.add_systems(Last, frame_limiter);
        }
        let window = script.window;
        app.insert_resource(ScriptCursor { active: true, pos: None })
            .add_systems(Startup, move |mut q: Query<&mut Window, With<PrimaryWindow>>| {
                let Ok(mut win) = q.single_mut() else { return };
                if let Some((w, h)) = window {
                    win.resolution.set(w, h);
                }
                // With vsync a hidden or occluded window can drop to ~1 fps on
                // macOS; game time is fixed per frame anyway, so run unthrottled.
                win.present_mode = bevy::window::PresentMode::AutoNoVsync;
            })
            .add_systems(PreUpdate, drive_script.in_set(ScriptSet).before(InputSystems))
            .insert_resource(ScriptRunner {
                script,
                path,
                places,
                section: String::new(),
                out_dir,
                report,
                wait_for_battle,
                idx: 0,
                frame: 0,
                t: 0.0,
                frames_total: 0,
                drag: None,
                drag_at_end: false,
                ui_last: None,
                click_at: None,
                run_ticks: None,
                started: None,
                passed: 0,
                failed: 0,
                fail_shots: 0,
                shots: 0,
                lines: Vec::new(),
                done: None,
            });
    }
}

/// Caps the frame rate at 60 so fixed-step game time keeps pace with the clock.
pub fn frame_limiter(mut last: Local<Option<std::time::Instant>>) {
    let target = Duration::from_secs_f64(FRAME_DT);
    if let Some(t) = *last {
        let spent = t.elapsed();
        if spent < target {
            std::thread::sleep(target - spent);
        }
    }
    *last = Some(std::time::Instant::now());
}

/// Everything a step needs to read or write.
#[derive(bevy::ecs::system::SystemParam)]
struct Io<'w, 's> {
    time: Res<'w, Time>,
    window: Query<'w, 's, (Entity, &'static Window), With<PrimaryWindow>>,
    cams: Query<'w, 's, (&'static Camera, &'static GlobalTransform), With<MainCam>>,
    /// The window, or the image of `--offscreen`.
    targets: Query<'w, 's, &'static RenderTarget, With<MainCam>>,
    mode: Option<Res<'w, State<ViewMode>>>,
    photo: Res<'w, game_core::camera::PhotoMode>,
    intro: Res<'w, game_core::camera::Intro>,
    app_state: Res<'w, State<AppState>>,
    cursor: ResMut<'w, ScriptCursor>,
    session: Option<ResMut<'w, BattleSession>>,
    selection: Option<Res<'w, Selection>>,
    fleets: Option<ResMut<'w, NavalSession>>,
    chosen: Res<'w, naval_session::Selection>,
    clock: Option<ResMut<'w, SimClock>>,
    cam2: Option<ResMut<'w, Cam2d>>,
    rig: Option<ResMut<'w, CamRig>>,
    egui_wants: Option<Res<'w, bevy_egui::input::EguiWantsInput>>,
    egui: Query<'w, 's, &'static mut EguiContext, With<PrimaryEguiContext>>,
    ev_cursor: ResMut<'w, Messages<CursorMoved>>,
    ev_button: ResMut<'w, Messages<MouseButtonInput>>,
    ev_key: ResMut<'w, Messages<KeyboardInput>>,
    ev_wheel: ResMut<'w, Messages<MouseWheel>>,
    ev_motion: ResMut<'w, Messages<MouseMotion>>,
    ev_focus: ResMut<'w, Messages<KeyboardFocusLost>>,
    /// bevy_egui reads pointer input from the `WindowEvent` mirror (as written by winit).
    ev_window: ResMut<'w, Messages<WindowEvent>>,
    exit: MessageWriter<'w, AppExit>,
    commands: Commands<'w, 's>,
}

impl Io<'_, '_> {
    /// Saves what the player would see.
    fn photograph(&mut self, path: PathBuf) {
        let shot = match self.targets.iter().next() {
            Some(RenderTarget::Image(target)) => Screenshot::image(target.handle.clone()),
            _ => Screenshot::primary_window(),
        };
        self.commands.spawn(shot).observe(save_to_disk(path));
    }

    /// Drops the real input that arrived this frame.
    fn drop_real_input(&mut self) {
        self.ev_cursor.clear();
        self.ev_button.clear();
        self.ev_key.clear();
        self.ev_wheel.clear();
        self.ev_motion.clear();
        self.ev_focus.clear();
        // Keep window lifecycle messages; drop the input mirrored there.
        let kept: Vec<WindowEvent> = self.ev_window.drain().filter(|e| !is_input_event(e)).collect();
        self.ev_window.write_batch(kept);
    }

    /// The battle at sea, if that is what is on.
    fn sea(&self) -> Option<&NavalSession> {
        let naval = matches!(self.app_state.get(), AppState::NavalBattle | AppState::NavalResults);
        self.fleets.as_deref().filter(|_| naval || self.session.is_none())
    }

    /// Tick and hash of whichever battle is on or was the last.
    fn state(&self) -> Option<(u64, u64)> {
        let land = || self.session.as_ref().map(|s| (s.battle.tick, s.battle.state_hash()));
        self.sea().map(|s| (s.battle.tick, s.battle.state_hash())).or_else(land)
    }

    fn win(&self) -> Option<(Entity, Vec2)> {
        self.window.single().ok().map(|(e, w)| (e, w.size()))
    }

    fn ui_targets(&mut self) -> Vec<UiTarget> {
        match self.egui.single_mut() {
            Ok(mut c) => uitarget::current(c.get_mut()),
            Err(_) => Vec::new(),
        }
    }

    fn ui_target(&mut self, label: &str) -> Result<UiTarget, String> {
        let all = self.ui_targets();
        uitarget::find(&all, label).ok_or_else(|| {
            let mut names: Vec<&str> = all.iter().map(|t| t.label.as_str()).collect();
            names.dedup();
            format!("no UI widget '{label}' (visible: {})", names.join(", "))
        })
    }

    /// The unit a reference names; `Err` explains why there is none.
    fn unit(&self, r: &UnitRef) -> Result<UnitId, String> {
        let session = self.session.as_ref().ok_or("no battle running")?;
        let b = &session.battle;
        let (me, foe) = (session.player, 1 - session.player);
        let nth = |side: u8, n: u32| b.units.iter().filter(|u| u.side == side && !u.is_general).nth(n as usize).map(|u| u.id);
        let named = |side: u8, name: &str| {
            let mut army = b.units.iter().filter(|u| u.side == side);
            army.clone().find(|u| u.name == name).map(|u| u.id).ok_or_else(|| {
                let names: Vec<&str> = army.by_ref().map(|u| u.name.as_str()).collect();
                format!("no unit '{name}' in that army (it has: {})", names.join(", "))
            })
        };
        let found = match r {
            UnitRef::OwnNamed(n) => return named(me, n),
            UnitRef::EnemyNamed(n) => return named(foe, n),
            UnitRef::Own(n) => nth(me, *n),
            UnitRef::Enemy(n) => nth(foe, *n),
            UnitRef::General => b.general_unit(me).map(|u| u.id),
            UnitRef::Id(i) => b.units.get(*i as usize).map(|u| u.id),
            UnitRef::SeenEnemy => {
                let own: Vec<Vec2> = b.units.iter().filter(|u| u.side == me && u.alive > 0).map(|u| u.centroid).collect();
                let c = own.iter().copied().sum::<Vec2>() / own.len().max(1) as f32;
                b.units
                    .iter()
                    .filter(|u| u.side != me && u.alive > 0 && session.unit_visible(u.id))
                    .min_by(|a, d| a.centroid.distance_squared(c).total_cmp(&d.centroid.distance_squared(c)))
                    .map(|u| u.id)
            }
        };
        found.ok_or_else(|| format!("no unit {r:?}"))
    }

    /// The battlefield point that `p` names; `Err` explains why there is none.
    fn world(&self, p: &Point) -> Result<Vec2, String> {
        if let (Some(session), Some(clock)) = (self.sea(), &self.clock) {
            return match p {
                Point::World(x, y) => Ok(Vec2::new(*x, *y)),
                Point::Ship(r) => naval::place(session, clock, r),
                Point::OffShip(r, right, ahead) => Ok(naval::ship(session, r)?.to_world(Vec2::new(*right, *ahead))),
                _ => Err(format!("{p:?} is not a place at sea")),
            };
        }
        let (Some(session), Some(clock)) = (&self.session, &self.clock) else { return Err("no battle running".into()) };
        let b = &session.battle;
        match p {
            Point::World(x, y) => Ok(Vec2::new(*x, *y)),
            Point::At(r) => {
                let u = &b.units[self.unit(r)? as usize];
                b.soldiers
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.unit == u.id && s.alive())
                    .map(|(i, _)| clock.soldier_pos(&session.battle, i))
                    .min_by(|a, c| a.distance_squared(u.centroid).total_cmp(&c.distance_squared(u.centroid)))
                    .ok_or_else(|| format!("{} has no soldiers left", u.name))
            }
            Point::Rel(r, dx, dy) => {
                let u = &b.units[self.unit(r)? as usize];
                Ok(u.anchor + sim_core::math::local_to_world(Vec2::new(*dx, *dy), u.facing))
            }
            Point::Screen(..) | Point::ScreenFrac(..) | Point::Ui(_) | Point::UiAt(..) | Point::Ship(_) | Point::OffShip(..) => {
                Err(format!("{p:?} is not a battlefield point"))
            }
        }
    }

    /// Where a point is on screen; `Err` explains why it can't be clicked.
    fn screen(&mut self, p: &Point) -> Result<Vec2, String> {
        let (_, size) = self.win().ok_or("no window")?;
        let s = match p {
            Point::Screen(x, y) => Vec2::new(*x, *y),
            Point::ScreenFrac(x, y) => Vec2::new(*x, *y) * size,
            Point::Ui(label) => {
                let c = self.ui_target(label)?.rect.center();
                Vec2::new(c.x, c.y)
            }
            Point::UiAt(label, fx, fy) => {
                let r = self.ui_target(label)?.rect;
                Vec2::new(r.min.x + fx * r.width(), r.min.y + fy * r.height())
            }
            _ => {
                let w = self.world(p)?;
                let mode = self.mode.as_ref().map(|m| *m.get()).unwrap_or(ViewMode::TwoD);
                let spot = match (self.sea(), mode) {
                    (Some(_), ViewMode::TwoD) => w.extend(0.0),
                    (Some(_), ViewMode::ThreeD) => Vec3::new(w.x, 0.5, -w.y),
                    (None, _) => sim_to_world(mode, &self.session.as_ref().ok_or("no battle")?.land.shape, w, 1.0),
                };
                let (cam, gt) = self.cams.single().map_err(|_| "no main camera")?;
                cam.world_to_viewport(gt, spot).map_err(|e| format!("{p:?} is not visible: {e:?}"))?
            }
        };
        if s.x < 0.0 || s.y < 0.0 || s.x > size.x || s.y > size.y {
            return Err(format!("{p:?} is off screen at ({:.0}, {:.0})", s.x, s.y));
        }
        Ok(s)
    }

    fn move_to(&mut self, s: Vec2, motion: bool) {
        let Some((window, _)) = self.win() else { return };
        let delta = self.cursor.pos.map(|p| s - p);
        self.cursor.pos = Some(s);
        let ev = CursorMoved { window, position: s, delta };
        self.ev_cursor.write(ev.clone());
        self.ev_window.write(WindowEvent::CursorMoved(ev));
        if let (true, Some(d)) = (motion, delta) {
            if d != Vec2::ZERO {
                self.ev_motion.write(MouseMotion { delta: d });
                self.ev_window.write(WindowEvent::MouseMotion(MouseMotion { delta: d }));
            }
        }
    }

    fn button(&mut self, b: Btn, down: bool) {
        let Some((window, _)) = self.win() else { return };
        let button = match b {
            Btn::Left => MouseButton::Left,
            Btn::Right => MouseButton::Right,
            Btn::Middle => MouseButton::Middle,
        };
        let state = if down { ButtonState::Pressed } else { ButtonState::Released };
        let ev = MouseButtonInput { button, state, window };
        self.ev_button.write(ev);
        self.ev_window.write(WindowEvent::MouseButtonInput(ev));
    }

    fn key(&mut self, name: &str, down: bool) -> Result<(), String> {
        let (key_code, logical_key) = parse_key(name).ok_or_else(|| format!("unknown key '{name}'"))?;
        let Some((window, _)) = self.win() else { return Ok(()) };
        let state = if down { ButtonState::Pressed } else { ButtonState::Released };
        let text = match (&logical_key, down) {
            (Key::Character(c), true) => Some(c.clone()),
            _ => None,
        };
        let ev = KeyboardInput { key_code, logical_key, state, text, repeat: false, window };
        self.ev_key.write(ev.clone());
        self.ev_window.write(WindowEvent::KeyboardInput(ev));
        Ok(())
    }

    fn wheel(&mut self, y: f32, unit: MouseScrollUnit) {
        if let Some((window, _)) = self.win() {
            let ev = MouseWheel { unit, x: 0.0, y, window, phase: bevy::input::touch::TouchPhase::Moved };
            self.ev_wheel.write(ev);
            self.ev_window.write(WindowEvent::MouseWheel(ev));
        }
    }

    fn check(&mut self, c: &Cond) -> Result<(), String> {
        let ok = |b: bool, msg: String| if b { Ok(()) } else { Err(msg) };
        // Conditions that don't need a battle.
        match c {
            Cond::Screen(s) => {
                let now = match self.app_state.get() {
                    AppState::Menu => Screen::Menu,
                    AppState::Battle => Screen::Battle,
                    AppState::Results => Screen::Results,
                    AppState::NavalBattle => Screen::NavalBattle,
                    AppState::NavalResults => Screen::NavalResults,
                };
                return ok(now == *s, format!("screen is {now:?}"));
            }
            Cond::UiVisible(l) => return self.ui_target(l).map(|_| ()),
            Cond::UiEnabled(l) => {
                let t = self.ui_target(l)?;
                return ok(t.enabled, format!("'{}' is disabled", t.label));
            }
            Cond::UiSelected(l, v) => {
                let t = self.ui_target(l)?;
                return match t.selected {
                    Some(s) => ok(s == *v, format!("'{}' selected = {s}", t.label)),
                    None => Err(format!("'{}' is not a toggle", t.label)),
                };
            }
            Cond::OverUi(v) => {
                let over = self.egui_wants.as_ref().is_some_and(|e| e.wants_any_pointer_input());
                return ok(over == *v, format!("over UI = {over}"));
            }
            Cond::PhotoMode(v) => return ok(self.photo.on == *v, format!("photo mode = {}", self.photo.on)),
            Cond::Pictures(n) => return ok(self.photo.count == *n, format!("{} pictures saved", self.photo.count)),
            Cond::Intro(v) => return ok(self.intro.running() == *v, format!("intro = {}", self.intro.running())),
            Cond::View(v) => {
                let m = self.mode.as_ref().map(|m| *m.get());
                let want = match v {
                    View::TwoD => ViewMode::TwoD,
                    View::ThreeD => ViewMode::ThreeD,
                };
                return ok(m == Some(want), format!("view is {m:?}"));
            }
            Cond::Paused(_) | Cond::Speed(_) => {
                let clock = self.clock.as_ref().ok_or("no battle running")?;
                return match c {
                    Cond::Speed(v) => ok((clock.speed - v).abs() < 1e-3, format!("speed = {}", clock.speed)),
                    _ => ok(matches!(c, Cond::Paused(v) if clock.paused == *v), format!("paused = {}", clock.paused)),
                };
            }
            Cond::Not(inner) => {
                if let (Cond::Ship(r @ ShipRef::OwnShip(_), _), Some(session)) = (&**inner, self.sea()) {
                    naval::ship(session, r)?;
                }
                let mut units = Vec::new();
                if !matches!(**inner, Cond::Exists(_)) {
                    cond_units(inner, &mut units);
                }
                for r in units {
                    if matches!(r, UnitRef::OwnNamed(_) | UnitRef::EnemyNamed(_)) {
                        self.unit(r)?;
                    }
                }
                return match self.check(inner) {
                    Ok(()) => Err(format!("{inner:?} holds")),
                    Err(_) => Ok(()),
                };
            }
            Cond::All(cs) => return cs.iter().try_for_each(|c| self.check(c)),
            Cond::Any(cs) => {
                let mut why = Vec::new();
                for c in cs {
                    match self.check(c) {
                        Ok(()) => return Ok(()),
                        Err(e) => why.push(e),
                    }
                }
                return Err(format!("none holds: {}", why.join("; ")));
            }
            _ => {}
        }
        if let Some(session) = self.sea() {
            return naval::check(session, &self.chosen, c);
        }
        let (Some(session), Some(selection)) = (&self.session, &self.selection) else {
            return Err("no battle running".into());
        };
        let unit = |r: &UnitRef| -> Result<&sim_core::Unit, String> { Ok(&session.battle.units[self.unit(r)? as usize]) };
        match c {
            Cond::SelectionCount(n) => ok(selection.units.len() == *n, format!("selection has {} units", selection.units.len())),
            Cond::Selected(r) => {
                let u = unit(r)?;
                ok(selection.units.contains(&u.id), format!("{} (id {}) not selected; selection {:?}", u.name, u.id, selection.units))
            }
            Cond::Hovered(r) => ok(selection.hovered == Some(unit(r)?.id), format!("hovered is {:?}", selection.hovered)),
            Cond::Order(r, k) => {
                let u = unit(r)?;
                let kind = match u.order {
                    Order::Idle => OrderKind::Idle,
                    Order::Move { .. } => OrderKind::Move,
                    Order::Attack { .. } => OrderKind::Attack,
                    Order::Assault { .. } => OrderKind::Assault,
                    Order::Flee => OrderKind::Flee,
                };
                ok(kind == *k, format!("{} order is {:?}", u.name, u.order))
            }
            Cond::PiecesAlight(n) => {
                let Some(castle) = &session.battle.terrain.castle else { return Err("there is no castle".into()) };
                let alight = castle.pieces.iter().filter(|p| p.alight()).count();
                ok(alight >= *n, format!("{alight} pieces are on fire"))
            }
            Cond::PiecesFallen(n) => {
                let Some(castle) = &session.battle.terrain.castle else { return Err("there is no castle".into()) };
                let fallen = castle.pieces.iter().filter(|p| !p.stands()).count();
                ok(fallen >= *n, format!("{fallen} pieces have fallen"))
            }
            Cond::Storey(r, n) => {
                let u = unit(r)?;
                let at = session.battle.terrain.level_at(u.centroid);
                ok(at == *n, format!("{} is on storey {at}", u.name))
            }
            Cond::Attacking(a, t) => {
                let u = unit(a)?;
                let tid = unit(t)?.id;
                ok(
                    matches!(u.order, Order::Attack { target, .. } if target == tid),
                    format!("{} order is {:?}, wanted attack on {tid}", u.name, u.order),
                )
            }
            Cond::DestNear(r, p, rad) | Cond::AnchorNear(r, p, rad) => {
                let u = unit(r)?;
                let target = self.world(p)?;
                let at = match (c, &u.order) {
                    (Cond::DestNear(..), Order::Move { dest, .. }) => *dest,
                    _ => u.anchor,
                };
                ok(
                    at.distance(target) <= *rad,
                    format!(
                        "{} is {:.1} m from ({:.0}, {:.0}) (at {:.0}, {:.0})",
                        u.name,
                        at.distance(target),
                        target.x,
                        target.y,
                        at.x,
                        at.y
                    ),
                )
            }
            Cond::Facing(r, x, y, deg) => {
                let u = unit(r)?;
                let want = Vec2::new(*x, *y).normalize_or_zero();
                let f = match u.order {
                    Order::Move { facing, .. } => facing,
                    _ => u.facing,
                };
                let ang = f.angle_to(want).abs().to_degrees();
                ok(ang <= *deg, format!("{} faces ({:.2}, {:.2}), {ang:.0}° off", u.name, f.x, f.y))
            }
            Cond::FilesBetween(r, lo, hi) => {
                let u = unit(r)?;
                ok(u.files >= *lo && u.files <= *hi, format!("{} has {} files", u.name, u.files))
            }
            Cond::Running(r, v) => {
                let u = unit(r)?;
                let run = match u.order {
                    Order::Move { run, .. } | Order::Attack { run, .. } => run,
                    _ => u.gait == sim_core::Gait::Gallop,
                };
                ok(run == *v, format!("{} run = {run}", u.name))
            }
            Cond::Gait(r, g) => {
                let u = unit(r)?;
                ok(u.gait == *g, format!("{} gait = {:?}", u.name, u.gait))
            }
            Cond::Queued(r, n) => {
                let u = unit(r)?;
                ok(u.queue.len() == *n, format!("{} has {} orders queued", u.name, u.queue.len()))
            }
            Cond::FireAtWill(r, v) => {
                let u = unit(r)?;
                ok(u.fire_at_will == *v, format!("{} fire_at_will = {}", u.name, u.fire_at_will))
            }
            Cond::AliveBetween(r, lo, hi) => {
                let u = unit(r)?;
                ok((*lo..=*hi).contains(&u.alive), format!("{} has {} of {} soldiers", u.name, u.alive, u.initial))
            }
            Cond::MoraleBetween(r, lo, hi) => {
                let u = unit(r)?;
                ok((*lo..=*hi).contains(&u.morale), format!("{} has morale {:.1}", u.name, u.morale))
            }
            Cond::Morale(r, m) => {
                let u = unit(r)?;
                ok(u.morale_state == *m, format!("{} is {:?}", u.name, u.morale_state))
            }
            Cond::Routing(r, v) => {
                let u = unit(r)?;
                ok(u.is_routing() == *v, format!("{} is {:?}", u.name, u.morale_state))
            }
            Cond::GroupSize(g, n) => {
                let len = selection.groups.get(*g).map_or(0, |v| v.len());
                ok(len == *n, format!("group {g} has {len} units"))
            }
            Cond::Phase(p) => {
                let want = match p {
                    BattlePhase::Deployment => Phase::Deployment,
                    BattlePhase::Battle => Phase::Battle,
                    BattlePhase::Ended => Phase::Ended,
                };
                ok(session.battle.phase == want, format!("phase is {:?}", session.battle.phase))
            }
            Cond::Winner(want) => {
                let r = session.battle.result.as_ref().ok_or("the battle is not over")?;
                let won = match r.winner {
                    None => Outcome::Draw,
                    Some(side) if side == session.player => Outcome::Player,
                    Some(_) => Outcome::Enemy,
                };
                ok(won == *want, format!("winner is {won:?}: {}", r.reason))
            }
            Cond::NoCommandErrors => ok(session.cmd_errors.is_empty(), format!("rejected: {}", session.cmd_errors.join("; "))),
            Cond::Exists(r) => self.unit(r).map(|_| ()),
            Cond::BattleTick(t) => ok(session.battle.tick == *t, format!("tick is {}", session.battle.tick)),
            Cond::BattleHash(h) => {
                let now = format!("{:016x}", session.battle.state_hash());
                ok(now == h.to_lowercase(), format!("hash is {now} (tick {})", session.battle.tick))
            }
            Cond::Ship(..) => Err("no battle at sea is running".into()),
            _ => unreachable!(),
        }
    }

    fn dump_units(&mut self) -> Vec<String> {
        if let Some(session) = self.sea() {
            return naval::dump(&session.battle, session.player);
        }
        let mut out = Vec::new();
        let Some(session) = self.session.as_ref() else { return vec!["(no battle)".into()] };
        let rows: Vec<(String, UnitId)> = {
            let mut rows = Vec::new();
            for side in [session.player, 1 - session.player] {
                let mut n = 0;
                for u in session.battle.units.iter().filter(|u| u.side == side) {
                    let r = match (u.is_general, side == session.player) {
                        (true, true) => "General".to_string(),
                        (true, false) => "(enemy gen)".to_string(),
                        (false, own) => {
                            n += 1;
                            format!("{}({})", if own { "Own" } else { "Enemy" }, n - 1)
                        }
                    };
                    rows.push((r, u.id));
                }
            }
            rows
        };
        for (r, id) in rows {
            let scr = self
                .screen(&Point::At(UnitRef::Id(id)))
                .map(|s| format!("({:.0}, {:.0})", s.x, s.y))
                .unwrap_or_else(|_| "off screen".into());
            let session = self.session.as_ref().unwrap();
            let u = &session.battle.units[id as usize];
            out.push(format!(
                "{r:<11} id {:>2} {:<20} alive {:>3} anchor ({:.0}, {:.0}) facing ({:.2}, {:.2}) files {} {:?} order {:?} screen {scr}",
                u.id, u.name, u.alive, u.anchor.x, u.anchor.y, u.facing.x, u.facing.y, u.files, u.morale_state, u.order
            ));
        }
        out
    }
}

pub fn parse_key(name: &str) -> Option<(KeyCode, Key)> {
    let ch = |c: &str| Key::Character(c.into());
    let n = name.trim();
    if n.len() == 1 {
        let c = n.chars().next()?;
        if c.is_ascii_alphabetic() {
            return parse_key(&format!("Key{}", c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return parse_key(&format!("Digit{c}"));
        }
    }
    if let Some(l) = n.strip_prefix("Key").filter(|l| l.len() == 1) {
        let codes = [
            KeyCode::KeyA,
            KeyCode::KeyB,
            KeyCode::KeyC,
            KeyCode::KeyD,
            KeyCode::KeyE,
            KeyCode::KeyF,
            KeyCode::KeyG,
            KeyCode::KeyH,
            KeyCode::KeyI,
            KeyCode::KeyJ,
            KeyCode::KeyK,
            KeyCode::KeyL,
            KeyCode::KeyM,
            KeyCode::KeyN,
            KeyCode::KeyO,
            KeyCode::KeyP,
            KeyCode::KeyQ,
            KeyCode::KeyR,
            KeyCode::KeyS,
            KeyCode::KeyT,
            KeyCode::KeyU,
            KeyCode::KeyV,
            KeyCode::KeyW,
            KeyCode::KeyX,
            KeyCode::KeyY,
            KeyCode::KeyZ,
        ];
        let c = l.chars().next()?;
        let i = (c as u8).checked_sub(b'A')? as usize;
        return codes.get(i).map(|k| (*k, ch(&l.to_ascii_lowercase())));
    }
    if let Some(d) = n.strip_prefix("Digit") {
        let codes = [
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
        let i: usize = d.parse().ok()?;
        return codes.get(i).map(|k| (*k, ch(d)));
    }
    if let Some(f) = n.strip_prefix('F').and_then(|d| d.parse::<usize>().ok()) {
        let codes = [
            KeyCode::F1,
            KeyCode::F2,
            KeyCode::F3,
            KeyCode::F4,
            KeyCode::F5,
            KeyCode::F6,
            KeyCode::F7,
            KeyCode::F8,
            KeyCode::F9,
            KeyCode::F10,
            KeyCode::F11,
            KeyCode::F12,
        ];
        return codes.get(f.checked_sub(1)?).map(|k| (*k, Key::Unidentified(bevy::input::keyboard::NativeKey::Unidentified)));
    }
    Some(match n {
        "Space" => (KeyCode::Space, Key::Space),
        "Tab" => (KeyCode::Tab, Key::Tab),
        "Escape" | "Esc" => (KeyCode::Escape, Key::Escape),
        "Enter" | "Return" => (KeyCode::Enter, Key::Enter),
        "NumpadEnter" => (KeyCode::NumpadEnter, Key::Enter),
        "Backspace" => (KeyCode::Backspace, Key::Backspace),
        "Delete" => (KeyCode::Delete, Key::Delete),
        "Shift" | "ShiftLeft" => (KeyCode::ShiftLeft, Key::Shift),
        "ShiftRight" => (KeyCode::ShiftRight, Key::Shift),
        "Ctrl" | "Control" | "ControlLeft" => (KeyCode::ControlLeft, Key::Control),
        "ControlRight" => (KeyCode::ControlRight, Key::Control),
        "Alt" | "AltLeft" => (KeyCode::AltLeft, Key::Alt),
        "AltRight" => (KeyCode::AltRight, Key::Alt),
        "Cmd" | "Super" | "SuperLeft" => (KeyCode::SuperLeft, Key::Super),
        "SuperRight" => (KeyCode::SuperRight, Key::Super),
        "Equal" | "+" | "=" => (KeyCode::Equal, ch("=")),
        "Minus" | "-" => (KeyCode::Minus, ch("-")),
        "NumpadAdd" => (KeyCode::NumpadAdd, ch("+")),
        "NumpadSubtract" => (KeyCode::NumpadSubtract, ch("-")),
        "Backquote" | "`" => (KeyCode::Backquote, ch("`")),
        "Period" | "." => (KeyCode::Period, ch(".")),
        "Comma" | "," => (KeyCode::Comma, ch(",")),
        "Up" | "ArrowUp" => (KeyCode::ArrowUp, Key::ArrowUp),
        "Down" | "ArrowDown" => (KeyCode::ArrowDown, Key::ArrowDown),
        "Left" | "ArrowLeft" => (KeyCode::ArrowLeft, Key::ArrowLeft),
        "Right" | "ArrowRight" => (KeyCode::ArrowRight, Key::ArrowRight),
        _ => return None,
    })
}

/// What a step did this frame.
enum Flow {
    /// Step finished; run the next one in the same frame.
    Next,
    /// Step finished but consumed this frame (input was sent).
    NextFrame,
    /// Step still running; call it again next frame.
    Stay,
}

fn drive_script(mut run: ResMut<ScriptRunner>, mut io: Io) {
    let dt = io.time.delta_secs();
    // A finished keep_open script hands the input back to the player.
    let handed_back = run.done.is_some() && run.script.keep_open;
    let owns_input = !(run.script.allow_real_input || handed_back);
    if owns_input {
        io.drop_real_input();
    } else if run.done.is_some() {
        io.cursor.active = false;
    }
    run.frames_total += 1;
    // Exit a moment after the end so screenshots can finish writing.
    if let Some(t) = run.done.as_mut() {
        *t -= dt;
        if *t <= 0.0 {
            run.done = Some(f32::INFINITY);
            io.exit.write(if run.failed == 0 { AppExit::Success } else { AppExit::from_code(1) });
        }
        return;
    }
    // Only until it has started: the battle may end while the script runs.
    if !run.script.immediate && run.started.is_none_or(|s| s < 0.5) {
        // Start once the battle (or the menu) is on screen and has settled.
        let ready = if run.wait_for_battle {
            let land = io.session.is_some() && *io.app_state.get() == AppState::Battle;
            let sea = io.fleets.is_some() && *io.app_state.get() == AppState::NavalBattle;
            !io.cams.is_empty() && (land || sea)
        } else {
            io.win().is_some()
        };
        if !ready {
            return;
        }
        let s = run.started.get_or_insert(0.0);
        *s += dt;
        if *s < 0.5 {
            return;
        }
    }
    // Up to 256 instant steps per frame.
    for _ in 0..256 {
        if run.idx >= run.script.steps.len() {
            finish(&mut run, &mut io);
            return;
        }
        let step = run.script.steps[run.idx].clone();
        let flow = exec(&mut run, &mut io, &step, dt);
        match flow {
            Flow::Stay => return,
            Flow::Next | Flow::NextFrame => {
                run.idx += 1;
                run.frame = 0;
                run.t = 0.0;
                run.drag = None;
                run.drag_at_end = false;
                run.ui_last = None;
                run.click_at = None;
                run.run_ticks = None;
                if matches!(flow, Flow::NextFrame) {
                    return;
                }
            }
        }
    }
}

fn record(run: &mut ScriptRunner, io: &mut Io, pass: bool, what: String) {
    let tick = io.state().map_or(0, |s| s.0);
    let section = if run.section.is_empty() { String::new() } else { format!(" in \"{}\"", run.section) };
    let line = format!(
        "[script] {} {}{section} (step {}, frame {}, tick {tick}): {what}",
        if pass { "PASS" } else { "FAIL" },
        run.place(),
        run.idx + 1,
        run.frames_total
    );
    println!("{line}");
    run.lines.push(line);
    if pass {
        run.passed += 1;
        return;
    }
    run.failed += 1;
    // Evidence: a screenshot and the state of both armies.
    if run.fail_shots < 10 {
        run.fail_shots += 1;
        let shot = run.out_dir.join(format!("fail_step{}.png", run.idx + 1));
        run.lines.push(format!("           screenshot: {}", shot.display()));
        io.photograph(shot);
    }
    let mut ui: Vec<String> = io.ui_targets().into_iter().map(|t| t.label).collect();
    ui.dedup();
    run.lines.push(format!("           screen: {:?}, UI: {}", io.app_state.get(), ui.join(" | ")));
    if let (Some(session), Some(selection), Some(clock)) = (&io.session, &io.selection, &io.clock) {
        run.lines.push(format!(
            "           battle: {:?} tick {} paused {} speed {} selection {:?}",
            session.battle.phase, session.battle.tick, clock.paused, clock.speed, selection.units
        ));
    }
    for l in io.dump_units() {
        run.lines.push(format!("           {l}"));
    }
}

fn note(run: &mut ScriptRunner, what: String) {
    let line = format!("[script]      {}: {what}", run.place());
    println!("{line}");
    run.lines.push(line);
}

fn finish(run: &mut ScriptRunner, io: &mut Io) {
    if let Some((tick, hash)) = io.state() {
        let l = format!("[script] end state: tick {tick} hash {hash:016x} after {} frames", run.frames_total);
        println!("{l}");
        run.lines.push(l);
    }
    let summary = format!("[script] '{}' ({}): {} passed, {} failed", run.script.name, run.path, run.passed, run.failed);
    println!("{summary}");
    run.lines.push(summary);
    if let Ok(mut f) = std::fs::File::create(&run.report) {
        let _ = writeln!(f, "{}", run.lines.join("\n"));
        println!("[script] report: {}", run.report.display());
    }
    run.done = Some(if run.script.keep_open { f32::INFINITY } else { 1.5 });
    if !run.script.keep_open {
        // Watchdog: if the app stalls instead of exiting, exit anyway.
        let code = if run.failed == 0 { 0 } else { 1 };
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(10));
            eprintln!("[script] app did not exit in time; forcing exit");
            std::process::exit(code);
        });
    }
}

fn exec(run: &mut ScriptRunner, io: &mut Io, step: &Step, dt: f32) -> Flow {
    let frame = run.frame;
    run.frame += 1;
    run.t += dt;
    match step {
        Step::Wait(s) => {
            if run.t >= *s - 1e-4 {
                Flow::Next
            } else {
                Flow::Stay
            }
        }
        Step::WaitFrames(n) => {
            if frame + 1 >= *n {
                Flow::NextFrame
            } else {
                Flow::Stay
            }
        }
        Step::Log(s) => {
            note(run, s.clone());
            run.section = s.trim_matches(['-', ' ']).to_string();
            Flow::Next
        }
        Step::MoveMouse(p) => match io.screen(p) {
            Ok(s) => {
                io.move_to(s, true);
                Flow::NextFrame
            }
            Err(e) => {
                record(run, io, false, format!("MoveMouse: {e}"));
                Flow::Next
            }
        },
        Step::Click(..) | Step::DoubleClick(..) | Step::ClickUi(_) => {
            let (b, p, clicks) = match step {
                Step::Click(b, p) => (*b, p.clone(), 1),
                Step::DoubleClick(b, p) => (*b, p.clone(), 2),
                Step::ClickUi(l) => (Btn::Left, Point::Ui(l.clone()), 1),
                _ => unreachable!(),
            };
            // Phase 1: for UI targets, wait until the widget is drawn, enabled
            // and has not moved since last frame (new windows are disabled on
            // their first frame, resized windows move their buttons).
            let Some(at) = run.click_at else {
                if let Point::Ui(label) | Point::UiAt(label, ..) = &p {
                    let t = io.ui_target(label);
                    let ready = match &t {
                        Ok(t) => {
                            t.enabled && run.ui_last.is_some_and(|r| r.min.distance(t.rect.min) < 0.5 && r.max.distance(t.rect.max) < 0.5)
                        }
                        Err(_) => false,
                    };
                    run.ui_last = t.as_ref().ok().map(|t| t.rect);
                    if !ready {
                        if run.t < 2.0 {
                            return Flow::Stay;
                        }
                        let why = match t {
                            Ok(t) if !t.enabled => format!("'{}' stayed disabled", t.label),
                            Ok(t) => format!("'{}' kept moving", t.label),
                            Err(e) => e,
                        };
                        record(run, io, false, format!("{step:?}: {why}"));
                        return Flow::Next;
                    }
                }
                match io.screen(&p) {
                    Ok(s) => {
                        io.move_to(s, true);
                        if run.script.verbose {
                            note(run, format!("{b:?} click at screen ({:.0}, {:.0})", s.x, s.y));
                        }
                    }
                    Err(e) => {
                        record(run, io, false, format!("{step:?}: {e}"));
                        return Flow::Next;
                    }
                }
                run.click_at = Some(frame);
                return Flow::Stay;
            };
            // Phase 2: press and release on alternate frames.
            let k = frame - at - 1;
            io.button(b, k.is_multiple_of(2));
            if k + 1 >= clicks * 2 {
                Flow::NextFrame
            } else {
                Flow::Stay
            }
        }
        Step::Drag(b, from, to, secs) => {
            if frame == 0 {
                match (io.screen(from), io.screen(to)) {
                    (Ok(a), Ok(c)) => {
                        run.drag = Some((a, c));
                        io.move_to(a, true);
                        if run.script.verbose {
                            note(run, format!("{b:?} drag ({:.0}, {:.0}) -> ({:.0}, {:.0})", a.x, a.y, c.x, c.y));
                        }
                    }
                    (Err(e), _) | (_, Err(e)) => {
                        record(run, io, false, format!("Drag: {e}"));
                        return Flow::Next;
                    }
                }
                return Flow::Stay;
            }
            let Some((a, c)) = run.drag else { return Flow::Next };
            if frame == 1 {
                io.button(*b, true);
                run.t = 0.0;
                return Flow::Stay;
            }
            if run.drag_at_end {
                // One full frame was spent at the end point: release.
                io.button(*b, false);
                return Flow::NextFrame;
            }
            let f = (run.t / secs.max(1e-3)).min(1.0);
            io.move_to(a.lerp(c, f), true);
            run.drag_at_end = f >= 1.0;
            Flow::Stay
        }
        Step::Press(b) => {
            io.button(*b, true);
            Flow::NextFrame
        }
        Step::Release(b) => {
            io.button(*b, false);
            Flow::NextFrame
        }
        Step::Key(k) => key_steps(run, io, step, std::slice::from_ref(k), frame),
        Step::Chord(ks) => key_steps(run, io, step, ks, frame),
        Step::KeyDown(k) | Step::KeyUp(k) => {
            if let Err(e) = io.key(k, matches!(step, Step::KeyDown(_))) {
                record(run, io, false, e);
                return Flow::Next;
            }
            Flow::NextFrame
        }
        Step::Hold(k, secs) => {
            if frame == 0 {
                if let Err(e) = io.key(k, true) {
                    record(run, io, false, e);
                    return Flow::Next;
                }
                return Flow::Stay;
            }
            if run.t >= *secs {
                let _ = io.key(k, false);
                return Flow::NextFrame;
            }
            Flow::Stay
        }
        Step::Scroll(lines) => {
            io.wheel(*lines, MouseScrollUnit::Line);
            Flow::NextFrame
        }
        Step::Focus(p) => {
            match io.world(p) {
                Ok(w) => {
                    if let Some(c) = io.cam2.as_mut() {
                        c.center = w;
                    }
                    if let Some(r) = io.rig.as_mut() {
                        r.focus = w;
                    }
                }
                Err(e) => {
                    record(run, io, false, format!("Focus: {e}"));
                    return Flow::Next;
                }
            }
            // Give the cameras a frame to move.
            if frame < 2 {
                Flow::Stay
            } else {
                Flow::Next
            }
        }
        Step::Expect(c) | Step::Require(c) | Step::WaitUntil(c, _) | Step::ExpectNow(c) => {
            let timeout = match step {
                Step::WaitUntil(_, t) => *t,
                Step::ExpectNow(_) => 0.0,
                _ => 1.0,
            };
            match io.check(c) {
                Ok(()) => {
                    record(run, io, true, format!("{c:?}"));
                    Flow::Next
                }
                Err(e) if run.t >= timeout => {
                    record(run, io, false, format!("{c:?}: {e}"));
                    if matches!(step, Step::Require(_)) {
                        let skipped = run.script.steps.len() - run.idx - 1;
                        note(run, format!("required, so the last {skipped} steps were skipped"));
                        run.idx = run.script.steps.len();
                        return Flow::Stay;
                    }
                    Flow::Next
                }
                Err(_) => Flow::Stay,
            }
        }
        Step::ClearErrors => {
            if let Some(session) = io.session.as_mut() {
                session.cmd_errors.clear();
            }
            if let Some(session) = io.fleets.as_mut() {
                session.cmd_errors.clear();
            }
            Flow::Next
        }
        Step::SetSpeed(v) => {
            match io.clock.as_mut() {
                Some(clock) => clock.speed = *v,
                None => record(run, io, false, "SetSpeed: no battle running".into()),
            }
            Flow::Next
        }
        Step::RunTicks(n) => run_ticks(run, io, *n),
        Step::Repeat(..) | Step::Include(_) => unreachable!("expanded when the script is loaded"),
        Step::DumpUnits => {
            for l in io.dump_units() {
                note(run, l);
            }
            Flow::Next
        }
        Step::DumpUi => {
            for t in io.ui_targets() {
                note(
                    run,
                    format!(
                        "UI '{}' at ({:.0}, {:.0}) enabled {} selected {:?}",
                        t.label,
                        t.rect.center().x,
                        t.rect.center().y,
                        t.enabled,
                        t.selected
                    ),
                );
            }
            Flow::Next
        }
        Step::Screenshot(path) => {
            run.shots += 1;
            let path = path.replace("{}", &format!("{:03}", run.shots));
            let p = Path::new(&path);
            let p = if p.is_absolute() { p.to_path_buf() } else { run.out_dir.join(p) };
            note(run, format!("screenshot -> {}", p.display()));
            io.photograph(p);
            Flow::NextFrame
        }
        Step::Raw(f) => {
            if let Some((x, y)) = f.cursor {
                io.move_to(Vec2::new(x, y), false);
            }
            if let Some((x, y)) = f.motion {
                let ev = MouseMotion { delta: Vec2::new(x, y) };
                io.ev_motion.write(ev);
                io.ev_window.write(WindowEvent::MouseMotion(ev));
            }
            for (b, down) in &f.buttons {
                io.button(*b, *down);
            }
            for (k, down) in &f.keys {
                if let Err(e) = io.key(k, *down) {
                    note(run, e);
                }
            }
            if let Some(w) = f.wheel {
                io.wheel(w, MouseScrollUnit::Line);
            }
            if let Some(w) = f.wheel_px {
                io.wheel(w, MouseScrollUnit::Pixel);
            }
            Flow::NextFrame
        }
        Step::Quit => {
            run.idx = run.script.steps.len();
            Flow::Stay
        }
    }
}

/// Hands the sim whole ticks through its clock, stopped so that no frame time
/// gets in, until the target tick.
fn run_ticks(run: &mut ScriptRunner, io: &mut Io, n: u32) -> Flow {
    let land = || io.session.as_ref().map(|s| (s.battle.tick, s.battle.phase == Phase::Battle));
    let now = io.sea().map(|s| (s.battle.tick, s.battle.phase == naval_core::Phase::Battle)).or_else(land);
    let (Some((tick, running)), Some(clock)) = (now, &mut io.clock) else {
        record(run, io, false, "RunTicks: no battle running".into());
        return Flow::Next;
    };
    let (target, speed) = *run.run_ticks.get_or_insert((tick + n as u64, clock.speed));
    let left = target.saturating_sub(tick) as u32;
    if left > 0 && running && !clock.paused {
        clock.speed = 0.0;
        // Half a tick extra, so that rounding can't lose the last one.
        clock.acc = (left.min(MAX_TICKS_PER_FRAME) as f32 + 0.5) * DT;
        return Flow::Stay;
    }
    clock.speed = speed;
    clock.acc = 0.0;
    if left > 0 {
        let why = if clock.paused { "the game is paused" } else { "there is no fighting" };
        record(run, io, false, format!("RunTicks({n}): {left} ticks left, but {why}"));
    }
    Flow::Next
}

/// Press keys in order (one per frame), then release in reverse order.
fn key_steps(run: &mut ScriptRunner, io: &mut Io, step: &Step, keys: &[String], frame: u32) -> Flow {
    let n = keys.len() as u32;
    let res = if frame < n {
        io.key(&keys[frame as usize], true)
    } else if frame < 2 * n {
        io.key(&keys[(2 * n - 1 - frame) as usize], false)
    } else {
        return Flow::Next;
    };
    if let Err(e) = res {
        record(run, io, false, format!("{step:?}: {e}"));
        return Flow::Next;
    }
    if frame + 1 == 2 * n {
        Flow::NextFrame
    } else {
        Flow::Stay
    }
}

/// The input kinds `Io::drop_real_input` discards, as mirrored in `WindowEvent`.
fn is_input_event(e: &WindowEvent) -> bool {
    matches!(
        e,
        WindowEvent::CursorMoved(_)
            | WindowEvent::MouseButtonInput(_)
            | WindowEvent::KeyboardInput(_)
            | WindowEvent::MouseWheel(_)
            | WindowEvent::MouseMotion(_)
            | WindowEvent::KeyboardFocusLost(_)
    )
}
