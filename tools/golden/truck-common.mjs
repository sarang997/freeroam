// Shared by the truck-*.mjs scripts. Reads the original game, writes only into this repository.
import { mkdirSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

export const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const original = join(homedir(), '4x4 multiplayer');
export const world = await import(join(original, 'packages/world/src/index.ts'));
export const sim = await import(join(original, 'packages/sim/src/index.ts'));
await sim.initPhysics();

/** FNV-1a over the bits of 32-bit floats or whole numbers. */
export function sum(values) {
  const words = values instanceof Float32Array ? new Uint32Array(values.buffer, values.byteOffset, values.length) : values;
  let h = 0x811c9dc5;
  for (let i = 0; i < words.length; i++) h = Math.imul(h ^ words[i], 0x01000193);
  return h >>> 0;
}
/** The same over the bits of 64-bit floats. */
export const sumOfDoubles = (values) => sum(new Uint32Array(Float64Array.from(values).buffer));

/** Every n-th entry. */
export const every = (values, n) => Array.from(values).filter((_, i) => i % n === 0);

/** Repeats exactly. */
export function random(seed) {
  let a = seed | 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** JSON has no Infinity, so it becomes null. */
export function write(crate, name, data) {
  const path = join(root, 'crates', crate, 'tests/golden', name);
  mkdirSync(dirname(path), { recursive: true });
  const text = JSON.stringify(data);
  writeFileSync(path, text);
  console.log(`${crate}/${name}: ${(text.length / 1024).toFixed(1)} kB`);
}
