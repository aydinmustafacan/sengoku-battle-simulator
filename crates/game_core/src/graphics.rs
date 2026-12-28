//! What the 3D view may spend on looks, kept in `saves/graphics.txt`.
use crate::args::CliArgs;
use crate::state::saves_dir;
use bevy::prelude::*;

/// Effects the player can turn on and off. The default keeps 60 frames a
/// second with thousands of men on a laptop.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Graphics {
    /// Glow around bright things.
    pub bloom: bool,
    /// Soft shade in corners and under things.
    pub occlusion: bool,
}

impl Default for Graphics {
    fn default() -> Self {
        Graphics { bloom: true, occlusion: false }
    }
}

impl Graphics {
    pub const HIGH: Graphics = Graphics { bloom: true, occlusion: true };

    /// Reads `standard`, `high`, or the wanted effects, as in `bloom` or
    /// `bloom+occlusion`.
    pub fn parse(s: &str) -> Option<Graphics> {
        let mut g = Graphics { bloom: false, occlusion: false };
        for word in s.trim().split('+') {
            match word.trim().to_lowercase().as_str() {
                "standard" => g = Graphics::default(),
                "high" => g = Graphics::HIGH,
                "bloom" => g.bloom = true,
                "occlusion" => g.occlusion = true,
                "none" => {}
                _ => return None,
            }
        }
        Some(g)
    }
}

impl std::fmt::Display for Graphics {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match (self.bloom, self.occlusion) {
            (true, true) => "bloom+occlusion",
            (true, false) => "bloom",
            (false, true) => "occlusion",
            (false, false) => "none",
        })
    }
}

pub struct GraphicsPlugin;

impl Plugin for GraphicsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<Graphics>().add_systems(PreStartup, load).add_systems(Update, save.run_if(resource_changed::<Graphics>));
    }
}

const FILE: &str = "saves/graphics.txt";

/// What was last read or written; None while `--graphics` decides.
#[derive(Resource)]
struct OnDisk(Option<Graphics>);

fn load(cli: Res<CliArgs>, mut graphics: ResMut<Graphics>, mut commands: Commands) {
    let asked = cli.get("--graphics").and_then(Graphics::parse);
    let saved = std::fs::read_to_string(FILE).ok().and_then(|s| Graphics::parse(&s)).unwrap_or_default();
    *graphics = asked.unwrap_or(saved);
    commands.insert_resource(OnDisk(asked.is_none().then_some(saved)));
}

fn save(graphics: Res<Graphics>, mut disk: ResMut<OnDisk>) {
    if disk.0.is_none_or(|d| d == *graphics) {
        return;
    }
    saves_dir("saves");
    if let Err(e) = std::fs::write(FILE, graphics.to_string()) {
        warn!("could not save the graphics setting: {e}");
    }
    disk.0 = Some(*graphics);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_can_be_read_back() {
        for (bloom, occlusion) in [(false, false), (true, false), (false, true), (true, true)] {
            let g = Graphics { bloom, occlusion };
            assert_eq!(Graphics::parse(&format!("{g}\n")), Some(g));
        }
        // From before the effects were separate, and for `--graphics`.
        assert_eq!(Graphics::parse("Standard\n"), Some(Graphics::default()));
        assert_eq!(Graphics::parse("High"), Some(Graphics::HIGH));
        assert_eq!(Graphics::parse("ultra"), None);
    }
}
