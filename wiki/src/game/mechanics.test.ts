import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import * as m from './mechanics';
import { formation, RULES, UNIT_DEFAULTS, UNITS, unitById } from './units';

/** Rust source without line breaks and repeated spaces, so that rustfmt can't break a test. */
const rust = (file: string, crate = 'sim_core') =>
  readFileSync(new URL(`../../../crates/${crate}/src/${file}.rs`, import.meta.url), 'utf8').replace(/\s+/g, ' ');

function expectIn(file: string, snippets: string[]) {
  const source = rust(file);
  for (const s of snippets) expect(source, `${file}.rs no longer contains: ${s}`).toContain(s);
}

/** The body of a Rust function. */
const body = (file: string, fn: string) => rust(file).split(`fn ${fn}(`)[1]!.split(' fn ')[0]!;

describe('the wiki agrees with the Rust source', () => {
  it('about terrain', () => {
    const speed = body('world/terrain', 'speed_factor');
    /** The value of a match arm that names this kind, or the `_` arm. */
    const arm = (source: string, kind: string) =>
      Number((source.match(new RegExp(`TerrainKind::${kind}\\b[^=]*=> ([\\d.]+)`)) ?? source.match(/ _ => ([\d.]+)/))![1]);
    for (const t of m.TERRAIN) {
      for (const [cavalry, value] of [[false, t.foot], [true, t.horse]] as const) {
        const own = speed.match(new RegExp(`\\(TerrainKind::${t.id}, (?:${cavalry}|_)\\) => ([\\d.]+)`));
        expect(Number(own?.[1]), `${t.id} ${cavalry}`).toBe(value);
      }
      expect(arm(body('world/terrain', 'fatigue_factor'), t.id), t.id).toBe(t.fatigue);
      expect(arm(body('world/terrain', 'defence_factor'), t.id), t.id).toBe(t.defence);
    }
    expectIn('world/terrain', ['1.0 - (rise * 1.5).clamp(-0.1, 0.45)', 'if forest_run > 28.0']);
    expect(m.TERRAIN).toHaveLength(rust('world/terrain').match(/pub enum TerrainKind \{([^}]*)\}/)![1]!.split(',').length - 1);
  });

  it('about what people built', () => {
    const f = (n: number) => n.toFixed(1);
    expectIn('world/terrain', [`CLIMBING: f32 = ${f(m.WORKS.climbing)};`, `HOUSE_HEIGHT: f32 = ${f(m.WORKS.houseHeight)};`, `Work::Palisade => ${f(m.WORKS.climbingDefence)},`]);
    expectIn('systems/missiles', [`PALISADE_STOPS: f32 = ${f(m.WORKS.palisadeStops)};`]);
  });

  it('about sieges', () => {
    const { SIEGE } = m;
    expectIn('world/terrain', [`CLIMB_RATE: (f32, f32) = (${SIEGE.climb}, ${SIEGE.ladder});`]);
    expectIn('systems/siege', [
      `SLIP: f32 = ${SIEGE.slip};`,
      `ON_LADDER: f32 = ${SIEGE.onLadder};`,
      `HOLD_S: f32 = ${SIEGE.hold.toFixed(1)};`,
      `HOLDERS: u32 = ${SIEGE.holders};`,
      `Weather::Rain { ${SIEGE.rain} }`,
      `(2.5, ${SIEGE.tower}) } else { (PARAPET_HEIGHT, ${SIEGE.wall}) }`,
      '((height - 2.5) / 8.5).clamp(0.0, 0.97)',
    ]);
  });

  it('about buildings in castles', () => {
    const source = rust('world/castle');
    const float = (n: number) => (Number.isInteger(n) ? n.toFixed(1) : String(n));
    for (const b of m.BUILDINGS) {
      const numbers = [b.high, b.strength, b.catches, b.burns, b.hot].map(float).join(', ');
      expect(source).toContain(`Building::${b.id} => make((${b.cells.join(', ')}), ${numbers}),`);
    }
    expect(source).toContain(`ALL: [Building; ${m.BUILDINGS.length}]`);
  });

  it('about fire and collapse', () => {
    const { FIRE } = m;
    expectIn('world/air', [
      `WOUNDS: f32 = ${FIRE.wounds};`,
      `TOO_HOT: f32 = ${FIRE.tooHot};`,
      '(b.make().hot, 1.05 * b.make().high)',
      's.heat * near * near.sqrt()',
    ]);
    expectIn('world/terrain', [`SMOKE: f32 = ${FIRE.smoke.toFixed(1)};`]);
    expectIn('systems/fire', [
      `SEARS: f32 = ${FIRE.sears.toFixed(1)};`,
      `COOLS: f32 = ${FIRE.cools.toFixed(1)};`,
      `SPARKS_FLY: (f32, f32) = (${FIRE.sparks.map((v) => v.toFixed(1)).join(', ')});`,
      `BLAST: (f32, f32, f32) = (${FIRE.blast.map((v) => v.toFixed(1)).join(', ')});`,
      '1.05 * (1.0 - d / BLAST.0)',
      'SEARS * much * (heat - WOUNDS) * SLOW',
    ]);
    expectIn('systems/siege', ['(0.6 * high).min(9.0)', '1.0 - 0.5 * d / crushed', '0.3 * (2.0 - d / crushed)', 'self.rng.random::<f32>() > 0.4']);
    expectIn('systems/morale', ['if horse { 110.0 } else { 45.0 }', '-fear.min(14.0)', '-6.0 * u.choked']);
    expectIn('systems/fatigue', ['0.009 * u.choked + 0.006 * u.scorched.min(1.0)']);
    const hall = m.BUILDINGS.find((b) => b.id === 'Hall')!;
    expect(m.heatAt(hall, 0)).toBeGreaterThan(m.heatAt(hall, 3));
    expect(m.searing(m.heatAt(hall, 20))).toBe(0);
    expect(m.collapseKills(hall.high, 0)).toBe(RULES.collapse);
    expect(m.collapseKills(hall.high, 20)).toBe(0);
  });

  it('about weather and sight', () => {
    const factor = (fn: string, kind: string, part = 0) => {
      const source = rust('conditions', 'sim_base').split(`fn ${fn}(`)[part + 1]!.split('} }')[0]!;
      return Number((source.match(new RegExp(`::${kind} => ([\\d.]+)`)) ?? source.match(/ _ => ([\d.]+)/))![1]);
    };
    for (const w of m.WEATHER) {
      expect([
        factor('sight_factor', w.name),
        factor('misfire_chance', w.name),
        factor('accuracy_factor', w.name),
        factor('fatigue_factor', w.name),
      ], w.name).toEqual([w.sight, w.misfire, w.accuracy, w.fatigue]);
    }
    for (const t of m.TIMES_OF_DAY) expect(factor('sight_factor', t.name, 1), t.name).toBe(t.sight);
    expectIn('systems/visibility', ['FOREST_SPOT_RANGE: f32 = 60.0', 'max.max(250.0 * sight_f.max(0.6))', 'if d < 20.0']);
  });

  it('about fatigue', () => {
    expectIn('systems/fatigue', [
      '1.0 - 0.35 * ((f - 0.5).max(0.0) / 0.5)',
      '1.0 - 0.3 * ((f - 0.4).max(0.0) / 0.6)',
      'f < 0.92',
      'def.walk_speed * 1.6',
      'if u.in_melee { 0.005 } else if !moving { -0.006 } else if def.class.is_cavalry() { rules.horse_tires(',
      'else if u.gait_now() == Gait::Gallop { 0.008 } else { 0.0012 }',
      'if rise > 0.02 { rate += rise * 0.012; }',
      'fatigue_factor() * weather / def.stamina',
    ]);
    expectIn('systems/manoeuvre', ['u.fatigue < 0.9;']);
  });

  it('about combat', () => {
    expectIn('systems/melee', [
      '100.0 / (100.0 + armour * 1.5)',
      '(0.35 + (atk - def) / 100.0).clamp(0.08, 0.92) * self.defs.rules.melee_lethality',
      'adef.weapon_damage * armour_factor(tdef.armour) + adef.ap_damage',
      'dmg += adef.bonus_vs_cavalry * 0.35',
      'atk -= (rise * 55.0).clamp(-15.0, 15.0)',
      'atk *= 0.85',
      'def *= 0.7',
      'if cosang < -0.4 { def *= 0.0; } else if cosang < 0.25 { def *= 0.5; }',
      'if t.stun > 0.0 { def *= 0.5; }',
      'charge_window = 4.0',
      'dmg *= 1.25',
      'def.bonus_vs_cavalry * 0.9 + tdef.weapon_damage * 0.5',
      'stun = 1.2',
    ]);
    expectIn('systems/missiles', [
      '(tdef.armour / 300.0).min(0.35)',
      'p.damage * armour_factor(tdef.armour) + p.ap',
      '((eye.z - teye.z) / 60.0).clamp(-0.1, 0.25)',
    ]);
    expectIn('defs/rules', ['self.missile_lethality * self.arrow_lethality']);
  });

  it('about morale', () => {
    expectIn('systems/morale', [
      'STEADY_THRESHOLD: f32 = 15.0',
      'GENERAL_AURA: f32 = 70.0',
      `INSPIRING_RANGE: f32 = ${m.INSPIRING_RANGE}.0`,
      'p.distance(at) < INSPIRING_RANGE + radius',
      'if !u.is_routing() && !def.fearless',
      '-lost * 45.0',
      'if rr > 0.1 { 2 } else if fl > 0.15 { 1 }',
      '-20.0 * self.defs.rules.flank_morale',
      '-10.0 * self.defs.rules.flank_morale',
      '"Commanded by the general", 10.0',
      '"General nearby", 12.0',
      '"General killed", -15.0',
      'p.distance(u.centroid) < 100.0',
      '(rcount as f32 * 6.0).min(24.0)',
      '(u.under_fire / u.alive as f32 * 40.0).min(12.0) * self.defs.rules.missile_morale',
      'if u.fatigue > 0.9 { mods.push(("Exhausted", -14.0)); } else if u.fatigue > 0.7 { mods.push(("Tired", -6.0)); }',
      '"Winning the fight", 8.0',
      '-(army_lost - 0.3) * 30.0',
      'u.shock.min(35.0)',
      'u.recent_losses *= 0.93',
      'if total < 0.0',
      'u.rout_count >= 3 || (alive as f32) < initial as f32 * 0.2',
      'v.radius > 60.0',
      'u.rout_time > 8.0 * slow && total + 12.0 > STEADY_THRESHOLD',
      'u.rally_progress >= 4.0 * slow',
    ]);
    expectIn('defs/rules', ['(felt / initial * 180.0).min(40.0)']);
    expectIn('battle/commands', ['distance(c) < 90.0', 'v.rally_boost = 25.0', 'v.shock *= 0.3', 'rally_cooldown = 90.0']);
    expectIn('battle/mod', ['u.shock += 10.0']);
  });

  it('about what a unit file may leave out', () => {
    for (const [fn, value] of [
      ['d_stamina', UNIT_DEFAULTS.stamina],
      ['d_spacing', UNIT_DEFAULTS.spacing_x],
      ['d_radius', UNIT_DEFAULTS.radius],
      ['d_reach', UNIT_DEFAULTS.reach],
      ['d_interval', UNIT_DEFAULTS.attack_interval],
      ['d_sight', UNIT_DEFAULTS.sight],
    ] as const)
      expect(Number(rust('defs/units').match(new RegExp(`fn ${fn}\\(\\) -> f32 \\{ ([\\d.]+)`))![1]), fn).toBe(value);
  });
});

