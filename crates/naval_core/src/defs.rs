//! Ship types and the rules they fight by, from `assets/naval/ships.ron`, and
//! where men stand on them, from `decks.ron`, which Blender writes.
use serde::{Deserialize, Serialize};
use sim_base::math::Vec2;
use std::collections::BTreeMap;

pub const BUILTIN_SHIPS: &str = include_str!("../../../assets/naval/ships.ron");
pub const BUILTIN_DECKS: &str = include_str!("../../../assets/naval/decks.ron");

/// The men who fight. Rowers are a number of their own: the hull hides them.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crew {
    pub archers: u32,
    pub gunners: u32,
    /// With sword, spear or naginata: they board, and throw them back.
    pub blades: u32,
    /// How many of the blades carry hōroku, firebombs on a rope.
    pub bombers: u32,
}

impl Crew {
    pub fn total(&self) -> u32 {
        self.archers + self.gunners + self.blades
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipDef {
    pub id: String,
    pub name: String,
    pub description: String,
    pub cost: u32,
    /// What it takes before she goes down.
    pub hull: f32,
    /// Tonnes.
    pub mass: f32,
    /// Rowing hard, fresh, in still water, in m/s.
    pub speed: f32,
    /// Under sail alone, with a strong wind behind.
    pub sail_speed: f32,
    /// Degrees a second at speed.
    pub turn: f32,
    /// Seconds to gather way.
    pub gather: f32,
    /// Seconds that her rowers can keep up their best.
    pub stamina: f32,
    /// Share of the missiles coming in low that shields and bulwark stop.
    pub cover: f32,
    /// How well fire takes hold; 1 for a boat of dry cedar.
    pub burns: f32,
    /// Share of the damage of a cannon ball that the hull shrugs off.
    pub armour: f32,
    pub sight: f32,
    pub crew: Crew,
}

/// Where men stand on a ship and what is in their way.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeckPlan {
    pub length: f32,
    pub beam: f32,
    pub draught: f32,
    /// Height of the fighting deck above the water, and of the shields around it.
    pub deck: f32,
    pub bulwark: f32,
    /// The deck: half its width, and where it ends.
    pub half: f32,
    pub bow: f32,
    pub stern: f32,
    pub oars: u32,
    /// Cabins and keeps: left, aft, right, fore.
    pub blocks: Vec<(f32, f32, f32, f32)>,
    pub guns: Vec<(f32, f32, f32)>,
    /// x, y, z, and the rail it is at: 1 starboard, -1 port, 0 neither.
    pub stations: Vec<(f32, f32, f32, f32)>,
}

impl DeckPlan {
    /// The hull as a line with a thickness: half the line, and the thickness.
    pub fn capsule(&self) -> (f32, f32) {
        ((self.length - self.beam) * 0.5, self.beam * 0.5)
    }

    /// Whether a point on the ship lies within her sides.
    pub fn within(&self, p: Vec2) -> bool {
        let (line, r) = self.capsule();
        p.x.abs() <= r && p.y.abs() <= line + r && (p.y.abs() <= line || (p.y.abs() - line).hypot(p.x) <= r)
    }

    pub fn block_at(&self, p: Vec2) -> bool {
        self.blocks.iter().any(|b| p.x > b.0 && p.x < b.2 && p.y > b.1 && p.y < b.3)
    }

    /// The nearest place on deck where a man can be.
    pub fn stand(&self, p: Vec2) -> Vec2 {
        let mut p = Vec2::new(p.x.clamp(-self.half, self.half), p.y.clamp(self.stern, self.bow));
        for b in &self.blocks {
            if p.x > b.0 && p.x < b.2 && p.y > b.1 && p.y < b.3 {
                // Out by the nearest side.
                let ways = [
                    (p.x - b.0, Vec2::new(b.0, p.y)),
                    (b.2 - p.x, Vec2::new(b.2, p.y)),
                    (p.y - b.1, Vec2::new(p.x, b.1)),
                    (b.3 - p.y, Vec2::new(p.x, b.3)),
                ];
                p = ways.into_iter().min_by(|a, b| a.0.total_cmp(&b.0)).map_or(p, |w| w.1);
            }
        }
        p
    }

