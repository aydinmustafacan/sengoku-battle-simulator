import Box from '@mui/material/Box';
import { DataGrid, type GridColDef } from '@mui/x-data-grid';
import { IntervalPlot, intervalTable } from '../../components/IntervalPlot';
import { Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { experiments, regret, skills, type Experiment } from '../../data/reports';
import { round, signed } from '../../format';

const points = (v: number) => signed(v, Number.isInteger(v) ? 0 : 1);
const worth = (kept: boolean) => ({
  rows: skills
    .filter((s) => s.kept === kept)
    .sort((a, b) => b.gain - a.gain)
    .map((s) => ({ label: s.label, note: `${s.battles} battles with it, and the same without`, points: [{ value: s.gain, ci: null }] })),
  series: ['Points gained'],
  format: points,
});
const [kept, dropped] = [worth(true), worth(false)];

const OPTIONS: Record<string, string> = {
  LineStands: 'The line stands still',
  HorseWaits: 'The horsemen wait',
  LineBack: 'The line goes back 80 m',
  ShootFirst: 'The archers shoot, the others stay behind them',
  ArchersShoot: 'All archers stop and shoot',
  LineCharges: 'The line charges',
  HorseAtArchers: 'The horsemen charge their archers',
  ArchersFocus: 'All archers shoot at one target',
  ArchersBack: 'The archers pull back',
  AllOut: 'Everybody charges',
};
const other = {
  rows: regret
    .filter((r) => r.role === 'attacker')
    .map((r) => {
      const d = regret.find((x) => x.role === 'defender' && x.option === r.option)!;
      return { label: OPTIONS[r.option] ?? r.option, points: [r, d].map((x) => ({ value: x.value * 100, ci: x.ci * 100 })) };
    }),
  series: ['As the attacker', 'As the defender'],
  format: (v: number) => signed(v, Number.isInteger(v) ? 0 : 1),
};

const columns: GridColDef<Experiment>[] = [
  { field: 'version', headerName: 'Version', width: 150 },
  { field: 'change', headerName: 'What was changed', flex: 1, minWidth: 320 },
  { field: 'battles', headerName: 'Battles', type: 'number', width: 90 },
  { field: 'firstSeed', headerName: 'First seed', type: 'number', width: 100, description: 'Runs with the same first seed and number of battles fought the same battles' },
  { field: 'score', headerName: 'Score (%)', type: 'number', width: 100, valueFormatter: (v: number) => round(v, 1) },
  { field: 'ci', headerName: '± (%)', type: 'number', width: 80, description: 'Half of the 95% interval', valueFormatter: (v: number) => round(v, 1) },
  { field: 'attacker', headerName: 'Attacking (%)', type: 'number', width: 120, valueFormatter: (v: number) => round(v, 1) },
  { field: 'defender', headerName: 'Defending (%)', type: 'number', width: 125, valueFormatter: (v: number) => round(v, 1) },
];

export default function ExperimentsPage() {
  const scale = { domain: [-12, 16] as [number, number], ticks: [-10, -5, 0, 5, 10, 15], reference: { value: 0, label: 'No difference' } };
  return (
    <Page title="Experiments" lead="Every skill had to earn its place: Hard fought version 3 with it and without it, in the same battles. Many good ideas turned out to be worth nothing.">
      <Section title="What each skill is worth" intro="Points of score gained. Up to 10 points in one row can be chance, so a skill also had to help on new starts or in the exam.">
        <Box sx={{ display: 'grid', gap: 2.5 }}>
          <Panel title="Skills that were kept" rules="original" table={intervalTable('Skill', kept)}><IntervalPlot {...kept} {...scale} /></Panel>
          <Panel title="Ideas that were dropped" note="The learned judge came back later for defenders only, where it helped." rules="original" table={intervalTable('Idea', dropped)}><IntervalPlot {...dropped} {...scale} /></Panel>
        </Box>
      </Section>

      <Section title="Would other orders have been better?" intro="Battles of version 3 were copied at 140 moments. In each copy one group did something else for a minute. This is how much of an army that gained or lost on average, judged two minutes after the copy.">
        <Panel title="Gain over what the general did" note="In percent of an army, with 95% intervals. No single order is good in general; charging with everybody is the worst habit." rules="original" table={intervalTable('Order', other)}>
          <IntervalPlot {...other} domain={[-21, 11]} ticks={[-20, -10, 0, 10]} reference={{ value: 0, label: 'As good' }} />
        </Panel>
      </Section>

      <Section title="All duels" intro="Hard against version 3, in the order they were run. Compare only rows with the same first seed and number of battles.">
        <Box sx={{ height: 560 }}>
          <DataGrid rows={experiments} columns={columns} showToolbar density="compact" disableRowSelectionOnClick label="All duels" initialState={{ pagination: { paginationModel: { pageSize: 25 } } }} pageSizeOptions={[25, 100]} sx={{ bgcolor: 'background.paper' }} />
        </Box>
        <Prose sx={{ mt: 2 }}>Measured with the original rules, before fights were slowed.</Prose>
      </Section>
    </Page>
  );
}
