// Golden values for the sky, the state of the roads and what tyres feel. node tools/golden/journey-weather.mjs
import { land, save, sim, world } from './journey-common.mjs';

const { x0, z0, x1, z1 } = land.bounds;
const h = world.hash2;
const list = (w) => [w.cloud, w.rain, w.snow, w.haze, w.fog, w.dust, w.wind, w.thunder, w.warmth, w.deck, w.veil];

const forecast = [];
for (let k = 0; k < 160; k++) {
  const p = [k * 37 % 971, x0 + (x1 - x0) * h(k, 2, 5), 40 + h(k, 4, 5) * 960, z0 + (z1 - z0) * h(k, 3, 5), h(k, 5, 5) * 400 - 20];
  forecast.push([p, list(sim.forecast(...p, sim.fairWeather()))]);
}

const patches = [];
for (let k = 0; k < 40; k++) {
  const [x, z] = [(h(k, 6, 5) - 0.5) * 40000, (h(k, 7, 5) - 0.5) * 40000];
  patches.push([x, z, sim.patches(x, z), sim.patchEdge(h(k, 8, 5))]);
}

// Roads through a day of showers, held weather, and what every surface becomes.
const roads = [];
const cases = [
  [100, 8, 1200, 180, -9000, null], [7, 14, -4000, 60, 9000, null], [4242, 17, 3000, 520, -20500, null],
  [100, 12, 500, 150, -12000, { rain: 0.8, snow: 0, cloud: 1 }], [100, 2, 1500, 780, -21000, { rain: 0, snow: 0.9, warmth: -4 }], [100, 13, 1500, 740, -21000, { warmth: 3, rain: 0 }], [100, 3, 1500, 740, -21000, { warmth: -5, snow: 0, rain: 0 }],
];
for (const [seed, hour, x, y, z, held] of cases) {
  const w = new sim.JourneyWeather(seed, hour);
  w.held = held;
  w.altitude = y * world.REAL_HEIGHT;
  const rows = [];
  for (let i = 1; i <= 1200; i++) {
    w.advance(0.1, x + i * 2, y, z - i);
    if (i === 1 || i % 200 === 0) rows.push([w.hours, w.wet, w.fresh, w.freeze, w.melt, w.ice, w.grip, w.hour]);
  }
  const felt = [];
  for (let s = 0; s < 14; s++) for (let k = 0; k < 24; k++) felt.push(w.feel(s, x + h(k, 1, 6) * 900, z + h(k, 2, 6) * 900, y + (h(k, 3, 6) - 0.5) * 80));
  w.sheltered = true;
  roads.push({ start: [seed, hour, x, y, z], held, rows, felt, sheltered: w.feel(7, x, z, y) });
}
save('journey-weather.json', { forecast, patches, roads, seeds: Array.from({ length: 20 }, (_, n) => sim.seedOf(n)) });
