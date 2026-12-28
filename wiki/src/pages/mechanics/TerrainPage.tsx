import { Bars, Lines } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { IntervalPlot, intervalTable } from '../../components/IntervalPlot';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { labFight } from '../../data/reports';
import { percent, range, round, share, signed } from '../../format';
import { FOREST_SPOT_RANGE, slopeAttack, slopeSpeed, TERRAIN, TIMES_OF_DAY, WEATHER, WORKS } from '../../game/mechanics';
import { UNIT_DEFAULTS } from '../../game/units';

const crossable = TERRAIN.filter((t) => t.foot > 0);
const speeds = crossable.map((t) => ({ label: t.name, values: [t.foot, t.horse] }));
const GRADES = range(-0.4, 0.4, 0.02);
const grade = (v: number) => (Math.abs(v) < 0.005 ? 'Level' : `${signed(v * 100)}%`);

const downhill = {
  rows: [
    { label: 'Spear levy', id: 'yari_ashigaru' },
    { label: 'Swordsmen', id: 'katana_samurai' },
  ].map(({ label, id }) => ({
    label,
    points: ['1v1 even', '1v1 downhill'].map((name) => {
      const f = labFight(name, id);
      return { value: f.win, ci: f.ci };
    }),
  })),
  series: ['On level ground', 'Fighting downhill'],
  format: percent,
};

export default function TerrainPage() {
  return (
    <Page title="Terrain and weather" lead="Ground decides how fast men arrive, how tired they are when they do, who sees them coming, and who strikes downhill.">
      <Section title="Kinds of ground">
        <Columns min={440}>
          <Panel title="Speed compared with grass" note="Riders lose more than men on foot nearly everywhere; fords are the exception.">
            <Bars rows={speeds} series={['On foot', 'Mounted']} format={share} labelWidth={120} />
          </Panel>
          <Panel title="Everything the ground changes" note="Fatigue multiplies how fast men tire while they move or fight there.">
            <DataTable
              label="Everything the ground changes"
              columns={['Ground', 'On foot', 'Mounted', 'Fatigue', 'Melee defence']}
              rows={TERRAIN.map((t) => [t.name, share(t.foot), share(t.horse), `${t.fatigue}×`, share(t.defence)])}
            />
          </Panel>
        </Columns>
        <Prose sx={{ mt: 2.5 }}>
          <ul>
            {TERRAIN.filter((t) => t.id !== 'Grass').map((t) => <li key={t.id}><strong>{t.name}.</strong> {t.note}</li>)}
          </ul>
        </Prose>
      </Section>

      <Section title="What people built" intro="Five of the seven maps have a bridge, lines of stakes or a village. Roads and water leave gaps in the stakes.">
        <Prose>
          <ul>
            <li><strong>Bridge.</strong> A road over water that nobody can cross otherwise. A company files over it, so it arrives in pieces.</li>
            <li><strong>Palisade.</strong> Men on foot climb it at {share(WORKS.climbing)} of their speed, and defend themselves with {share(WORKS.climbingDefence)} of their skill meanwhile. Horses have to go round. A spear reaches over it. It stops {share(WORKS.palisadeStops)} of the low missiles, except those of a company that stands right behind it.</li>
            <li><strong>House.</strong> Nobody gets in. It blocks sight and missiles up to {WORKS.houseHeight} m.</li>
          </ul>
        </Prose>
      </Section>

      <Section
        title="Slopes"
        intro="Going up costs speed, up to 45% on a grade of 30%, and tires men on top. Going down gives back at most 10%. In a fight, the man above gains what the man below loses."
      >
        <Columns>
          <Panel
            title="Speed when moving up or down"
            note="Compared with level ground. Minus is downhill."
            table={{ columns: ['Grade', 'Speed'], rows: GRADES.map((g) => [grade(g), share(slopeSpeed(g))]) }}
          >
            <Lines x={GRADES} xLabel="Grade in the direction of the march" formatX={grade} series={[{ label: 'Speed', values: GRADES.map(slopeSpeed) }]} format={share} min={0.5} max={1.2} />
          </Panel>
          <Panel
            title="Melee attack when striking up or down"
            note="Points added to attack. One point is one more blow landed in a hundred, before lethality."
            table={{ columns: ['Grade', 'Attack'], rows: GRADES.map((g) => [grade(g), signed(slopeAttack(g), 1)]) }}
          >
            <Lines x={GRADES} xLabel="Grade towards the enemy" formatX={grade} series={[{ label: 'Attack', values: GRADES.map(slopeAttack) }]} format={(v) => signed(v)} min={-20} max={20} />
          </Panel>
        </Columns>
        <Prose sx={{ my: 2.5 }}>That is a small edge for each blow and a large one for a whole fight:</Prose>
        <Panel title="Equal units: fights won by the side above" note="60 fights each, both units full and fresh. Lines show 95% intervals." rules="before-arrows" table={intervalTable('Units', downhill)}>
          <IntervalPlot {...downhill} domain={[0, 100]} ticks={[0, 25, 50, 75, 100]} reference={{ value: 50, label: 'Even' }} />
        </Panel>
      </Section>

      <Section title="Weather and light">
        <Columns min={400}>
          <Panel title="How far foot soldiers see" note={`In metres, from ${UNIT_DEFAULTS.sight} m on a clear day. Riders see further: 400 to 450 m.`}>
            <DataTable
              label="How far foot soldiers see, in metres"
              columns={['Weather', ...TIMES_OF_DAY.map((t) => t.name)]}
              rows={WEATHER.map((w) => [w.name, ...TIMES_OF_DAY.map((t) => round(UNIT_DEFAULTS.sight * w.sight * t.sight))])}
            />
          </Panel>
          <Panel title="What else the weather does" note="Rain spoils an army that lives by its guns, and slows down everybody who must run.">
            <DataTable
              label="What else the weather does"
              columns={['Weather', 'Guns misfire', 'Accuracy', 'Fatigue']}
              rows={WEATHER.map((w) => [w.name, share(w.misfire), share(w.accuracy), `${w.fatigue}×`])}
            />
          </Panel>
        </Columns>
      </Section>

      <Section title="Hiding and being seen">
        <Prose>
          <ul>
            <li>A unit in a forest that neither shoots nor fights is seen only from {FOREST_SPOT_RANGE} m, or less if sight is shorter.</li>
            <li>Hills block sight. So does a belt of trees deeper than about 28 m.</li>
            <li>Shooting gives a unit away for a few seconds, guns for longer than bows, from up to 250 m on a clear day.</li>
            <li>Within 20 m everybody is seen.</li>
          </ul>
        </Prose>
      </Section>
    </Page>
  );
}
