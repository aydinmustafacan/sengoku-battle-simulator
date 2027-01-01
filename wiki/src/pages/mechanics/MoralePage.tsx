import Alert from '@mui/material/Alert';
import Box from '@mui/material/Box';
import FormControlLabel from '@mui/material/FormControlLabel';
import MenuItem from '@mui/material/MenuItem';
import Slider from '@mui/material/Slider';
import Switch from '@mui/material/Switch';
import TextField from '@mui/material/TextField';
import Typography from '@mui/material/Typography';
import { useState } from 'react';
import { Bars } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { routs } from '../../data/reports';
import { round, share, signed } from '../../format';
import { GENERAL_AURA, INSPIRING_RANGE, moraleModifiers, moraleState, STEADY_THRESHOLD, type MoraleSituation, type MoraleState } from '../../game/mechanics';
import { RULES, UNITS, unitById } from '../../game/units';

const MEANING: Record<MoraleState, { severity: 'success' | 'warning' | 'error'; text: string }> = {
  Steady: { severity: 'success', text: 'It fights at full strength.' },
  Wavering: { severity: 'warning', text: 'It still fights, with 15% less attack. The next shock may break it.' },
  Routing: { severity: 'error', text: 'It breaks and runs for its own edge of the map.' },
};

/** The most that a friend can inspire. */
const INSPIRES = Math.max(...UNITS.map((u) => u.inspires));

const CALM: Omit<MoraleSituation, 'base' | 'fearless'> = {
  lost: 0.15, recentMelee: 0.03, recentShot: 0, armyLost: 0.1, fatigue: 0.3, struck: 'front',
  general: 'away', inspired: 0, alliesFleeing: 0, underFire: false, winning: false, rallyCry: false,
};

