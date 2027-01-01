/**
 * The simulation's rules, as `crates/sim_core` has them. `mechanics.test.ts` compares the
 * numbers with the Rust source, so a change there that isn't made here fails the tests.
 */
import { isCavalry, RULES, type Missile, type Unit } from './units';

const clamp = (x: number, min: number, max: number) => Math.min(max, Math.max(min, x));

// --- world/terrain.rs

export interface TerrainKind {
  id: string;
  name: string;
  foot: number;
  horse: number;
  fatigue: number;
  defence: number;
  note: string;
}

export const TERRAIN: TerrainKind[] = [
  { id: 'Road', name: 'Road', foot: 1.15, horse: 1.15, fatigue: 1, defence: 1, note: 'The only ground faster than grass.' },
  { id: 'Grass', name: 'Grassland', foot: 1, horse: 1, fatigue: 1, defence: 1, note: 'What everything else is measured against.' },
  { id: 'Rough', name: 'Rough ground', foot: 0.8, horse: 0.65, fatigue: 1.3, defence: 1, note: 'A nuisance on foot, worse on horseback.' },
  { id: 'Forest', name: 'Forest', foot: 0.7, horse: 0.45, fatigue: 1.3, defence: 1, note: 'Hides units that neither shoot nor fight.' },
  { id: 'Paddy', name: 'Rice paddy', foot: 0.6, horse: 0.45, fatigue: 1.8, defence: 0.85, note: 'Slow and tiring, and men in it are easier to hit.' },
  { id: 'ShallowWater', name: 'Ford or shallows', foot: 0.45, horse: 0.5, fatigue: 1.8, defence: 0.75, note: 'The worst place to be caught in a fight.' },
  { id: 'DeepWater', name: 'Deep water', foot: 0, horse: 0, fatigue: 1, defence: 1, note: 'Nobody can cross it.' },
];

/** Bridges, palisades and houses. */
export const WORKS = { climbing: 0.2, climbingDefence: 0.6, palisadeStops: 0.5, houseHeight: 5 };

/** Castles: `systems/siege.rs` and `CLIMB_RATE` in `world/terrain.rs`. Rates in metres a second. */
export const SIEGE = { climb: 0.35, ladder: 0.75, slip: 0.0011, onLadder: 0.2, rain: 1.8, wall: 0.65, tower: 0.75, hold: 180, holders: 15 };
/** The chance that a fall from so many metres kills. */
export const fallKills = (height: number): number => clamp((height - 2.5) / 8.5, 0, 0.97);
/** The chance that a fresh man who climbs a wall unharmed falls off it. */
export function slips(wall: number, ladder: boolean, rain = false): number {
  const rate = ladder ? SIEGE.ladder : SIEGE.climb;
  // The chance grows with the height, which on average is half the wall's.
  const each = SIEGE.slip * (ladder ? SIEGE.onLadder : 1) * (rain ? SIEGE.rain : 1);
  return 1 - Math.exp((-each * wall * wall) / 2 / rate);
}

/** What stands in the baileys: `Building::make` in `world/castle.rs`. `cells` of 4 m, `high` in metres, `burns` in seconds. */
export const BUILDINGS = [
  { id: 'Barracks', name: 'Barracks', cells: [4, 2], high: 5.4, strength: 700, catches: 1, burns: 100, hot: 1 },
  { id: 'Storehouse', name: 'Storehouse', cells: [2, 2], high: 6.5, strength: 1300, catches: 0.25, burns: 240, hot: 0.6 },
  { id: 'Stable', name: 'Stable', cells: [3, 2], high: 4.5, strength: 450, catches: 1.8, burns: 70, hot: 1.1 },
  { id: 'Hall', name: 'Hall', cells: [5, 4], high: 7.2, strength: 1700, catches: 0.8, burns: 160, hot: 1.3 },
  { id: 'Powder', name: 'Powder store', cells: [2, 2], high: 5, strength: 1500, catches: 0.2, burns: 240, hot: 0.6 },
] as const;

