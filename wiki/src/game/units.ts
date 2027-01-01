import source from '@repo/assets/data/units.ron?raw';
import { parseRon } from '../data/ron';

export type UnitClass =
  | 'SpearInfantry'
  | 'SwordInfantry'
  | 'PolearmInfantry'
  | 'MissileInfantry'
  | 'Cavalry'
  | 'MissileCavalry'
  | 'General';

export interface Missile {
  kind: 'Arrow' | 'Bullet';
  range: number;
  accuracy: number;
  reload: number;
  ammo: number;
  damage: number;
  ap_damage: number;
  speed: number;
}

/** What the crews of a unit serve. */
export interface Engine {
  kind: 'Cannon' | 'Mangonel';
  crew: number;
  range: number;
  min_range: number;
  reload: number;
  ammo: number;
  /** Damage to the works of a castle, and to a man struck. */
  structure: number;
  damage: number;
}

/** Field names are those of `units.ron`. */
export interface Unit {
  id: string;
  name: string;
  description: string;
  class: UnitClass;
  soldiers: number;
  cost: number;
  hp: number;
  melee_attack: number;
  melee_defence: number;
  armour: number;
  weapon_damage: number;
  ap_damage: number;
  charge_bonus: number;
  bonus_vs_cavalry: number;
  mass: number;
  walk_speed: number;
  run_speed: number;
  /** Of horses. */
  trot_speed: number | null;
  canter_speed: number | null;
  stamina: number;
  morale: number;
  spacing_x: number;
  spacing_y: number;
  radius: number;
  reach: number;
  attack_interval: number;
  can_brace: boolean;
  sight: number;
  missile: Missile | null;
  engine: Engine | null;
  fearless: boolean;
  /** Morale it gives to friends nearby. */
  inspires: number;
}

export interface CombatRules {
  missile_lethality: number;
  arrow_lethality: number;
  missile_morale: number;
  melee_lethality: number;
  melee_morale: number;
  cavalry_charge: number;
  cavalry_shove: number;
  flank_morale: number;
  rally_time: number;
  steady_fire: number;
  fire_heat: number;
  fire_smoke: number;
  fire_wind: number;
  fire_light: number;
  collapse: number;
  horse_gathers: number;
  horse_walk: number;
  horse_trot: number;
  horse_canter: number;
  horse_gallop: number;
}

/** What the game assumes for fields that a unit leaves out (`defs/units.rs`). */
export const UNIT_DEFAULTS = {
  description: '',
  ap_damage: 0,
  charge_bonus: 0,
  bonus_vs_cavalry: 0,
  trot_speed: null,
  canter_speed: null,
  stamina: 1,
  spacing_x: 1.2,
  spacing_y: 1.2,
  radius: 0.35,
  reach: 1.2,
  attack_interval: 1.4,
  can_brace: false,
  sight: 350,
  missile: null,
  engine: null,
  fearless: false,
  inspires: 0,
};

const ENGINE_DEFAULTS = { min_range: 0 };

const file = parseRon(source) as unknown as { rules: CombatRules; units: Partial<Unit>[] };

export const RULES: CombatRules = file.rules;
export const UNITS: Unit[] = file.units.map((unit) => ({ ...UNIT_DEFAULTS, ...unit, engine: unit.engine ? { ...ENGINE_DEFAULTS, ...unit.engine } : null }) as Unit);

export const CLASS_LABELS: Record<UnitClass, string> = {
  SpearInfantry: 'Spear infantry',
  SwordInfantry: 'Sword infantry',
  PolearmInfantry: 'Polearm infantry',
  MissileInfantry: 'Missile infantry',
  Cavalry: 'Shock cavalry',
  MissileCavalry: 'Missile cavalry',
  General: 'General',
};

export const isCavalry = (unit: Unit): boolean => ['Cavalry', 'MissileCavalry', 'General'].includes(unit.class);
const isMissileClass = (unit: Unit): boolean => ['MissileInfantry', 'MissileCavalry'].includes(unit.class);

export function unitById(id: string): Unit {
  const unit = UNITS.find((u) => u.id === id);
  if (!unit) throw new Error(`No unit '${id}' in units.ron`);
  return unit;
}

/** Where each man stands when a unit first forms up, in metres; the front rank is at y = 0. */
export function formation(unit: Unit): { x: number; y: number }[] {
  const ranks = isCavalry(unit) ? 2 : isMissileClass(unit) ? 3 : 4;
  const files = Math.ceil(unit.soldiers / ranks);
  return Array.from({ length: unit.soldiers }, (_, i) => {
    const rank = Math.floor(i / files);
    const inRank = Math.min(files, unit.soldiers - rank * files);
    return { x: ((i % files) - (inRank - 1) / 2) * unit.spacing_x, y: rank * unit.spacing_y };
  });
}
