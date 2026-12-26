/** Parsers for the reports that `headless` prints. A report that no longer fits throws. */

function all<T>(what: string, text: string, pattern: RegExp, read: (m: string[]) => T): T[] {
  const found = [...text.matchAll(pattern)].map((m) => read([...m].map((g) => g ?? '')));
  if (found.length === 0) throw new Error(`Found no ${what} in the report`);
  return found;
}

const n = (text: string | undefined) => Number((text ?? '').replace('+', ''));

export interface Duel {
  a: string;
  b: string;
  score: number;
  ci: number;
  battles: number;
  attacking: number;
  defending: number;
}

/** `headless duel` */
export const parseDuels = (text: string): Duel[] =>
  all(
    'duels',
    text,
    /^(\S+) vs (\S+): score ([\d.]+)% ± ([\d.]+).*?\| (\d+) battles.*\n.*\n.* score as attacker ([\d.]+)%, as defender ([\d.]+)%/gm,
    (m) => ({ a: m[1]!, b: m[2]!, score: n(m[3]), ci: n(m[4]), battles: n(m[5]), attacking: n(m[6]), defending: n(m[7]) }),
  );

export interface Evaluation extends Duel {
  test: string;
}

/** The duels of `headless evaluate` */
export const parseEvaluation = (text: string): Evaluation[] =>
  all(
    'evaluations',
    text,
    /^(new \w+) +(\S+) v (\S+) +([\d.]+)% ± *([\d.]+) of +(\d+), attacking +([\d.]+)%, defending +([\d.]+)%/gm,
    (m) => ({ test: m[1]!, a: m[2]!, b: m[3]!, score: n(m[4]), ci: n(m[5]), battles: n(m[6]), attacking: n(m[7]), defending: n(m[8]) }),
  );

export interface ExamMark {
  situation: string;
  naive: number;
  expert: number;
  marks: { mark: number; ci: number | null }[];
  lesson: string;
}

export interface Exam {
  generals: string[];
  marks: ExamMark[];
  /** Per general, as printed; the intervals are missing in older reports. */
  mean: { mark: number; ci: number | null }[];
}

/** `headless exam`: one entry for every table in the report. */
export function parseExams(text: string): Exam[] {
  const tables = text.split(/^ +naive +expert +/m).slice(1);
  if (tables.length === 0) throw new Error('Found no exams in the report');
  return tables.map((table) => {
    const header = table.slice(0, table.indexOf('marks:')).trim();
    const mark = String.raw`(-?\d+)(?: ± *(\d+))?`;
    const pair = (m: string[], at: number) => ({ mark: n(m[at]), ci: m[at + 1] ? n(m[at + 1]) : null });
    return {
      generals: header.split(/\s+/),
      marks: all('marks', table, new RegExp(`^(\\S.*?) {2,}([\\d.]+) +([\\d.]+) +${mark} +${mark} {2,}(.+)$`, 'gm'), (m) => ({
        situation: m[1]!,
        naive: n(m[2]),
        expert: n(m[3]),
        marks: [pair(m, 4), pair(m, 6)],
        lesson: m[8]!,
      })),
      mean: all('mean mark', table, new RegExp(`^mean (?:mark|of marks within -50\\.\\.150) +${mark} +${mark}`, 'gm'), (m) => [
        pair(m, 1),
        pair(m, 3),
      ])[0]!,
    };
  });
}

export interface RegretOption {
  role: 'attacker' | 'defender';
  option: string;
  value: number;
  ci: number;
  best: number;
}

/** `headless regret` */
export const parseRegret = (text: string): RegretOption[] =>
  text
    .split(/^(?=\S+ as the )/m)
    .filter((part) => part.trim() !== '')
    .flatMap((part) =>
      all('options', part, /^ +(\w+) +([+-][\d.]+) ± ([\d.]+) on average, best in +(\d+)%/gm, (m) => ({
        role: part.includes('as the attacker') ? ('attacker' as const) : ('defender' as const),
        option: m[1]!,
        value: n(m[2]),
        ci: n(m[3]),
        best: n(m[4]),
      })),
    );

export interface RoutAnatomy {
  role: 'attacking' | 'defending';
  perBattle: number;
  ralliedLater: number;
  /** Percent of routs by how long the unit had been in melee. */
  melee: { label: string; share: number }[];
  causes: { label: string; loss: number }[];
}

/** The part of `headless anatomy` about units that break; two entries for every match-up. */
export const parseRouts = (text: string): RoutAnatomy[] =>
  all(
    'routs',
    text,
    /^ +(attacking|defending) units break ([\d.]+) times a battle:\n +(.+)\n.*rallied later (\d+)%\n.*by cause: (.+)$/gm,
    (m) => ({
      role: m[1] as RoutAnatomy['role'],
      perBattle: n(m[2]),
      ralliedLater: n(m[4]),
      melee: ['Never in melee', 'Under 10 s', '10 to 30 s', 'Longer'].map((label, i) => ({
        label,
        share: n([...m[3]!.matchAll(/(\d+)%/g)][i]?.[1]),
      })),
      causes: m[5]!.split(', ').map((cause) => {
        const at = cause.lastIndexOf(' ');
        return { label: cause.slice(0, at), loss: n(cause.slice(at + 1)) };
      }),
    }),
  );

export interface Matchup {
  armies: string;
  leader: 'AI' | 'charges';
  attackerWins: number;
  ci: number;
  timeUp: number;
}

/** `headless matchup` */
export const parseMatchups = (text: string): Matchup[] =>
  all('match-ups', text, /^(\S.*? v .+?) +(AI|charges) +\| +([\d.]+)% ± +([\d.]+) \| +(\d+)%/gm, (m) => ({
    armies: m[1]!,
    leader: m[2] as Matchup['leader'],
    attackerWins: n(m[3]),
    ci: n(m[4]),
    timeUp: n(m[5]),
  }));

export interface ForecastCheck {
  fights: number;
  /** Percent of fights where it named the unit that broke first. */
  model: number;
  power: number;
}

/** The line about melee in `headless fights` */
export const parseForecast = (text: string): ForecastCheck =>
  all('forecasts', text, /^melee: (\d+) fights .*forecast right in (\d+)%, power alone in (\d+)%/gm, (m) => ({
    fights: n(m[1]),
    model: n(m[2]),
    power: n(m[3]),
  }))[0]!;
