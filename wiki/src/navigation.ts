export interface NavPage {
  path: string;
  title: string;
  /** What a reader finds there. */
  about: string;
}

export const NAVIGATION: { part: string; about: string; pages: NavPage[] }[] = [
  {
    part: 'Game mechanics',
    about: 'What the simulation does with your orders.',
    pages: [
      { path: '/units', title: 'Units', about: 'A card for every unit, with what it is good at.' },
      { path: '/compare', title: 'Compare units', about: 'All units and all their stats in one table.' },
      { path: '/combat', title: 'Combat', about: 'Who hits, how hard, and what armour is worth.' },
      { path: '/terrain', title: 'Terrain and weather', about: 'Speed, slopes, cover, rain and the dark.' },
      { path: '/sieges', title: 'Sieges', about: 'Walls, gates, fire, and the long way down.' },
      { path: '/fatigue', title: 'Fatigue', about: 'What tires men, and what it costs them.' },
      { path: '/morale', title: 'Morale', about: 'Why units break and how they come back.' },
    ],
  },
  {
    part: 'The AI',
    about: 'How the enemy commander thinks, and how good it is.',
    pages: [
      { path: '/ai', title: 'How it thinks', about: 'Layers, plans, difficulty and personalities.' },
      { path: '/ai/strength', title: 'Strength', about: 'Duels and exams against its older versions.' },
      { path: '/ai/battles', title: 'What battles are like', about: 'How long fights last, and what decides them.' },
      { path: '/ai/experiments', title: 'Experiments', about: 'Every skill that was tried, failures included.' },
    ],
  },
];
