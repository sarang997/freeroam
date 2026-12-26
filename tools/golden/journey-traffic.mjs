// Who is on the roads: at the start of a drive, and some seconds later. node tools/golden/journey-traffic.mjs
import { land, netcode, placeNamed, save, STILL, world } from './journey-common.mjs';

const net = new world.RoadNet(land);
const flag = (b) => (b ? 1 : 0);
const cars = (drive) => drive.flow.vehicles.filter((v) => v.here).map((v) => [v.index, v.road, v.dir, v.along, v.lane, v.out, v.haste, flag(v.broken), v.speed, v.stretch, v.mode, flag(v.passing), v.position.x + drive.roaming.origin.x, v.position.y, v.position.z + drive.roaming.origin.z, v.rotation.y, v.rotation.w]);
const groups = (drive) => drive.wayfarers.companies.map((c) => ({ name: c.name, key: c.key, at: [c.road, c.s, c.way, c.side, c.home, c.spread, c.aside, flag(c.walking), c.mood], who: c.members.map((w) => [w.kind, w.look, w.size, w.s, w.aside, w.yaw]) }));

const scenes = [];
for (const [name, hour, seed] of [['Karnal', 11, 100], ['Shimla', 9, 100], ['Kullu', 11, 7], ['Marhi', 13, 100], ['Karnal', 2, 100]]) {
  const { road, sample } = placeNamed(name);
  const line = land.roads[road];
  // Beside the road, so that nobody has to go round the truck.
  const out = line.level[sample] + 2.5;
  const pad = { x: line.x[sample] + line.hz[sample] * out, z: line.z[sample] - line.hx[sample] * out, yaw: Math.atan2(line.hx[sample], line.hz[sample]) };
  const drive = new netcode.JourneyDrive(land, pad, { hour, seed });
  const scene = { name, hour, seed, pad: [pad.x, pad.z, pad.yaw], bustle: drive.flow.bustle, grip: drive.flow.grip, cars: cars(drive), groups: groups(drive), later: [] };
  for (const ticks of [60, 540]) {
    for (let t = 0; t < ticks; t++) drive.step(() => STILL);
    scene.later.push({ cars: cars(drive), groups: groups(drive).map((g) => ({ name: g.name, at: g.at, who: g.who.map((w) => [w[3], w[4]]) })) });
  }
  scenes.push(scene);
  drive.dispose();
}
save('journey-traffic.json', scenes);
