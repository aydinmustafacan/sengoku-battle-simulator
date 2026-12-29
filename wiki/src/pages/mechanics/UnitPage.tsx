import Box from '@mui/material/Box';
import Link from '@mui/material/Link';
import Typography from '@mui/material/Typography';
import { Link as RouterLink, useParams } from 'react-router';
import { Bars } from '../../components/Charts';
import { Field } from '../../components/Field';
import { Formation } from '../../components/Formation';
import { Columns, Page, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { UnitViewer } from '../../components/UnitViewer';
import { round } from '../../format';
import { secondsToFell, strikesToFell, traitsOf } from '../../game/mechanics';
import { showStat, STATS } from '../../game/stats';
import { CLASS_LABELS, UNITS } from '../../game/units';
import { NotFoundPage } from '../NotFoundPage';

const GROUPS = [...new Set(STATS.map((s) => s.group))];
const seconds = (v: number) => `${round(v)} s`;

export default function UnitPage() {
  const { id } = useParams();
  const unit = UNITS.find((u) => u.id === id);
  if (!unit) return <NotFoundPage what="unit" />;

  const duels = UNITS.map((enemy) => ({ label: enemy.name, values: [secondsToFell(unit, enemy), secondsToFell(enemy, unit)] }));
  const duelSeries = ['To cut down an enemy', 'To be cut down'];
  const { missile } = unit;
  const strikes = missile && UNITS.map((enemy) => ({ label: enemy.name, values: [strikesToFell(missile, enemy)] }));

  return (
    <Page title={unit.name} lead={unit.description}>
      <Box sx={{ mt: 3, display: 'grid', gap: 2.5, alignItems: 'center', gridTemplateColumns: { xs: '1fr', md: '360px 1fr' } }}>
        <UnitViewer key={unit.id} unit={unit} />
        <div>
          <Box sx={{ borderRadius: 1, overflow: 'hidden' }}><Field><Formation unit={unit} /></Field></Box>
          <Typography variant="body2" sx={{ mt: 1, color: 'text.secondary' }}>
            {CLASS_LABELS[unit.class]}, {unit.soldiers} men for {unit.cost}. The lines are ten metres apart.
            {unit.can_brace && ' Braces against horsemen when it stands still.'}
          </Typography>
          {traitsOf(unit).map((t) => <Typography key={t} variant="body2" sx={{ mt: 0.5 }}>{t}</Typography>)}
        </div>
      </Box>

      <Section title="Stats">
        <Box sx={{ display: 'grid', gap: 4, gridTemplateColumns: 'repeat(auto-fit, minmax(min(230px, 100%), 1fr))' }}>
          {GROUPS.filter((g) => g !== 'Shooting' || missile).map((group) => (
            <div key={group}>
              <Typography variant="h3" sx={{ mb: 0.5 }}>{group}</Typography>
              <Box component="dl" sx={{ m: 0 }}>
                {STATS.filter((s) => s.group === group).map((s) => (
                  <Box key={s.key} sx={{ py: 0.75, borderTop: 1, borderColor: 'divider', display: 'grid', gridTemplateColumns: '1fr auto', columnGap: 2 }}>
                    <dt>{s.label}</dt>
                    <Box component="dd" sx={{ m: 0, fontWeight: 700, textAlign: 'right' }}>{showStat(s, s.of(unit))}</Box>
                    <Box component="dd" sx={{ m: 0, gridColumn: '1 / -1', fontSize: 13, color: 'text.secondary' }}>{s.help}</Box>
                  </Box>
                ))}
              </Box>
            </div>
          ))}
        </Box>
      </Section>

      <Section title="Against other units">
        <Columns min={420}>
          <Panel
            title="One man against one enemy"
            note="Average seconds, worked out from the rules: both men fresh, face to face, on level grass, without a charge. Real fights also turn on numbers, flanks and nerve."
            table={{ columns: ['Enemy', ...duelSeries], rows: duels.map((d) => [d.label, ...d.values.map(seconds)]) }}
          >
            <Bars rows={duels} series={duelSeries} format={seconds} />
          </Panel>
          {missile && strikes && (
            <Panel
              title={`${missile.kind === 'Arrow' ? 'Arrows' : 'Bullets'} that must strike to fell one man`}
              note="On average, worked out from the rules. Shots that miss come on top."
              table={{ columns: ['Enemy', 'Strikes'], rows: strikes.map((s) => [s.label, round(s.values[0]!, 1)]) }}
            >
              <Bars rows={strikes} series={['Strikes']} format={(v) => round(v)} />
            </Panel>
          )}
        </Columns>
        <Typography sx={{ mt: 2 }}>
          See <Link component={RouterLink} to="/combat">Combat</Link> for how these are worked out.
        </Typography>
      </Section>
    </Page>
  );
}