/** Burning castles: `systems/fire.rs` and `world/air.rs`. Distances in metres, `cools` in seconds. */
export const FIRE = { wounds: 0.25, tooHot: 0.12, sears: 10, cools: 150, sparks: [9, 16], blast: [15, 26, 90], smoke: 12 } as const;
/** Heat so many metres from a building that is all in flames, in a calm. */
export function heatAt(building: { hot: number; high: number }, distance: number): number {
  const near = Math.max(0, 1 - distance / (1.05 * building.high));
  return building.hot * near * Math.sqrt(near) * RULES.fire_heat;
}
/** Health a man loses in a second in such heat. */
export const searing = (heat: number): number => FIRE.sears * Math.max(0, heat - FIRE.wounds);
/** The chance that the explosion of a powder store kills at this distance. */
export const blastKills = (distance: number): number => clamp(1.05 * (1 - distance / FIRE.blast[0]), 0, 1);
/** The chance that something `high` metres tall kills a man so far from its foot when it falls. */
export function collapseKills(high: number, distance: number): number {
  const crushed = Math.min(0.6 * high, 9);
  if (distance < crushed) return RULES.collapse * (1 - (0.5 * distance) / crushed);
  // Beams fly as far again, and strike two in five.
  return distance < 2 * crushed ? RULES.collapse * 0.4 * 0.3 * (2 - distance / crushed) : 0;
}

/** Share of its speed that a unit keeps when it climbs `rise` metres per metre. */
export const slopeSpeed = (rise: number): number => 1 - clamp(rise * 1.5, -0.1, 0.45);
/** What the slope adds to melee attack; `rise` is positive when striking uphill. */
export const slopeAttack = (rise: number): number => 0 - clamp(rise * 55, -15, 15);

// --- world/conditions.rs, systems/visibility.rs

export const WEATHER = [
  { name: 'Clear', sight: 1, misfire: 0.02, accuracy: 1, fatigue: 1 },
  { name: 'Rain', sight: 0.75, misfire: 0.7, accuracy: 0.85, fatigue: 1.2 },
  { name: 'Fog', sight: 0.35, misfire: 0.1, accuracy: 1, fatigue: 1 },
] as const;

export const TIMES_OF_DAY = [
  { name: 'Day', sight: 1 },
  { name: 'Dusk', sight: 0.75 },
  { name: 'Night', sight: 0.45 },
] as const;

export const FOREST_SPOT_RANGE = 60;

// --- systems/fatigue.rs: fatigue goes from 0 (fresh) to 1 (spent)

export const fatigueSpeed = (f: number): number => 1 - 0.35 * (Math.max(f - 0.5, 0) / 0.5);
export const fatigueCombat = (f: number): number => 1 - 0.3 * (Math.max(f - 0.4, 0) / 0.6);
export const RUN_LIMIT = 0.92;
export const BRACE_LIMIT = 0.9;

/** Only horses trot and canter; their `run` is the gallop. */
export type Activity = 'rest' | 'march' | 'trot' | 'canter' | 'run' | 'fight';

export interface FatigueSituation {
  activity: Activity;
  cavalry: boolean;
  stamina: number;
  terrainFactor: number;
  weatherFactor: number;
  /** Metres climbed per metre; only counts while moving. */
  rise: number;
}

/** Change of fatigue per second. */
export function fatigueRate(s: FatigueSituation): number {
  const going = s.cavalry
    ? { march: RULES.horse_walk, trot: RULES.horse_trot, canter: RULES.horse_canter, run: RULES.horse_gallop }
    : { march: 0.0012, trot: 0.0012, canter: 0.0012, run: 0.008 };
  let rate = { fight: 0.005, rest: -0.006, ...going }[s.activity];
  if (s.activity in going && s.rise > 0.02) rate += s.rise * 0.012;
  return rate > 0 ? (rate * s.terrainFactor * s.weatherFactor) / s.stamina : rate;
}

// --- systems/melee.rs

/** Share of base weapon damage that gets through armour. */
export const armourFactor = (armour: number): number => 100 / (100 + armour * 1.5);

/** Chance that one blow lands: both men fresh, face to face, on level grass. */
export function hitChance(attacker: Unit, target: Unit): number {
  const attack = attacker.melee_attack + (isCavalry(target) ? attacker.bonus_vs_cavalry : 0);
  return clamp(0.35 + (attack - target.melee_defence) / 100, 0.08, 0.92) * RULES.melee_lethality;
}

