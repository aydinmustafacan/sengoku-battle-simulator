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
        self.active()
            .filter(|e| filter(e))
            .min_by(|a, b| a.pos.distance(p).partial_cmp(&b.pos.distance(p)).unwrap())
    }
    pub fn centre(&self) -> Option<Vec2> {
        let (sum, w) = self
            .active()
            .fold((Vec2::ZERO, 0.0), |(s, w), e| (s + e.pos * e.alive as f32, w + e.alive as f32));
        (w > 0.0).then(|| sum / w)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::*;

    fn hide_all(b: &mut Battle, side: u8) {
        b.visible[side as usize].iter_mut().for_each(|v| *v = false);
        b.last_seen[side as usize].iter_mut().for_each(|p| *p = None);
    }

    #[test]
    fn unseen_enemies_are_unknown_without_cheat() {
        let mut b = battle(flat_map(), &["yari_ashigaru"], &["yari_ashigaru", "katana_samurai"], 1);
        hide_all(&mut b, 0);
        assert!(SideView::new(&b, 0, false).enemies.is_empty());
        // Cheat vision sees every enemy, and only enemies.
        let v = SideView::new(&b, 0, true);
        assert_eq!(v.enemies.len(), 2);
        assert!(v.enemies.iter().all(|e| b.units[e.id as usize].side == 1 && e.visible));
    }

    #[test]
    fn hidden_enemy_is_remembered_where_last_seen() {
        let mut b = battle(flat_map(), &["yari_ashigaru"], &["katana_samurai"], 1);
        hide_all(&mut b, 0);
        let enemy = b.units.iter().find(|u| u.side == 1).unwrap().id;
        let ghost = Vec2::new(123.0, 456.0);
        let seen = Sighting { alive: 80, radius: 9.0, facing: Vec2::X, routing: false };
        b.last_seen[0][enemy as usize] = Some(ghost);
        b.last_sighting[0][enemy as usize] = Some(seen);
        // Since then it has fought, lost men, turned and broken.
        let u = &mut b.units[enemy as usize];
        u.in_melee = true;
        u.alive = 5;
        u.radius = 2.0;
        u.facing = -Vec2::Y;
        u.morale_state = MoraleState::Routing;
        let v = SideView::new(&b, 0, false);
        assert_eq!(v.enemies.len(), 1);
        let k = &v.enemies[0];
        assert_eq!(k.pos, ghost);
        assert!(!k.visible);
        // What can't be seen can't be known: strength, facing and morale are
        // as last seen, and there is no melee/brace info.
        assert_eq!((k.alive, k.radius, k.facing, k.routing), (80, 9.0, Vec2::X, false));
        assert_eq!(k.power, 80.0 * b.def_of(enemy).power());
        assert!(!k.in_melee && !k.braced);
    }

    #[test]
    fn destroyed_units_are_not_listed() {
        let mut b = battle(flat_map(), &["yari_ashigaru"], &["katana_samurai", "yari_ashigaru"], 1);
        let enemy = b.units.iter().find(|u| u.side == 1).unwrap().id;
        b.units[enemy as usize].alive = 0;
        let v = SideView::new(&b, 0, true);
        assert_eq!(v.enemies.len(), 1);
        assert_ne!(v.enemies[0].id, enemy);
    }

    #[test]
    fn centre_is_weighted_by_soldiers_and_ignores_routers() {
        let mut router = known(2, 1000.0, 1000.0, UnitClass::SpearInfantry, 500);
        router.routing = true;
        let v = SideView {
            side: 0,
            enemies: vec![known(0, 0.0, 0.0, UnitClass::SpearInfantry, 100), known(1, 100.0, 0.0, UnitClass::SpearInfantry, 300), router],
        };
        let c = v.centre().unwrap();
        assert!((c.x - 75.0).abs() < 1e-3 && c.y.abs() < 1e-3, "{c:?}");
        assert_eq!(v.active().count(), 2);
        assert!(SideView { side: 0, enemies: vec![] }.centre().is_none());
    }

    #[test]
    fn nearest_active_applies_the_filter() {
        let v = SideView {
            side: 0,
            enemies: vec![known(0, 10.0, 0.0, UnitClass::Cavalry, 40), known(1, 50.0, 0.0, UnitClass::SpearInfantry, 120)],
        };
        assert_eq!(v.nearest_active(Vec2::ZERO, |_| true).unwrap().id, 0);
        assert_eq!(v.nearest_active(Vec2::ZERO, |e| !e.class.is_cavalry()).unwrap().id, 1);
        assert!(v.nearest_active(Vec2::ZERO, |e| e.class == UnitClass::General).is_none());
    }
}
