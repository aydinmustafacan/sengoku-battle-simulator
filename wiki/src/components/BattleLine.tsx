import source from '@repo/assets/scenarios/1_nagashino.ron?raw';
import Box from '@mui/material/Box';
import { useNavigate } from 'react-router';
import { parseRon } from '../data/ron';
import { formation, isCavalry, unitById, type Unit } from '../game/units';

interface Army {
  name: string;
  color: [number, number, number];
  units: string[];
}

const nagashino = parseRon(source) as unknown as { name: string; armies: [Army, Army] };

const GAP = 9;
const front = (unit: Unit) => formation(unit)[0]!.x * -2;
const depth = (unit: Unit) => Math.max(...formation(unit).map((p) => p.y));

/** Units side by side, centred on x = 0. */
function placeRow(units: Unit[]): { unit: Unit; x: number }[] {
  const total = units.reduce((sum, u) => sum + front(u) + GAP, -GAP);
  let x = -total / 2;
  return units.map((unit) => {
    const placed = { unit, x: x + front(unit) / 2 };
    x += front(unit) + GAP;
    return placed;
  });
}

/** Two rows for each army: who goes first, and who stands behind. */
function armyRows(army: Army, first: (u: Unit) => boolean) {
  const units = army.units.map(unitById);
  return [placeRow(units.filter(first)), placeRow(units.filter((u) => !first(u)))];
}

/** The two armies of Nagashino from the game's own scenario file: every man, to scale. */
export function BattleLine() {
  const navigate = useNavigate();
  const [oda, takeda] = nagashino.armies;
  const sides = [
    { army: takeda, rows: armyRows(takeda, isCavalry), y: -13, away: -1 },
    { army: oda, rows: armyRows(oda, (u) => u.can_brace), y: 13, away: 1 },
  ];
  return (
    <Box component="figure" sx={{ m: 0, mt: 4 }}>
      <Box sx={{ bgcolor: 'var(--field)', borderRadius: 1, overflow: 'hidden' }}>
        <Box component="svg" viewBox="-232 -37 464 74" preserveAspectRatio="xMidYMid slice" role="group" aria-label={`The armies of ${nagashino.name}`} sx={{ display: 'block', width: '100%', minHeight: 210 }}>
          {sides.map(({ army, rows, y, away }) => {
            const fill = `rgb(${army.color.map((c) => Math.round(55 + c * 200)).join(' ')})`;
            return rows.map((row, r) =>
              row.map(({ unit, x }, i) => (
                <Box
                  component="a"
                  key={`${army.name}-${r}-${i}`}
                  href={`/units/${unit.id}`}
                  aria-label={`${unit.name}, ${army.name}`}
                  onClick={(e: React.MouseEvent) => {
                    if (e.metaKey || e.ctrlKey || e.shiftKey) return;
                    e.preventDefault();
                    void navigate(`/units/${unit.id}`);
                  }}
                  sx={{ '& rect': { fill: 'transparent' }, '&:hover rect, &:focus-visible rect': { fill: 'rgba(255,255,255,0.2)' }, outline: 'none' }}
                >
                  <title>{`${unit.name}: ${unit.soldiers} men`}</title>
                  <g transform={`translate(${x} ${y + away * r * 13})`}>
                    <rect x={-front(unit) / 2 - 2} y={away > 0 ? -2.5 : -depth(unit) - 2.5} width={front(unit) + 4} height={depth(unit) + 5} rx={1} />
                    {formation(unit).map((p, k) =>
                      isCavalry(unit) ? (
                        <ellipse key={k} cx={p.x} cy={p.y * away} rx={0.5} ry={1.2} fill={fill} />
                      ) : (
                        <circle key={k} cx={p.x} cy={p.y * away} r={0.42} fill={fill} />
                      ),
                    )}
                  </g>
                </Box>
              )),
            );
          })}
        </Box>
      </Box>
      <Box component="figcaption" sx={{ mt: 1, color: 'text.secondary', fontSize: 14, maxWidth: '80ch' }}>
        {nagashino.name}: {takeda.name} horsemen in red above, facing the {oda.name} spears and guns in gold. Every man of both
        armies is here, in formation and to scale; only the ground between them is shortened. Choose a unit to read about it.
      </Box>
    </Box>
  );
}
