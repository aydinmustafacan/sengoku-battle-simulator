use crate::defs::CombatRules;
use crate::orders::Gait;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum UnitClass {
    SpearInfantry,
    SwordInfantry,
    PolearmInfantry,
    MissileInfantry,
    Cavalry,
    MissileCavalry,
    General,
}

impl UnitClass {
    pub fn is_cavalry(self) -> bool {
        matches!(self, UnitClass::Cavalry | UnitClass::MissileCavalry | UnitClass::General)
    }
    pub fn is_missile(self) -> bool {
        matches!(self, UnitClass::MissileInfantry | UnitClass::MissileCavalry)
    }
    pub fn is_melee_infantry(self) -> bool {
        matches!(self, UnitClass::SpearInfantry | UnitClass::SwordInfantry | UnitClass::PolearmInfantry)
    }
    pub fn label(self) -> &'static str {
        match self {
            UnitClass::SpearInfantry => "Spear infantry",
            UnitClass::SwordInfantry => "Sword infantry",
            UnitClass::PolearmInfantry => "Polearm infantry",
            UnitClass::MissileInfantry => "Missile infantry",
            UnitClass::Cavalry => "Shock cavalry",
            UnitClass::MissileCavalry => "Missile cavalry",
            UnitClass::General => "General",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum MissileKind {
    Arrow,
    Bullet,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MissileDef {
    pub kind: MissileKind,
    pub range: f32,
    pub accuracy: f32,
    pub reload: f32,
    pub ammo: u32,
    pub damage: f32,
    pub ap_damage: f32,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum EngineKind {
    /// Shoots flat, and breaks stone.
    Cannon,
    /// Throws stones and fire in a high arc.
    Mangonel,
}

/// What a unit that serves siege engines shoots with. Its men are the crews.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct EngineDef {
    pub kind: EngineKind,
    /// Men it takes to serve one.
    pub crew: u32,
    pub range: f32,
    #[serde(default)]
    pub min_range: f32,
    pub reload: f32,
    /// Shots for each.
    pub ammo: u32,
    pub speed: f32,
    /// Metres it goes astray for every hundred it flies.
    pub spread: f32,
    /// Damage to walls and buildings, and to men within `splash` metres.
    pub structure: f32,
    pub damage: f32,
    pub splash: f32,
    /// How much of a building one hit sets alight, 0..1.
    #[serde(default)]
    pub ignites: f32,
}

fn d_stamina() -> f32 {
    1.0
}
fn d_spacing() -> f32 {
    1.2
}
fn d_radius() -> f32 {
    0.35
}
fn d_reach() -> f32 {
    1.2
}
fn d_interval() -> f32 {
    1.4
}
fn d_sight() -> f32 {
    350.0
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct UnitDef {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub class: UnitClass,
    pub soldiers: u32,
    pub cost: u32,
    pub hp: f32,
    pub melee_attack: f32,
    pub melee_defence: f32,
    pub armour: f32,
    pub weapon_damage: f32,
    #[serde(default)]
    pub ap_damage: f32,
    #[serde(default)]
    pub charge_bonus: f32,
    #[serde(default)]
    pub bonus_vs_cavalry: f32,
    pub mass: f32,
    pub walk_speed: f32,
    pub run_speed: f32,
    /// Of horses. Left out (0), they lie between the walk and the gallop.
    #[serde(default)]
    pub trot_speed: f32,
    #[serde(default)]
    pub canter_speed: f32,
    #[serde(default = "d_stamina")]
    pub stamina: f32,
    pub morale: f32,
    #[serde(default = "d_spacing")]
    pub spacing_x: f32,
    #[serde(default = "d_spacing")]
    pub spacing_y: f32,
    #[serde(default = "d_radius")]
    pub radius: f32,
    #[serde(default = "d_reach")]
    pub reach: f32,
    #[serde(default = "d_interval")]
    pub attack_interval: f32,
    #[serde(default)]
    pub can_brace: bool,
    #[serde(default = "d_sight")]
    pub sight: f32,
    #[serde(default)]
    pub missile: Option<MissileDef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engine: Option<EngineDef>,
    /// Doesn't lose heart when friends flee nearby.
    #[serde(default)]
    pub fearless: bool,
    /// Morale it gives to friends nearby. Only the best of several counts.
    #[serde(default)]
    pub inspires: f32,
}

impl UnitDef {
    /// Neither mounted nor bound to an engine: its men can climb.
    pub fn on_foot(&self) -> bool {
        !self.class.is_cavalry() && self.engine.is_none()
    }
    /// How fast it goes at a gait when fresh. Men on foot walk instead of
    /// trotting and cantering.
    pub fn speed_at(&self, gait: Gait) -> f32 {
        let or = |speed: f32, share: f32| if speed > 0.0 { speed } else { self.walk_speed + (self.run_speed - self.walk_speed) * share };
        match gait {
            Gait::Gallop => self.run_speed,
            Gait::Trot if self.class.is_cavalry() => or(self.trot_speed, 0.25),
            Gait::Canter if self.class.is_cavalry() => or(self.canter_speed, 0.55),
            _ => self.walk_speed,
        }
    }
    /// How many engines a full unit serves.
    pub fn engines(&self) -> u32 {
        self.engine.as_ref().map_or(0, |e| self.soldiers.div_ceil(e.crew.max(1)))
    }
    /// Body height in metres (used for missile hits and line of sight).
    pub fn body_height(&self) -> f32 {
        if self.class.is_cavalry() {
            2.5
        } else {
            1.7
        }
    }
    /// Horsemen who fight on with the sword after the charge, instead of riding
    /// off to charge again with the spear.
    pub fn is_mounted_swordsman(&self) -> bool {
        self.class == UnitClass::Cavalry && self.reach < 1.6
    }
    /// What sets it apart besides its numbers, in words.
    pub fn traits(&self) -> Vec<String> {
        let mut out = Vec::new();
        if self.fearless {
            out.push("Fearless: friends in flight don't shake it".to_string());
        }
        if self.inspires > 0.0 {
            out.push(format!("Inspiring: friends nearby get +{:.0} morale", self.inspires));
        }
        out
    }
    /// Rough fighting value of one soldier, used by AI and army balance.
    pub fn power(&self) -> f32 {
        let melee = self.melee_attack + self.melee_defence + self.armour * 0.4 + self.charge_bonus * 0.3;
        let missile = self.missile.as_ref().map(|m| (m.damage + m.ap_damage) * m.accuracy * 60.0 / m.reload).unwrap_or(0.0);
        let engine = self.engine.as_ref().map(|e| (e.structure + e.damage) * 8.0 / e.reload).unwrap_or(0.0);
        (melee + missile + engine) * (self.hp / 40.0) * if self.class.is_cavalry() { 1.6 } else { 1.0 }
    }
}

#[derive(Deserialize, Serialize)]
struct UnitFile {
    #[serde(default)]
    rules: CombatRules,
    units: Vec<UnitDef>,
}

/// All unit definitions available for a battle.
#[derive(Clone, Debug)]
pub struct DefLibrary {
    pub rules: CombatRules,
    pub defs: Vec<UnitDef>,
    by_id: HashMap<String, usize>,
}

pub const BUILTIN_UNITS: &str = include_str!("../../../../assets/data/units.ron");

impl DefLibrary {
    pub fn from_ron(text: &str) -> Result<Self, String> {
        let file: UnitFile = ron::from_str(text).map_err(|e| e.to_string())?;
        let by_id = file.units.iter().enumerate().map(|(i, d)| (d.id.clone(), i)).collect();
        Ok(DefLibrary { rules: file.rules, defs: file.units, by_id })
    }
    pub fn builtin() -> Self {
        Self::from_ron(BUILTIN_UNITS).expect("built-in unit file must parse")
    }
    pub fn index_of(&self, id: &str) -> Option<usize> {
        self.by_id.get(id).copied()
    }
    pub fn get(&self, id: &str) -> Option<&UnitDef> {
        self.index_of(id).map(|i| &self.defs[i])
    }
    /// Replace the rules, and the stats of existing definitions, from a freshly loaded library
    /// (hot reload). Unknown ids are ignored; the soldier count is kept since
    /// it cannot change mid-battle.
    pub(crate) fn hot_reload_from(&mut self, other: &DefLibrary) -> usize {
        self.rules = other.rules.clone();
        let mut n = 0;
        for d in self.defs.iter_mut() {
            if let Some(o) = other.get(&d.id) {
                let soldiers = d.soldiers;
                *d = o.clone();
                d.soldiers = soldiers;
                n += 1;
            }
        }
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn builtin_parses() {
        let lib = DefLibrary::builtin();
        assert!(lib.defs.len() >= 10);
        assert!(lib.get("yari_ashigaru").unwrap().can_brace);
        assert!(lib.get("teppo_ashigaru").unwrap().missile.is_some());
        assert!(lib.get("katana_cavalry").unwrap().is_mounted_swordsman());
        assert!(!lib.get("yari_cavalry").unwrap().is_mounted_swordsman());
        assert_eq!(lib.get("naginata_monk").unwrap().traits().len(), 2);
        assert!(lib.get("naginata_samurai").unwrap().traits().is_empty());
    }

    /// Replays carry their unit file: one from before there were rules must be
    /// played back as it was fought.
    #[test]
    fn a_file_without_rules_means_the_original_ones() {
        let (start, end) = (BUILTIN_UNITS.find("rules: (").unwrap(), BUILTIN_UNITS.find("units: [").unwrap());
        let old = format!("{}{}", &BUILTIN_UNITS[..start], &BUILTIN_UNITS[end..]);
        assert_eq!(DefLibrary::from_ron(&old).unwrap().rules, CombatRules::default());
        assert_ne!(DefLibrary::builtin().rules, CombatRules::default());
    }
}
