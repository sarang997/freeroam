// Tyres, drivetrain, ground under a wheel, traffic, and how the original's truck drives, with its own Rapier.
import { random, sim, world, write } from './truck-common.mjs';

const { chooseGear, engineTorque, frictionCurve, GroundQuery, lockTorque, NEUTRAL_INPUT, overallRatio, RouteDriver, rotate, scriptedInput, SimWorld, stepEngine, stepTyre, TUNING, X, WHEEL_STRIDE, yawOf, highwayLap, followTrail, FIGURE_EIGHT, PROVING_LAP, Winch, wheelSteer } = sim;
const { getMap, headingAt, heightAt, PROVING_GROUND, SURFACES, Surface } = world;
const proving = getMap('proving-ground');
const valley = getMap('valley');
const next = random(11);
const between = (a, b) => a + (b - a) * next();

const tyre = [];
for (let i = 0; i < 160; i++) {
  const patch = { ux: 0, uy: 0, fx: 0, fy: 0, slip: 0, stiffness: 0 };
  const args = [i % 14, between(0, 12000), between(-8, 8), between(-6, 6), between(0, 25), 1 + Math.floor(next() * 60)];
  for (let k = 0; k < args[5]; k++) stepTyre(patch, SURFACES[args[0]], args[1], args[2], args[3], args[4], 1 / 360);
  tyre.push([...args, patch.ux, patch.uy, patch.fx, patch.fy, patch.slip, patch.stiffness]);
}
const engine = [];
for (let i = 0; i < 160; i++) {
  const args = [between(40, 500), between(-20, 90), i % 4 === 0 ? 0 : next(), overallRatio(1 + (i % 6), i % 7 === 0 ? -1 : 1, i % 3 === 0), [0, 0.35, 1][i % 3], i % 2 === 0];
  const out = { wheelTorque: 0, slope: 0, engineSpeed: 0 };
  stepEngine(out, ...args, 1 / 360);
  engine.push([...args, out.wheelTorque, out.slope, out.engineSpeed]);
}
const gears = [];
for (let i = 0; i < 300; i++) {
  const args = [1 + (i % 6), between(0, 500), i % 4 === 0 ? 0 : next(), i % 3 === 0, i % 11 === 0];
  gears.push([...args, chooseGear(...args)]);
}

// Rays from beside, above and below the ground, on a bare map.
const rays = [];
{
  const bare = new SimWorld({ ...proving, props: [], barrels: [] });
  const body = bare.addTruck('t').body;
  const query = new GroundQuery(proving, bare.physics);
  const hit = { distance: 0, nx: 0, ny: 1, nz: 0, collider: null };
  for (let i = 0; i < 400; i++) {
    const [x, z] = [between(-150, 150), between(-150, 150)];
    const [turn, tilt] = [next() * Math.PI * 2, next() * 1.36];
    const d = [Math.sin(tilt) * Math.cos(turn), -Math.cos(tilt), Math.sin(tilt) * Math.sin(turn)];
    const y = heightAt(proving, x, z) + between(-0.6, 1.6);
    query.cast(hit, x, y, z, ...d, 1.2, false, body);
    rays.push([x, y, z, ...d, Number.isFinite(hit.distance) ? hit.distance : null, hit.nx, hit.ny, hit.nz]);
  }
  bare.dispose();
}

// Traffic that meets nobody uses no physics, so its state must match to the last bit.
const traffic = [];
{
  const w = new SimWorld(valley);
  for (const ticks of [0, 1, 599, 3000]) {
    for (let i = 0; i < ticks; i++) w.step(new Map());
    traffic.push(Array.from(w.traffic.capture()));
  }
  w.dispose();
}

function rig(spawn = proving.spawns[1], settle = 1.5, on = proving) {
  const w = new SimWorld(on);
  const truck = w.addTruck('t', spawn);
  const step = (input = {}) => w.step(new Map([['t', { ...NEUTRAL_INPUT, ...input }]]));
  const run = (seconds, input, each) => { for (let i = 0; i < Math.round(seconds * 60); i++) { step(input); each?.(i); } };
  const until = (done, seconds, input) => { let i = 0; while (!done() && i < seconds * 60) { step(input); i++; } return i / 60; };
  const follow = (route, seconds) => { const d = new RouteDriver(route); let i = 0; while (!d.finished && i < seconds * 60) { step(d.drive(truck)); i++; } return i / 60; };
  run(settle);
  return { w, truck, run, until, follow, at: () => ({ ...truck.body.translation() }) };
}
function launch(truck, speed) {
  const s = truck.captureState();
  const f = rotate({ x: s[3], y: s[4], z: s[5], w: s[6] }, { x: 0, y: 0, z: 1 });
  [s[7], s[8], s[9]] = [f.x * speed, f.y * speed, f.z * speed];
  for (let i = 0; i < 4; i++) s[X.wheels + i * WHEEL_STRIDE + 2] = speed / TUNING.tyreRadius;
  truck.restoreState(s);
}
const pad = (trail, i, back = false) => { const h = headingAt(trail, i); return { x: trail.x[i], z: trail.z[i], yaw: Math.atan2(h.x, h.z) + (back ? Math.PI : 0) }; };

