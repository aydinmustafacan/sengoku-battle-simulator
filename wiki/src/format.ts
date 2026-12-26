/** 0.853 as "85%" */
export const share = (value: number): string => `${Math.round(value * 100)}%`;
/** 85.3 as "85.3%", 85 as "85%" */
export const percent = (value: number): string => `${Math.round(value * 10) / 10}%`;
export const signed = (value: number, digits = 0): string => `${value > 0 ? '+' : value < 0 ? '−' : ''}${Math.abs(value).toFixed(digits)}`;
export const round = (value: number, digits = 0): string => value.toFixed(digits);

export function duration(seconds: number): string {
  if (!Number.isFinite(seconds)) return 'never';
  if (seconds < 90) return `${Math.round(seconds)} s`;
  const minutes = seconds / 60;
  return `${minutes < 10 ? minutes.toFixed(1) : Math.round(minutes)} min`;
}

export const range = (from: number, to: number, step: number): number[] =>
  Array.from({ length: Math.round((to - from) / step) + 1 }, (_, i) => from + i * step);

const VERSIONS: Record<string, string> = { base: 'first version', v2: 'version 2', v3: 'version 3', v4: 'version 4' };

/** "v3:hard/cunning" as "Hard, version 3, Cunning" */
export function generalName(id: string): string {
  const [level = '', personality] = id.split(':').at(-1)!.split('/');
  const version = id.includes(':') ? VERSIONS[id.split(':')[0]!] : undefined;
  const capital = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);
  return [capital(level), version, personality && capital(personality)].filter(Boolean).join(', ');
}
