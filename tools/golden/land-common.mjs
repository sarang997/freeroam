// Shared by the land-*.mjs scripts: the original's world, and small helpers. Reads the original, writes only here.
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';

const here = dirname(fileURLToPath(import.meta.url));
export const root = join(here, '..', '..');
export const world = await import(join(homedir(), '4x4 multiplayer/packages/world/src/index.ts'));

let made = null;
export const land = () => (made ??= new world.Land(world.decodeWorld(gunzipSync(readFileSync(join(root, 'assets/himachal.world'))))));

/** FNV-1a over 32-bit words: the bits of floats, or whole numbers. */
export function sum(values) {
  const words = values instanceof Float32Array ? new Uint32Array(values.buffer, values.byteOffset, values.length) : values;
  let h = 0x811c9dc5;
  for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words[i], 0x01000193);
  return h >>> 0;
}
export const sumOfDoubles = (values) => {
  const bits = new Uint32Array(Float64Array.from(values).buffer);
  return sum(bits);
};

/** About `n` samples spread over a list, as [index, value]. JSON has no Infinity. */
export function some(values, n) {
  const step = Math.max(1, Math.floor(values.length / n));
  const out = [];
  for (let k = Math.floor(step / 2); k < values.length; k += step) out.push(Number.isFinite(values[k]) ? values[k] : null);
  return { step, first: Math.floor(step / 2), values: out };
}

export function write(name, data) {
  const path = join(root, 'crates/world/tests/golden', name);
  mkdirSync(dirname(path), { recursive: true });
  const text = JSON.stringify(data);
  writeFileSync(path, text);
  console.log(name, `${(text.length / 1024).toFixed(1)} kB`);
}

/** Places that between them hold one of everything. */
export function spots() {
  const l = land();
  const at = (road, i, back = 32) => [Math.floor(l.roads[road].x[i]) - back, Math.floor(l.roads[road].z[i]) - back];
  const first = (road, want, from = 1) => { const r = l.roads[road]; for (let i = from; i < r.count; i++) if (r.built[i] === want && r.built[i - 1] === 0) return i; return -1; };
  const place = (name) => l.data.places.find((p) => p.name === name);
  const by = (name, dx, dz) => { const p = place(name); return [Math.round(p.x) + dx, Math.round(p.z) + dz]; };
  const tunnels = world.tunnelsOf(l.roads);
  const river = l.data.rivers.map((r, n) => ({ n, w: r.half[Math.floor(r.half.length / 2)] })).sort((a, b) => b.w - a.w)[0].n;
  const mid = Math.floor(l.data.rivers[river].x.length / 2);
  const lakeAt = (k) => [l.data.x0 + l.data.lakes[k].rows[1] * 16 - 24, l.data.z0 + l.data.lakes[k].rows[0] * 16 - 24];
  // The steepest ground, the most terraced and the largest crossing are looked for on a coarse net.
  let [cliff, steepest] = [[0, 0], 0];
  let [terraces, most] = [[0, 0], 0];
  for (const p of l.data.places) {
    for (let k = 0; k < 6; k++) {
      const [x, z] = [Math.round(p.x) + Math.round(Math.sin(k * 1.047) * 260), Math.round(p.z) + Math.round(Math.cos(k * 1.047) * 260)];
      const s = l.survey(x, z, 8, 9, 1);
      const [a, b] = [s.slope.reduce((u, v) => u + v, 0), s.terraced.reduce((u, v) => u + v, 0)];
      if (a > steepest) [steepest, cliff] = [a, [x, z]];
      if (b > most) [most, terraces] = [b, [x, z]];
    }
  }
  const join_ = l.roads.findIndex((r, n) => n > 2 && r.start);
  const j = l.roads[join_].start;
  return {
    plains: [-2900, 23000], expressway: at(0, 3000), city: by('Chandigarh', -30, -40), hill: at(2, 5000), rough: at(l.roads.findIndex((r) => r.kind[200] === 4), 200), track: at(l.roads.findIndex((r) => r.kind[200] === 5), 200),
    bridge: at(0, first(0, 1)), hillBridge: at(2, first(2, 1)), mouth: at(tunnels[0].road, tunnels[0].from), longTunnel: at(tunnels.at(-1).road, tunnels.at(-1).to), junction: at(j[0], j[1]),
    river: [Math.round(l.data.rivers[river].x[mid]) - 32, Math.round(l.data.rivers[river].z[mid]) - 32], lake: lakeAt(38), smallLake: lakeAt(0), town: by('Manali', -20, -50), desert: by('Kaza', 10, -30), pass: by('Rohtang La', -32, -32), terraces, cliff, edge: [-17428, -30550], corner: [l.bounds.x1 - 40, l.bounds.z1 - 40],
  };
}
