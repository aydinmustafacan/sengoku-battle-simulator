/** Facts about the AI, as `crates/ai` has them; `ai.test.ts` compares them with the source. */
export const PERSONALITIES = [
  { name: 'Aggressive', habit: 'Attacks early and hard, and rarely stops to rest.' },
  { name: 'Defensive', habit: 'Prefers high ground and arrows, and lets you come.' },
  { name: 'Cunning', habit: 'Works round your flanks and sets traps.' },
  { name: 'Cautious', habit: 'Keeps strong reserves and strikes back late.' },
  { name: 'Opportunistic', habit: 'Bold when ahead, careful when behind; looks for weak spots.' },
];

/** Seconds between two decisions. */
export const REACTION = { Easy: 4, Normal: 2, Hard: 1 };
