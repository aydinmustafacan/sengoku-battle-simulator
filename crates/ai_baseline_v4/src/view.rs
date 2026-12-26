//! Perception: the battle as one side can see it through fog of war.
use sim_core::*;

/// What one side knows about an enemy unit.
#[derive(Clone, Debug)]
pub struct Known {
    pub id: UnitId,
    pub pos: Vec2,
    pub radius: f32,
    pub facing: Vec2,
    pub class: UnitClass,
    pub alive: u32,
    pub power: f32,
    pub routing: bool,
    pub in_melee: bool,
    pub braced: bool,
    pub can_brace: bool,
    pub visible: bool,
}

/// The battle as seen from one side.
pub struct SideView {
    pub side: u8,
    pub enemies: Vec<Known>,
}

impl SideView {
    pub fn new(b: &Battle, side: u8, cheat: bool) -> Self {
        let mut enemies = Vec::new();
        for u in b.units.iter().filter(|u| u.side != side && u.alive > 0) {
            let vis = cheat || b.visible[side as usize][u.id as usize];
            // Out of sight, only what was last seen is known. (Destroyed units
            // are dropped even if unseen, like the player's map markers.)
            let (pos, seen) = if vis {
                (u.centroid, Sighting { alive: u.alive, radius: u.radius, facing: u.facing, routing: u.is_routing() })
            } else {
                match (b.last_seen[side as usize][u.id as usize], b.last_sighting[side as usize][u.id as usize]) {
                    (Some(pos), Some(seen)) => (pos, seen),
                    _ => continue,
                }
            };
            let def = &b.defs.defs[u.def];
            enemies.push(Known {
                id: u.id,
                pos,
                radius: seen.radius,
                facing: seen.facing,
                class: def.class,
                alive: seen.alive,
                power: seen.alive as f32 * def.power(),
                routing: seen.routing,
                in_melee: vis && u.in_melee,
                braced: vis && u.braced,
                can_brace: def.can_brace,
                visible: vis,
            });
        }
        SideView { side, enemies }
    }
    pub fn active(&self) -> impl Iterator<Item = &Known> {
        self.enemies.iter().filter(|e| !e.routing)
    }
    pub fn nearest_active(&self, p: Vec2, filter: impl Fn(&Known) -> bool) -> Option<&Known> {
        self.active().filter(|e| filter(e)).min_by(|a, b| a.pos.distance(p).partial_cmp(&b.pos.distance(p)).unwrap())
    }
    pub fn centre(&self) -> Option<Vec2> {
        let (sum, w) = self.active().fold((Vec2::ZERO, 0.0), |(s, w), e| (s + e.pos * e.alive as f32, w + e.alive as f32));
        (w > 0.0).then(|| sum / w)
    }
}
