//! Line of sight and fog of war, per side.
use crate::battle::{Battle, Sighting};
use crate::world::TerrainKind;

pub const FOREST_SPOT_RANGE: f32 = 60.0;

impl Battle {
    pub(crate) fn update_visibility(&mut self) {
        let (clear, dark) = (self.setup.weather.sight_factor(), self.setup.time_of_day.sight_factor());
        let n = self.units.len();
        for u in self.units.iter_mut() {
            u.hidden = u.fired_recently <= 0.0 && !u.in_melee && self.terrain.kind_at(u.centroid) == TerrainKind::Forest;
        }
        // Whoever stands near a fire by night is seen by its light.
        let sight_of: Vec<f32> = self.units.iter().map(|u| clear * self.sight_by_firelight(u.centroid, dark)).collect();
        for side in 0..2u8 {
            let mut vis = vec![false; n];
            for (ei, e) in self.units.iter().enumerate() {
                if e.alive == 0 {
                    continue;
                }
                if e.side == side {
                    vis[ei] = true;
                    continue;
                }
                let sight_f = sight_of[ei];
                let e_head = e.centroid.extend(self.terrain.height_at(e.centroid) + self.defs.defs[e.def].body_height());
                for o in self.units.iter().filter(|o| o.side == side && o.alive > 0) {
                    let d = o.centroid.distance(e.centroid) - e.radius;
                    if d < 20.0 || (o.in_melee && d < 30.0) {
                        vis[ei] = true;
                        break;
                    }
                    let sight = self.defs.defs[o.def].sight * sight_f;
                    let max = if e.hidden { FOREST_SPOT_RANGE.min(sight) } else { sight };
                    // Gun smoke and muzzle flashes give positions away.
                    let max = if e.fired_recently > 0.0 { max.max(250.0 * sight_f.max(0.6)) } else { max };
                    if d > max {
                        continue;
                    }
                    let eye = o.centroid.extend(self.terrain.height_at(o.centroid) + self.defs.defs[o.def].body_height());
                    // Check centre, then the unit's extremities.
                    if self.terrain.line_of_sight(eye, e_head) {
                        vis[ei] = true;
                        break;
                    }
                }
            }
            for (i, v) in vis.iter().enumerate() {
                if *v {
                    let u = &self.units[i];
                    self.last_seen[side as usize][i] = Some(u.centroid);
                    self.last_sighting[side as usize][i] =
                        Some(Sighting { alive: u.alive, radius: u.radius, facing: u.facing, routing: u.is_routing() });
                }
            }
            self.visible[side as usize] = vis;
        }
    }
}
