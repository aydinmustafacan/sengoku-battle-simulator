/** Rendered by `tools/blender/wiki.py`: one picture per unit, named by its id. */
const files = import.meta.glob<string>('@repo/assets/wiki/units/*.webp', { eager: true, query: '?url', import: 'default' });

/** Where each unit's picture is, by the unit's id. */
export const UNIT_PICTURES: ReadonlyMap<string, string> = new Map(
  Object.entries(files).map(([path, url]) => [path.slice(path.lastIndexOf('/') + 1, -'.webp'.length), url]),
);
