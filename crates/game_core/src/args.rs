//! Command-line arguments, shared by the CLI quick-start and the dev tools
//! (an input script's `launch:` header appends to them at startup).
use bevy::prelude::*;

#[derive(Resource, Default, Clone)]
pub struct CliArgs {
    pub args: Vec<String>,
}

impl CliArgs {
    pub fn from_env() -> Self {
        CliArgs { args: std::env::args().skip(1).collect() }
    }
    pub fn has(&self, k: &str) -> bool {
        self.args.iter().any(|a| a == k)
    }
    pub fn get(&self, k: &str) -> Option<&str> {
        self.args.iter().position(|a| a == k).and_then(|i| self.args.get(i + 1)).map(|s| s.as_str())
    }
}
