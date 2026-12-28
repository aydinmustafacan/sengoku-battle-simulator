import { expect, it } from 'vitest';
import { UNIT_PICTURES } from './pictures';
import { UNITS } from './units';

it('every unit has a picture, and every picture a unit', () => {
  expect([...UNIT_PICTURES.keys()].sort()).toEqual(UNITS.map((u) => u.id).sort());
});