// One drive with a script, to be compared second by second.
const script = [];
{
  const { w, truck } = rig();
  for (let t = 0; t < 60 * 18; t++) {
    w.step(new Map([['t', scriptedInput(t)]]));
    if (t % 60 === 59) script.push(Array.from(truck.captureState().slice(0, 13)));
  }
  w.dispose();
}

const figures = {};
const measure = (name, unit, f) => { figures[name] = [f(), unit]; console.log(name, figures[name][0].toFixed(3), unit); };
measure('ride height', 'm', () => rig(undefined, 3).at().y);
measure('0 to 50 km/h', 's', () => { const r = rig({ x: 0, z: -118, yaw: 0 }); return r.until(() => r.truck.forwardSpeed * 3.6 > 50, 15, { throttle: 1 }); });
measure('0 to 80 km/h', 's', () => { const r = rig({ x: 0, z: -118, yaw: 0 }); return r.until(() => r.truck.forwardSpeed * 3.6 > 80, 15, { throttle: 1 }); });
measure('turning circle', 'm', () => {
  const r = rig({ x: 0, z: 0, yaw: 0 });
  let [low, high] = [Infinity, -Infinity];
  for (let i = 0; i < 14 * 60; i++) { r.run(1 / 60, { steer: 1, throttle: r.truck.forwardSpeed < 2 ? 0.3 : 0 }); if (i > 240) { low = Math.min(low, r.at().x); high = Math.max(high, r.at().x); } }
  return high - low;
});
for (const [name, c] of [['20 degree climb', PROVING_GROUND.climb20], ['30 degree climb', PROVING_GROUND.climb30]]) {
  measure(name, 's', () => { const r = rig({ x: c.x, z: c.startZ + 4, yaw: 0 }, 0); return r.until(() => r.at().z > c.topZ + 2, 30, { throttle: 1, lowRange: true }); });
}
measure('handbrake creep on 20 degrees over 5 s', 'm', () => {
  const c = PROVING_GROUND.climb20;
  const r = rig({ x: c.x, z: c.startZ + 12, yaw: 0 }, 0);
  r.run(1.5, { handbrake: true, brake: 1 });
  const z = r.at().z;
  r.run(5, { handbrake: true });
  return Math.abs(r.at().z - z);
});
for (const lowRange of [true, false]) {
  measure(`descent in ${lowRange ? 'low' : 'high'} range`, 'km/h', () => {
    const c = PROVING_GROUND.climb20;
    const r = rig({ x: c.x, z: c.topZ - 1, yaw: Math.PI }, 0.2);
    r.run(0.6, { throttle: 0.4, lowRange });
    r.run(2.6, { lowRange });
    return r.truck.forwardSpeed * 3.6;
  });
}
const stop = (speed, x, on = proving) => { const r = rig({ x, z: -40, yaw: 0 }, 1, on); launch(r.truck, speed); const z = r.at().z; r.until(() => r.truck.forwardSpeed < 0.3, 15, { brake: 1 }); return r.at().z - z; };
measure('36 km/h stop on gravel', 'm', () => stop(10, 0));
measure('36 km/h stop on mud', 'm', () => stop(10, 61));
measure('50 km/h stop on gravel', 'm', () => stop(14, 0, { ...proving, surfaceAt: () => Surface.Gravel }));
measure('50 km/h stop on tarmac', 'm', () => stop(14, 0, { ...proving, surfaceAt: () => Surface.Tarmac }));
measure('handbrake turn in 1.5 s', 'deg', () => {
  const r = rig({ x: 0, z: -110, yaw: 0 });
  launch(r.truck, 13);
  r.run(0.2, { throttle: 0.3 });
  const yaw = yawOf(r.truck.body.rotation());
  r.run(1.5, { steer: 1, handbrake: true });
  return ((yawOf(r.truck.body.rotation()) - yaw) * 180) / Math.PI;
});
measure('roll in a 60 km/h lane change', 'deg', () => {
  const r = rig({ x: 0, z: -115, yaw: 0 });
  launch(r.truck, 17);
  let up = 1;
  const watch = () => { up = Math.min(up, r.truck.uprightness); };
  r.run(0.7, { throttle: 0.3, steer: 1 }, watch);
  r.run(1.1, { throttle: 0.3, steer: -1 }, watch);
  r.run(2, { throttle: 0.3 }, watch);
  return (Math.acos(up) * 180) / Math.PI;
});
measure('speed after 4 s in the creek', 'km/h', () => { const r = rig({ x: PROVING_GROUND.creekX + 5 * Math.sin(-0.5), z: -15, yaw: 0 }, 1); r.run(4, { throttle: 1 }); return r.truck.forwardSpeed * 3.6; });
measure('figure eight', 's', () => rig({ x: 0, z: -40, yaw: 0 }).follow(FIGURE_EIGHT, 60));
measure('proving lap', 's', () => rig({ x: 0, z: -40, yaw: 0 }).follow([...PROVING_LAP, { x: 0, z: -32, speed: 8 }], 200));
for (const [name, k] of [['empty', 6], ['full', 7]]) {
  measure(`speed lost to an ${name} barrel`, 'km/h', () => { const b = proving.barrels[k].position; const r = rig({ x: b.x, z: b.z - 9, yaw: 0 }, 0.5); launch(r.truck, 8); r.run(1.3); return (8 - r.truck.forwardSpeed) * 3.6; });
}
const [main] = valley.trails;
measure('camp to lookout', 's', () => rig(valley.spawns[1], 1, valley).follow(followTrail(main, 11, { from: 20 }), 420));
measure('lookout to camp', 's', () => rig(pad(main, main.count - 30, true), 1, valley).follow(followTrail(main, 9, { from: main.count - 40, to: 40 }), 420));
for (const way of [1, -1]) {
  measure(`highway lap, ${way === 1 ? 'up' : 'down'}`, 's', () => {
    const { road, lane, portals } = valley.highway;
    const i = way === 1 ? portals[0] + 24 : portals[1] - 24;
    const h = headingAt(road, i);
    const w = new SimWorld(valley);
    w.traffic.vehicles.length = 0;
    const truck = w.addTruck('t', { x: road.x[i] + h.z * way * lane, z: road.z[i] - h.x * way * lane, yaw: Math.atan2(h.x * way, h.z * way) });
    const d = new RouteDriver(highwayLap(valley.highway, way, 13), true);
    let ticks = 0;
    while (d.laps < 1 && ticks < 60 * 260) { w.step(new Map([['t', d.drive(truck)]])); ticks++; }
    w.dispose();
    return ticks / 60;
  });
}
measure('tension while towing on the flat', 'N', () => {
  const r = rig({ x: 0, z: -40, yaw: 0 }, 0);
  const back = r.w.addTruck('back', { x: 0, z: -45 - 2 * TUNING.winch.anchorReach, yaw: 0 });
  for (let i = 0; i < 60; i++) r.w.step(new Map([['t', { ...NEUTRAL_INPUT, handbrake: true }], ['back', { ...NEUTRAL_INPUT, handbrake: true }]]));
  const hitch = r.w.hitch(r.truck, back);
  r.w.winch = new Winch(r.truck, back, hitch.ends, hitch.distance);
  let [total, n] = [0, 0];
  r.run(7, { throttle: 0 }, () => {});
  for (let i = 0; i < 420; i++) { r.w.step(new Map([['t', { ...NEUTRAL_INPUT, throttle: r.truck.forwardSpeed < 5 ? 0.6 : 0.15 }]])); if (i > 240) { total += r.w.winch.tension; n++; } }
  return total / n;
});

write('sim', 'truck-sim.json', {
  tyre, engine, gears, rays, traffic, script, figures,
  curve: Array.from({ length: 40 }, (_, i) => [i * 0.12, frictionCurve(i * 0.12, 0.8)]),
  torque: Array.from({ length: 50 }, (_, i) => [i * 100, engineTorque(i * 100)]),
  lock: [[3, 1], [-3, 4], [100, 0]].map(([a, b]) => [a, b, lockTorque(a, b, TUNING.transmission.centreLock)]),
  steer: [-0.5, -0.1, 0, 0.2, 0.62].flatMap((s) => [0, 1, 2].map((i) => [s, i, wheelSteer(s, i)])),
});
