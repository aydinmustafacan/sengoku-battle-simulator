import { formation, isCavalry, type Unit } from '../game/units';

/** Metres across every picture, so that units can be compared by eye. */
const WIDTH = 56;
const HEIGHT = 9;

/** A unit as it forms up, seen from above and drawn to scale: one mark for each man or rider. */
export function Formation({ unit }: { unit: Unit }) {
  const men = formation(unit);
  const depth = Math.max(...men.map((p) => p.y));
  const horse = isCavalry(unit);
  return (
    <svg viewBox={`${-WIDTH / 2} ${-HEIGHT / 2} ${WIDTH} ${HEIGHT}`} width="100%" style={{ display: 'block' }} role="img" aria-label={`${unit.soldiers} men, drawn to scale`}>
      {men.map((p, i) => {
        const y = p.y - depth / 2;
        return horse ? <ellipse key={i} cx={p.x} cy={y} rx={0.42} ry={1.15} fill="var(--men)" /> : <circle key={i} cx={p.x} cy={y} r={unit.radius} fill="var(--men)" />;
      })}
    </svg>
  );
}
