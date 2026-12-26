// Surveys of every sort of place at every grain, and the plain look-ups that they are made of.
import { land, some, spots, sum, write, world } from './land-common.mjs';

const l = land();
const places = spots();
const open = world.tunnelsOf(l.roads);
const fields = ['height', 'slope', 'gap', 'aside', 'along', 'road', 'shore', 'bank', 'terraced', 'water'];
const seen = {};
const cases = [];
for (const [name, [x, z]] of Object.entries(places)) {
  // Fine ones for physics, then those of drawn tiles, which reach a little past their edges.
  for (const [step, side, grain, tunnels] of [[1, 65, 1, false], [1, 34, 1, true], [2, 35, 2, false], [4, 35, 4, false], [8, 35, 8, false], [16, 35, 16, false], [32, 35, 32, false], [128, 35, 128, false]]) {
    const s = l.survey(x - (step > 1 ? step : 0), z - (step > 1 ? step : 0), step, side, grain, tunnels ? open : []);
    if (step === 1) for (const [what, yes] of Object.entries({ road: s.gap.some((v) => v < 0), river: s.shore.some((v) => v < 0), terraces: s.terraced.some((v) => v > 0.5), water: s.water.some((v) => v > 0), steep: s.slope.some((v) => v > 1.2) })) if (yes) (seen[what] ??= []).push(name);
    cases.push({ name, x: s.x0, z: s.z0, step, side, grain, open: tunnels, sums: Object.fromEntries(fields.map((f) => [f, sum(s[f])])), height: some(s.height, 24) });
  }
}
console.log(seen);

const luck = (k, salt) => world.hash2(k, salt, 99);
const looks = [];
const { x0, z0, x1, z1 } = l.bounds;
for (let k = 0; k < 400; k++) {
  // Half of them near a road, where the fine grid is.
  const r = l.roads[Math.floor(luck(k, 1) * l.roads.length)];
  const i = Math.floor(luck(k, 2) * r.count);
  const [x, z] = k % 2 ? [r.x[i] + luck(k, 3) * 200 - 100, r.z[i] + luck(k, 4) * 200 - 100] : [x0 - 300 + luck(k, 3) * (x1 - x0 + 600), z0 - 300 + luck(k, 4) * (z1 - z0 + 600)];
  const y = l.smoothAt(x, z);
  const lake = l.lakeAt(x, z);
  looks.push([x, z, y, l.coverAt(x, z), l.raggedCover(x, z), l.settled(x, z), l.useAt(x, z, y, luck(k, 5)), luck(k, 5), l.roadGap(x, z, 40), l.riverGap(x, z, 14), lake > -1e6 ? lake : null, k % 8 ? null : l.heightAt(x, z, [])]);
}
write('land-survey.json', { cases, looks });
