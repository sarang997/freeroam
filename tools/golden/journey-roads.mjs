// Golden values for junctions, the curves through them, and the shapes of rocks. node tools/golden/journey-roads.mjs
import { land, placeNamed, roadOf, save, sim, STILL, world, netcode } from './journey-common.mjs';

const net = new world.RoadNet(land);
const crossings = new sim.Crossings(net);
const ways = [];
const curves = [];
const spot = () => ({ x: 0, y: 0, z: 0, hx: 0, hz: 1, bank: 0 });
net.stretches.forEach((s, k) => {
  for (const way of [1, -1]) {
    const list = crossings.from(k, way);
    ways.push(list.map((c) => [c.stretch, c.way, c.through ? 1 : 0, c.leave, c.join, c.angle, c.yields ? 1 : 0]));
    for (const c of list) {
      if (c.through || curves.length >= 60) continue;
      const [a, b] = [net.spot(s.road, c.leave, way * 1.5, spot()), net.spot(net.stretches[c.stretch].road, c.join, c.way * 1.5, spot())];
      const curve = new sim.Curve(a, way, b, c.way);
      const row = [k, way, c.stretch, c.way, curve.long];
      for (const f of [0, 0.13, 0.5, 0.77, 1]) { const p = { x: 0, y: 0, z: 0 }; curve.spot(curve.long * f, p); row.push(p.x, p.y, p.z); }
      curves.push(row);
    }
  }
});
const at = [];
for (let k = 0; k < 120; k++) {
  const road = Math.floor(world.hash2(k, 1, 9) * land.roads.length);
  const s = world.hash2(k, 2, 9) * (land.roads[road].count - 1) * world.ROAD_STEP;
  at.push([road, s, crossings.stretchAt(road, s)]);
}
const reach = [];
for (let k = 0; k < 14; k++) for (let i = 0; i < 6; i++) {
  const [y, a] = [world.hash2(k, i, 11) * 2 - 1, world.hash2(k, i, 12) * 6.283];
  const r = Math.sqrt(1 - y * y);
  reach.push([k, Math.sin(a) * r, y, Math.cos(a) * r, sim.rockReach(k, Math.sin(a) * r, y, Math.cos(a) * r)]);
}

// Which cuttings something can fall from, and what comes down at one of them.
const falls = [];
const slides = [];
for (const [id, sample] of [['kinnaur', 6000], ['shimla', 9337]]) {
  const road = roadOf(id);
  const line = land.roads[road];
  const drive = new netcode.JourneyDrive(land, { x: line.x[sample], z: line.z[sample], yaw: 0 }, { hour: 11, seed: 7 });
  drive.travel(drive.net.pad(road, sample, 1));
  drive.flow.bustle = 0;
  for (const v of drive.flow.vehicles) v.here = false;
  for (let i = sample - 60; i < sample + 60; i++) falls.push([road, sample, i, drive.rockfall.steepness(road, line, i)]);
  for (let t = 0; t < 30; t++) drive.step(() => STILL);
  const p = drive.truck.body.translation();
  const v = { x: line.hx[sample] * 5, z: line.hz[sample] * 5 };
  const begun = drive.rockfall.begin(p, v);
  const { slide, rocks } = drive.rockfall;
  slides.push({ road, sample, begun, p: [p.x, p.y, p.z], v: [v.x, v.z], slide: [slide.road, slide.sample, slide.side, slide.x, slide.y, slide.z, slide.dx, slide.dz, slide.strength], delays: rocks.map((r) => r.delay), stays: rocks.map((r) => (r.stays ? 1 : 0)) });
}

// The window as physics sees it.
const windows = [];
for (const name of ['Karnal', 'Kullu', 'Marhi']) {
  const { road, sample } = placeNamed(name);
  const pad = net.pad(road, sample, 1);
  const roaming = new sim.Roaming(land, pad);
  const world3 = new sim.SimWorld(roaming.map);
  roaming.attach(world3);
  let colliders = 0;
  world3.physics.forEachCollider(() => colliders++);
  const looks = [];
  for (let k = 0; k < 150; k++) {
    const [x, z] = [(world.hash2(k, 1, 13) - 0.5) * 400, (world.hash2(k, 2, 13) - 0.5) * 400];
    looks.push([x, z, world.heightAt(roaming.map, x, z), roaming.map.surfaceAt(x, z), Math.max(-1e6, roaming.map.waterLevelAt(x, z))]);
  }
  windows.push({ name, pad: [pad.x, pad.z, pad.yaw], origin: [roaming.origin.x, roaming.origin.z], colliders, looks });
}
save('journey-roads.json', { ways, curves, at, reach, falls, slides, windows });
