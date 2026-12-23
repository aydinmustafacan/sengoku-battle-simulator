//! Records a play session as an input script.
//!
//!   battle-sim --quick --record-script my_bug.ron
//!   battle-sim --input-script my_bug.ron          # replays it exactly
//!
//! Every frame's raw mouse and keyboard input is written as a `Raw` step
//! (idle stretches become `WaitFrames`). Recording runs the game at a fixed
//! 1/60 s per frame, capped at 60 fps, which is what makes the replay exact:
//! the same input on the same frames gives the same game. When the game
//! closes, the file ends with checks on the final state (screen, sim tick
//! and state hash), so replaying the recording verifies it reaches the same
//! place. Add your own `Expect(...)` steps to turn it into a regression test.
//!
//! The file is also rewritten every 5 seconds, so a crash loses little.
//!
//! It can run together with `--input-script`: the recording then captures
//! the script's synthetic input (used to test that recordings replay exactly).
use crate::script::{frame_limiter, parse_key, ron_options, Btn, RawFrame, FRAME_DT};
use bevy::input::keyboard::KeyboardInput;
use bevy::input::mouse::{MouseButtonInput, MouseMotion, MouseScrollUnit, MouseWheel};
use bevy::input::{ButtonState, InputSystems};
use bevy::prelude::*;
use bevy::time::TimeUpdateStrategy;
use bevy::window::{CursorMoved, PrimaryWindow};
use game_core::session::*;
use game_core::state::*;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Resource)]
struct Recorder {
    path: PathBuf,
    launch: Vec<String>,
    window: Option<(f32, f32)>,
    /// Current frame (1 = first update, same numbering as the script runner).
    frame: u64,
    /// First frame not yet covered by a written step.
    next_free: u64,
    steps: Vec<String>,
    cursor: Option<Vec2>,
    held: u32,
    skipped_keys: Vec<String>,
    last_flush: f64,
    finished: bool,
}

pub struct RecordPlugin;

impl Plugin for RecordPlugin {
    fn build(&self, app: &mut App) {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let Some(i) = args.iter().position(|a| a == "--record-script") else { return };
        let Some(path) = args.get(i + 1).map(PathBuf::from) else {
            panic!("--record-script needs a file path");
        };
        // The flags that set up the battle (including an input script's
        // `launch:` header, which the CLI resource has absorbed), minus the
        // recording and scripting flags.
        let all = app.world().resource::<game_core::args::CliArgs>().args.clone();
        let mut launch = Vec::new();
        let mut it = all.iter();
        while let Some(a) = it.next() {
            if matches!(a.as_str(), "--record-script" | "--input-script" | "--script-out" | "--script-report") {
                it.next();
                continue;
            }
            launch.push(a.clone());
        }
        // The recording must load again, so don't start one that can't.
        let problems = game_core::args::flag_problems(&launch);
        if !problems.is_empty() {
            eprintln!("[record] {}", problems.join("; "));
            std::process::exit(2);
        }
        println!("[record] recording input to {}", path.display());
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(FRAME_DT)))
            .insert_resource(Recorder {
                path,
                launch,
                window: None,
                frame: 0,
                next_free: 1,
                steps: Vec::new(),
                cursor: None,
                held: 0,
                skipped_keys: Vec::new(),
                last_flush: 0.0,
                finished: false,
            })
            .add_systems(PreUpdate, record_input.before(InputSystems).after(crate::script::ScriptSet))
            .add_systems(Last, (finish_recording, frame_limiter).chain());
    }
}

