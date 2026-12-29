//! Deployment: where units may stand, and placing them there at once.
use super::Battle;
use crate::army::*;
use crate::defs::UnitClass;
use crate::math::*;
use crate::world::Walker;

impl Battle {
    /// Places a side's units in a sensible battle line inside its zone:
    /// missiles in front, melee infantry in the centre line, cavalry on the
    /// wings, the general behind.
    pub fn default_deployment(&mut self, side: u8) {
        if self.terrain.castle.as_ref().is_some_and(|c| c.side == side) {
            return self.man_the_castle(side);
        }
        let (zmin, zmax) = self.setup.map.deploy_zone(side);
        let forward = if side == 0 { Vec2::Y } else { -Vec2::Y };
        let center_x = (zmin.x + zmax.x) * 0.5;
        let front_y = if side == 0 { zmax.y - 30.0 } else { zmin.y + 30.0 };
        let mut missiles = vec![];
        let mut melee = vec![];
        let mut cav = vec![];
        let mut general = vec![];
        for u in self.units.iter().filter(|u| u.side == side) {
            let c = self.defs.defs[u.def].class;
            if c == UnitClass::General {
                general.push(u.id);
            } else if c.is_cavalry() {
                cav.push(u.id);
            } else if c.is_missile() {
                missiles.push(u.id);
            } else {
                melee.push(u.id);
            }
        }
        let gap = 6.0;
        let width_of = |b: &Battle, id: UnitId| {
            let u = &b.units[id as usize];
            u.files as f32 * b.defs.defs[u.def].spacing_x
        };
        let place_row = |b: &mut Battle, ids: &[UnitId], y: f32, cx: f32| -> (f32, f32) {
            let total: f32 = ids.iter().map(|&i| width_of(b, i)).sum::<f32>() + gap * ids.len().saturating_sub(1) as f32;
            let mut x = cx - total * 0.5;
            for &id in ids {
                let w = width_of(b, id);
                let pos = Vec2::new(x + w * 0.5, y);
                b.place_unit(id, pos, forward);
                x += w + gap;
            }
            (cx - total * 0.5, cx + total * 0.5)
        };
        let main_y = front_y - forward.y * 25.0;
        let (l, r) = place_row(self, &melee, main_y, center_x);
        place_row(self, &missiles, front_y, center_x);
        let half = cav.len().div_ceil(2);
        let (left, right) = cav.split_at(half);
        let mut x = l - gap;
        for &id in left {
            let w = width_of(self, id);
            self.place_unit(id, Vec2::new(x - w * 0.5, main_y), forward);
            x -= w + gap;
        }
        let mut x = r + gap;
        for &id in right {
            let w = width_of(self, id);
            self.place_unit(id, Vec2::new(x + w * 0.5, main_y), forward);
            x += w + gap;
        }
        place_row(self, &general, main_y - forward.y * 40.0, center_x);
    }

    /// Instantly positions a unit (deployment only).
    pub fn place_unit(&mut self, id: UnitId, pos: Vec2, facing: Vec2) {
        let (zmin, zmax) = self.setup.map.deploy_zone(self.units[id as usize].side);
        let mut pos = Vec2::new(pos.x.clamp(zmin.x, zmax.x), pos.y.clamp(zmin.y, zmax.y));
        if !self.in_deploy_zone(self.units[id as usize].side, pos) {
            pos = self.nearest_in_castle(pos);
        }
        self.teleport_unit(id, pos, facing);
    }

    /// Instantly positions a unit anywhere (scenario scripting and tests).
    pub fn teleport_unit(&mut self, id: UnitId, pos: Vec2, facing: Vec2) {
        let pos = self.terrain.nearest_passable(pos);
        let u = &mut self.units[id as usize];
        u.anchor = pos;
        u.facing = safe_norm(facing, u.facing);
        u.order = Order::Idle;
        u.queue.clear();
        u.marching = false;
        u.path.clear();
        let def = &self.defs.defs[u.def];
        let count = u.alive.max(1);
        let mut k = 0;
        for &sid in &u.soldiers {
            let s = &mut self.soldiers[sid as usize];
            if !s.alive() {
                continue;
            }
            s.slot = k;
            let off = slot_offset(k, u.files, count, def);
            let place = u.anchor + local_to_world(off, u.facing);
            s.pos = if self.terrain.castle.is_some() {
                // Not on the other side of a wall.
                let w = Walker { side: s.side, foot: def.on_foot() };
                let p = self.terrain.straight_way(u.anchor, place, w, false, self.tick);
                let p = if p == place { p } else { p + s.loose_offset };
                if self.terrain.straight_way(u.anchor, p, w, false, self.tick) == p {
                    p
                } else {
                    u.anchor
                }
            } else {
                self.terrain.nearest_passable(place)
            };
            s.vel = Vec2::ZERO;
            s.facing = u.facing;
            k += 1;
        }
    }

    pub fn in_deploy_zone(&self, side: u8, p: Vec2) -> bool {
        let (a, b) = self.setup.map.deploy_zone(side);
        if self.terrain.castle.as_ref().is_some_and(|c| c.side == side) && (self.terrain.level_at(p) == 0 || !self.terrain.passable(p)) {
            return false;
        }
        p.x >= a.x && p.y >= a.y && p.x <= b.x && p.y <= b.y
    }
}