describe('formulas', () => {
  it('read every unit and rule', () => {
    expect(UNITS.length).toBeGreaterThanOrEqual(10);
    expect(Object.values(RULES).every(Number.isFinite)).toBe(true);
    for (const u of UNITS) expect(formation(u), u.id).toHaveLength(u.soldiers);
  });

  it('make a levy fall sooner than a samurai', () => {
    const katana = unitById('katana_samurai');
    const [levy, samurai] = [unitById('yari_ashigaru'), unitById('yari_samurai')];
    // 32 / 1.3 + 6 = 30.6 damage a blow against 40 HP: two blows.
    expect(m.blowDamage(katana, levy)).toBeCloseTo(30.62, 2);
    expect(m.hitChance(katana, levy)).toBeCloseTo((0.35 + 0.18) * RULES.melee_lethality);
    expect(m.secondsToFell(katana, levy)).toBeLessThan(m.secondsToFell(katana, samurai));
  });

  it('turn a situation into a morale state', () => {
    const calm: m.MoraleSituation = {
      base: 30, lost: 0, recentMelee: 0, recentShot: 0, armyLost: 0, fatigue: 0, struck: 'front',
      general: 'away', alliesFleeing: 0, fearless: false, inspired: 0, underFire: false, winning: false, rallyCry: false,
    };
    const total = (s: m.MoraleSituation) => m.moraleModifiers(s).reduce((sum, x) => sum + x.value, 0);
    expect(m.moraleState(total(calm))).toBe('Steady');
    expect(m.moraleState(total({ ...calm, struck: 'rear' }))).toBe('Wavering');
    expect(total({ ...calm, alliesFleeing: 2, inspired: 6 })).toBe(24);
    expect(total({ ...calm, alliesFleeing: 2, fearless: true })).toBe(30);
    expect(m.moraleState(total({ ...calm, struck: 'rear', alliesFleeing: 2 }))).toBe('Routing');
  });

  it('rest whatever the ground and the weather', () => {
    const s = { cavalry: false, stamina: 1, terrainFactor: 1.8, weatherFactor: 1.2, rise: 0.2 };
    expect(m.fatigueRate({ ...s, activity: 'rest' })).toBe(-0.006);
    expect(m.fatigueRate({ ...s, activity: 'march' })).toBeCloseTo((0.0012 + 0.0024) * 1.8 * 1.2);
    // Horses get their breath back at a walk, on the flat.
    expect(m.fatigueRate({ ...s, cavalry: true, rise: 0, activity: 'march' })).toBe(RULES.horse_walk);
    expect(RULES.horse_walk).toBeLessThan(0);
  });
});
