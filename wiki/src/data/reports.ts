/**
 * The measurements in `docs/ai_data`, parsed. They were taken under three sets of rules:
 * see `RulesUsed`. Never put numbers from different ones side by side without saying so.
 */
import anatomyText from '@repo/docs/ai_data/balance/chosen_anatomy_v4.txt?raw';
import balanceText from '@repo/docs/ai_data/balance/9_confirmation.csv?raw';
import duelsText from '@repo/docs/ai_data/balance/chosen_duels.txt?raw';
import evaluateText from '@repo/docs/ai_data/balance/chosen_evaluate.txt?raw';
import examText from '@repo/docs/ai_data/balance/chosen_exam.txt?raw';
import fightsText from '@repo/docs/ai_data/balance/chosen_fights.txt?raw';
import labText from '@repo/docs/ai_data/balance/chosen_lab.csv?raw';
import matchupAfterText from '@repo/docs/ai_data/balance/matchup_after.txt?raw';
import matchupBeforeText from '@repo/docs/ai_data/balance/matchup_before.txt?raw';
import oldExamText from '@repo/docs/ai_data/exam_hard.txt?raw';
import experimentsText from '@repo/docs/ai_data/experiments.csv?raw';
import finalText from '@repo/docs/ai_data/final.txt?raw';
import regretText from '@repo/docs/ai_data/regret_v3.txt?raw';
import { parseCsv } from './csv';
import { parseDuels, parseEvaluation, parseExams, parseForecast, parseMatchups, parseRegret, parseRouts } from './results';

export type RulesUsed = 'current' | 'before-arrows' | 'original';

export const RULES_USED: Record<RulesUsed, string> = {
  current: 'Measured with the current rules',
  'before-arrows': 'Measured just before arrows were weakened and loading slowed',
  original: 'Measured with the original rules, before fights were slowed',
};

// Before arrows were weakened
export const duels = parseDuels(duelsText);
export const evaluation = parseEvaluation(evaluateText);
export const exam = parseExams(examText)[0]!;
export const routs = parseRouts(anatomyText);
export const forecast = parseForecast(fightsText);

export interface LabFight {
  name: string;
  what: string;
  fights: number;
  win: number;
  ci: number;
}

export const lab: LabFight[] = parseCsv(labText).map((r) => ({
  name: r.name!,
  what: r.what!,
  fights: Number(r.fights),
  win: Number(r.win_pct),
  ci: Number(r.win_ci),
}));

export function labFight(name: string, what: string): LabFight {
  const fight = lab.find((f) => f.name === name && f.what === what);
  if (!fight) throw new Error(`No fight '${name}', '${what}' in chosen_lab.csv`);
  return fight;
}

/** The same 200 battles by both sets of rules. */
const balance = parseCsv(balanceText);
export const balanceChosen = balance.find((r) => r.rules === '')!;
export const balanceOriginal = balance.find((r) => r.rules === 'original')!;

// Across the change to arrows
export const matchupsBefore = parseMatchups(matchupBeforeText);
export const matchupsAfter = parseMatchups(matchupAfterText);

// By the original rules
export const oldDuels = parseDuels(finalText);
export const oldExam = parseExams(oldExamText)[0]!;
export const regret = parseRegret(regretText);

export interface Experiment {
  id: number;
  version: string;
  change: string;
  battles: number;
  firstSeed: number;
  score: number;
  ci: number;
  attacker: number;
  defender: number;
}

export const experiments: Experiment[] = parseCsv(experimentsText).map((r, id) => ({
  id,
  version: r.version!,
  change: r.change!,
  battles: Number(r.seeds) * 2, // both AIs play both roles on every seed
  firstSeed: Number(r.first_seed),
  score: Number(r.score),
  ci: Number(r.ci),
  attacker: Number(r.attacker),
  defender: Number(r.defender),
}));

/** The score of a run on these seeds; `change` as written in experiments.csv. */
function run(change: string, firstSeed: number): Experiment {
  const found = experiments.find((e) => e.change === change && e.firstSeed === firstSeed);
  if (!found) throw new Error(`No experiment '${change}' from seed ${firstSeed}`);
  return found;
}

/**
 * What a skill is worth: the score with it minus the score without it, on the same battles.
 * Skills that were measured twice appear twice.
 */
export const skills = (
  [
    ['Archers share out their targets and shoot in step', 'no counterattacks', 'no counterattacks; no fire', 1, true],
    ['Units that fled gather and return together', 'no counterattacks', 'no counterattacks; no regroup', 1, true],
    ['The line stays out of range until the archers are done', 'no counterattacks', 'no counterattacks; no dodge', 1, true],
    ['Archers stop as soon as they are in range', '+stand: archers stop as soon as they are in range', 'no counterattacks', 1000, true],
    ['Archers stop as soon as they are in range, second run', 'base for the next rows', 'no stand', 2000, true],
    ['Horsemen ride down the fleeing', '+pursuit: horsemen hunt the fleeing', 'no counterattacks', 1000, true],
    ['Horsemen ride down the fleeing, second run', 'base for the next rows', 'no pursuit', 2000, true],
    ['Charges go by the forecast', 'all of them; archers go out 15 s after the enemy has stopped', 'no assault (charge forecast)', 4000, true],
    ['Charges are shared out by the forecast', 'all of them; archers go out 15 s after the enemy has stopped', 'no targets', 4000, true],
    ['A learned judge advises both roles', '+judge (60 s stances) in both roles', 'all of them; archers go out 15 s after the enemy has stopped', 4000, false],
    ['The general saves his rally for two shaken units', '+rally: the general waits for two shaken units', 'no counterattacks', 1000, false],
    ['Fronts 1.4 times as wide', '+wide: fronts 1.4 times as wide', 'no counterattacks', 1000, false],
    ['Charges prefer archers', '+at_archers: charges prefer archers', 'no counterattacks', 1000, false],
    ['Horsemen raid archers who are shooting', 'sally 0; +raid', 'sally 0; no raid', 3000, false],
  ] as const
).map(([label, using, without, firstSeed, kept]) => {
  const [a, b] = [run(using, firstSeed), run(without, firstSeed)];
  return { label, kept, battles: a.battles, gain: Math.round((a.score - b.score) * 10) / 10 };
});
