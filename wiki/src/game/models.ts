import table from '@repo/assets/models/soldiers.ron?raw';
import who from '@repo/assets/wiki/units.json?raw';
import { parseRon } from '../data/ron';
import type { Unit } from './units';

/** A stretch of the animation texture, one row per frame. */
export interface Clip {
  name: string;
  first: number;
  frames: number;
  loops: boolean;
  /** Metres covered by one turn. */
  stride: number;
}

type Rgb = [number, number, number];

/** Linear colours that the horse's paint is multiplied by, and how much white it has on face and legs, 0 to 1. */
export interface Coat {
  body: Rgb;
  points: Rgb;
  mane: Rgb;
  white: number;
}

export interface UnitModel {
  url: string;
  /** Numbers of the parts he wears, of those that only some men do; see `soldiers.py`. */
  wears: number[];
  /** His horse's, if he has one. */
  coat?: Coat;
  clips: ReadonlyMap<string, Clip>;
}

/** The game's own models, at their finest. */
const files = import.meta.glob<string>('@repo/assets/models/{*_ashigaru,*_samurai,*_cavalry,*_monk,general}_0.glb', { eager: true, query: '?url', import: 'default' });
const { clips } = parseRon(table) as unknown as { clips: Record<string, Clip[]> };

/** Each unit's model, by the unit's id. `tools/blender/wiki.py` says who wears what and rides which horse, as in the pictures. */
export const UNIT_MODELS: ReadonlyMap<string, UnitModel> = new Map(
  Object.entries(JSON.parse(who) as Record<string, { model: string; wears: number[]; coat?: Coat }>).map(([id, { model, wears, coat }]) => {
    const url = Object.entries(files).find(([path]) => path.endsWith(`/${model}_0.glb`))?.[1];
    if (!url || !clips[model]) throw new Error(`No model '${model}' for '${id}'`);
    return [id, { url, wears, coat, clips: new Map(clips[model].map((c) => [c.name, c])) }];
  }),
);

/** A clip shown for some seconds; one that repeats takes `turn` seconds each time. */
export interface Step {
  clip: Clip;
  seconds: number;
  turn: number;
}

/** Seconds, as in `soldier_model.rs`. */
const GUARD = 2.3;
const ATTACK = 0.45;
const FIRE = 0.6;

/** What a man can be seen doing, over and over, at the pace he does it in battle. */
export function movesOf(unit: Unit): Map<string, Step[]> {
  const model = UNIT_MODELS.get(unit.id);
  if (!model) throw new Error(`No model for '${unit.id}'`);
  const step = (name: string, seconds: number, turn = seconds): Step => {
    const clip = model.clips.get(name);
    if (!clip) throw new Error(`No clip '${name}' for '${unit.id}'`);
    return { clip, seconds, turn };
  };
  const gait = (name: string, speed: number) => [step(name, (model.clips.get(name)?.stride ?? 0) / speed)];
  const moves = new Map<string, Step[]>([
    ['Ready', [step('guard', GUARD)]],
    ['Walk', gait('walk', unit.walk_speed)],
    ...(unit.trot_speed && unit.canter_speed ? ([['Trot', gait('trot', unit.trot_speed)], ['Canter', gait('canter', unit.canter_speed)]] as const) : []),
    [unit.canter_speed ? 'Gallop' : 'Run', gait('run', unit.run_speed)],
    ['Fight', ['attack', 'attack_b', 'attack_c', 'attack_d'].flatMap((a) => [step(a, ATTACK), step('guard', unit.attack_interval - ATTACK, GUARD)])],
  ]);
  if (unit.missile) moves.set('Shoot', [step('shoot', FIRE), step('reload', unit.missile.reload - FIRE)]);
  return moves;
}

/** Two rows of the animation and how far it is from the first to the second. */
export type Moment = [a: number, b: number, share: number];

/** `time` seconds into the step. */
export function momentOf({ clip, turn }: Step, time: number): Moment {
  if (clip.loops) {
    const f = ((time / turn) % 1) * clip.frames;
    const i = Math.floor(f);
    return [clip.first + (i % clip.frames), clip.first + ((i + 1) % clip.frames), f - i];
  }
  const f = Math.min(time / turn, 1) * (clip.frames - 1);
  const i = Math.min(Math.floor(f), clip.frames - 2);
  return [clip.first + i, clip.first + i + 1, f - i];
}