export function blowDamage(attacker: Unit, target: Unit): number {
  const against = isCavalry(target) ? attacker.bonus_vs_cavalry * 0.35 : 0;
  return attacker.weapon_damage * armourFactor(target.armour) + attacker.ap_damage + against;
}

/** Seconds that one man needs on average to cut down one enemy, under the same conditions. */
export function secondsToFell(attacker: Unit, target: Unit): number {
  const blows = Math.ceil(target.hp / blowDamage(attacker, target));
  return (blows * attacker.attack_interval) / hitChance(attacker, target);
}

// --- systems/missiles.rs

/** How many arrows or bullets have to strike a man of this unit, on average, before he falls. */
export function strikesToFell(missile: Missile, target: Unit): number {
  const deflected = Math.min(target.armour / 300, 0.35);
  const wounds = RULES.missile_lethality * (missile.kind === 'Arrow' ? RULES.arrow_lethality : 1);
  const damage = missile.damage * armourFactor(target.armour) + missile.ap_damage;
  return Math.ceil(target.hp / damage) / ((1 - deflected) * wounds);
}

// --- systems/morale.rs

export const STEADY_THRESHOLD = 15;
export const GENERAL_AURA = 70;
export const INSPIRING_RANGE = 50;

/** What sets a unit apart besides its numbers. */
export function traitsOf(unit: Unit): string[] {
  const traits = [];
  if (unit.fearless) traits.push('Fearless: friends in flight do not shake it.');
  if (unit.inspires > 0) traits.push(`Inspiring: friends within ${INSPIRING_RANGE} m get +${unit.inspires} morale.`);
  return traits;
}

export interface MoraleSituation {
  base: number;
  fearless: boolean;
  /** What the best inspiring friend nearby gives. */
  inspired: number;
  /** Shares from 0 to 1. The recent ones are men who fell in about the last 7 seconds. */
  lost: number;
  recentMelee: number;
  recentShot: number;
  armyLost: number;
  fatigue: number;
  struck: 'front' | 'flank' | 'rear';
  general: 'near' | 'away' | 'dead';
  alliesFleeing: number;
  underFire: boolean;
  winning: boolean;
  rallyCry: boolean;
}

export interface MoraleModifier {
  label: string;
  value: number;
}

/** The same list that the unit panel shows in the game. */
export function moraleModifiers(s: MoraleSituation): MoraleModifier[] {
  const recent = Math.min((s.recentMelee * RULES.melee_morale + s.recentShot * RULES.missile_morale) * 180, 40);
  const all: MoraleModifier[] = [
    { label: 'Base', value: s.base },
    { label: 'Casualties', value: s.lost > 0.01 ? -s.lost * 45 : 0 },
    { label: 'Heavy recent losses', value: recent > 0.5 ? -recent : 0 },
    { label: 'Attacked from the rear', value: s.struck === 'rear' ? -20 * RULES.flank_morale : 0 },
    { label: 'Attacked in the flank', value: s.struck === 'flank' ? -10 * RULES.flank_morale : 0 },
    { label: 'General nearby', value: s.general === 'near' ? 12 : 0 },
    { label: 'Inspired by friends nearby', value: s.inspired },
    { label: 'General killed', value: s.general === 'dead' ? -15 : 0 },
    { label: 'Allies fleeing', value: s.fearless ? 0 : -Math.min(s.alliesFleeing * 6, 24) },
    { label: 'Under missile fire', value: s.underFire ? -12 * RULES.missile_morale : 0 },
    { label: 'Exhausted', value: s.fatigue > 0.9 ? -14 : 0 },
    { label: 'Tired', value: s.fatigue > 0.7 && s.fatigue <= 0.9 ? -6 : 0 },
    { label: 'Winning the fight', value: s.winning ? 8 : 0 },
    { label: 'Army losing', value: s.armyLost > 0.3 ? -(s.armyLost - 0.3) * 30 : 0 },
    { label: 'Rallied by the general', value: s.rallyCry ? 25 : 0 },
  ];
  return all.filter((m) => m.value !== 0);
}

export type MoraleState = 'Steady' | 'Wavering' | 'Routing';

export const moraleState = (morale: number): MoraleState =>
  morale < 0 ? 'Routing' : morale < STEADY_THRESHOLD ? 'Wavering' : 'Steady';
