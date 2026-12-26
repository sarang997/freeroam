// The valley, its highway and roadside, and the proving ground, as the original builds them.
import { every, random, sum, sumOfDoubles, world, write } from './truck-common.mjs';

const { getMap, heightAt, terrainChecksum, throughTunnel, wild } = world;

function ask(map, n, seed) {
  const next = random(seed);
  const out = [];
  for (let i = 0; i < n; i++) {
    const [x, z] = [(next() - 0.5) * map.size, (next() - 0.5) * map.size];
    const water = map.waterLevelAt(x, z);
    out.push([x, z, heightAt(map, x, z), map.surfaceAt(x, z), Number.isFinite(water) ? water : null]);
  }
  return out;
}

function propsOf(map) {
  const numbers = map.props.flatMap((p) => [p.position.x, p.position.y, p.position.z, p.radius ?? 0, p.yaw ?? 0, p.height ?? 0, p.half?.x ?? 0, p.half?.y ?? 0, p.half?.z ?? 0]);
  const count = (kind) => map.props.filter((p) => p.kind === kind).length;
  return {
    count: map.props.length, boxes: count('box'), logs: count('log'), trees: count('tree'), rocks: count('rock'),
    sum: sumOfDoubles(numbers), ids: sum([...map.props.map((p) => p.id).join(' ')].map((c) => c.charCodeAt(0))),
    some: every(map.props, Math.ceil(map.props.length / 60)).map((p) => [p.id, p.position.x, p.position.y, p.position.z]),
  };
}

const describe = (map) => ({
  checksum: terrainChecksum(map), heights: sum(map.heights), asked: ask(map, 400, 5), props: propsOf(map), version: map.version, seed: map.seed,
  checkpoints: map.checkpoints.map((c) => [c.name ?? null, c.x, c.z, c.radius, c.yaw]), barrels: map.barrels.map((b) => [b.id, b.position.x, b.position.y, b.position.z, b.mass]),
  spawns: map.spawns.map((s) => [s.x, s.z, s.yaw]),
});

const valley = getMap('valley');
const { highway, roadside, data } = valley;
const tunnel = [];
for (const end of highway.portals) {
  for (let dx = -20; dx <= 20; dx += 2) for (const vx of [-5, 5]) {
    const [x, z] = [highway.road.x[end] + dx, highway.road.z[end] + 1];
    const s = throughTunnel(highway, x, z, vx);
    tunnel.push([x, z, vx, s ? [s.x, s.y, s.z] : null]);
  }
}
write('world', 'truck-valley.json', {
  ...describe(valley),
  surfaces: sum(data.surfaces), trailDistance: sum(data.trailDistance), creek: [data.creek.z, data.creek.level, data.creek.half].map(sumOfDoubles),
  trails: [...valley.trails, highway.road].map((t) => ({ name: t.name, count: t.count, length: t.length, x: sumOfDoubles(t.x), y: sumOfDoubles(t.y), z: sumOfDoubles(t.z), half: sumOfDoubles(t.half), some: every(t.y, 100) })),
  highway: { lane: highway.lane, portals: highway.portals, bridge: highway.bridge, crossing: highway.crossing },
  roadside: { count: roadside.length, sum: sumOfDoubles(roadside.flatMap((p) => [p.x, p.y, p.z, p.fx, p.fz, p.tint])), models: roadside.map((p) => p.model).join(' ') },
  tunnel, wild: Array.from({ length: 60 }, (_, i) => [i * 53 - 1600, 1500 - i * 47]).map(([x, z]) => [x, z, wild(x, z)]),
});
write('world', 'truck-proving.json', { ...describe(getMap('proving-ground')), some: every(getMap('proving-ground').heights, 97) });
