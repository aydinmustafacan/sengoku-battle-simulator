import Box from '@mui/material/Box';
import type { ReactNode } from 'react';

/** The ground that formations stand on: a line every ten metres of the 56 that a formation picture spans. */
export function Field({ children }: { children: ReactNode }) {
  return (
    <Box sx={{ bgcolor: 'var(--field)', backgroundImage: 'linear-gradient(to right, var(--field-line) 1px, transparent 1px)', backgroundSize: `${(10 / 56) * 100}% 100%`, backgroundPosition: 'center' }}>
      {children}
    </Box>
  );
}
