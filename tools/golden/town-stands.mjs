// Writes what the original puts on some patches of land: houses, poles, models, sites, roadworks, lamps, wires and signs.
// Run: node tools/golden/town-stands.mjs
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';
import { gunzipSync } from 'node:zlib';

const ORIGINAL = '/Users/sarang/4x4 multiplayer/';
const { decodeWorld, Land, homesOn, streetOn, roadworks, signBook, TILE } = await import(`${ORIGINAL}packages/world/src/index.ts`);
const { makeStand, PATCH, PROP_STRIDE, LIGHT_STRIDE, PROP_NAMES } = await import(`${ORIGINAL}apps/client/src/journey/stand-maker.ts`);

const land = new Land(decodeWorld(new Uint8Array(gunzipSync(readFileSync(`${ORIGINAL}apps/client/public/worlds/himachal.world`)))));
const round = (v, k = 1000) => Math.round(v * k) / k;
const sum = (list, f) => round(list.reduce((n, v) => n + f(v), 0));
const place = (name) => land.data.places.find((p) => p.name.startsWith(name));
const spots = ['Manali', 'Shimla', 'Kaza', 'Kullu', 'Karnal'].map((name) => [name, place(name).x, place(name).z]);
// A piece of the road over Rohtang where nobody lives.
const rohtang = place('Rohtang La');
spots.push(['Rohtang La', rohtang.x, rohtang.z]);
// A tunnel, a long bridge and the metro of Delhi.
const atal = land.data.roads.findIndex((r) => r.id === 'atal');
const r = land.roads[atal];
const mouth = r.built.findIndex((b) => b === 2);
spots.push(['Atal Tunnel', r.x[mouth], r.z[mouth]]);
const trunk = land.roads[0];
spots.push(['Metro', trunk.x[400], trunk.z[400]]);
const bridge = trunk.built.findIndex((b, i) => b === 1 && trunk.built[i + 6] === 1);
spots.push(['Bridge', trunk.x[bridge], trunk.z[bridge]]);

const out = { patches: [] };
for (const [name, x, z] of spots) {
  for (const reach of ['near', 'far']) {
    const { size } = PATCH[reach];
    const [cx, cz] = [Math.floor(x / size), Math.floor(z / size)];
    const around = reach === 'near' ? [[0, 0], [-1, 0], [0, 1], [1, -1]] : [[0, 0], [-1, 0]];
    for (const [i, j] of around) {
      const [px, pz] = [cx + i, cz + j];
      const [x0, z0] = [px * size, pz * size];
      const all = homesOn(land, x0 - 16, z0 - 16, size + 32, []);
      const homes = all.filter((h) => h.x >= x0 && h.x < x0 + size && h.z >= z0 && h.z < z0 + size);
      const street = streetOn(land, x0, z0, size, all);
      const items = [];
      for (let tz = z0 / TILE; tz < (z0 + size) / TILE; tz++) for (let tx = x0 / TILE; tx < (x0 + size) / TILE; tx++) roadworks(land, tx, tz, items);
      const started = performance.now();
      const stand = makeStand(land, reach, px, pz, { least: 900, most: 1700 });
      const spent = performance.now() - started;
      const styles = [0, 1, 2, 3, 4, 5].map((s) => homes.filter((h) => h.style === s).length);
      const kinds = {};
      for (const i of items) kinds[i.kind] = (kinds[i.kind] ?? 0) + 1;
      const posts = {};
      for (const p of street.posts) posts[p.kind] = (posts[p.kind] ?? 0) + 1;
      const props = [];
      for (let k = 0; k < stand.props.length; k += PROP_STRIDE) props.push([PROP_NAMES[stand.props[k + 5]], round(stand.props[k]), round(stand.props[k + 1]), round(stand.props[k + 2]), stand.props[k + 6]]);
      const lights = [];
      for (let k = 0; k < stand.lights.length; k += LIGHT_STRIDE) lights.push([...stand.lights.subarray(k, k + LIGHT_STRIDE)].map((v) => round(v)));
      const signs = stand.signs.map((s) => [s.key, round(s.x - x0), round(s.y), round(s.z - z0), s.struts.length]);
      out.patches.push({
        name, reach, px, pz,
        homes: { count: homes.length, styles, shops: homes.filter((h) => h.shop).length, floors: sum(homes, (h) => h.floors), x: sum(homes, (h) => h.x - x0), y: sum(homes, (h) => h.y), z: sum(homes, (h) => h.z - z0), wide: sum(homes, (h) => h.wide), foot: sum(homes, (h) => h.foot) },
        posts, items: kinds, sites: street.sites.map((s) => [s.kind, round(s.x - x0), round(s.y), round(s.z - z0)]),
        deck: stand.deck ? stand.deck.position.length / 3 : 0,
        props: { count: props.length, first: props.slice(0, 6), x: sum(props, (p) => p[1]), z: sum(props, (p) => p[2]) },
        wires: { count: stand.wires.length / 6, sum: sum([...stand.wires], (v) => v) },
        lights: { count: lights.length, first: lights.slice(0, 4), sum: sum(lights, (l) => l[0] + l[2] + l[3] + l[4]) },
        signs: signs.slice(0, 8), signCount: signs.length,
      });
      console.log(`${name} ${reach} ${px},${pz}: ${homes.length} houses, ${stand.built ? stand.built.index.length / 3 : 0} triangles, ${stand.built ? stand.built.position.length / 3 : 0} corners, ${props.length} props, ${lights.length} lamps, ${signs.length} signs, ${spent.toFixed(1)} ms`);
    }
  }
}
mkdirSync(new URL('../../crates/scenery/tests/golden/', import.meta.url), { recursive: true });
writeFileSync(new URL('../../crates/scenery/tests/golden/town-stands.json', import.meta.url), JSON.stringify(out));
