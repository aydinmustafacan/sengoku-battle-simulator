import Box from '@mui/material/Box';
import { DataTable } from '../../components/DataTable';
import { Page, Prose, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { forecast } from '../../data/reports';
import { PERSONALITIES, REACTION } from '../../game/ai';

export default function AiPage() {
  return (
    <Page title="How it thinks" lead="The enemy commander gives the same orders that you can give, and sees only what its units see. It never gets stronger soldiers: a harder level only decides better and faster.">
      <Section title="Three layers">
        <Box component="ol" sx={{ m: 0, pl: 2.5, maxWidth: '72ch', '& li + li': { mt: 1.5 } }}>
          <li><strong>The general</strong> scores every plan that is possible at the moment and follows the best one. The plan in progress gets a bonus, so that the army doesn't march to and fro.</li>
          <li><strong>The groups</strong> carry it out: the line keeps together, missile units find their places, cavalry works round the flanks and a reserve waits.</li>
          <li><strong>Each unit</strong> has reflexes: it avoids braced spears, rests when exhausted, stays out of woods and doesn't chase horsemen on foot.</li>
          <li><strong>Horses</strong> save their strength on Normal and Hard: they walk or trot to where they wait, canter round the flank, and gallop to charge, to chase or to get away. Arrows and danger hurry them, tiredness slows them.</li>
        </Box>
      </Section>

      <Section title="Plans and manoeuvres" intro="A plan is for the whole army. A manoeuvre takes a few units through several stages, and is given up when a stage takes too long.">
        <Panel title="What the general can choose">
          <DataTable
            label="Plans and manoeuvres"
            columns={['Name', 'Kind', 'What happens']}
            rows={[
              ['Advance in line', 'Plan', 'An attacker gathers out of range, rests, and goes in as one line.'],
              ['Hold the position', 'Plan', "A defender waits, on high ground if there is any nearby, and doesn't let itself be lured away."],
              ['Hold the high ground', 'Plan', 'Without a role: wait on a hill for the enemy.'],
              ['Missile defence', 'Plan', 'Without a role: stand and shoot when it clearly out-shoots the enemy.'],
              ['Refuse a flank', 'Plan, Hard only', 'Hold back the wing that faces stronger cavalry.'],
              ['Hammer and anvil', 'Manoeuvre', 'The line pins the enemy while a strong force strikes from the side.'],
              ['Feigned retreat', 'Manoeuvre, Hard only', 'A few horsemen provoke the enemy, run, and lead them to the line.'],
              ['Refuse and counterattack', 'Manoeuvre, Hard only', 'Let their cavalry come at the wing held back, then strike it.'],
              ['Breakthrough', 'Manoeuvre, Hard only', 'Mass the best troops against the weakest place.'],
            ]}
          />
        </Panel>
      </Section>

      <Section title="Difficulty">
        <Panel title="What changes with the level">
          <DataTable
            label="What changes with the level"
            columns={['', 'Easy', 'Normal', 'Hard']}
            rows={[
              ['Decides', ...Object.values(REACTION).map((s) => (s === 1 ? 'every second' : `every ${s} seconds`))],
              ['Judges its plans', 'With mistakes', 'Correctly', 'Correctly'],
              ['As a defender', 'Always loses patience', 'Loses patience half the time', 'Waits for you'],
              ['Manoeuvres', 'None', 'Hammer and anvil', 'All four'],
              ["The general's rally", 'Never used', 'Used', 'Used'],
              ['Forecasts of who will break', 'No', 'No', 'Yes'],
            ]}
          />
        </Panel>
      </Section>

      <Section title="What only Hard can do">
        <Prose>
          <p>
            Hard works out who will break first, and when, before it commits. In {forecast.fights.toLocaleString('en')} test fights hand to
            hand, that forecast named the right unit in {forecast.model}% of cases; comparing strength alone managed {forecast.power}%. It uses it like this:
          </p>
          <ul>
            <li>Archers stop as soon as they are in range and share out their targets.</li>
            <li>The line stays out of the enemy's range until the archers have done their work.</li>
            <li>Units that fled gather and go back together, not one by one.</li>
            <li>Horsemen ride down the fleeing.</li>
            <li>Charges are shared out to break as much of the enemy as possible.</li>
            <li>A defender asks a small learned judge whether to charge, shoot it out or pull back a little.</li>
          </ul>
        </Prose>
      </Section>

      <Section title="Personalities" intro="Every general has a character. It changes habits, not strength. You can choose one in the menu; otherwise it is random. The historical battles have their own.">
        <Panel title="The five generals">
          <DataTable label="The five generals" columns={['Personality', 'Habits']} rows={PERSONALITIES.map((p) => [p.name, p.habit])} />
        </Panel>
      </Section>
    </Page>
  );
}
