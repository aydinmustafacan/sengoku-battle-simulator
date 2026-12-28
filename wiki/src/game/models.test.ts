import { describe, expect, it } from 'vitest';
import { momentOf, movesOf, UNIT_MODELS, type Clip } from './models';
import { UNITS } from './units';

it('every unit has a model, and every model a unit', () => {
  expect([...UNIT_MODELS.keys()].sort()).toEqual(UNITS.map((u) => u.id).sort());
});

it('every unit has moves that take time, and only those with missiles shoot', () => {
  for (const unit of UNITS) {
    const moves = movesOf(unit);
    expect(moves.has('Shoot'), unit.id).toBe(unit.missile !== null);
    for (const step of [...moves.values()].flat()) expect(step.seconds, `${unit.id}: ${step.clip.name}`).toBeGreaterThan(0);
  }
});

describe('momentOf', () => {
  const clip: Clip = { name: 'x', first: 10, frames: 4, loops: true, stride: 0 };
  it('goes from the last frame to the first in a clip that repeats', () => {
    expect(momentOf({ clip, seconds: 4, turn: 4 }, 3.5)).toEqual([13, 10, 0.5]);
    expect(momentOf({ clip, seconds: 9, turn: 4 }, 5)).toEqual([11, 12, 0]);
  });
  it('stays on the last frame of one that does not', () => {
    const once = { clip: { ...clip, loops: false }, seconds: 3, turn: 3 };
    expect(momentOf(once, 1.5)).toEqual([11, 12, 0.5]);
    expect(momentOf(once, 5)).toEqual([12, 13, 1]);
  });
});
