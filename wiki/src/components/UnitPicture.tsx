import Box from '@mui/material/Box';
import { UNIT_PICTURES } from '../game/pictures';
import type { Unit } from '../game/units';

/** One man of the unit, or its general, on the colour of the field. */
export function UnitPicture({ unit, lazy = false }: { unit: Unit; lazy?: boolean }) {
  return (
    <Box
      component="img"
      src={UNIT_PICTURES.get(unit.id)}
      alt={`${unit.name}, ready to fight`}
      width={800}
      height={800}
      loading={lazy ? 'lazy' : 'eager'}
      sx={{ display: 'block', width: '100%', height: 'auto', bgcolor: 'var(--field)' }}
    />
  );
}
