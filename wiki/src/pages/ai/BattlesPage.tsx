import Link from '@mui/material/Link';
import { Link as RouterLink } from 'react-router';
import { Bars } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { IntervalPlot, intervalTable } from '../../components/IntervalPlot';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { balanceChosen, balanceOriginal, matchupsAfter, matchupsBefore } from '../../data/reports';
import { percent, round } from '../../format';

const both = (column: string) => [Number(balanceOriginal[column]), Number(balanceChosen[column])] as const;
const SERIES = ['Original rules', 'Slower fights'];
const pct = (v: number) => `${round(v)}%`;
const secs = (v: number) => `${round(v, v < 10 ? 1 : 0)} s`;

const FACTS: [string, string, (v: number) => string][] = [
  ['Attacker wins', 'attacker_win', pct],
  ['Battles decided by the clock', 'timeouts', pct],
  ['Length of a battle', 'minutes', (v) => `${round(v)} min`],
  ['Units that break before melee', 'routs_before_melee', pct],
  ['Median fight in a battle', 'melee_median_s', secs],
  ['Chances for a reserve to help, per battle', 'reserve_chances', (v) => round(v)],
  ['Duel of two archer levies', 'archer_duel_s', secs],
  ['Equal fight of swordsmen', 'sword_fight_s', secs],
  ['Swordsmen beat archers', 'swords_v_archers_win', pct],
];

const LOSSES = [
  { label: 'Hand to hand', values: [...both('lost_in_melee')] },
  { label: 'To missiles', values: [...both('lost_to_missiles')] },
  { label: 'While fleeing', values: [...both('lost_fleeing')] },
];
const KILLS = [
  ['Missile infantry', 'missile_infantry'],
  ['Shock cavalry', 'shock_cavalry'],
  ['Missile cavalry', 'missile_cavalry'],
  ['Sword infantry', 'sword_infantry'],
  ['Polearm infantry', 'polearm_infantry'],
  ['Spear infantry', 'spear_infantry'],
].map(([label, column]) => ({ label: label!, values: [...both(`kills_${column}`)] }));

const ARMIES: Record<string, string> = {
  'melee v 70% bows': 'Defender has 70% bows',
  'melee v 70% guns': 'Defender has 70% guns',
  'melee v 70% missiles': 'Defender has 70% bows and guns',
  'melee v 35% missiles': 'Defender has 35% bows and guns',
};
const matchups = {
  rows: Object.entries(ARMIES).map(([armies, label]) => ({
    label,
    points: [matchupsBefore, matchupsAfter].map((list) => {
      const m = list.find((x) => x.armies === armies && x.leader === 'AI')!;
      return { value: m.attackerWins, ci: m.ci };
    }),
  })),
  series: ['Before', 'With the current rules'],
  format: percent,
};

const chart = (first: string, rows: { label: string; values: number[] }[]) => ({
  columns: [first, ...SERIES],
  rows: rows.map((r) => [r.label, ...r.values.map((v) => round(v, 1))]),
});

export default function BattlesPage() {
  return (
    <Page title="What battles are like" lead="Measured by letting the AI fight itself. By the original rules, most units broke under arrows before anybody crossed swords, and no plan had time to matter. So the rules were changed.">
      <Section title="Slower fights" intro="Two copies of Hard, version 4, fought 200 battles under each set of rules. Under the original rules the attacker had half as much again to spend; now it has 10% more.">
        <Panel title="Before and after" rules="before-arrows" note="Fights and duels between single units were staged separately.">
          <DataTable label="Before and after" columns={['', ...SERIES]} rows={FACTS.map(([label, column, format]) => [label, ...both(column).map(format)])} />
        </Panel>
        <Prose sx={{ my: 2.5 }}>
          Fights now last long enough for a reserve to arrive. Two goals were missed: more units than wanted still break before melee, and about a third
          of the battles still run out of time.
        </Prose>
        <Columns min={420}>
          <Panel title="How an army loses its men" note="Share of all men, in percent." rules="before-arrows" table={chart('How', LOSSES)}>
            <Bars rows={LOSSES} series={SERIES} format={(v) => `${round(v, v % 1 ? 1 : 0)}%`} labelWidth={105} />
          </Panel>
          <Panel title="Kills for every 1,000 points spent" note="Archers and gunners still kill the most. Shock cavalry kills more than twice as many as before, missile cavalry half as many." rules="before-arrows" table={chart('Class', KILLS)}>
            <Bars rows={KILLS} series={SERIES} format={(v) => round(v)} labelWidth={125} />
          </Panel>
        </Columns>
      </Section>

      <Section title="Then weaker arrows" intro="An army without archers still lost nearly every battle against one full of them. Arrows were weakened, loading was slowed, and men on foot now stand still to shoot.">
        <Panel title="Battles won by an attacker without archers" note="28 battles each, so the 95% intervals are wide. Both armies are led by Hard, version 4." rules="current" table={intervalTable("Defender's army", matchups)}>
          <IntervalPlot {...matchups} domain={[0, 100]} ticks={[0, 25, 50, 75, 100]} reference={{ value: 50, label: 'Even' }} />
        </Panel>
        <Prose sx={{ mt: 2.5 }}>
          "Before" is with slower fights but the old arrows. What makes units break is on the <Link component={RouterLink} to="/morale">Morale</Link> page.
        </Prose>
      </Section>
    </Page>
  );
}
