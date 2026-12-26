import Box from '@mui/material/Box';
import Typography from '@mui/material/Typography';
import type { ReactNode } from 'react';

/** A wiki page: its title, what it is about in a sentence or two, and its sections. */
export function Page({ title, lead, children }: { title: string; lead: ReactNode; children: ReactNode }) {
  return (
    <article>
      <title>{`${title} | Sengoku Battle Simulator wiki`}</title>
      <Typography variant="h1">{title}</Typography>
      <Typography sx={{ mt: 1.5, maxWidth: '68ch', fontSize: '1.15rem', color: 'text.secondary' }}>{lead}</Typography>
      {children}
    </article>
  );
}

export function Section({ title, intro, children }: { title: string; intro?: ReactNode; children?: ReactNode }) {
  return (
    <Box component="section" sx={{ mt: 6 }}>
      <Typography variant="h2">{title}</Typography>
      {intro && <Prose sx={{ mt: 1 }}>{intro}</Prose>}
      {children && <Box sx={{ mt: 2.5 }}>{children}</Box>}
    </Box>
  );
}

/** Running text, no wider than is easy to read. */
export function Prose({ children, sx }: { children: ReactNode; sx?: object }) {
  return (
    <Typography component="div" sx={{ maxWidth: '72ch', '& p': { m: 0 }, '& p + p, & p + ul': { mt: 1.25 }, '& ul': { pl: 2.5, my: 0 }, '& li + li': { mt: 0.5 }, ...sx }}>
      {children}
    </Typography>
  );
}

/** Lays panels out side by side where there is room. */
export function Columns({ children, min = 340 }: { children: ReactNode; min?: number }) {
  return (
    <Box sx={{ display: 'grid', gap: 2.5, gridTemplateColumns: `repeat(auto-fit, minmax(min(${min}px, 100%), 1fr))`, '& > *': { minWidth: 0 } }}>
      {children}
    </Box>
  );
}
