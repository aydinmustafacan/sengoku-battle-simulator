//! Command-line arguments, shared by the CLI quick-start and the dev tools
//! (an input script's `launch:` header appends to them at startup).
use bevy::prelude::*;

/// Every flag the game understands, and whether a value follows it.
const FLAGS: &[(&str, bool)] = &[
    ("--3d", false),
    ("--ablaze", true),
    ("--after", true),
    ("--army", true),
    ("--audio-capture", true),
    ("--budget", true),
    ("--burn", false),
    ("--defend", false),
    ("--dist", true),
    ("--dusk", false),
    ("--focus", true),
    ("--follow", false),
    ("--fps", false),
    ("--general", true),
    ("--graphics", true),
    ("--input-script", true),
    ("--lod", true),
    ("--map", true),
    ("--melee", false),
    ("--intro", false),
    ("--mute", false),
    ("--naval", false),
    ("--naval-scenario", true),
    ("--night", false),
    ("--offscreen", true),
    ("--pitch", true),
    ("--quick", false),
    ("--record-script", true),
    ("--render-bench", true),
    ("--scenario", true),
    ("--screenshot", true),
    ("--script-out", true),
    ("--script-report", true),
    ("--season", true),
    ("--seed", true),
    ("--spectate", false),
    ("--speed", true),
    ("--sturdy", false),
    ("--time-limit", true),
    ("--topple", true),
    ("--unit", true),
    ("--walk", false),
    ("--weather", true),
    ("--worn", true),
    ("--yaw", true),
    ("--zoom", true),
];

/// What is wrong with a list of arguments: unknown flags, missing values and
/// stray words, all of which the game itself ignores.
pub fn flag_problems(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut args = args.iter().peekable();
    while let Some(a) = args.next() {
        match FLAGS.iter().find(|(f, _)| f == a) {
            Some((_, false)) => {}
            Some((_, true)) => {
                if args.next_if(|v| !v.starts_with("--")).is_none() {
                    out.push(format!("'{a}' needs a value"));
                }
            }
            None if a.starts_with("--") => out.push(format!("unknown flag '{a}'")),
            None => out.push(format!("unexpected '{a}'")),
        }
    }
    out
}

/// Catches a new flag that wasn't added to `FLAGS`, the first time it is read.
fn assert_listed(flag: &str) {
    debug_assert!(FLAGS.iter().any(|(f, _)| *f == flag), "add {flag} to FLAGS");
}

#[derive(Resource, Default, Clone)]
pub struct CliArgs {
    pub args: Vec<String>,
}

impl CliArgs {
    pub fn from_env() -> Self {
        CliArgs { args: std::env::args().skip(1).collect() }
    }
    pub fn has(&self, k: &str) -> bool {
        assert_listed(k);
        self.args.iter().any(|a| a == k)
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        assert_listed(k);
        self.args.iter().position(|a| a == k).and_then(|i| self.args.get(i + 1)).map(|s| s.as_str())
    }
}
