//! What the 3D view may spend on looks, kept in `saves/graphics.txt`.
use crate::args::CliArgs;
use crate::state::saves_dir;
use bevy::prelude::*;

/// How many pixels the 3D view may have. The picture is enlarged to the size of
/// the window, and the interface drawn over it in full. A budget rather than a
/// share of the window: a small one has no pixels to spare, a Retina screen
/// has more than anybody can tell apart.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Resolution {
    Fast,
    Balanced,
    /// As many as the window.
    Full,
}

impl Resolution {
    pub const ALL: [Resolution; 3] = [Resolution::Fast, Resolution::Balanced, Resolution::Full];

    fn budget(self) -> f32 {
        match self {
            Resolution::Fast => 1.5e6,
            Resolution::Balanced => 3.25e6,
            Resolution::Full => f32::INFINITY,
        }
    }

    /// Size of the picture for a window of `full` pixels.
    pub fn size(self, full: UVec2) -> UVec2 {
        let scale = (self.budget() / (full.x as f32 * full.y as f32)).sqrt();
        // Not worth it for a few.
        if scale > 0.94 {
            return full;
        }
        (full.as_vec2() * scale.max(0.5)).round().as_uvec2().max(UVec2::ONE)
    }

    pub fn label(self) -> &'static str {
        match self {
            Resolution::Fast => "Fast",
            Resolution::Balanced => "Balanced",
            Resolution::Full => "Full",
        }
    }
}

/// How far from the camera men and trees keep their finer models, and shadows
/// are drawn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Detail {
    Low,
    Medium,
    High,
}

impl Detail {
    pub const ALL: [Detail; 3] = [Detail::Low, Detail::Medium, Detail::High];

    pub fn label(self) -> &'static str {
        match self {
            Detail::Low => "Low detail",
            Detail::Medium => "Medium detail",
            Detail::High => "High detail",
        }
    }
}

/// What the player chose. The default keeps 60 frames a second with thousands
/// of men on a laptop.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub struct Graphics {
    pub resolution: Resolution,
    pub detail: Detail,
    /// Glow around bright things.
    pub bloom: bool,
    /// Soft shade in corners and under things.
    pub occlusion: bool,
}

impl Default for Graphics {
    fn default() -> Self {
        Graphics::MEDIUM
    }
}

impl Graphics {
    pub const LOW: Graphics = Graphics { resolution: Resolution::Fast, detail: Detail::Low, bloom: false, occlusion: false };
    pub const MEDIUM: Graphics = Graphics { resolution: Resolution::Balanced, detail: Detail::Medium, bloom: true, occlusion: true };
    pub const HIGH: Graphics = Graphics { resolution: Resolution::Full, detail: Detail::Medium, bloom: true, occlusion: true };
    pub const ULTRA: Graphics = Graphics { resolution: Resolution::Full, detail: Detail::High, bloom: true, occlusion: true };
    pub const PRESETS: [(&'static str, Graphics); 4] =
        [("Low", Graphics::LOW), ("Medium", Graphics::MEDIUM), ("High", Graphics::HIGH), ("Ultra", Graphics::ULTRA)];

    /// Reads a preset, or words such as `fast+bloom+high-detail`. An effect that
    /// isn't mentioned is off, anything else as usual.
    pub fn parse(s: &str) -> Option<Graphics> {
        let mut g = Graphics { bloom: false, occlusion: false, ..default() };
        for word in s.trim().split('+') {
            let word = word.trim().to_lowercase();
            let is = |label: &str| label.to_lowercase().replace(' ', "-") == word;
            if let Some((_, preset)) = Graphics::PRESETS.into_iter().find(|p| is(p.0)) {
                g = preset;
            } else if let Some(r) = Resolution::ALL.into_iter().find(|r| is(r.label())) {
                g.resolution = r;
            } else if let Some(d) = Detail::ALL.into_iter().find(|d| is(d.label())) {
                g.detail = d;
            } else {
                match word.as_str() {
                    "standard" => g = Graphics::default(),
                    "bloom" => g.bloom = true,
                    "occlusion" => g.occlusion = true,
                    "none" => {}
                    _ => return None,
                }
            }
        }
        Some(g)
    }
}

impl std::fmt::Display for Graphics {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let words = format!("{}+{}", self.resolution.label(), self.detail.label()).to_lowercase().replace(' ', "-");
        let [bloom, occlusion] = [(self.bloom, "+bloom"), (self.occlusion, "+occlusion")].map(|(on, word)| if on { word } else { "" });
        write!(f, "{words}{bloom}{occlusion}")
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
        for resolution in Resolution::ALL {
            for detail in Detail::ALL {
                for (bloom, occlusion) in [(false, false), (true, false), (false, true), (true, true)] {
                    let g = Graphics { resolution, detail, bloom, occlusion };
                    assert_eq!(Graphics::parse(&format!("{g}\n")), Some(g));
                }
            }
        }
        // Files from before there was more than effects, and `--graphics`.
        assert_eq!(Graphics::parse("Standard\n"), Some(Graphics::default()));
        assert_eq!(Graphics::parse("bloom+occlusion"), Some(Graphics::default()));
        assert_eq!(Graphics::parse("bloom\n"), Some(Graphics { occlusion: false, ..default() }));
        assert_eq!(Graphics::parse("none"), Some(Graphics { bloom: false, occlusion: false, ..default() }));
        assert_eq!(Graphics::parse("Ultra"), Some(Graphics::ULTRA));
        assert_eq!(Graphics::parse("low+bloom"), Some(Graphics { bloom: true, ..Graphics::LOW }));
        assert_eq!(Graphics::parse("splendid"), None);
    }

    #[test]
    fn only_large_windows_are_drawn_smaller() {
        let (hd, retina) = (UVec2::new(1920, 1080), UVec2::new(3200, 1800));
        assert_eq!(Resolution::Balanced.size(hd), hd);
        for r in Resolution::ALL {
            let size = r.size(retina).as_vec2();
            assert!((size.x / size.y - 16.0 / 9.0).abs() < 0.002, "{size} keeps its shape");
            assert!(size.x * 2.0 >= 3200.0);
        }
        assert_eq!(Resolution::Balanced.size(retina), UVec2::new(2404, 1352));
        assert_eq!(Resolution::Full.size(retina), retina);
        assert!(Resolution::Fast.size(hd).x < 1920);
    }
}
