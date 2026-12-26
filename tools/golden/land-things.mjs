// Everything that stands on the land: tiles for physics, sites, signs, the net of roads, and the noise beneath it all.
import { land, spots, sum, write, world as w } from './land-common.mjs';

const l = land();
const places = spots();
const round = (v) => (typeof v === 'number' ? (Number.isFinite(v) ? Math.round(v * 1e6) / 1e6 : null) : v);
const row = (o, keys) => keys.map((k) => round(o[k]));
const letters = (text) => sum([...Array(text.length).keys()].map((i) => text.charCodeAt(i)));
const luck = (k, salt) => w.hash2(k, salt, 98);

// Noise, climate, fields.
const noise = [];
for (let k = 0; k < 200; k++) {
  const [x, z] = [(luck(k, 1) - 0.5) * 60000, (luck(k, 2) - 0.5) * 60000];
  const f = w.fieldAt(x, z, { crop: 0, tint: 0, edge: 0, row: 0 });
  noise.push([x, z, w.hash2(Math.floor(x), Math.floor(z), k), w.valueNoise(x * 0.31, z * 0.31, k), w.drynessAt(x, z), w.snowiness(600, luck(k, 3) * 1.6, luck(k, 4), x, z), w.driftBeside(x, z, 780, k * 37), f.crop, f.tint, f.edge, f.row]);
}

// Roads as they are made ready.
const lines = ['median', 'paved', 'level', 'hx', 'hz', 'bend', 'bank', 'steep', 'fallLeft', 'fallRight', 'lay', 'drift'];
const roads = l.roads.map((r) => ({ id: r.id, count: r.count, sums: lines.map((k) => sum(r[k])), lays: r.lays.map((q) => [q.from, q.mid, q.to, q.side, q.wide, q.use, q.seed]) }));

// Tiles: those around the usual places, and some more in towns, whose streets are the fullest.
const open = w.tunnelsOf(l.roads);
const corners = Object.values(places).map(([x, z]) => [Math.floor((x + 32) / 64), Math.floor((z + 32) / 64), false]);
for (const name of ['Delhi', 'Kullu', 'Kasol', 'Shimla', 'Kaza', 'Ambala', 'Mandi', 'Keylong']) {
  const p = l.data.places.find((q) => q.name === name);
  corners.push([Math.floor(p.x / 64), Math.floor(p.z / 64), false], [Math.floor(p.x / 64) + 1, Math.floor(p.z / 64), false]);
}
corners.push([...corners[10].slice(0, 2), true], [...corners[11].slice(0, 2), true]);
const kinds = { highwayDhaba: w.sitesOf(l).all.find((s) => s.kind === 'highway-dhaba') };
for (const kind of ['stall', 'chorten', 'view', 'yard', 'fuel', 'toll', 'pagoda', 'kiln', 'dhaba', 'shrine', 'shelter']) kinds[kind] = w.sitesOf(l).all.find((s) => s.kind === kind);
for (const s of Object.values(kinds)) if (s) corners.push([Math.floor(s.x / 64), Math.floor(s.z / 64), false]);
// Tall bridges with piers, and hairpins with chevrons.
let [piers, bent] = [0, 0];
l.roads.forEach((r, n) => {
  if (n === 0) return;
  for (let i = 15; i + 15 < r.count; i += 15) {
    const tile = [Math.floor(r.x[i] / 64), Math.floor(r.z[i] / 64), false];
    if (piers < 3 && r.built[i] === 1 && r.built[i + 1] === 1 && r.y[i] - l.smoothAt(r.x[i], r.z[i]) > 6) piers++, corners.push(tile);
    if (bent < 4 && n % 5 === bent && Math.abs(r.bend[i]) > 0.05) bent++, corners.push(tile);
  }
});
const tiles = corners.map(([tx, tz, inside]) => {
  const t = w.makeGroundTile(l, tx, tz, inside ? open : []);
  const { plants, homes, items, street, boxes } = t.things;
  const rows = Array.from({ length: plants.length / 8 }, (_, k) => plants.subarray(k * 8, k * 8 + 8));
  return {
    tx, tz, open: inside, heights: sum(t.heights), surfaces: sum(t.surfaces), water: sum(t.water), plants: [rows.length, sum(plants)],
    homes: homes.map((h) => row(h, ['x', 'y', 'z', 'hx', 'hz', 'wide', 'deep', 'floors', 'foot', 'style', 'seed']).concat(h.shop ? 1 : 0)),
    items: items.map((i) => row(i, ['kind', 'x', 'y', 'z', 'hx', 'hz', 'climb', 'wide', 'tall', 'long', 'tint', 'road', 'sample'])),
    posts: street.posts.map((p) => row(p, ['kind', 'x', 'y', 'z', 'hx', 'hz', 'tall', 'toRoad', 'seed', 'road', 'sample']).concat(p.steel ? 1 : 0, p.lit ? 1 : 0, p.next ? round(p.next.x) : null)),
    models: street.models.map((m) => row(m, ['model', 'x', 'y', 'z', 'fx', 'fz', 'tint'])), sites: street.sites.length,
    boxes: [boxes.length, letters(boxes.map((b) => `${b.id}:${b.surface}`).join()), ...['x', 'y', 'z'].map((k) => round(boxes.reduce((a, b) => a + b.position[k], 0))), ...['x', 'y', 'z'].map((k) => round(boxes.reduce((a, b) => a + b.half[k], 0))), round(boxes.reduce((a, b) => a + b.pitch, 0)), round(boxes.reduce((a, b) => a + (b.facing?.x ?? 0) - 2 * (b.facing?.z ?? 0), 0))],
  };
});
// A coarser survey for drawing, as the client grows its stands.
const stands = [];
for (const name of ['hill', 'plains', 'town', 'desert']) {
  const [x0, z0] = places[name].map((v) => Math.floor(v / 256) * 256);
  const homes = w.homesOn(l, x0 - 16, z0 - 16, 256 + 32, []);
  const grown = [];
  w.plantsOn(l, l.survey(x0, z0, 8, 33, 8), x0, z0, 256, homes, grown);
  stands.push([x0, z0, homes.length, grown.length, sum(Float32Array.from(grown))]);
}

