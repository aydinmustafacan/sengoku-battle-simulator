import { describe, expect, it } from 'vitest';
import { parseCsv } from './csv';
import * as reports from './reports';
import { parseRon } from './ron';

describe('parseRon', () => {
  it('reads structs, lists, options, variants and comments', () => {
    const text = '// top\n(a: 1.5, b: "x \\"y\\"", c: [Rain, -2,], d: Some((e: true)), f: None, g: (1, 2),)';
    expect(parseRon(text)).toEqual({ a: 1.5, b: 'x "y"', c: ['Rain', -2], d: { e: true }, f: null, g: [1, 2] });
  });
  it('reads maps', () => {
    expect(parseRon('{"a": [(x: 1)], "b": [],}')).toEqual({ a: [{ x: 1 }], b: [] });
  });
  it('rejects broken files', () => {
    expect(() => parseRon('(a: 1')).toThrow();
    expect(() => parseRon('(a: 1) b')).toThrow();
    expect(() => parseRon('(a: ?)')).toThrow();
  });
});

it('parseCsv keeps commas in quotes, empty fields and skips comments', () => {
  expect(parseCsv('# note\na,b,c\n"x, y",,3\n"",2,\n')).toEqual([
    { a: 'x, y', b: '', c: '3' },
    { a: '', b: '2', c: '' },
  ]);
});

describe('the reports in docs/ai_data', () => {
  const finite = (value: unknown): boolean =>
    typeof value === 'number' ? Number.isFinite(value) : value && typeof value === 'object' ? Object.values(value).every(finite) : true;

  it('hold only real numbers', () => {
    for (const [name, report] of Object.entries(reports)) expect(finite(report), name).toBe(true);
  });
  it('are read completely', () => {
    expect(reports.duels).toHaveLength(4);
    expect(reports.duels[0]).toEqual({ a: 'hard', b: 'v3:hard', score: 54, ci: 6.8, battles: 200, attacking: 49, defending: 59 });
    expect(reports.oldDuels).toHaveLength(4);
    expect(reports.evaluation).toHaveLength(9);
    expect(reports.exam.generals).toEqual(['hard', 'v3:hard']);
    expect(reports.exam.marks).toHaveLength(10);
    expect(reports.exam.mean[0]).toEqual({ mark: 88, ci: 5 });
    expect(reports.oldExam.marks).toHaveLength(10);
    expect(reports.oldExam.mean).toEqual([{ mark: 99, ci: null }, { mark: 37, ci: null }]);
    expect(reports.regret).toHaveLength(20);
    expect(reports.regret.filter((r) => r.role === 'attacker')).toHaveLength(10);
    expect(reports.routs.map((r) => [r.role, r.perBattle, r.ralliedLater])).toEqual([['attacking', 17.4, 61], ['defending', 13.3, 35]]);
    expect(reports.routs[0]!.melee.map((m) => m.share)).toEqual([75, 11, 8, 6]);
    expect(reports.matchupsAfter).toHaveLength(10);
    expect(reports.matchupsBefore).toHaveLength(6);
    expect(reports.experiments).toHaveLength(60);
    expect(reports.lab).toHaveLength(168);
    expect(reports.forecast).toEqual({ fights: 2989, model: 90, power: 62 });
    // As in the table in docs/AI_RESULTS.md, which rounds.
    expect(reports.skills.map((s) => Math.round(s.gain))).toEqual([13, 11, 6, 10, 2, 1, 6, 5, 2, -8, -1, -2, -4, -2]);
  });
});