fn record_input(
    mut rec: ResMut<Recorder>,
    time: Res<Time<Real>>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut cursor_ev: MessageReader<CursorMoved>,
    mut button_ev: MessageReader<MouseButtonInput>,
    mut key_ev: MessageReader<KeyboardInput>,
    mut wheel_ev: MessageReader<MouseWheel>,
    mut motion_ev: MessageReader<MouseMotion>,
) {
    rec.frame += 1;
    if rec.window.is_none() {
        if let Ok(w) = windows.single() {
            rec.window = Some((w.width(), w.height()));
        }
    }
    let mut f = RawFrame::default();
    if let Some(e) = cursor_ev.read().last() {
        let p = e.position;
        if rec.cursor != Some(p) {
            rec.cursor = Some(p);
            f.cursor = Some((round(p.x), round(p.y)));
        }
    }
    for e in button_ev.read() {
        let b = match e.button {
            MouseButton::Left => Btn::Left,
            MouseButton::Right => Btn::Right,
            MouseButton::Middle => Btn::Middle,
            _ => continue,
        };
        let down = e.state == ButtonState::Pressed;
        if down {
            rec.held += 1;
        } else {
            rec.held = rec.held.saturating_sub(1);
        }
        f.buttons.push((b, down));
    }
    for e in key_ev.read() {
        if e.repeat {
            continue;
        }
        let name = format!("{:?}", e.key_code);
        if parse_key(&name).is_none() {
            if !rec.skipped_keys.contains(&name) {
                rec.skipped_keys.push(name);
            }
            continue;
        }
        f.keys.push((name, e.state == ButtonState::Pressed));
    }
    let (mut lines, mut px) = (0.0, 0.0);
    for e in wheel_ev.read() {
        match e.unit {
            MouseScrollUnit::Line => lines += e.y,
            MouseScrollUnit::Pixel => px += e.y,
        }
    }
    if lines != 0.0 {
        f.wheel = Some(lines);
    }
    if px != 0.0 {
        f.wheel_px = Some(round(px));
    }
    let motion: Vec2 = motion_ev.read().map(|e| e.delta).sum();
    if motion != Vec2::ZERO {
        f.motion = Some((round(motion.x), round(motion.y)));
    }
    let empty =
        f.cursor.is_none() && f.motion.is_none() && f.buttons.is_empty() && f.keys.is_empty() && f.wheel.is_none() && f.wheel_px.is_none();
    if !empty {
        let frame = rec.frame;
        rec.wait_until(frame);
        let line = format!("Raw({}),", ron::ser::to_string(&f).unwrap_or_default());
        rec.steps.push(line);
        rec.next_free = frame + 1;
    }
    let now = time.elapsed_secs_f64();
    if now - rec.last_flush > 5.0 {
        rec.last_flush = now;
        rec.write(&[]);
    }
}

fn round(v: f32) -> f32 {
    (v * 100.0).round() / 100.0
}

impl Recorder {
    /// Pads with `WaitFrames` so the next step runs on `frame`.
    fn wait_until(&mut self, frame: u64) {
        if frame > self.next_free {
            let n = frame - self.next_free;
            self.steps.push(format!("WaitFrames({n}),"));
            self.next_free = frame;
        }
    }

    fn write(&self, tail: &[String]) {
        let launch = self.launch.iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join(", ");
        let window = match self.window {
            Some((w, h)) => format!("Some(({w}, {h}))"),
            None => "None".into(),
        };
        let mut out = String::new();
        out += "// Recorded play session. Replay with:\n";
        out += &format!("//   battle-sim --input-script {}\n", self.path.display());
        if !self.skipped_keys.is_empty() {
            out += &format!("// Keys not recorded (no script name): {}\n", self.skipped_keys.join(", "));
        }
        out += "(\n";
        out +=
            &format!("    name: \"recording {}\",\n", self.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
        out += &format!("    launch: [{launch}],\n");
        out += &format!("    window: {window},\n");
        out += "    immediate: true,\n    realtime: true,\n    steps: [\n";
        for s in self.steps.iter().chain(tail) {
            out += "        ";
            out += s;
            out += "\n";
        }
        out += "    ],\n)\n";
        // Sanity check: never write a file the runner can't read.
        if let Err(e) = ron_options().from_str::<crate::script::Script>(&out) {
            eprintln!("[record] internal error, recording is not valid RON: {e}");
        }
        if let Err(e) = std::fs::write(&self.path, out) {
            eprintln!("[record] cannot write {}: {e}", self.path.display());
        }
    }
}

/// On exit: append checks on the final state and write the file.
fn finish_recording(
    mut rec: ResMut<Recorder>,
    mut exit: MessageReader<AppExit>,
    state: Res<State<AppState>>,
    session: Option<Res<BattleSession>>,
) {
    if rec.finished || exit.read().next().is_none() {
        return;
    }
    rec.finished = true;
    // The state after this frame is what the replay sees at the start of the next.
    let next = rec.frame + 1;
    rec.wait_until(next);
    let screen = match state.get() {
        AppState::Menu => "Menu",
        AppState::Battle => "Battle",
        AppState::Results => "Results",
    };
    let mut tail = vec![format!("ExpectNow(Screen({screen})),")];
    if let Some(session) = session {
        tail.push(format!("ExpectNow(BattleTick({})),", session.battle.tick));
        tail.push(format!("ExpectNow(BattleHash(\"{:016x}\")),", session.battle.state_hash()));
    }
    rec.write(&tail);
    println!("[record] wrote {} ({} frames, {} steps)", rec.path.display(), rec.frame, rec.steps.len() + tail.len());
}
