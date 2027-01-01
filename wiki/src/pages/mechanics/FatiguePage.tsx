import Box from '@mui/material/Box';
import MenuItem from '@mui/material/MenuItem';
import Slider from '@mui/material/Slider';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import { useState } from 'react';
import { Lines } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { IntervalPlot, intervalTable } from '../../components/IntervalPlot';
import { Columns, Page, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { labFight } from '../../data/reports';
import { duration, percent, range, round, share } from '../../format';
import { BRACE_LIMIT, fatigueCombat, fatigueRate, fatigueSpeed, RUN_LIMIT, TERRAIN, WEATHER, type Activity } from '../../game/mechanics';
import { isCavalry, RULES, UNITS, unitById } from '../../game/units';

const LEVELS = range(0, 1, 0.02);
const effects = [
  { label: 'Speed', values: LEVELS.map(fatigueSpeed) },
  { label: 'Attack and defence', values: LEVELS.map(fatigueCombat) },
];

const tired = {
  rows: [
    { label: 'Spear levy', id: 'yari_ashigaru' },
    { label: 'Swordsmen', id: 'katana_samurai' },
  ].map(({ label, id }) => ({
    label,
    points: ['1v1 even', '1v1 tired 0.5', '1v1 tired 0.8'].map((name) => {
      const f = labFight(name, id);
      return { value: f.win, ci: f.ci };
    }),
  })),
  series: ['Both fresh', 'At 50% fatigue', 'At 80% fatigue'],
  format: percent,
};

const LIMITS = [
  { at: 0.4, what: 'Attack and defence begin to fall' },
  { at: 0.5, what: 'Speed begins to fall' },
  { at: 0.7, what: 'Tired: 6 morale lost' },
  { at: BRACE_LIMIT, what: 'Exhausted: 14 morale lost, and spears no longer brace' },
  { at: RUN_LIMIT, what: 'Too tired to run' },
];

const ACTIVITIES: Record<Activity, string> = { march: 'Marching', trot: 'Trotting', canter: 'Cantering', run: 'Running', fight: 'Fighting hand to hand', rest: 'Standing still' };

function Calculator() {
  const [unitId, setUnit] = useState('yari_ashigaru');
  const [chosen, setActivity] = useState<Activity>('run');
  const [ground, setGround] = useState('Grass');
  const [weather, setWeather] = useState('Clear');
  const [rise, setRise] = useState(0);

  const unit = unitById(unitId);
  const horse = isCavalry(unit);
  const activities = (Object.entries(ACTIVITIES) as [Activity, string][]).filter(([a]) => horse || (a !== 'trot' && a !== 'canter'));
  // Whoever turns from horses to men on foot can no longer trot.
  const activity = activities.some(([a]) => a === chosen) ? chosen : 'march';
  const moves = activity !== 'rest' && activity !== 'fight';
  const rate = fatigueRate({
    activity,
    cavalry: horse,
    stamina: unit.stamina,
    terrainFactor: TERRAIN.find((t) => t.id === ground)!.fatigue,
    weatherFactor: WEATHER.find((w) => w.name === weather)!.fatigue,
    rise: rise / 100,
  });

  const select = <T extends string>(label: string, value: T, set: (v: T) => void, options: [T, string][]) => (
    <TextField select fullWidth size="small" label={label} value={value} onChange={(e) => set(e.target.value as T)}>
      {options.map(([v, text]) => <MenuItem key={v} value={v}>{text}</MenuItem>)}
    </TextField>
  );

  return (
    <Panel title="How long can they keep it up?" note="For a unit that starts fresh. The ground, the weather and a slope change how fast it tires, never how fast it rests standing.">
      <Columns min={300}>
        <Box sx={{ display: 'grid', gap: 2, alignContent: 'start' }}>
          {select('Unit', unitId, setUnit, UNITS.map((u) => [u.id, u.name]))}
          {select('Doing what', activity, setActivity, activities)}
          {select('Ground', ground, setGround, TERRAIN.filter((t) => t.foot > 0).map((t) => [t.id, t.name]))}
          {select('Weather', weather, setWeather, WEATHER.map((w) => [w.name, w.name]))}
          <div>
            <Typography id="climb" variant="body2">Climbing a grade of {rise}%</Typography>
            <Slider aria-labelledby="climb" value={rise} onChange={(_, v) => setRise(v as number)} min={0} max={40} step={5} disabled={!moves} />
          </div>
        </Box>
        <Box aria-live="polite">
          {rate < 0 ? (
            <Typography>
              {activity === 'rest' ? 'Standing still' : 'At a walk'}, a spent unit is fresh again after <strong>{duration(1 / -rate)}</strong>, and fit enough to run after {duration((1 - RUN_LIMIT) / -rate)}.
            </Typography>
          ) : (
            <DataTable
              label="When fatigue starts to tell"
              columns={['What happens', 'Fatigue', 'After']}
              rows={LIMITS.map((l) => [l.what, share(l.at), duration(l.at / rate)])}
            />
          )}
        </Box>
      </Columns>
    </Panel>
  );
}

export default function FatiguePage() {
  return (
    <Page title="Fatigue" lead="Every unit carries a level of fatigue from 0%, fresh, to 100%, spent. The first 40% cost nothing. After that a unit gets weaker, then slower, then frightened.">
      <Section title="What it costs">
        <Columns min={420}>
          <Panel
            title="What a unit has left"
            note="A spent unit moves at 65% of its speed and fights at 70% of its attack and defence."
            table={{ columns: ['Fatigue', ...effects.map((e) => e.label)], rows: LEVELS.map((l, i) => [share(l), ...effects.map((e) => share(e.values[i]!))]) }}
          >
            <Lines x={LEVELS} xLabel="Fatigue" formatX={share} series={effects} format={share} min={0.5} max={1} />
          </Panel>
          <Panel title="Tired units against fresh ones" note="Fights won against an equal, fresh unit, 60 each. Lines show 95% intervals." rules="before-arrows" table={intervalTable('Units', tired)}>
            <IntervalPlot {...tired} domain={[0, 100]} ticks={[0, 25, 50, 75, 100]} reference={{ value: 50, label: 'Even' }} />
          </Panel>
        </Columns>
      </Section>

      <Section title="What causes it" intro="Running is the costliest thing men can do, dearer even than fighting. Rest is quick: a minute of standing still wins back about what 45 seconds of running took.">
        <Calculator />
      </Section>

      <Section title="In practice" intro={
        <ul>
          <li>Walk up to the enemy and charge only the last stretch. After {round((0.4 / 0.008) * unitById('yari_ashigaru').run_speed)} m of running, a levy has used up the 40% that costs it nothing.</li>
          <li>Horses get their breath back at a walk and tire little at a trot. Bring them up that way, canter round the flank, and keep the gallop for the charge: it tires them {round(RULES.horse_gallop / RULES.horse_canter)} times as fast as a canter.</li>
          <li>Let a unit stand for a minute or two before it fights again.</li>
          <li>Fighting in a ford or a paddy tires men 80% faster. Make the enemy cross it.</li>
          <li>Keep out of the smoke of a burning castle: in the thick of it even men who stand still grow tired.</li>
          <li>Running away is running: a unit that comes back from a rout comes back tired.</li>
        </ul>
      } />
    </Page>
  );
}