const sites = w.sitesOf(l).all.map((s) => row(s, ['kind', 'x', 'y', 'z', 'hx', 'hz', 'radius', 'foot', 'seed', 'road', 'sample', 'side']).map((v) => (typeof v === 'number' ? Math.round(v * 1e4) / 1e4 : v)));

const book = w.signBook(l);
const signs = l.roads.map((r, n) => {
  const all = book.on(n);
  const total = (f) => round(all.reduce((a, s) => a + f(s), 0));
  return [all.length, letters(all.map((s) => s.key).join('\n')), sum(all.flatMap((s) => [s.sample, s.way, s.solid ? 1 : 0, s.struts.length, s.number])), total((s) => s.x), total((s) => s.y), total((s) => s.z), total((s) => s.fx), total((s) => s.up), total((s) => s.wide * 3 + s.tall), total((s) => s.struts.flat().reduce((a, b) => a + b, 0))];
});
const few = book.on(9).slice(0, 12).map((s) => [s.look, s.tone, s.mark, s.key, s.sample, s.way, s.x, s.z]);
const inside = Object.values(places).map(([x, z]) => { const found = book.within(x - 200, z - 200, x + 264, z + 264); return [x, z, found.length, sum(found.flatMap((s) => [s.road, s.sample]))]; });
const bends = l.roads.map((r) => { const all = w.bendsOf(r); return [all.length, sum(all.flatMap((b) => [b.from, b.to, b.number, b.of]))]; });

const net = book.guide.net;
const arms = net.stretches.flatMap((s, n) => [1, -1].map((way) => w.armsAt(l, net, n, way).map((a) => [a.stretch, a.sample, a.way, a.arrow])));
const routes = [];
const near = [];
for (let k = 0; k < 60; k++) {
  const [a, b] = [l.data.places[Math.floor(luck(k, 11) * l.data.places.length)], l.data.places[Math.floor(luck(k, 12) * l.data.places.length)]];
  const legs = net.route(a, b);
  routes.push([a.road, a.sample, b.road, b.sample, legs && legs.map((g) => [g.road, g.from, g.to])]);
  const road = Math.floor(luck(k, 13) * l.roads.length);
  const [s, aside, way] = [luck(k, 14) * (l.roads[road].count + 4) * 4, luck(k, 15) * 20 - 10, k % 2 ? 1 : -1];
  const spot = net.spot(road, s, aside, {});
  const pad = net.pad(road, Math.floor(s / 4), way);
  const height = k % 3 ? null : spot.y;
  const on = net.nearest(spot.x + luck(k, 16) * 30, spot.z, 25, height);
  near.push({ road, s, aside, way, spot: ['x', 'y', 'z', 'hx', 'hz', 'bank'].map((q) => spot[q]), pad: [pad.x, pad.z, pad.yaw], from: [spot.x + luck(k, 16) * 30, spot.z, height], on: on && [on.road, on.s, on.aside, on.distance] });
}
write('land-things.json', { noise, roads, tiles, stands, sites });
write('land-net.json', { signs, few, inside, bends, arms, routes, near, stretches: net.stretches.map((s) => [s.road, s.from, s.to, s.a, s.b]), nodes: net.nodes, tunnels: open.map((o) => [o.road, o.from, o.to]) });
const count = {};
for (const t of tiles) { for (const i of [...t.items, ...t.posts, ...t.models]) count[i[0]] = (count[i[0]] ?? 0) + 1; count.homes = (count.homes ?? 0) + t.homes.length; count.plants = (count.plants ?? 0) + t.plants[0]; }
console.log(count);
