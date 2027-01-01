import { Lines } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { range, share } from '../../format';
import { blastKills, BUILDINGS, collapseKills, fallKills, FIRE, heatAt, searing, SIEGE, slips } from '../../game/mechanics';
import { RULES, UNITS } from '../../game/units';

const HEIGHTS = range(0, 12, 0.5);
const WALLS = [4, 8, 12];
const metres = (v: number) => `${v} m`;
const seconds = (v: number) => `${Math.round(v)} s`;
const NEAR = range(0, 16, 0.5);
const AWAY = range(0, 30, 1);
const [BARRACKS, , , HALL] = BUILDINGS;
/** How high a tower is, and a great keep: `height_of` in `world/castle.rs`. */
const TOWER = 10;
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

      <Section title="Buildings" intro="Barracks, storehouses, stables, halls and powder stores stand in the baileys. They are in the way of men, of sight and of missiles, so they give cover, until they burn or are shot to pieces.">
        <Panel title="What stands in a bailey" note="Beside a barracks, a stable burns nearly twice as eagerly and a storehouse of thick clay a quarter as much. Strength is the damage of engines that brings it down.">
          <DataTable
            label="Buildings in castles"
            columns={['Building', 'Size', 'Height', 'Strength', 'Catches fire', 'Burns for']}
            rows={BUILDINGS.map((b) => [b.name, `${b.cells[0] * 4} x ${b.cells[1] * 4} m`, metres(b.high), b.strength, `x${b.catches}`, seconds(b.burns)])}
          />
        </Panel>
        <Prose>
          <p>
            What is left of one is a heap that can be crossed, slowly, and where a fight is harder. If it burnt, it is too hot to step into for the first minute
            or two. Nobody goes into a building.
          </p>
        </Prose>
      </Section>

      <Section title="When a building comes down">
        <Prose>
          <p>
            A building, a tower or a keep that has burnt creaks for a moment before it falls, and most of those near it get away. One that is shot to pieces gives
            no warning. {share(RULES.collapse)} of the men right at its foot die, and most of the others are hurt and thrown down. It doesn't ask whose men they are.
          </p>
          <p>
            A powder store is worse. If fire gets into it, it blows up: nobody near it lives, what stands beside it breaks and burns, and units
            within {FIRE.blast[2]} m lose heart. Shot to pieces without a fire it only falls.
          </p>
        </Prose>
        <Columns>
          <Panel
            title="Killed when it falls"
            note="By the distance from its wall."
            table={{ columns: ['Distance', 'Barracks', 'Tower'], rows: NEAR.map((d) => [metres(d), share(collapseKills(BARRACKS.high, d)), share(collapseKills(TOWER, d))]) }}
          >
            <Lines
              x={NEAR}
              xLabel="Distance"
              formatX={metres}
              series={[
                { label: 'Barracks', values: NEAR.map((d) => collapseKills(BARRACKS.high, d)) },
                { label: 'Tower', values: NEAR.map((d) => collapseKills(TOWER, d)) },
              ]}
              format={share}
              min={0}
              max={1}
            />
          </Panel>
          <Panel
            title="Killed by exploding powder"
            note="By the distance from the middle of the store."
            table={{ columns: ['Distance', 'Killed'], rows: AWAY.map((d) => [metres(d), share(blastKills(d))]) }}
          >
            <Lines x={AWAY} xLabel="Distance" formatX={metres} series={[{ label: 'Killed', values: AWAY.map(blastKills) }]} format={share} min={0} max={1} />
          </Panel>
        </Columns>
      </Section>

      <Section title="Fire">
        <Prose>
          <ul>
            <li><strong>Heat.</strong> Men step back from a fire by themselves and walk round it, unless they are fighting or have just been told to light it. Those who can't get away burn.</li>
            <li><strong>Horses and engines</strong> go nowhere near flames, and horses that are forced to stand close lose heart faster than men.</li>
            <li><strong>Wind.</strong> The panel of the siege says where it blows. Sparks fly {FIRE.sparks[0]} m in a calm and up to {FIRE.sparks[0] + FIRE.sparks[1]} m on a strong breeze, so what stands downwind burns next.</li>
            <li><strong>Smoke</strong> drifts with it. Nobody sees through the thick of it, and men who stand in it tire and lose heart.</li>
            <li><strong>Firelight.</strong> At dusk and by night a fire gives away whoever stands near it, as if it were day.</li>
            <li><strong>Scorched earth.</strong> A garrison can burn its own buildings (Shift + right-click), so that the enemy finds no cover there. Nobody puts out such a fire. The AI does this when it gives up a storey.</li>
          </ul>
        </Prose>
        <Panel
          title="What the heat does"
          note="Health a man loses in a second beside a building that is all in flames. Foot soldiers have 40 to 60."
          table={{ columns: ['Distance', 'Barracks', 'Hall'], rows: NEAR.map((d) => [metres(d), searing(heatAt(BARRACKS, d)).toFixed(1), searing(heatAt(HALL, d)).toFixed(1)]) }}
        >
          <Lines
            x={NEAR}
            xLabel="Distance"
            formatX={metres}
            series={[
              { label: 'Barracks', values: NEAR.map((d) => searing(heatAt(BARRACKS, d))) },
              { label: 'Hall', values: NEAR.map((d) => searing(heatAt(HALL, d))) },
            ]}
            format={(v) => v.toFixed(1)}
            min={0}
          />
        </Panel>
      </Section>

      <Section title="Cover and torches">
        <Prose>
          <ul>
            <li>A parapet stops {share(SIEGE.wall)} of the missiles that come in low, a tower {share(SIEGE.tower)}, until it is shot to pieces.</li>
            <li>Archers sent at a piece of the castle shoot burning arrows; men with nothing better use torches.</li>
            <li>Parapets, gates, towers, keeps, barricades and buildings burn. The garrison puts it out if it is near and has its hands free. Rain helps it.</li>
            <li>Stone never burns.</li>
          </ul>
        </Prose>
      </Section>
    </Page>
  );
}
