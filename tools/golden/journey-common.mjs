// Shared by the journey golden scripts. Reads the original game, writes only into this repository.
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { gunzipSync } from 'node:zlib';

export const ORIGINAL = '/Users/sarang/4x4 multiplayer';
const from = (path) => import(`file://${encodeURI(ORIGINAL)}/${path}`);
export const world = await from('packages/world/src/index.ts');
export const sim = await from('packages/sim/src/index.ts');
export const netcode = await from('packages/netcode/src/index.ts');
await sim.initPhysics();
export const land = new world.Land(world.decodeWorld(new Uint8Array(gunzipSync(readFileSync(`${ORIGINAL}/apps/client/public/worlds/himachal.world`)))));
export const roadOf = (id) => land.data.roads.findIndex((r) => r.id === id);
export const placeNamed = (name) => land.data.places.find((p) => p.name === name);
export const STILL = { throttle: 0, brake: 0, steer: 0, handbrake: true, lowRange: false, recover: false };

/** Numbers with as many digits as a comparison to 1e-9 needs. */
const round = (key, v) => (typeof v === 'number' && !Number.isInteger(v) ? Number(v.toPrecision(12)) : v === Infinity ? 1e300 : v);
export function save(name, data) {
  const path = fileURLToPath(new URL(`../../crates/sim/tests/golden/${name}`, import.meta.url));
  const text = JSON.stringify(data, round);
  writeFileSync(path, text);
  console.log(`${name}: ${(text.length / 1024).toFixed(1)} KB`);
}
