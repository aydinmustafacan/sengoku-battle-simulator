import Box from '@mui/material/Box';
import { Bars } from '../../components/Charts';
import { ExamPlot } from '../../components/ExamPlot';
import { IntervalPlot, intervalTable } from '../../components/IntervalPlot';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { duels, evaluation, exam, oldDuels, oldExam } from '../../data/reports';
import type { Duel } from '../../data/results';
import { generalName, percent } from '../../format';

const scale = { domain: [0, 100] as [number, number], ticks: [0, 25, 50, 75, 100], reference: { value: 50, label: 'Even' } };
const versus = (d: Duel) => `${generalName(d.a)} v ${generalName(d.b)}`;
const scores = (list: Duel[], label = versus) => ({
  rows: list.map((d) => ({ label: label(d), note: `${d.battles} battles`, points: [{ value: d.score, ci: d.ci }] })),
  series: ['Score of the first'],
  format: percent,
});

// The fourth duel in the report switches the learned judge off: it belongs to the experiments.
const ladder = duels.slice(0, 3);
const roles = (list: Duel[]) => list.map((d) => ({ label: versus(d), values: [d.attacking, d.defending] }));

const TESTS: Record<string, string> = { 'new seeds': 'New starts', 'new maps': 'Maps that are not in the game', 'new mixes': 'New mixes of units' };
const evaluationScores = scores(evaluation, (d) => {
  const test = TESTS[(d as (typeof evaluation)[number]).test];
  return test ? `${test}, v ${generalName(d.b)}` : `v ${generalName(d.b)}`;
});
const now = scores(ladder);
const before = scores(oldDuels);

export default function StrengthPage() {
  return (
    <Page title="Strength" lead="To measure the AI, it fights frozen copies of its older versions, hundreds of battles at a time. Both sides get the same kind of army, and each plays both attacker and defender.">
      <Section title="The levels against each other" intro="A win counts 1 and a draw a half, so 50% is even. The lines are 95% intervals: where one crosses 50%, the difference may be chance.">
        <Columns min={440}>
          <Panel title="Score in duels" note="On maps and starts that nothing was tuned on." rules="before-arrows" table={intervalTable('Match-up', now)}>
            <IntervalPlot {...now} {...scale} />
          </Panel>
          <Panel title="The same score by role" note="Of the first general named." rules="before-arrows" table={{ columns: ['Match-up', 'Attacking', 'Defending'], rows: roles(ladder).map((r) => [r.label, ...r.values.map(percent)]) }}>
            <Bars rows={roles(ladder)} series={['Attacking', 'Defending']} format={(v) => `${v}%`} labelWidth={170} />
          </Panel>
        </Columns>
        <Prose sx={{ mt: 2.5 }}>
          Since fights were slowed, Hard is no longer clearly better than version 3 on these maps. Its skills were made for the old rules. Its full
          strength hasn't been measured again since arrows were weakened and loading slowed.
        </Prose>
      </Section>

      <Section title="Under conditions it has never seen" intro="Hard on new starts, maps, armies and opponents, one change at a time. The matches of 16 battles are too short to prove much.">
        <Panel title="Hard's score" rules="before-arrows" table={intervalTable('Test', evaluationScores)}>
          <IntervalPlot {...evaluationScores} {...scale} />
        </Panel>
      </Section>

      <Section title="The exam" intro="Ten small situations with a known answer. A general who just charges gets 0 marks, one who knows the answer gets 100. Doing better than that is possible.">
        <ExamPlot exam={exam} title="Marks in each situation" note="Intervals that run past the edge of the chart are cut off there. The average counts each mark as −50 at worst and 150 at best." rules="before-arrows" domain={[-60, 340]} />
      </Section>

      <Section title="How Hard got its tactical layer" intro="Version 3 lost battles that good archery would have won. These are the results of teaching it better, before the rules were changed. They can't be compared with the numbers above.">
        <Box sx={{ display: 'grid', gap: 2.5 }}>
          <ExamPlot exam={oldExam} title="Exam before and after" note="This older report has no intervals." rules="original" domain={[-180, 220]} />
          <Panel title="Duels after the change" note="On maps and starts that nothing was tuned on." rules="original" table={intervalTable('Match-up', before)}>
            <IntervalPlot {...before} {...scale} />
          </Panel>
        </Box>
      </Section>
    </Page>
  );
}
