import Box from '@mui/material/Box';
import Button from '@mui/material/Button';
import Paper from '@mui/material/Paper';
import Typography from '@mui/material/Typography';
import { useState, type ReactNode } from 'react';
import { RULES_USED, type RulesUsed } from '../data/reports';
import { DataTable, type TableData } from './DataTable';

interface PanelProps {
  title: string;
  /** How to read it, in a sentence. */
  note?: ReactNode;
  /** For measurements: the rules that the battles were fought by. */
  rules?: RulesUsed;
  /** The numbers behind a chart, shown on request. */
  table?: TableData;
  children: ReactNode;
}

/** A surface for one chart, table or calculator. */
export function Panel({ title, note, rules, table, children }: PanelProps) {
  const [asTable, setAsTable] = useState(false);
  return (
    <Paper variant="outlined" component="figure" sx={{ m: 0, p: { xs: 2, sm: 2.5 }, display: 'flex', flexDirection: 'column' }}>
      <Box component="figcaption" sx={{ mb: 2 }}>
        <Box sx={{ display: 'flex', gap: 1, alignItems: 'flex-start', justifyContent: 'space-between' }}>
          <Typography variant="h3">{title}</Typography>
          {table && (
            <Button size="small" onClick={() => setAsTable(!asTable)} sx={{ flexShrink: 0, my: -0.5 }}>
              {asTable ? 'Show chart' : 'Show table'}
            </Button>
          )}
        </Box>
        {note && <Typography variant="body2" sx={{ mt: 0.5, color: 'text.secondary', maxWidth: '72ch' }}>{note}</Typography>}
      </Box>
      <Box>{table && asTable ? <DataTable {...table} label={title} /> : children}</Box>
      {rules && (
        <Typography variant="body2" sx={{ mt: 'auto', pt: 2, color: 'text.secondary' }}>
          {RULES_USED[rules]}
        </Typography>
      )}
    </Paper>
  );
}
