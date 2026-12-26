import Box from '@mui/material/Box';
import { SERIES } from '../theme';

export function Legend({ series }: { series: string[] }) {
  return (
    <Box component="ul" sx={{ display: 'flex', flexWrap: 'wrap', gap: '4px 20px', m: 0, mb: 1.5, p: 0, listStyle: 'none', fontSize: 14 }}>
      {series.map((name, i) => (
        <Box component="li" key={name} sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          <Box sx={{ width: 10, height: 10, borderRadius: '50%', bgcolor: SERIES[i] }} />
          {name}
        </Box>
      ))}
    </Box>
  );
}