/** Bars to the left or right of zero; morale is a sum, so the reader can add them up. */
function Sum({ items, total }: { items: { label: string; value: number }[]; total: number }) {
  const [min, max] = [-90, 110];
  const at = (v: number) => ((Math.min(max, Math.max(min, v)) - min) / (max - min)) * 100;
  return (
    <Box component="ul" sx={{ listStyle: 'none', m: 0, p: 0, fontSize: 14 }}>
      {[...items, { label: 'Morale', value: total }].map((m, i) => {
        const last = i === items.length;
        return (
          <Box component="li" key={m.label} sx={{ display: 'grid', gridTemplateColumns: '150px 1fr 44px', gap: 1.5, alignItems: 'center', py: 0.5, ...(last && { borderTop: '1px solid var(--axis-line)', fontWeight: 700, mt: 0.5, pt: 1 }) }}>
            <span>{m.label}</span>
            <Box sx={{ position: 'relative', height: 14 }}>
              <Box sx={{ position: 'absolute', top: -4, bottom: -4, left: `${at(0)}%`, borderLeft: '1px solid var(--axis-line)' }} />
              <Box
                sx={{
                  position: 'absolute', top: 1, bottom: 1,
                  left: `${at(Math.min(0, m.value))}%`, width: `${at(Math.max(0, m.value)) - at(Math.min(0, m.value))}%`,
                  borderRadius: m.value < 0 ? '4px 0 0 4px' : '0 4px 4px 0', bgcolor: m.value < 0 ? 'var(--series-2)' : 'var(--series-1)',
                }}
              />
            </Box>
            <Box sx={{ textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}>{last ? round(m.value).replace('-', '−') : signed(m.value)}</Box>
          </Box>
        );
      })}
    </Box>
  );
}

function Calculator() {
  const [unitId, setUnit] = useState('yari_ashigaru');
  const [s, setSituation] = useState(CALM);
  const set = (change: Partial<typeof CALM>) => setSituation({ ...s, ...change });
  const { morale: base, fearless } = unitById(unitId);
  const items = moraleModifiers({ ...s, base, fearless });
  const total = items.reduce((sum, m) => sum + m.value, 0);
  const state = moraleState(total);

  const slider = (label: string, key: 'lost' | 'recentMelee' | 'recentShot' | 'armyLost' | 'fatigue', max: number, step: number) => (
    <div>
      <Typography id={key} variant="body2">{label}: {share(s[key])}</Typography>
      <Slider size="small" aria-labelledby={key} value={s[key]} onChange={(_, v) => set({ [key]: v as number })} min={0} max={max} step={step} />
    </div>
  );
  const toggle = (label: string, key: 'underFire' | 'winning' | 'rallyCry') => (
    <FormControlLabel label={label} control={<Switch size="small" checked={s[key]} onChange={(e) => set({ [key]: e.target.checked })} />} />
  );

  return (
    <Panel title="Will they hold?" note="The same sum that the game shows in the unit panel. Shock from bullets, charges and a general's death is left out, as it fades within seconds.">
      <Columns min={320}>
        <Box sx={{ display: 'grid', gap: 1.5, alignContent: 'start' }}>
          <TextField select size="small" label="Unit" value={unitId} onChange={(e) => setUnit(e.target.value)}>
            {UNITS.filter((u) => u.class !== 'General').map((u) => <MenuItem key={u.id} value={u.id}>{u.name}</MenuItem>)}
          </TextField>
          <Box sx={{ display: 'grid', gap: 1.5, gridTemplateColumns: '1fr 1fr' }}>
            <TextField select size="small" label="Attacked from" value={s.struck} onChange={(e) => set({ struck: e.target.value as MoraleSituation['struck'] })}>
              <MenuItem value="front">The front only</MenuItem>
              <MenuItem value="flank">The flank</MenuItem>
              <MenuItem value="rear">The rear</MenuItem>
            </TextField>
            <TextField select size="small" label="General" value={s.general} onChange={(e) => set({ general: e.target.value as MoraleSituation['general'] })}>
              <MenuItem value="near">Nearby</MenuItem>
              <MenuItem value="away">Far away</MenuItem>
              <MenuItem value="dead">Killed</MenuItem>
            </TextField>
          </Box>
          {slider('Men lost so far', 'lost', 0.8, 0.05)}
          {slider('Men lost in the last seconds, hand to hand', 'recentMelee', 0.3, 0.01)}
          {slider('Men lost in the last seconds, to missiles', 'recentShot', 0.3, 0.01)}
          {slider('Fatigue', 'fatigue', 1, 0.05)}
          {slider('Losses of the whole army', 'armyLost', 0.8, 0.05)}
          <div>
            <Typography id="fleeing" variant="body2">Friendly units fleeing within 100 m: {s.alliesFleeing}</Typography>
            <Slider size="small" aria-labelledby="fleeing" value={s.alliesFleeing} onChange={(_, v) => set({ alliesFleeing: v as number })} min={0} max={5} step={1} marks />
          </div>
          <Box sx={{ display: 'flex', flexWrap: 'wrap' }}>
            {toggle('Under heavy fire', 'underFire')}
            {toggle('Winning its fight', 'winning')}
            {toggle("General's rally", 'rallyCry')}
            <FormControlLabel label="Warrior monks nearby" control={<Switch size="small" checked={s.inspired > 0} onChange={(e) => set({ inspired: e.target.checked ? INSPIRES : 0 })} />} />
          </Box>
        </Box>
        <Box>
          <Alert severity={MEANING[state].severity} sx={{ mb: 2 }}><strong>{state}.</strong> {MEANING[state].text}</Alert>
          <Sum items={items} total={total} />
        </Box>
      </Columns>
    </Panel>
  );
}

const [attacking, defending] = [routs.find((r) => r.role === 'attacking')!, routs.find((r) => r.role === 'defending')!];
const causes = attacking.causes
  .map((c) => ({ label: c.label, values: [c.loss, defending.causes.find((d) => d.label === c.label)?.loss ?? 0] }))
  .concat(defending.causes.filter((d) => !attacking.causes.some((c) => c.label === d.label)).map((d) => ({ label: d.label, values: [0, d.loss] })))
  .filter((c) => Math.max(...c.values) >= 0.5);
const ROLES = ['Attackers', 'Defenders'];
const fought = attacking.melee.map((m, i) => ({ label: m.label, values: [m.share, defending.melee[i]!.share] }));

export default function MoralePage() {
  return (
    <Page title="Morale" lead="Units are rarely wiped out. They break. Twice a second the game adds up everything that lifts or frightens a unit, and the sum decides whether it stands.">
      <Section title="From steady to shattered">
        <Panel title="The five states of a unit">
          <DataTable
            label="The five states of a unit"
            columns={['State', 'When', 'What it means']}
            rows={[
              ['Steady', `Morale of ${STEADY_THRESHOLD} or more`, 'Fights at full strength.'],
              ['Wavering', `Morale from 0 to ${STEADY_THRESHOLD}`, 'Loses 15% of its attack.'],
              ['Routing', 'Morale below 0', 'Drops its orders and runs. It frightens friends within 100 m.'],
              ['Rallied', 'Safe and calm for a while', 'Turns round and obeys again, though it is still wavering.'],
              ['Shattered', 'Third rout, or a rout with under 20% of its men', 'Gone for good.'],
            ]}
          />
        </Panel>
      </Section>

      <Section title="Try it"><Calculator /></Section>

      <Section title="What moves it">
        <Panel title="Everything that counts" note="As the unit panel in the game names them.">
          <DataTable
            label="Everything that counts for morale"
            columns={['Cause', 'Morale', 'Notes']}
            rows={[
              ['Base', '25 to 75', 'From levies to the general. See the unit cards.'],
              ['Casualties', '−4.5 for each 10% lost', 'Never goes away.'],
              ['Heavy recent losses', 'Down to −40', 'Many men falling within seconds. Fades when the killing stops.'],
              ['Shock', 'Down to −35', 'Charges, the noise of guns and the death of the general. Fades within seconds.'],
              ['Attacked from the rear', signed(-20 * RULES.flank_morale), 'More than one enemy behind for every ten men.'],
              ['Attacked in the flank', signed(-10 * RULES.flank_morale), 'The same from the side, for every seven men.'],
              ['Allies fleeing', '−6 each, down to −24', 'Within 100 m. This is how a line collapses. Warrior monks do not care.'],
              ['Under missile fire', `Down to ${signed(-12 * RULES.missile_morale)}`, 'Being shot at, whether men fall or not.'],
              ['Close to a fire', 'Down to −14', 'The hotter, the worse. Horses fear it more than twice as much as men.'],
              ['Choking in the smoke', 'Down to −6', 'In the smoke of a burning castle.'],
              ['Tired, exhausted', '−6, −14', 'Above 70% and 90% fatigue.'],
              ['Army losing', '−3 for each 10%', 'Once the army has lost 30%. Units that flee count half.'],
              ['General killed', '−15', 'For the rest of the battle, with a shock of 10 on top.'],
              ['General nearby', '+12', `Within ${GENERAL_AURA} m of the unit's edge.`],
              ['Inspired by friends nearby', signed(INSPIRES), `Warrior monks within ${INSPIRING_RANGE} m of the unit's edge. Several count once.`],
              ['Winning the fight', '+8', 'Killing clearly more than it loses.'],
              ['Rallied by the general', '+25', 'Fades in about 20 seconds.'],
            ]}
          />
        </Panel>
      </Section>

      <Section title="What breaks units in real battles" intro={`In 40 battles between two Hard AIs, the attacker's units broke ${attacking.perBattle} times a battle and the defender's ${defending.perBattle} times. ${attacking.ralliedLater}% and ${defending.ralliedLater}% of them rallied later.`}>
        <Columns min={440}>
          <Panel title="Morale lost by cause when a unit broke" note="Average points at the moment of the rout. Causes under half a point are left out." rules="before-arrows" table={{ columns: ['Cause', ...ROLES], rows: causes.map((c) => [c.label, ...c.values.map((v) => round(v, 1))]) }}>
            <Bars rows={causes} series={ROLES} format={(v) => round(v, v % 1 ? 1 : 0)} labelWidth={165} />
          </Panel>
          <Panel title="How long they had fought when they broke" note="Share of routs by time spent hand to hand. Most units break before anybody reaches them, archers above all." rules="before-arrows" table={{ columns: ['Time in melee', ...ROLES], rows: fought.map((f) => [f.label, ...f.values.map((v) => `${v}%`)]) }}>
            <Bars rows={fought} series={ROLES} format={(v) => `${v}%`} labelWidth={110} />
          </Panel>
        </Columns>
      </Section>

      <Section title="Coming back">
        <Prose>
          <p>
            A routing unit rallies when it has run for {8 * RULES.rally_time} seconds, no fighting enemy is within 60 m, and its
            morale has stayed above 3 for {4 * RULES.rally_time} seconds. Panic alone doesn't keep it running, so give it room and time.
          </p>
          <p>
            The general's rally lifts every unit within 90 m that isn't shattered by 25 and takes away most of its shock. He can
            do it once every 90 seconds. Keep him close enough to help and far enough from the spears: nothing hurts an army like
            losing him.
          </p>
        </Prose>
      </Section>
    </Page>
  );
}
