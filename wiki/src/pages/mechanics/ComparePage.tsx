import Box from '@mui/material/Box';
import Link from '@mui/material/Link';
import MenuItem from '@mui/material/MenuItem';
import TextField from '@mui/material/TextField';
import { DataGrid, type GridColDef, type GridColumnGroupingModel } from '@mui/x-data-grid';
import { useState } from 'react';
import { Link as RouterLink } from 'react-router';
import { Bars } from '../../components/Charts';
import { Page, Section } from '../../components/Page';
import { Panel } from '../../components/Panel';
import { showStat, STATS, type Stat } from '../../game/stats';
import { CLASS_LABELS, UNITS, type Unit } from '../../game/units';

const columns: GridColDef<Unit>[] = [
  {
    field: 'name',
    headerName: 'Name',
    width: 180,
    hideable: false,
    renderCell: ({ row }) => <Link component={RouterLink} to={`/units/${row.id}`}>{row.name}</Link>,
  },
  { field: 'class', headerName: 'Class', width: 140, valueGetter: (_, u) => CLASS_LABELS[u.class] },
  ...STATS.map((s): GridColDef<Unit> => ({
    field: s.key,
    headerName: s.unit ? `${s.label} (${s.unit})` : s.label,
    description: s.help,
    type: 'number',
    width: 118,
    valueGetter: (_, u) => s.of(u),
    valueFormatter: (v: number | null) => (v === null ? '' : (s.format?.(v) ?? String(v))),
  })),
  { field: 'can_brace', headerName: 'Can brace', description: 'Stops horsemen who charge its front', type: 'boolean', width: 100 },
];

const inGroup = (group: Stat['group']) => STATS.filter((s) => s.group === group).map((s) => ({ field: s.key }));
const groups: GridColumnGroupingModel = [
  { groupId: 'Unit', children: [{ field: 'name' }, { field: 'class' }, ...inGroup('Unit')] },
  { groupId: 'Hand to hand', children: inGroup('Hand to hand') },
  { groupId: 'Shooting', children: inGroup('Shooting') },
  { groupId: 'Movement and nerve', children: [...inGroup('Movement and nerve'), { field: 'can_brace' }] },
];

export default function ComparePage() {
  const [key, setKey] = useState('cost');
  const stat = STATS.find((s) => s.key === key)!;
  const ranked = UNITS.flatMap((u) => {
    const value = stat.of(u);
    return value === null ? [] : [{ label: u.name, values: [value] }];
  }).sort((a, b) => b.values[0]! - a.values[0]!);

  return (
    <Page title="Compare units" lead="All stats as the game reads them. Choose a column's heading to sort by it; a few details are hidden until you turn them on under Columns.">
      <Box sx={{ mt: 3, display: 'flex', flexDirection: 'column' }}>
        <DataGrid
          rows={UNITS}
          columns={columns}
          columnGroupingModel={groups}
          initialState={{ columns: { columnVisibilityModel: Object.fromEntries(STATS.filter((s) => s.detail).map((s) => [s.key, false])) } }}
          showToolbar
          hideFooter
          disableRowSelectionOnClick
          density="compact"
          label="All units and their stats"
          sx={{ bgcolor: 'background.paper' }}
        />
      </Box>

      <Section title="One stat at a time">
        <TextField select size="small" label="Stat" value={key} onChange={(e) => setKey(e.target.value)} sx={{ mb: 2, minWidth: 220 }}>
          {STATS.map((s) => <MenuItem key={s.key} value={s.key}>{s.label}</MenuItem>)}
        </TextField>
        <Panel title={stat.label} note={`${stat.help}.${ranked.length < UNITS.length ? ' Units that cannot shoot are left out.' : ''}`}>
          <Bars rows={ranked} series={[stat.label]} format={(v) => showStat(stat, Math.round(v * 100) / 100)} />
        </Panel>
      </Section>
    </Page>
  );
}
