import { Lines } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { range, share } from '../../format';
import { fallKills, SIEGE, slips } from '../../game/mechanics';
import { UNITS } from '../../game/units';

const HEIGHTS = range(0, 12, 0.5);
const WALLS = [4, 8, 12];
const metres = (v: number) => `${v} m`;
const seconds = (v: number) => `${Math.round(v)} s`;
const engines = UNITS.flatMap((u) => (u.engine ? [{ ...u.engine, name: u.name }] : []));

export default function SiegesPage() {
  return (
    <Page title="Sieges" lead="A castle is a hill of stone terraces, open to the sky. Those within shoot from cover; those without need a way up.">
      <Section title="Who wins">
        <Prose>
          The attacker wins by routing the garrison, or by holding the highest storey for {SIEGE.hold / 60} minutes with at least {SIEGE.holders} men
          and more than the garrison has there. If time runs out first, the castle has held.
        </Prose>
      </Section>

      <Section title="Ways in">
        <Prose>
          <ul>
            <li><strong>Gates.</strong> They open for those who hold them. Others ram them, burn them, or take them from within.</li>
            <li><strong>Breaches.</strong> Cannon and mangonels bring a wall down. Its rubble can be walked up, by riders too.</li>
            <li><strong>Climbing.</strong> Every man on foot can climb. Companies put up ladders if nobody disturbs them, which is faster and much safer. Rain makes a slip {SIEGE.rain} times as likely, and a wounded man often lets go.</li>
          </ul>
        </Prose>
        <Columns>
          <Panel title="Climbing a wall" note="Fresh men whom nobody shoots at, in dry weather.">
            <DataTable
              label="Climbing a wall"
              columns={['Wall', 'By hand', 'Fall', 'On a ladder', 'Fall']}
              rows={WALLS.map((w) => [metres(w), seconds(w / SIEGE.climb), share(slips(w, false)), seconds(w / SIEGE.ladder), share(slips(w, true))])}
            />
          </Panel>
          <Panel
            title="Falls that kill"
            note="Those who live are hurt and lie stunned for a while."
            table={{ columns: ['Height', 'Killed'], rows: HEIGHTS.map((h) => [metres(h), share(fallKills(h))]) }}
          >
            <Lines x={HEIGHTS} xLabel="Height of the fall" formatX={metres} series={[{ label: 'Killed', values: HEIGHTS.map(fallKills) }]} format={share} min={0} max={1} />
          </Panel>
        </Columns>
      </Section>

      <Section title="Engines">
        <Panel title="What breaks walls" note="Damage to the works of a castle by one shot. Mangonels also set fire to what they hit.">
          <DataTable
            label="Siege engines"
            columns={['Engine', 'Range', 'Not within', 'Reload', 'Shots', 'Damage to walls']}
            rows={engines.map((e) => [e.name, metres(e.range), e.min_range ? metres(e.min_range) : 'None', `${e.reload} s`, e.ammo, e.structure])}
          />
        </Panel>
      </Section>

      <Section title="Cover and fire">
        <Prose>
          <ul>
            <li>A parapet stops {share(SIEGE.wall)} of the missiles that come in low, a tower {share(SIEGE.tower)}, until it is shot to pieces.</li>
            <li>Archers sent at a piece of the castle shoot burning arrows; men with nothing better use torches.</li>
            <li>Parapets, gates, towers, keeps and barricades burn, and fire jumps to what stands close by. The garrison puts it out if it is near and has its hands free. Rain helps it.</li>
            <li>Stone never burns. When a tower or a keep comes down, those next to it flee or die.</li>
          </ul>
        </Prose>
      </Section>
    </Page>
  );
}