    /// Which way a heavy gun points: over the bow, or over the side it is at.
    pub fn gun_facing(&self, gun: usize) -> Vec2 {
        let (x, y, _) = self.guns[gun];
        if y > self.bow - 2.0 || x.abs() < 1.0 {
            Vec2::Y
        } else {
            Vec2::new(x.signum(), 0.0)
        }
    }
}

/// How deadly things are at sea. One place to balance them all.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavalRules {
    pub bow_range: f32,
    pub bow_reload: f32,
    pub bow_damage: f32,
    pub bow_ammo: u32,
    /// A burning arrow does less harm to a man and takes longer to shoot.
    pub fire_arrow_reload: f32,
    pub fire_arrow_ember: f32,
    pub gun_range: f32,
    pub gun_reload: f32,
    pub gun_damage: f32,
    pub gun_ammo: u32,
    /// Heavy guns, ōzutsu.
    pub cannon_range: f32,
    pub cannon_reload: f32,
    pub cannon_hull: f32,
    pub bomb_range: f32,
    pub bomb_reload: f32,
    pub bombs: u32,
    pub bomb_radius: f32,
    pub bomb_damage: f32,
    pub bomb_hull: f32,
    pub bomb_ember: f32,
    /// How far missiles stray, as a share of the distance, in a calm.
    pub scatter: f32,
    /// How fast fire spreads, and how fast a full crew puts it out.
    pub fire_spread: f32,
    pub fire_douse: f32,
    /// Share of the hull that a ship ablaze loses each second.
    pub fire_hull: f32,
    pub ram: f32,
    pub blade_damage: f32,
    /// Seconds between blows.
    pub blade_interval: f32,
    /// Morale: what a whole crew lost would cost, and so on.
    pub fear_losses: f32,
    pub fear_fire: f32,
    pub fear_boarded: f32,
    pub fear_flagship: f32,
    /// Morale below which a crew wavers, and below which it flees.
    pub waver: f32,
    pub flee: f32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipFile {
    rules: NavalRules,
    ships: Vec<ShipDef>,
}

#[derive(Clone, Debug)]
pub struct ShipLibrary {
    pub rules: NavalRules,
    pub defs: Vec<ShipDef>,
    /// Beside each def its deck.
    pub decks: Vec<DeckPlan>,
}

impl ShipLibrary {
    pub fn from_ron(ships: &str, decks: &str) -> Result<ShipLibrary, String> {
        let file: ShipFile = ron::from_str(ships).map_err(|e| format!("ships.ron: {e}"))?;
        let mut plans: BTreeMap<String, DeckPlan> = ron::from_str(decks).map_err(|e| format!("decks.ron: {e}"))?;
        let mut decks = Vec::new();
        for d in &file.ships {
            let plan = plans.remove(&d.id).ok_or_else(|| format!("no deck for '{}'", d.id))?;
            if (d.crew.total() as usize) > plan.stations.len() {
                return Err(format!("'{}' has {} men but room for {}", d.id, d.crew.total(), plan.stations.len()));
            }
            if d.crew.bombers > d.crew.blades {
                return Err(format!("'{}' has more bombers than blades", d.id));
            }
            decks.push(plan);
        }
        if file.ships.is_empty() {
            return Err("no ships".into());
        }
        Ok(ShipLibrary { rules: file.rules, defs: file.ships, decks })
    }

    pub fn builtin() -> ShipLibrary {
        ShipLibrary::from_ron(BUILTIN_SHIPS, BUILTIN_DECKS).expect("the built-in ships are valid")
    }

    pub fn index(&self, id: &str) -> Option<usize> {
        self.defs.iter().position(|d| d.id == id)
    }
}
