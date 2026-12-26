// How robots, traffic and steps fare in the original, to compare with `cargo test -p sim --release --test journey_long -- --ignored --nocapture`.
// Prints only. node tools/golden/journey-figures.mjs [seconds]
import { land, netcode, placeNamed, roadOf, sim, world } from './journey-common.mjs';

const seconds = Number(process.argv[2] ?? 240);
const net = new world.RoadNet(land);
const way = (l) => Math.sign(l.to - l.from);
const q = (list, f) => [...list].sort((a, b) => a - b)[Math.floor(list.length * f)];

function touching(a, b) {
  const [dx, dz] = [b.self.x - a.self.x, b.self.z - a.self.z];
  if (Math.abs(dx) > 14 || Math.abs(dz) > 14 || Math.abs(a.self.y - b.self.y) > 3) return false;
  const facing = ({ rotation: r }) => ({ x: 2 * (r.x * r.z + r.w * r.y), z: 1 - 2 * (r.x * r.x + r.y * r.y) });
  const [f, g] = [facing(a), facing(b)];
  for (const n of [f, g, { x: f.z, z: -f.x }, { x: g.z, z: -g.x }]) {
    const reach = (h, v) => Math.abs(h.x * n.x + h.z * n.z) * (v.kind.length / 2 - 0.15) + Math.abs(h.z * n.x - h.x * n.z) * (v.kind.width / 2 - 0.08);
    if (Math.abs(dx * n.x + dz * n.z) > reach(f, a) + reach(g, b)) return false;
  }
  return true;
}

function go(name, legs, traffic, trust = 1) {
  const drive = new netcode.JourneyDrive(land, net.pad(legs[0].road, legs[0].from, way(legs[0])), { hour: 11 });
  if (!traffic) {
    Object.defineProperty(drive.flow, 'bustle', { get: () => 0, set: () => undefined });
    for (const v of drive.flow.vehicles) drive.flow.retire(v);
  }
  const robot = new sim.RoadRobot(drive.net, drive.roaming, legs);
  robot.trust = trust;
  if (traffic) robot.traffic = drive.flow;
  let [astray, worst, low, tipped, before, here, looks, jams, ticks] = [0, 0, 1, 0, 0, 0, 0, 0, 0];
  const cost = [];
  const pairs = new Set();
  const still = new Map();
  for (let t = 0; t < seconds * 60 && !robot.finished; t++) {
    const t0 = performance.now();
    drive.step((truck) => ({ ...robot.drive(truck), recover: false }));
    cost.push(performance.now() - t0);
    ticks++;
    const speed = drive.truck.forwardSpeed;
    if (t > 60) { worst = Math.max(worst, Math.abs(speed - before)); astray = Math.max(astray, robot.astray); }
    before = speed;
    low = Math.min(low, drive.truck.uprightness);
    if (drive.truck.uprightness < 0.5) tipped++;
    if (t % 6 !== 0) continue;
    const on = drive.flow.vehicles.filter((v) => v.here && v.mode === sim.Mode.Lane);
    looks++;
    here += on.length;
    for (const v of on) {
      const since = v.speed < 0.3 && !v.broken && !v.halt ? (still.get(v) ?? 0) + 0.1 : 0;
      still.set(v, since);
      if (since > 40 && since < 40.15) jams++;
    }
    for (let i = 0; i < on.length; i++) for (let j = i + 1; j < on.length; j++) if (touching(on[i], on[j])) pairs.add(`${on[i].index}-${on[j].index}`);
  }
  console.log(`${name.padEnd(22)} ${traffic ? 'traffic' : 'empty  '} ${(ticks / 60).toFixed(0).padStart(4)} s ${(robot.travelled / 1000).toFixed(2)} km, stuck ${robot.stuck}, tipped ${tipped}, upright > ${low.toFixed(2)}, astray < ${astray.toFixed(2)} m, jolt < ${worst.toFixed(2)} m/s, vehicles ${(here / looks).toFixed(1)}, overlaps ${pairs.size}, jams ${jams}, step ${q(cost, 0.5).toFixed(3)} / p95 ${q(cost, 0.95).toFixed(3)} / most ${q(cost, 0.9999).toFixed(1)} ms`);
  drive.dispose();
}

const between = (a, b) => net.route(placeNamed(a), placeNamed(b));
for (const traffic of [false, true]) {
  go('Kullu to Manali', between('Kullu', 'Manali'), traffic);
  go('Manali to Rohtang La', between('Manali', 'Rohtang La'), traffic);
  go('Marhi to Rohtang La', between('Marhi', 'Rohtang La'), traffic);
  go('Shimla to Narkanda', between('Shimla', 'Narkanda'), traffic);
  go('Karnal to Ambala', between('Karnal', 'Ambala'), traffic);
  go('Bhuntar to Manali', between('Bhuntar', 'Manali'), traffic);
  const trail = roadOf('serolsar');
  go('Serolsar trail', [{ road: trail, from: 4, to: land.roads[trail].count - 6 }], traffic);
}
