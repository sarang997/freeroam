// Tiles of land as the original makes them: a checksum of everything, and a few hundred samples to find faults with.
//     node tools/golden/ground-tiles.mjs
import { mkdirSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { join } from 'node:path';
import { land, root, sum } from './land-common.mjs';

const from = (path) => import(join(homedir(), '4x4 multiplayer/apps/client/src', path));
const { makeTile, sizeOf, TEXELS, GRID } = await from('journey/tile-maker.ts');
const { paint } = await from('journey/painter.ts');

const l = land();
/** Every `step`-th texel of a picture with `n` numbers each. */
const some = (values, n, step) => {
  const out = [];
  for (let k = 0; k * n < values.length; k += step) for (let c = 0; c < n; c++) out.push(values[k * n + c]);
  return out;
};
const place = (name) => l.data.places.find((p) => p.name.includes(name));

const tiles = [];
for (const [name, levels] of [['Karnal', [0, 6]], ['Shimla', [1, 5]], ['Aut', [0, 2]], ['Marhi', [0, 4]], ['Kunzum La', [1, 7]], ['Kaza', [0, 2, 3]]]) {
  for (const level of levels) {
    const { x, z } = place(name);
    const [tx, tz] = [Math.floor(x / sizeOf(level + 1)), Math.floor(z / sizeOf(level + 1))];
    const t = makeTile(l, level, tx, tz);
    tiles.push({
      name, level, tx, tz, low: t.low, high: t.high,
      heights: sum(t.heights), colour: sum(t.colour), shape: some(t.shape, 4, 331), someColour: some(t.colour, 4, 331), ground: some(t.ground, 4, 83), road: t.road && some(t.road, 4, 331),
    });
  }
}
// What grows, on the squares that wheels need.
const looks = [];
for (const name of ['Karnal', 'Shimla', 'Aut', 'Marhi', 'Kaza']) {
  const { x, z } = place(name);
  const [tx, tz] = [Math.floor(x / 64) + 1, Math.floor(z / 64)];
  const p = paint(l, l.survey(tx * 64 - 1, tz * 64 - 1, 1, 66, 1, []), 0, false, true);
  looks.push({ name, tx, tz, colour: sum(p.colour), ground: sum(p.ground), growth: sum(p.growth), someGrowth: some(p.growth, 1, 29) });
}
const path = join(root, 'crates/scenery/tests/golden/ground-tiles.json');
mkdirSync(join(path, '..'), { recursive: true });
const text = JSON.stringify({ texels: TEXELS, grid: GRID, tiles, looks });
writeFileSync(path, text);
console.log(`${(text.length / 1024).toFixed(1)} kB`);
