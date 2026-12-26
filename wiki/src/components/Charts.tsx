import { BarChart } from '@mui/x-charts/BarChart';
import { LineChart } from '@mui/x-charts/LineChart';
import { SERIES } from '../theme';

// Doubled to win over the chart's own styles.
const chartSx = {
  '&& .MuiChartsGrid-line': { stroke: 'var(--grid-line)' },
  '&& .MuiChartsAxis-line, && .MuiChartsAxis-tick': { stroke: 'var(--axis-line)' },
};

/** The charts leave out tick labels that don't fit, and our typeface is too tall for the default of 25. */
const AXIS_HEIGHT = 32;

interface BarsProps {
  /** One row for each category, in the order shown. */
  rows: { label: string; values: (number | null)[] }[];
  series: string[];
  format: (value: number) => string;
  labelWidth?: number;
}

/** Horizontal bars, so that names of any length can be read. */
export function Bars({ rows, series, format, labelWidth = 150 }: BarsProps) {
  const single = series.length === 1;
  const thickness = single ? 30 : 14 * series.length + 14;
  // Room for the number at the end of the longest bar.
  const max = single ? Math.max(...rows.map((r) => r.values[0] ?? 0)) * 1.3 : undefined;
  return (
    <BarChart
      layout="horizontal"
      height={rows.length * thickness + (single ? 50 : 85)}
      margin={{ left: 0, right: 24, top: 5, bottom: 0 }}
      borderRadius={4}
      grid={{ vertical: true }}
      hideLegend={single}
      yAxis={[{ scaleType: 'band', data: rows.map((r) => r.label), width: labelWidth, categoryGapRatio: 0.35, barGapRatio: 0.1, disableTicks: true }]}
      xAxis={[{ valueFormatter: (v: number) => format(v), tickNumber: 5, height: AXIS_HEIGHT, max }]}
      series={series.map((label, i) => ({
        label,
        data: rows.map((r) => r.values[i] ?? null),
        color: SERIES[i]!,
        valueFormatter: (v) => (v === null ? 'none' : format(v)),
        ...(single ? { barLabel: (item: { value: number | null }) => (item.value === null ? '' : format(item.value)), barLabelPlacement: 'outside' as const } : {}),
      }))}
      sx={{ ...chartSx, '& .MuiBarChart-label': { fill: 'var(--mui-palette-text-primary)' } }}
    />
  );
}

interface LinesProps {
  x: number[];
  xLabel: string;
  formatX: (value: number) => string;
  series: { label: string; values: number[] }[];
  format: (value: number) => string;
  min?: number;
  max?: number;
}

export function Lines({ x, xLabel, formatX, series, format, min, max }: LinesProps) {
  return (
    <LineChart
      height={300}
      margin={{ left: 0, right: 20, top: 10, bottom: 5 }}
      grid={{ horizontal: true }}
      hideLegend={series.length === 1}
      xAxis={[{ data: x, label: xLabel, valueFormatter: (v: number) => formatX(v), min: x[0], max: x.at(-1), tickNumber: 6, height: AXIS_HEIGHT + 24 }]}
      yAxis={[{ valueFormatter: (v: number) => format(v), min, max, width: 52, tickNumber: 5 }]}
      series={series.map((s, i) => ({
        label: s.label,
        data: s.values,
        color: SERIES[i]!,
        showMark: false,
        curve: 'linear' as const,
        valueFormatter: (v) => (v === null ? '' : format(v)),
      }))}
      sx={chartSx}
    />
  );
}
