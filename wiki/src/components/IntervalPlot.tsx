import Box from '@mui/material/Box';
import Tooltip from '@mui/material/Tooltip';
import { SERIES } from '../theme';
import type { TableData } from './DataTable';
import { Legend } from './Legend';

export interface IntervalRow {
  label: string;
  note?: string;
  /** One for each series; `ci` is half of the 95% interval. */
  points: { value: number; ci: number | null }[];
}

interface IntervalPlotProps {
  rows: IntervalRow[];
  series: string[];
  domain: [number, number];
  ticks: number[];
  format: (value: number) => string;
  /** A value to compare with, such as an even score. */
  reference?: { value: number; label: string };
}

/** An interval of 0 only means that every battle ended the same way, so it isn't shown as certainty. */
export const withCi = (p: { value: number; ci: number | null }, format: (v: number) => string) =>
  !p.ci ? format(p.value) : `${format(p.value)} ± ${format(p.ci).replace('+', '')}`;

export const intervalTable = (first: string, { rows, series, format }: Pick<IntervalPlotProps, 'rows' | 'series' | 'format'>): TableData => ({
  columns: [first, ...series],
  rows: rows.map((r) => [r.label, ...r.points.map((p) => withCi(p, format))]),
});

const LANE = 20;

/** Measured values as dots with their 95% intervals: one row for each thing measured. */
export function IntervalPlot({ rows, series, domain, ticks, format, reference }: IntervalPlotProps) {
  const [min, max] = domain;
  const at = (v: number) => ((Math.min(max, Math.max(min, v)) - min) / (max - min)) * 100;
  const line = (v: number, sx: object) => <Box key={v} sx={{ position: 'absolute', top: 0, bottom: 0, left: `${at(v)}%`, ...sx }} />;

  return (
    <Box>
      {series.length > 1 && <Legend series={series} />}
      <Box sx={{ display: 'grid', gridTemplateColumns: { xs: '1fr auto', sm: 'minmax(120px, 34%) 1fr auto' }, columnGap: 2, fontSize: 14 }}>
        {rows.map((row) => (
          <Box key={row.label} sx={{ display: 'contents' }}>
            <Box sx={{ gridColumn: { xs: '1 / -1', sm: 'auto' }, alignSelf: 'center', pt: { xs: 1, sm: 0.75 }, pb: { xs: 0, sm: 0.75 }, lineHeight: 1.35 }}>
              {row.label}
              {row.note && <Box sx={{ color: 'text.secondary', fontSize: 13 }}>{row.note}</Box>}
            </Box>
            <Box sx={{ position: 'relative', display: 'flex', flexDirection: 'column', justifyContent: 'center', mx: 1, py: 0.5 }}>
              {ticks.map((t) => line(t, { borderLeft: '1px solid var(--grid-line)' }))}
              {reference && line(reference.value, { borderLeft: '1.5px dashed', borderColor: 'text.secondary' })}
              {row.points.map((p, i) => {
                const [from, to] = [at(p.value - (p.ci ?? 0)), at(p.value + (p.ci ?? 0))];
                const text = `${series[i]}: ${withCi(p, format)}`;
                return (
                  <Tooltip key={series[i]} title={<><strong>{withCi(p, format)}</strong> {series[i]}</>} placement="top" followCursor>
                    <Box
                      tabIndex={0}
                      role="img"
                      aria-label={`${row.label}, ${text}`}
                      sx={{ position: 'relative', height: LANE, borderRadius: 0.5, '&:hover': { bgcolor: 'action.hover' }, '&:focus-visible': { outline: '2px solid', outlineColor: 'primary.main' } }}
                    >
                      <Box sx={{ position: 'absolute', top: LANE / 2 - 1, height: 2, left: `${from}%`, width: `${to - from}%`, bgcolor: SERIES[i], opacity: 0.55 }} />
                      <Box sx={{ position: 'absolute', top: LANE / 2 - 5, ml: '-5px', left: `${at(p.value)}%`, width: 10, height: 10, borderRadius: '50%', bgcolor: SERIES[i], boxShadow: '0 0 0 2px var(--mui-palette-background-paper)' }} />
                    </Box>
                  </Tooltip>
                );
              })}
            </Box>
            <Box sx={{ alignSelf: 'center', py: 0.5, textAlign: 'right', fontVariantNumeric: 'tabular-nums' }}>
              {row.points.map((p, i) => (
                <Box key={series[i]} sx={{ height: LANE, lineHeight: `${LANE}px`, whiteSpace: 'nowrap' }}>
                  {withCi(p, format)}
                </Box>
              ))}
            </Box>
          </Box>
        ))}
        <Box sx={{ gridColumn: { xs: 1, sm: 2 }, position: 'relative', height: reference ? 40 : 22, mx: 1, borderTop: '1px solid var(--axis-line)', color: 'text.secondary', fontSize: 12.5, fontVariantNumeric: 'tabular-nums' }}>
          {ticks.map((t) => (
            <Box key={t} sx={{ position: 'absolute', top: 3, left: `${at(t)}%`, transform: 'translateX(-50%)' }}>{format(t)}</Box>
          ))}
          {reference && (
            <Box sx={{ position: 'absolute', top: 20, left: `${at(reference.value)}%`, transform: 'translateX(-50%)', whiteSpace: 'nowrap' }}>{reference.label}</Box>
          )}
        </Box>
      </Box>
    </Box>
  );
}
