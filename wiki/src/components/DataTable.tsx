import Table from '@mui/material/Table';
import TableBody from '@mui/material/TableBody';
import TableCell from '@mui/material/TableCell';
import TableContainer from '@mui/material/TableContainer';
import TableHead from '@mui/material/TableHead';
import TableRow from '@mui/material/TableRow';
import type { ReactNode } from 'react';

export interface TableData {
  columns: string[];
  rows: ReactNode[][];
}

/** The first column names the row. Columns that hold numbers are aligned to the right. */
export function DataTable({ columns, rows, label }: TableData & { label: string }) {
  const numeric = columns.map((_, i) => i > 0 && rows.every((r) => typeof r[i] === 'number' || /^[-+−]?[\d.,]/.test(String(r[i]))));
  return (
    <TableContainer tabIndex={0} role="region" aria-label={label}>
      <Table size="small" aria-label={label}>
        <TableHead>
          <TableRow>
            {columns.map((c, i) => (
              <TableCell key={c} align={numeric[i] ? 'right' : 'left'}>{c}</TableCell>
            ))}
          </TableRow>
        </TableHead>
        <TableBody>
          {rows.map((row, r) => (
            <TableRow key={r}>
              {row.map((cell, i) => (
                <TableCell
                  key={columns[i]}
                  {...(i === 0 ? { component: 'th', scope: 'row' } : {})}
                  align={numeric[i] ? 'right' : 'left'}
                  sx={numeric[i] ? { fontVariantNumeric: 'tabular-nums', whiteSpace: 'nowrap' } : undefined}
                >
                  {cell}
                </TableCell>
              ))}
            </TableRow>
          ))}
        </TableBody>
      </Table>
    </TableContainer>
  );
}
