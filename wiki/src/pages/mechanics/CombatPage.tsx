import Link from '@mui/material/Link';
import { Link as RouterLink } from 'react-router';
import { Lines } from '../../components/Charts';
import { DataTable } from '../../components/DataTable';
import { IntervalPlot, intervalTable } from '../../components/IntervalPlot';
import { Columns, Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { labFight } from '../../data/reports';
import { percent, range, round, share } from '../../format';
import { armourFactor } from '../../game/mechanics';
import { RULES, unitById } from '../../game/units';

const ARMOURS = range(0, 90, 5);
const WEAPONS = [
  { label: 'Bullet', damage: unitById('teppo_ashigaru').missile!.damage, piercing: unitById('teppo_ashigaru').missile!.ap_damage },
  { label: 'Samurai sword', damage: unitById('katana_samurai').weapon_damage, piercing: unitById('katana_samurai').ap_damage },
  { label: 'Levy arrow', damage: unitById('yumi_ashigaru').missile!.damage, piercing: unitById('yumi_ashigaru').missile!.ap_damage },
].map((w) => ({ label: w.label, values: ARMOURS.map((a) => w.damage * armourFactor(a) + w.piercing) }));

const MATCHUPS = [
  { label: 'Swordsmen v spear levy', fight: labFight('match-up', 'katana_samurai v yari_ashigaru') },
  { label: 'Swordsmen v spear samurai', fight: labFight('match-up', 'katana_samurai v yari_samurai') },
  { label: 'Naginata v swordsmen', fight: labFight('match-up', 'naginata_samurai v katana_samurai') },
  { label: 'Lancers v archer levy', fight: labFight('match-up', 'yari_cavalry v yumi_ashigaru') },
  { label: 'Lancers v swordsmen', fight: labFight('match-up', 'yari_cavalry v katana_samurai') },
  { label: 'Lancers v braced spear levy', fight: labFight('charge into spears', 'yari_cavalry v braced yari_ashigaru') },
].map(({ label, fight }) => ({ label, points: [{ value: fight.win, ci: fight.ci }] }));
const matchups = { rows: MATCHUPS, series: ['Fights won by the first'], format: percent };

export default function CombatPage() {
  return (
    <Page title="Combat" lead="Every blow and every arrow is worked out man by man. A unit wins by landing more of them, by hitting where nobody looks, or by breaking the enemy's nerve first.">
      <Section
        title="Landing a blow"
        intro={
          <>
            <p>
              The chance starts at 35% and moves by one point for each point of attack above the enemy's defence. It stays
              between 8% and 92%. The game then multiplies it by {RULES.melee_lethality}, which is what makes fights last long
              enough for a reserve to arrive.
            </p>
            <p>These change attack or defence before that:</p>
          </>
        }
      >
        <Panel title="What makes it easier or harder to hit">
          <DataTable
            label="What makes it easier or harder to hit"
            columns={['Situation', 'Effect']}
            rows={[
              ['The target is struck from behind', 'No defence'],
              ['The target is struck from the side', 'Half its defence'],
              ['The target is fighting somebody else', '70% of its defence'],
              ['The target is stunned by a charge', 'Half its defence'],
              ['The target is running away', 'No defence'],
              ['The target stands in a ford', '75% of its defence'],
              ['The target stands in a rice paddy', '85% of its defence'],
              ['The attacker is wavering', '85% of its attack'],
              ['Either side is tired', 'Down to 70% of attack and defence'],
              ['The attacker strikes downhill or uphill', 'Up to 15 points more or fewer'],
              ['A spearman or naginata strikes a rider', 'Their bonus against horse is added'],
            ]}
          />
        </Panel>
      </Section>

      <Section
        title="Armour"
        intro="Armour takes a share of a weapon's base damage, and each further point is worth a little less. Piercing damage ignores it, so guns stay deadly against the best armour while arrows fade. Armour also turns away up to a third of missiles outright."
      >
        <Panel
          title="Damage that gets through armour"
          note="A levy soldier wears 15 to 20 armour and has 40 hit points; naginata samurai wear 75 and have 50."
          table={{ columns: ['Armour', ...WEAPONS.map((w) => w.label)], rows: ARMOURS.map((a, i) => [String(a), ...WEAPONS.map((w) => round(w.values[i]!, 1))]) }}
        >
          <Lines x={ARMOURS} xLabel="Armour" formatX={String} series={WEAPONS} format={(v) => round(v)} min={0} />
        </Panel>
      </Section>

      <Section title="Charging and bracing">
        <Columns>
          <Prose>
            <p>
              A man who has run for a second strikes with his charge bonus on top of his attack. It fades over four seconds,
              during which his blows also do 25% more damage. Horses at a trot or a canter have no such force: sent to attack, they break into a gallop for the last 60 m. For riders the bonus counts {RULES.cavalry_charge} times.
            </p>
            <p>
              A heavy, fast charger throws his target back and stuns him. A stunned man can't strike back. Riders throw men
              {' '}{RULES.cavalry_shove} times as hard as men on foot would with the same weight and speed.
            </p>
          </Prose>
          <Prose>
            <p>
              Spearmen who have no orders, stand still and aren't exhausted are braced. A rider who charges them from the
              front is stopped dead, hurt and stunned for 1.2 seconds, and loses his charge.
            </p>
            <p>Bracing does nothing against a charge from the side or from behind.</p>
          </Prose>
        </Columns>
      </Section>

      <Section title="Shooting">
        <Prose>
          <ul>
            <li>Men on foot must stand still to shoot and to reload. Horse archers do both in the saddle.</li>
            <li>Arrows can be lobbed over friends and hills. Guns need a clear line to the target.</li>
            <li>Gunners hold their fire when friends stand in the way, but any shot that goes astray wounds whoever it strikes.</li>
            <li>Shooting from higher ground adds up to 25% to the range; shooting uphill costs up to 10%.</li>
            <li>Rain makes 7 in 10 matchlocks misfire. See <Link component={RouterLink} to="/terrain">Terrain and weather</Link>.</li>
            <li>
              Of the arrows that strike and aren't turned away, {share(RULES.missile_lethality * RULES.arrow_lethality)} wound; of
              the bullets, {share(RULES.missile_lethality)}.
            </li>
          </ul>
        </Prose>
      </Section>

      <Section title="Who beats whom">
        <Panel
          title="Fights won by the first unit named"
          note="60 fights between one full unit and another. Points cost and headcount differ, so this shows what to send at whom, not which unit is better value. Lines show 95% intervals."
          rules="before-arrows"
          table={intervalTable('Fight', matchups)}
        >
          <IntervalPlot {...matchups} domain={[0, 100]} ticks={[0, 25, 50, 75, 100]} reference={{ value: 50, label: 'Even' }} />
        </Panel>
      </Section>
    </Page>
  );
}
