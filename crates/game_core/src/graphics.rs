//! How much the 3D view may cost, kept in `saves/graphics.txt`.
use crate::args::CliArgs;
use crate::state::saves_dir;
use bevy::prelude::*;

#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Quality {
    /// Keeps 60 frames a second with thousands of men on a laptop.
    #[default]
    Standard,
    /// Adds glow around bright things and soft shade in the corners.
    High,
}

impl Quality {
    pub const ALL: [Quality; 2] = [Quality::Standard, Quality::High];

    pub fn label(self) -> &'static str {
        match self {
            Quality::Standard => "Standard",
            Quality::High => "High",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Quality::Standard => "Smooth in large battles, also on a laptop.",
            Quality::High => "Adds bloom and ambient occlusion. Needs a fast graphics card in large battles.",
        }
    }

    pub fn parse(s: &str) -> Option<Quality> {
        Quality::ALL.into_iter().find(|q| q.label().eq_ignore_ascii_case(s.trim()))
    }
}

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Quality>().add_systems(PreStartup, load).add_systems(Update, save.run_if(resource_changed::<Quality>));
    }
}

const FILE: &str = "saves/graphics.txt";

/// What was last read or written; None while `--graphics` decides.
#[derive(Resource)]
struct OnDisk(Option<Quality>);

fn load(cli: Res<CliArgs>, mut quality: ResMut<Quality>, mut commands: Commands) {
    let asked = cli.get("--graphics").and_then(Quality::parse);
    let saved = std::fs::read_to_string(FILE).ok().and_then(|s| Quality::parse(&s)).unwrap_or_default();
    *quality = asked.unwrap_or(saved);
    commands.insert_resource(OnDisk(asked.is_none().then_some(saved)));
}

fn save(quality: Res<Quality>, mut disk: ResMut<OnDisk>) {
    if disk.0.is_none_or(|d| d == *quality) {
        return;
    }
    saves_dir("saves");
    if let Err(e) = std::fs::write(FILE, quality.label()) {
        warn!("could not save the graphics setting: {e}");
    }
    disk.0 = Some(*quality);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_can_be_read_back() {
        for q in Quality::ALL {
            assert_eq!(Quality::parse(&format!("{}\n", q.label().to_lowercase())), Some(q));
        }
        assert_eq!(Quality::parse("ultra"), None);
    }
}
