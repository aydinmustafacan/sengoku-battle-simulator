import { readFileSync } from 'node:fs';
import { expect, it } from 'vitest';
import { PERSONALITIES, REACTION } from './ai';

const rust = (file: string) => readFileSync(new URL(`../../../crates/${file}`, import.meta.url), 'utf8');

it('describes every personality as the game does', () => {
  const source = rust('ai/src/personality.rs');
  for (const p of PERSONALITIES) expect(source).toContain(`Personality::${p.name} => "${p.habit}"`);
  expect(source).toContain(`ALL: [Personality; ${PERSONALITIES.length}]`);
});

it('knows how fast each difficulty reacts', () => {
  const ticks = Number(rust('sim_core/src/lib.rs').match(/TICK_HZ: u32 = (\d+)/)![1]);
  for (const [level, seconds] of Object.entries(REACTION))
    expect(rust('ai/src/config.rs')).toContain(`Difficulty::${level} => ${seconds * ticks},`);
});
