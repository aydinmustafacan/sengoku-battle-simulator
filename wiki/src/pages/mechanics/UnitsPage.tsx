import Box from '@mui/material/Box';
import Card from '@mui/material/Card';
import CardActionArea from '@mui/material/CardActionArea';
import CardContent from '@mui/material/CardContent';
import ToggleButton from '@mui/material/ToggleButton';
import ToggleButtonGroup from '@mui/material/ToggleButtonGroup';
import Typography from '@mui/material/Typography';
import { useState } from 'react';
import { Link } from 'react-router';
import { Field } from '../../components/Field';
import { Formation } from '../../components/Formation';
import { Page } from '../../components/Page';
import { UnitPicture } from '../../components/UnitPicture';
import { CLASS_LABELS, isCavalry, UNITS, type Unit } from '../../game/units';

const KINDS: Record<string, (u: Unit) => boolean> = {
  All: () => true,
  'On foot': (u) => !isCavalry(u),
  Mounted: isCavalry,
  'With missiles': (u) => u.missile !== null,
};

const METERS: { label: string; of: (u: Unit) => number }[] = [
  { label: 'Attack', of: (u) => u.melee_attack },
  { label: 'Defence', of: (u) => u.melee_defence },
  { label: 'Armour', of: (u) => u.armour },
  { label: 'Morale', of: (u) => u.morale },
  { label: 'Charge', of: (u) => u.charge_bonus },
];

function Meter({ label, value, most }: { label: string; value: number; most: number }) {
  return (
    <Box sx={{ display: 'grid', gridTemplateColumns: '68px 1fr 28px', alignItems: 'center', gap: 1, fontSize: 14 }}>
      <span>{label}</span>
      <Box sx={{ height: 6, borderRadius: 3, bgcolor: 'var(--grid-line)' }}>
        <Box sx={{ height: '100%', width: `${(value / most) * 100}%`, borderRadius: 3, bgcolor: 'primary.main' }} />
      </Box>
      <Box sx={{ textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}>{value}</Box>
    </Box>
  );
}

function UnitCard({ unit }: { unit: Unit }) {
  return (
    <Card variant="outlined" sx={{ display: 'flex' }}>
      <CardActionArea component={Link} to={`/units/${unit.id}`} sx={{ display: 'flex', flexDirection: 'column', alignItems: 'stretch', justifyContent: 'flex-start' }}>
        <UnitPicture unit={unit} lazy />
        <Field><Formation unit={unit} /></Field>
        <CardContent sx={{ flexGrow: 1, display: 'flex', flexDirection: 'column' }}>
          <Typography variant="h2" sx={{ fontSize: '1.3rem' }}>{unit.name}</Typography>
          <Typography variant="body2" sx={{ color: 'text.secondary' }}>
            {CLASS_LABELS[unit.class]}, {unit.soldiers} men for {unit.cost}
          </Typography>
          <Typography variant="body2" sx={{ mt: 1.25, mb: 2 }}>{unit.description}</Typography>
          <Box sx={{ mt: 'auto', display: 'grid', gap: 0.5 }}>
            {METERS.map((m) => (
              <Meter key={m.label} label={m.label} value={m.of(unit)} most={Math.max(...UNITS.map(m.of))} />
            ))}
          </Box>
          <Typography variant="body2" sx={{ mt: 1.5, minHeight: '1.5em' }}>
            {unit.engine
              ? `Fires ${unit.engine.range} m, every ${unit.engine.reload} s`
              : unit.missile
              ? `Shoots ${unit.missile.range} m, every ${unit.missile.reload} s, ${unit.missile.ammo} times`
              : unit.can_brace
                ? 'Braces against horsemen when it stands still'
                : `Charges at ${unit.run_speed} m/s`}
          </Typography>
        </CardContent>
      </CardActionArea>
    </Card>
  );
}

export default function UnitsPage() {
  const [kind, setKind] = useState('All');
  return (
    <Page
      title="Units"
      lead="Below each picture is the unit as it forms up, one mark for each man, all at the same scale: the lines are ten metres apart. Bars compare a unit with the best of all units."
    >
      <ToggleButtonGroup exclusive size="small" color="primary" value={kind} onChange={(_, k: string | null) => k && setKind(k)} aria-label="Which units to show" sx={{ mt: 3, flexWrap: 'wrap' }}>
        {Object.keys(KINDS).map((k) => <ToggleButton key={k} value={k} sx={{ px: 2 }}>{k}</ToggleButton>)}
      </ToggleButtonGroup>
      <Box sx={{ mt: 2.5, display: 'grid', gap: 2.5, gridTemplateColumns: 'repeat(auto-fill, minmax(min(300px, 100%), 1fr))' }}>
        {UNITS.filter(KINDS[kind]!).map((unit) => <UnitCard key={unit.id} unit={unit} />)}
      </Box>
    </Page>
  );
}
