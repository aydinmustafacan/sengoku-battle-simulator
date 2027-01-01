import type { Unit } from './units';

export interface Stat {
  key: string;
  label: string;
  unit?: string;
  group: 'Unit' | 'Hand to hand' | 'Shooting' | 'Movement and nerve';
  /** What the number does. */
  help: string;
  of: (unit: Unit) => number | null;
  format?: (value: number) => string;
  /** Left out of the table until the reader asks for it. */
  detail?: boolean;
}

export const STATS: Stat[] = [
  { key: 'soldiers', label: 'Men', group: 'Unit', help: 'Men in a full unit', of: (u) => u.soldiers },
  { key: 'cost', label: 'Cost', group: 'Unit', help: 'Points from the army budget', of: (u) => u.cost },
  { key: 'hp', label: 'Hit points', group: 'Unit', help: 'Damage that one man can take', of: (u) => u.hp },
  { key: 'armour', label: 'Armour', group: 'Unit', help: 'Reduces base damage from weapons and missiles', of: (u) => u.armour },
  { key: 'melee_attack', label: 'Attack', group: 'Hand to hand', help: 'Raises the chance to land a blow', of: (u) => u.melee_attack },
  { key: 'melee_defence', label: 'Defence', group: 'Hand to hand', help: 'Lowers the chance to be hit', of: (u) => u.melee_defence },
  { key: 'weapon_damage', label: 'Damage', group: 'Hand to hand', help: 'Base damage of a blow, reduced by armour', of: (u) => u.weapon_damage },
  { key: 'ap_damage', label: 'Piercing', group: 'Hand to hand', help: 'Damage of a blow that armour does not reduce', of: (u) => u.ap_damage },
  { key: 'charge_bonus', label: 'Charge', group: 'Hand to hand', help: 'Extra attack for four seconds after a charge strikes home', of: (u) => u.charge_bonus },
  { key: 'bonus_vs_cavalry', label: 'Against horse', group: 'Hand to hand', help: 'Extra attack against mounted units', of: (u) => u.bonus_vs_cavalry },
  { key: 'attack_interval', label: 'Blow every', unit: 's', group: 'Hand to hand', help: 'Seconds between two blows', of: (u) => u.attack_interval, detail: true },
  { key: 'reach', label: 'Reach', unit: 'm', group: 'Hand to hand', help: 'How far the weapon reaches', of: (u) => u.reach, detail: true },
  { key: 'range', label: 'Range', unit: 'm', group: 'Shooting', help: 'How far it shoots on level ground', of: (u) => u.missile?.range ?? null },
  { key: 'accuracy', label: 'Accuracy', group: 'Shooting', help: 'Higher means that shots scatter less', of: (u) => u.missile?.accuracy ?? null, format: (v) => `${Math.round(v * 100)}%` },
  { key: 'reload', label: 'Reload', unit: 's', group: 'Shooting', help: 'Seconds between two shots', of: (u) => u.missile?.reload ?? null },
  { key: 'ammo', label: 'Shots', group: 'Shooting', help: 'Arrows or bullets that each man carries', of: (u) => u.missile?.ammo ?? null },
  { key: 'missile_damage', label: 'Shot damage', group: 'Shooting', help: 'Base damage of an arrow or bullet, reduced by armour', of: (u) => u.missile?.damage ?? null },
  { key: 'missile_ap', label: 'Shot piercing', group: 'Shooting', help: 'Damage of an arrow or bullet that armour does not reduce', of: (u) => u.missile?.ap_damage ?? null },
  { key: 'morale', label: 'Morale', group: 'Movement and nerve', help: 'Where its nerve starts from', of: (u) => u.morale },
  { key: 'walk_speed', label: 'Walk', unit: 'm/s', group: 'Movement and nerve', help: 'Speed when marching on grass', of: (u) => u.walk_speed },
  { key: 'trot_speed', label: 'Trot', unit: 'm/s', group: 'Movement and nerve', help: 'Speed of horses at a trot on grass', of: (u) => u.trot_speed, detail: true },
  { key: 'canter_speed', label: 'Canter', unit: 'm/s', group: 'Movement and nerve', help: 'Speed of horses at a canter on grass', of: (u) => u.canter_speed, detail: true },
  { key: 'run_speed', label: 'Run', unit: 'm/s', group: 'Movement and nerve', help: 'Speed when running or charging on grass', of: (u) => u.run_speed },
  { key: 'stamina', label: 'Stamina', group: 'Movement and nerve', help: 'Below 1 it tires faster', of: (u) => u.stamina, detail: true },
  { key: 'sight', label: 'Sight', unit: 'm', group: 'Movement and nerve', help: 'How far it sees on a clear day', of: (u) => u.sight, detail: true },
  { key: 'mass', label: 'Mass', unit: 'kg', group: 'Movement and nerve', help: 'Weight of a man, and of his horse if he has one', of: (u) => u.mass, detail: true },
];

export const showStat = (stat: Stat, value: number | null): string =>
  value === null ? 'None' : (stat.format?.(value) ?? `${value}${stat.unit ? ` ${stat.unit}` : ''}`);
