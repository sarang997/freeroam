//! The 4x4: a rigid body on four sprung hubs.

use crate::clock::STEP_SECONDS;
use crate::controls::{sanitize_input, ControlInput};
use crate::drivetrain::{available_torque, choose_gear, lock_torque, overall_ratio, step_engine};
use crate::ground::{group, groups, surface_of_collider, GroundHit, GroundQuery};
use crate::journey::weather::RoadFeel;
use crate::math::{approach, clamp, cross, dot, length, minus, multiply_quat, plus, rotate, sign, times, yaw_of, yaw_quat};
use crate::physics::{from_rotation, from_vector, to_point, to_rotation, to_vector, Physics};
use crate::state::{wheel_steer, x, TruckState, TRUCK_STATE_SIZE, WHEEL_STRIDE};
use crate::tuning::{CHASSIS_BOXES, STATIC_LENGTH, TUNING, WHEEL_GUARD, WHEEL_POSITIONS};
use crate::tyre::{step_tyre, TyrePatch};
use rapier3d::prelude::{ColliderBuilder, ColliderHandle, MassProperties, RigidBodyBuilder, RigidBodyHandle};
use std::f64::consts::PI;
use world::{lerp, GameMap, Quat, SpawnPad, Surface, SurfaceId, SurfaceProperties, Vec3, SURFACES};

#[derive(Clone, Copy, Debug)]
pub struct WheelState {
    pub contact: bool,
    pub surface: SurfaceId,
    /// Strut length, from `droop_length - travel` when bottomed to `droop_length` at full droop.
    pub suspension_length: f64,
    /// Vertical tyre force in newtons.
    pub load: f64,
    pub steer: f64,
    /// Accumulated roll angle for visuals.
    pub spin: f64,
    /// Combined slip, where 1 is peak grip and more is sliding.
    pub slip: f64,
    /// Speed of the tread across the ground in m/s.
    pub slide_speed: f64,
    /// Metres that the wheel has dug into soft ground.
    pub sink: f64,
    /// World position of the contact patch while in contact.
    pub point: Vec3,
}

/// Everything that a truck stands on.
#[derive(Clone, Copy)]
pub struct Footing<'a> {
    pub map: &'a GameMap,
    pub ground: &'a GroundQuery,
    /// What rain and snow have done to the ground, and where the middle of the map is in the world.
    pub feel: Option<RoadFeel>,
    pub origin: (f64, f64),
}

impl Footing<'_> {
    /// What a tyre feels at a place, on the ground or on a solid.
    pub fn surface_of(&self, physics: &Physics, collider: Option<ColliderHandle>, x: f64, z: f64) -> SurfaceId {
        if let Some(collider) = collider {
            return surface_of_collider(physics, collider);
        }
        let surface = self.map.surface_at(x, z);
        let Some(feel) = &self.feel else { return surface };
        let k = self.map.cell_at(x, z);
        let y = self.map.heights[k / self.map.cells * (self.map.cells + 1) + k % self.map.cells];
        feel.feel(surface, x + self.origin.0, z + self.origin.1, f64::from(y))
    }
}

/// How far a truck has come on a course.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub checkpoint: usize,
    pub laps: u32,
    /// Whether the whole route has been driven.
    pub done: bool,
}

const SUBSTEPS: usize = 6;
const H: f64 = STEP_SECONDS / SUBSTEPS as f64;
const G: f64 = 9.81;
const R: f64 = TUNING.tyre_radius;
const RPM: f64 = 60.0 / (2.0 * PI);
const MIN_LENGTH: f64 = TUNING.suspension.droop_length - TUNING.suspension.travel;

/// Probe positions along the tyre as shares of its radius, so that it rolls over edges instead of snapping up them, and
/// the cosine that goes with each.
const PROBES: [(f64, f64); 7] = [
    (-0.9, 0.435_889_894_354_067_35),
    (-0.6, 0.8),
    (-0.3, 0.953_939_201_416_945_6),
    (0.0, 1.0),
    (0.3, 0.953_939_201_416_945_6),
    (0.6, 0.8),
    (0.9, 0.435_889_894_354_067_35),
];
/// Probes within this distance of the deepest one share the load.
const PATCH_DEPTH: f64 = 0.03;
/// Rays start this far above the strut top, so ground above the hub is still found.
const PROBE_LIFT: f64 = 0.25;

#[derive(Clone, Copy, Debug)]
struct Corner {
    // World-space geometry, fixed for the tick.
    contact: bool,
    normal: Vec3,
    forward: Vec3,
    side: Vec3,
    /// Contact patch and strut mount relative to the centre of mass.
    patch_arm: Vec3,
    mount_arm: Vec3,
    /// Strut length at which the tyre just touches, and the alignment of the ground with the strut.
    ground: f64,
    align: f64,
    /// Ground velocity, for tyres resting on moving bodies.
    ground_speed: Vec3,
    under: Option<RigidBodyHandle>,
    reaction: Vec3,
    // Integrated through the substeps.
    length: f64,
    speed: f64,
    omega: f64,
    load: f64,
    drag: f64,
    /// Resistance of soft ground as a fraction of load.
    plough: f64,
    patch: TyrePatch,
}

const CORNER: Corner = Corner {
    contact: false,
    normal: Vec3::new(0.0, 1.0, 0.0),
    forward: Vec3::new(0.0, 0.0, 1.0),
    side: Vec3::new(1.0, 0.0, 0.0),
    patch_arm: Vec3::ZERO,
    mount_arm: Vec3::ZERO,
    ground: 0.0,
    align: 1.0,
    ground_speed: Vec3::ZERO,
    under: None,
    reaction: Vec3::ZERO,
    length: STATIC_LENGTH,
    speed: 0.0,
    omega: 0.0,
    load: 0.0,
    drag: 0.0,
    plough: 0.0,
    patch: TyrePatch { ux: 0.0, uy: 0.0, fx: 0.0, fy: 0.0, slip: 0.0, stiffness: 0.0 },
};

/// Force and moment about the centre of mass.
#[derive(Clone, Copy)]
struct Push {
    force: Vec3,
    moment: Vec3,
}

impl Push {
    #[inline]
    fn add(&mut self, force: Vec3, arm: Vec3) {
        self.force = plus(self.force, force, 1.0);
        self.moment = plus(self.moment, cross(arm, force), 1.0);
    }
}

/// Axes of the chassis in the world.
#[derive(Clone, Copy)]
struct Axes {
    leftward: Vec3,
    up: Vec3,
    nose: Vec3,
}

/// A 4x4 simulated as a rigid body on four sprung hubs. Each tick casts rays to find the ground, then
/// integrates tyres, struts, wheels and engine in short substeps against a private copy of the
/// chassis velocity. The summed impulse is handed to Rapier, which resolves collisions.
#[derive(Clone, Debug)]
pub struct Truck {
    pub id: String,
    pub body: RigidBodyHandle,
    pub wheels: [WheelState; 4],
    pub braking: bool,
    /// Whether the engine turns. Without it the pedals only brake and the wheels roll freely. It is no part of the state
    /// that is captured and restored.
    pub running: bool,
    pub fuel: crate::fuel::Tank,
    s: TruckState,
    corners: [Corner; 4],
}

impl Truck {
    pub fn new(id: &str, map: &GameMap, physics: &mut Physics, ground: &mut GroundQuery, spawn: SpawnPad) -> Self {
        let com = TUNING.centre_of_mass;
        let body = physics.create_rigid_body(
            RigidBodyBuilder::dynamic()
                .additional_mass_properties(MassProperties::new(to_point(com), TUNING.mass as f32, to_vector(TUNING.inertia)))
                .can_sleep(false)
                .ccd_enabled(true),
        );
        let mut attach = |builder: ColliderBuilder, at: Vec3, friction: f64| {
            let builder = builder.translation(to_vector(at)).density(0.0).friction(friction as f32).restitution(0.05);
            physics.create_collider(builder.collision_groups(groups(group::TRUCK, group::ALL)), Some(body));
        };
        for shape in &CHASSIS_BOXES {
            let r = 0.06;
            let [hx, hy, hz] = [shape.half.x - r, shape.half.y - r, shape.half.z - r].map(|v| v as f32);
            attach(ColliderBuilder::round_cuboid(hx, hy, hz, r as f32), shape.centre, TUNING.chassis_friction);
        }
        for p in &WHEEL_POSITIONS {
            attach(ColliderBuilder::ball(WHEEL_GUARD.radius as f32), Vec3::new(sign(p.x) * WHEEL_GUARD.x, WHEEL_GUARD.y, p.z), 0.2);
        }
        // Additional mass is otherwise applied during the next world step, and the first update
        // would then divide by zero mass.
        physics.bodies[body].recompute_mass_properties_from_colliders(&physics.colliders);
        ground.add_movable(body);

        let wheel = WheelState {
            contact: false,
            surface: Surface::Gravel,
            suspension_length: STATIC_LENGTH,
            load: 0.0,
            steer: 0.0,
            spin: 0.0,
            slip: 0.0,
            slide_speed: 0.0,
            sink: 0.0,
            point: Vec3::ZERO,
        };
        let mut truck = Self { id: id.to_owned(), body, wheels: [wheel; 4], braking: false, running: true, fuel: crate::fuel::Tank::new(crate::VehicleName::Jeep,0.48), s: [0.0; TRUCK_STATE_SIZE], corners: [CORNER; 4] };
        truck.set_safe(spawn);
        truck.place_at(map, physics, spawn);
        truck
    }

    /// Takes the truck out of the world.
    pub fn dispose(&self, physics: &mut Physics, ground: &mut GroundQuery) {
        ground.remove_movable(self.body);
        physics.remove_rigid_body(self.body);
    }

    #[inline]
    fn at(&self, i: usize) -> f64 {
        f64::from(self.s[i])
    }

    #[inline]
    fn set(&mut self, i: usize, v: f64) {
        self.s[i] = v as f32;
    }

    pub fn position(&self, physics: &Physics) -> Vec3 {
        physics.position(self.body)
    }

    pub fn rotation(&self, physics: &Physics) -> Quat {
        physics.rotation(self.body)
    }

    pub fn linvel(&self, physics: &Physics) -> Vec3 {
        physics.linvel(self.body)
    }

    pub fn angvel(&self, physics: &Physics) -> Vec3 {
        physics.angvel(self.body)
    }

    /// Signed speed along the truck's nose, in m/s.
    pub fn forward_speed(&self, physics: &Physics) -> f64 {
        dot(rotate(self.rotation(physics), Vec3::new(0.0, 0.0, 1.0)), self.linvel(physics))
    }

    /// 1 when forward is selected, -1 in reverse.
    pub fn current_gear(&self) -> i32 {
        if self.s[x::DIRECTION] == -1.0 {
            -1
        } else {
            1
        }
    }

    /// Forward gear from 1 to 6.
    pub fn gear_index(&self) -> u32 {
        (self.s[x::GEAR] as u32).clamp(1, TUNING.transmission.ratios.len() as u32)
    }

    pub fn rpm(&self) -> f64 {
        self.at(x::ENGINE) * RPM
    }

    pub fn throttle(&self) -> f64 {
        self.at(x::THROTTLE)
    }

    pub fn is_low_range(&self) -> bool {
        self.s[x::LOW_RANGE] == 1.0
    }

    pub fn recoveries(&self) -> u32 {
        self.s[x::RECOVERIES] as u32
    }

    /// Times the truck was put somewhere rather than driven there.
    pub fn placements(&self) -> u32 {
        self.s[x::PLACEMENTS] as u32
    }

    /// Index of the next checkpoint, the number of finished laps, and whether the whole route has been driven.
    pub fn progress(&self, map: &GameMap) -> Progress {
        let checkpoint = self.s[x::CHECKPOINT] as usize;
        let laps = self.s[x::LAPS] as u32;
        Progress { checkpoint, laps, done: laps > 0 || (checkpoint > 0 && checkpoint >= map.checkpoints.len()) }
    }

    /// Starts over from a pad, with nothing driven and nothing recovered.
    pub fn reset(&mut self, map: &GameMap, physics: &mut Physics, pad: SpawnPad, checkpoint: usize) {
        self.place_at(map, physics, pad);
        self.set_safe(pad);
        self.s[x::CHECKPOINT] = checkpoint as f32;
        self.s[x::LAPS] = 0.0;
        self.s[x::RECOVERIES] = 0.0;
    }

    /// World Y of the truck's up axis: 1 upright, -1 on its roof.
    pub fn uprightness(&self, physics: &Physics) -> f64 {
        rotate(self.rotation(physics), Vec3::new(0.0, 1.0, 0.0)).y
    }

    pub fn safe_pose(&self) -> SpawnPad {
        SpawnPad { x: self.at(x::SAFE_X), z: self.at(x::SAFE_Z), yaw: self.at(x::SAFE_YAW) }
    }

    /// Applies controls, suspension, tyre and engine forces. Call once per tick, before the world steps.
    pub fn update(&mut self, footing: &Footing, physics: &mut Physics, raw_input: &ControlInput) {
        let input = sanitize_input(raw_input);
        let body = physics.body(self.body);
        let q = from_rotation(body.rotation());
        let origin = from_vector(body.translation());
        let com = from_vector(&body.center_of_mass().coords);
        let lv = from_vector(body.linvel());
        let av = from_vector(body.angvel());
        let axes = Axes {
            leftward: rotate(q, Vec3::new(1.0, 0.0, 0.0)),
            up: rotate(q, Vec3::new(0.0, 1.0, 0.0)),
            nose: rotate(q, Vec3::new(0.0, 0.0, 1.0)),
        };
        let Axes { leftward, up, nose } = axes;
        let speed = dot(nose, lv);
        let sideways = dot(leftward, lv);
        let yaw_rate = dot(up, av);

        self.select_direction(&input, speed);
        let direction = self.current_gear();
        let (throttle_pedal, brake_pedal) = match direction {
            _ if !self.running => (0.0, input.brake),
            1 => (input.throttle, input.brake),
            _ => (input.brake, input.throttle),
        };
        let pedals = &TUNING.pedals;
        let (throttle_now, brake_now) = (self.at(x::THROTTLE), self.at(x::BRAKE));
        let throttle_rate = if throttle_pedal > throttle_now { pedals.throttle_rate } else { pedals.throttle_release };
        let brake_rate = if brake_pedal > brake_now { pedals.brake_rate } else { pedals.brake_release };
        self.set(x::THROTTLE, approach(throttle_now, throttle_pedal, throttle_rate * STEP_SECONDS));
        self.set(x::BRAKE, approach(brake_now, brake_pedal, brake_rate * STEP_SECONDS));
        self.braking = brake_pedal > 0.0 || input.handbrake;
        if input.low_range != self.is_low_range() && speed.abs() < TUNING.range_change_speed {
            self.s[x::LOW_RANGE] = if input.low_range { 1.0 } else { 0.0 };
            self.s[x::GEAR] = 1.0;
        }
        self.update_steering(input.steer, speed, sideways + yaw_rate * (TUNING.wheelbase / 2.0));
        self.probe_ground(footing, physics, origin, com, q, &axes);

        // Rotation axes and inverse inertia stay fixed for the tick.
        let inverse = Vec3::new(1.0 / TUNING.inertia.x, 1.0 / TUNING.inertia.y, 1.0 / TUNING.inertia.z);
        let inverse_mass = 1.0 / TUNING.mass;
        let mut v = lv;
        let mut w = av;
        let mut impulse = Vec3::ZERO;
        let mut twist = Vec3::ZERO;

        let mut mean = 0.0;
        for (i, c) in self.corners.iter_mut().enumerate() {
            let k = x::WHEELS + i * WHEEL_STRIDE;
            c.length = f64::from(self.s[k]);
            c.speed = f64::from(self.s[k + 1]);
            c.omega = f64::from(self.s[k + 2]);
            c.patch.ux = f64::from(self.s[k + 3]);
            c.patch.uy = f64::from(self.s[k + 4]);
            mean += c.omega / 4.0;
        }

        self.shift(mean, speed, nose.y);
        let low_range = self.is_low_range();
        let ratio = overall_ratio(self.gear_index(), direction, low_range);
        let throttle = if self.braking || !self.running { 0.0 } else { self.at(x::THROTTLE) };
        // The converter lets go at a standstill off throttle, so gravity decides what happens on a slope.
        // High range lets go sooner, or idle creep would never let the truck stop. Low range holds on for engine braking.
        let idle = throttle == 0.0 && speed.abs() < if low_range { 1.2 } else { 2.6 };
        let coupling = if idle || input.handbrake || !self.running {
            0.0
        } else if self.s[x::SHIFT_TIMER] > 0.0 {
            0.35
        } else {
            1.0
        };
        let locked = coupling == 1.0 && mean * ratio * RPM > 1500.0 && (self.gear_index() > 1 || low_range || throttle == 0.0);
        let mut engine_speed = self.at(x::ENGINE);
        let rescue = if input.handbrake || low_range { 0.0 } else { self.stability_torque(speed, yaw_rate) };

        let s = &TUNING.suspension;
        let brakes = &TUNING.brakes;
        let holding = speed.abs() < 0.6;
        // Low range locks the differentials and lets go of the anti-roll bars.
        let crawl = &TUNING.crawl;
        let gearbox = &TUNING.transmission;
        let (centre_lock, front_diff, rear_diff, bars) =
            if low_range { (&crawl.centre_lock, &crawl.front_diff, &crawl.rear_diff, crawl.bars) } else { (&gearbox.centre_lock, &gearbox.front_diff, &gearbox.rear_diff, 1.0) };
        let steady = if low_range { self.steadied(&input, speed, nose.y) } else { 0.0 };
        let brake_pedal_now = self.at(x::BRAKE);
        let grounds = self.wheels.map(|wheel| {
            let kind = wheel.surface as usize;
            SurfaceProperties { grip: SURFACES[kind].grip * TUNING.tyre.tread[kind], ..SURFACES[kind] }
        });
        let corners = &mut self.corners;

        for _ in 0..SUBSTEPS {
            let omega = corners.map(|c| c.omega);
            let front = (omega[0] + omega[1]) / 2.0;
            let rear = (omega[2] + omega[3]) / 2.0;
            let eased = if low_range { throttle * traction(corners, &grounds) } else { throttle };
            let drive = step_engine(engine_speed, (front + rear) / 2.0, eased, ratio, coupling, locked, low_range, H);
            engine_speed = drive.engine_speed;
            let centre = lock_torque(front, rear, centre_lock);
            let across_front = lock_torque(omega[0], omega[1], front_diff);
            let across_rear = lock_torque(omega[2], omega[3], rear_diff);
            let mut push = Push { force: Vec3::ZERO, moment: Vec3::ZERO };

            for i in 0..4 {
                let other_length = corners[i ^ 1].length;
                let c = &mut corners[i];
                let is_front = i < 2;
                let left = i % 2 == 0;

                // Suspension: spring, two-stage damper, anti-roll bar and bump stop.
                let compression = s.droop_length - c.length;
                let into = MIN_LENGTH + s.bump_stop_length - c.length;
                let stop_rate = if into > 0.0 { s.bump_stop_rate } else { 0.0 };
                let rate = if c.speed < 0.0 { s.bump } else { s.rebound };
                let shaft = c.speed.abs();
                let damp = if shaft < s.knee_speed {
                    rate * c.speed
                } else {
                    sign(c.speed) * rate * (s.knee_speed + (shaft - s.knee_speed) * s.knee_slope)
                };
                let bar = bars * if is_front { s.anti_roll_front } else { s.anti_roll_rear };
                let strut = s.spring_rate * compression + stop_rate * into.max(0.0) - damp + bar * (other_length - c.length);

                // Velocity of the chassis at the contact patch, relative to the ground there.
                let p = minus(plus(v, cross(w, c.patch_arm), 1.0), c.ground_speed);
                let mut load = 0.0;
                let mut radial_rate = 0.0;
                let mut radial_damping = 0.0;
                if c.contact {
                    let closing = dot(p, c.normal) / c.align;
                    c.ground += closing * H;
                    let squash = c.length - c.ground;
                    if squash > 0.0 {
                        radial_rate = TUNING.tyre.radial_rate;
                        radial_damping = TUNING.tyre.radial_damping;
                        load = clamp(radial_rate * squash + radial_damping * (c.speed - closing), 0.0, 60000.0);
                    }
                }
                c.load = load;

                // Hub on its spring and tyre, solved implicitly because the hub is light.
                let relax = 1.0 + (H * (rate + radial_damping) + H * H * (s.spring_rate + bar + stop_rate + radial_rate)) / s.unsprung_mass;
                c.speed += (H * (strut - load * c.align)) / s.unsprung_mass / relax;
                c.length += c.speed * H;
                if c.length > s.droop_length {
                    c.length = s.droop_length;
                    c.speed = c.speed.min(0.0);
                } else if c.length < MIN_LENGTH - 0.02 {
                    c.length = MIN_LENGTH - 0.02;
                    c.speed = c.speed.max(0.0);
                }
                // A strut hanging at full droop pulls on nothing.
                let lift = if c.length >= s.droop_length && load == 0.0 { 0.0 } else { strut };
                push.add(times(up, lift), c.mount_arm);

                // Tyre slip in the plane of the ground.
                let surface = &grounds[i];
                let along = dot(p, c.forward);
                let across = dot(p, c.side);
                let slip_x = c.omega * R - along;
                step_tyre(&mut c.patch, surface, load, slip_x, -across, along.abs(), H);
                let (grip, side) = (c.patch.fx, c.patch.fy);
                // The part of the ground reaction that the strut cannot absorb acts on the chassis directly.
                let rest = plus(c.normal, up, -c.align);
                let wade = -c.drag * along * along.abs() - c.plough * load * clamp(along / 0.06, -1.0, 1.0);
                let g = Vec3 {
                    x: c.forward.x * grip + c.side.x * side + rest.x * load,
                    y: c.forward.y * grip + c.side.y * side + rest.y * load,
                    z: c.forward.z * grip + c.side.z * side + rest.z * load,
                };
                push.add(plus(g, c.forward, wade), c.patch_arm);
                if c.under.is_some() {
                    c.reaction = plus(c.reaction, plus(g, up, load * c.align), -H);
                }

                // Wheel spin: engine, couplings and tyre first, then brakes, which can only ever stop it.
                let lock = if is_front { front_diff } else { rear_diff };
                let between = if is_front { -centre } else { centre };
                let beside = if is_front { across_front } else { across_rear };
                let torque = drive.wheel_torque - grip * R + (between + if left { -beside } else { beside }) / 2.0;
                let stiffness = R * R * c.patch.stiffness + drive.slope + centre_lock.slope / 2.0 + lock.slope;
                let gain = H / (TUNING.tyre.wheel_inertia + H * stiffness);
                let spin = c.omega + torque * gain;
                let mut pads = steady + brake_pedal_now * if is_front { brakes.front } else { brakes.rear };
                // Anti-lock braking, switched off in low range where digging in stops the truck sooner.
                if !low_range && along.abs() > 2.5 && slip_x.abs() > brakes.abs_slip * along.abs() {
                    pads *= 0.15;
                }
                // The locked transfer case lets the rear handbrake hold the front axle too.
                if is_front && rescue != 0.0 && (rescue > 0.0) != left {
                    pads += rescue.abs();
                }
                if input.handbrake && (!is_front || holding) {
                    pads += brakes.handbrake;
                }
                let stop = (pads + surface.rolling_resistance * load * R) * gain;
                c.omega = if spin.abs() <= stop { 0.0 } else { spin - sign(spin) * stop };
            }

            let Push { force, moment } = push;
            v.x += force.x * inverse_mass * H;
            v.y += (force.y * inverse_mass - G) * H;
            v.z += force.z * inverse_mass * H;
            // Torque into the body frame, through the inverse inertia and back.
            let ax = dot(moment, leftward) * inverse.x * H;
            let ay = dot(moment, up) * inverse.y * H;
            let az = dot(moment, nose) * inverse.z * H;
            w.x += leftward.x * ax + up.x * ay + nose.x * az;
            w.y += leftward.y * ax + up.y * ay + nose.y * az;
            w.z += leftward.z * ax + up.z * ay + nose.z * az;
            impulse = plus(impulse, force, H);
            twist = plus(twist, moment, H);
        }

        // Air drag and the lift of partly submerged tyres.
        let air = TUNING.air_drag * length(lv.x, lv.y, lv.z) * STEP_SECONDS;
        let float: f64 = corners.iter().map(|c| if c.drag > 0.0 { (c.drag / TUNING.water.drag_per_metre) * TUNING.water.buoyancy_per_metre } else { 0.0 }).sum();
        // Handed over as a force, because Rapier spreads forces over the same solver substeps as
        // gravity. An impulse would act all at once and make a parked truck creep uphill.
        let per_second = 1.0 / STEP_SECONDS;
        let mut force = times(plus(impulse, lv, -air), per_second);
        force.y += float;
        let body = physics.body_mut(self.body);
        body.reset_forces(false);
        body.reset_torques(false);
        body.add_force(to_vector(force), true);
        body.add_torque(to_vector(times(twist, per_second)), true);

        self.set(x::ENGINE, engine_speed);
        for i in 0..4 {
            let c = self.corners[i];
            let k = x::WHEELS + i * WHEEL_STRIDE;
            self.set(k, c.length);
            self.set(k + 1, c.speed);
            self.set(k + 2, c.omega);
            self.set(k + 3, c.patch.ux);
            self.set(k + 4, c.patch.uy);
            self.set(k + 5, (self.at(k + 5) + c.omega * STEP_SECONDS) % (PI * 2.0));
            let along = dot(minus(v, c.ground_speed), c.forward);
            let spin = self.at(k + 5);
            let depth = self.at(k + 6);
            let wheel = &mut self.wheels[i];
            wheel.load = c.load;
            wheel.suspension_length = c.length;
            wheel.spin = spin;
            wheel.slip = c.patch.slip;
            wheel.slide_speed = if c.load > 0.0 { c.omega * R - along } else { 0.0 };
            wheel.sink = dig(&c, wheel, depth, along.abs());
            self.s[k + 6] = wheel.sink as f32;
            if let Some(under) = c.under {
                physics.body_mut(under).apply_impulse_at_point(to_vector(c.reaction), to_point(self.wheels[i].point), true);
            }
        }
    }

    /// Call after the world has stepped.
    pub fn after_step(&mut self, map: &GameMap, physics: &mut Physics) {
        self.track_safe_pose(map, physics);
        self.track_checkpoints(map, physics);
        let p = self.position(physics);
        if p.y < -30.0 || !p.y.is_finite() {
            self.recover(map, physics, None);
        }
    }

    /// Puts the truck back, upright and stationary, on its last safe pose or on a pad that is known to be better.
    pub fn recover(&mut self, map: &GameMap, physics: &mut Physics, pad: Option<SpawnPad>) {
        let pad = pad.unwrap_or_else(|| self.safe_pose());
        self.place_at(map, physics, pad);
        self.set_safe(pad);
        self.s[x::RECOVERIES] += 1.0;
    }

    /// Carries the truck through a tunnel to its other mouth, still moving.
    pub fn carry(&mut self, physics: &mut Physics, by: Vec3) {
        let p = self.position(physics);
        physics.set_translation(self.body, plus(p, by, 1.0));
        self.s[x::PLACEMENTS] += 1.0;
        self.s[x::PENDING_TICKS] = -1.0;
    }

    /// Moves the truck with everything around it, because the world has been given a new middle. Nothing about its motion changes.
    pub fn rebase(&mut self, physics: &mut Physics, dx: f64, dz: f64) {
        let p = self.position(physics);
        physics.set_translation(self.body, Vec3::new(p.x + dx, p.y, p.z + dz));
        for (i, by) in [(x::SAFE_X, dx), (x::SAFE_Z, dz), (x::PENDING_X, dx), (x::PENDING_Z, dz)] {
            self.set(i, self.at(i) + by);
        }
        for wheel in &mut self.wheels {
            wheel.point.x += dx;
            wheel.point.z += dz;
        }
    }

    pub fn place_at(&mut self, map: &GameMap, physics: &mut Physics, pad: SpawnPad) {
        // Fit the pose to the slope so that recovery never drops or buries an axle.
        let (sin, cos) = pad.yaw.sin_cos();
        let at = |dx: f64, dz: f64| map.height_at(pad.x + dx, pad.z + dz);
        let half_base = TUNING.wheelbase / 2.0;
        let half_track = TUNING.track_width / 2.0;
        let nose = at(sin * half_base, cos * half_base);
        let tail = at(-sin * half_base, -cos * half_base);
        let left = at(cos * half_track, -sin * half_track);
        let right = at(-cos * half_track, sin * half_track);
        let pitch = -(nose - tail).atan2(TUNING.wheelbase);
        let roll = (left - right).atan2(TUNING.track_width);
        let rotation = multiply_quat(
            yaw_quat(pad.yaw),
            multiply_quat(
                Quat { x: (pitch / 2.0).sin(), y: 0.0, z: 0.0, w: (pitch / 2.0).cos() },
                Quat { x: 0.0, y: 0.0, z: (roll / 2.0).sin(), w: (roll / 2.0).cos() },
            ),
        );
        let ground = at(0.0, 0.0).max((nose + tail) / 2.0).max((left + right) / 2.0);
        let body = physics.body_mut(self.body);
        body.reset_forces(false);
        body.reset_torques(false);
        body.set_translation(to_vector(Vec3::new(pad.x, ground + TUNING.tyre_radius, pad.z)), true);
        body.set_rotation(to_rotation(rotation), true);
        body.set_linvel(to_vector(Vec3::ZERO), true);
        body.set_angvel(to_vector(Vec3::ZERO), true);
        let s = &mut self.s;
        s[x::PLACEMENTS] += 1.0;
        for i in [x::STEER, x::THROTTLE, x::BRAKE, x::SHIFT_TIMER, x::SINCE_SHIFT, x::DIRECTION_TIMER] {
            s[i] = 0.0;
        }
        s[x::PENDING_TICKS] = -1.0;
        s[x::ENGINE] = (TUNING.engine.idle_rpm / RPM) as f32;
        s[x::GEAR] = 1.0;
        s[x::DIRECTION] = 1.0;
        for i in 0..4 {
            let k = x::WHEELS + i * WHEEL_STRIDE;
            s[k] = STATIC_LENGTH as f32;
            for j in [1, 2, 3, 4, 6] {
                s[k + j] = 0.0;
            }
        }
    }

    pub fn capture_state(&self, physics: &Physics) -> TruckState {
        let mut out = self.s;
        let body = physics.body(self.body);
        out[0..3].copy_from_slice(body.translation().as_slice());
        // Rapier keeps x, y, z, w in this order.
        out[3..7].copy_from_slice(body.rotation().coords.as_slice());
        out[7..10].copy_from_slice(body.linvel().as_slice());
        out[10..13].copy_from_slice(body.angvel().as_slice());
        out
    }

    /// Restores a captured state exactly. Replaying the same inputs gives the same result.
    pub fn restore_state(&mut self, physics: &mut Physics, state: &TruckState) {
        self.s = *state;
        let at = |i: usize| f64::from(state[i]);
        physics.set_translation(self.body, Vec3::new(at(0), at(1), at(2)));
        physics.set_rotation(self.body, Quat::new(at(3), at(4), at(5), at(6)));
        physics.set_linvel(self.body, Vec3::new(at(7), at(8), at(9)));
        physics.set_angvel(self.body, Vec3::new(at(10), at(11), at(12)));
    }

    /// Swaps between forward and reverse once the opposing pedal has nearly stopped the truck.
    fn select_direction(&mut self, input: &ControlInput, speed: f64) {
        let direction = self.current_gear();
        let wanted = if input.throttle > 0.0 {
            1
        } else if input.brake > 0.0 {
            -1
        } else {
            direction
        };
        let s = &mut self.s;
        if wanted == direction || input.handbrake || !self.running {
            s[x::DIRECTION_TIMER] = 0.0;
            return;
        }
        // On a climb a truck that is already rolling forward needs no pause.
        let rolling = wanted == 1 && speed > TUNING.gear_change_speed;
        if speed.abs() < TUNING.gear_change_speed || rolling {
            s[x::DIRECTION_TIMER] += 1.0;
        } else {
            s[x::DIRECTION_TIMER] = 0.0;
        }
        if f64::from(s[x::DIRECTION_TIMER]) >= if wanted == 1 { 2.0 } else { TUNING.gear_change_ticks } {
            s[x::DIRECTION] = wanted as f32;
            s[x::GEAR] = 1.0;
            for i in [x::THROTTLE, x::BRAKE, x::DIRECTION_TIMER] {
                s[i] = 0.0;
            }
        }
    }

    /// Signed like the yaw rate it corrects. The outer front wheel is the one that takes it.
    fn stability_torque(&self, speed: f64, yaw_rate: f64) -> f64 {
        let t = &TUNING.stability;
        if speed < t.min_speed {
            return 0.0;
        }
        let wanted = (speed * self.at(x::STEER)) / (TUNING.wheelbase * (1.0 + t.understeer * speed * speed));
        let excess = (yaw_rate - wanted) * sign(yaw_rate) - t.tolerance;
        if excess <= 0.0 {
            0.0
        } else {
            sign(yaw_rate) * t.max_torque.min(excess * t.gain)
        }
    }

    /// Brake torque per wheel in low range with no pedal pressed: enough to stand on a slope, and to walk down one.
    fn steadied(&self, input: &ControlInput, speed: f64, climb: f64) -> f64 {
        let t = &TUNING.crawl;
        if input.throttle > 0.0 || input.brake > 0.0 || climb.abs() < 0.05 {
            return 0.0;
        }
        // Rolling back on a climb is stopped, and going down it is only kept slow.
        let downhill = -climb * sign(speed);
        let limit = if climb * f64::from(self.current_gear()) > 0.0 { 0.0 } else { t.descent };
        if speed.abs() < 0.35 {
            t.hold
        } else if downhill > 0.0 {
            t.hold * clamp((speed.abs() - limit) * 0.6, 0.0, 1.0)
        } else {
            0.0
        }
    }

    fn shift(&mut self, mean_wheel_speed: f64, speed: f64, climb: f64) {
        let gearbox = &TUNING.transmission;
        if self.s[x::SHIFT_TIMER] > 0.0 {
            self.s[x::SHIFT_TIMER] -= 1.0;
        }
        self.s[x::SINCE_SHIFT] = (self.s[x::SINCE_SHIFT] + 1.0).min(600.0);
        if self.current_gear() == -1 || self.at(x::SINCE_SHIFT) < gearbox.min_ticks_between_shifts {
            return;
        }
        let gear = self.gear_index();
        let turbine = mean_wheel_speed * overall_ratio(gear, 1, self.is_low_range());
        let slipping = mean_wheel_speed * R > speed.abs() * 1.6 + 1.5;
        let next = choose_gear(gear, turbine, self.throttle(), self.is_low_range(), slipping);
        // On a climb the next gear waits until it can carry the truck, or the box would go up and down all the way.
        if next > gear && climb > 0.0 {
            let above = overall_ratio(next, 1, self.is_low_range());
            let need = TUNING.mass * G * (climb + 0.06) * R / (above * gearbox.efficiency);
            if available_torque(mean_wheel_speed * above * RPM, self.is_low_range()) * 0.92 < need && turbine * RPM < 4350.0 {
                return;
            }
        }
        if next != gear {
            self.s[x::GEAR] = next as f32;
            self.s[x::SHIFT_TIMER] = gearbox.shift_ticks as f32;
            self.s[x::SINCE_SHIFT] = 0.0;
        }
    }

    fn update_steering(&mut self, input: f64, speed: f64, front_sideways: f64) {
        let t = &TUNING.steering;
        let pace = speed.abs();
        let lock = t.lock.min((TUNING.wheelbase * t.target_lateral) / (pace * pace).max(1.0) + t.slip_allowance);
        // Caster turns the front wheels toward the direction of travel, which steadies a slide.
        let caster = if speed > 3.0 {
            lerp(t.caster_free, t.caster_held, input.abs()) * front_sideways.atan2(speed) * ((speed - 3.0) / 4.0).min(1.0)
        } else {
            0.0
        };
        let target = clamp(input * lock + caster, -t.lock, t.lock);
        let current = self.at(x::STEER);
        let returning = target.abs() < current.abs() || target * current < 0.0;
        self.set(x::STEER, approach(current, target, if returning { t.return_rate } else { t.rate } * STEP_SECONDS));
    }

    /// Finds the ground under each tyre and fixes the contact geometry for this tick.
    fn probe_ground(&mut self, footing: &Footing, physics: &Physics, origin: Vec3, com: Vec3, q: Quat, axes: &Axes) {
        let steer = self.at(x::STEER);
        let droop = TUNING.suspension.droop_length;
        let reach = PROBE_LIFT + droop + R;
        let Axes { leftward, up, nose } = *axes;
        let down = times(up, -1.0);
        for i in 0..4 {
            let depth_dug = self.at(x::WHEELS + i * WHEEL_STRIDE + 6);
            let c = &mut self.corners[i];
            let wheel = &mut self.wheels[i];
            let place = WHEEL_POSITIONS[i];
            let angle = wheel_steer(steer, i);
            wheel.steer = angle;
            let (sin, cos) = angle.sin_cos();
            let h = plus(times(nose, cos), leftward, sin);
            let l = plus(times(leftward, cos), nose, -sin);

            let top = plus(origin, rotate(q, Vec3::new(place.x, STATIC_LENGTH, place.z)), 1.0);
            c.mount_arm = minus(top, com);

            let mut best = f64::INFINITY;
            let mut best_hit = GroundHit::NOTHING;
            let mut hits = [GroundHit::NOTHING; PROBES.len()];
            let mut depths = [f64::INFINITY; PROBES.len()];
            let objects = footing.ground.near(physics, top.x, top.y, top.z, self.body);
            let start = plus(top, up, PROBE_LIFT);
            for (k, (share, drop)) in PROBES.iter().enumerate() {
                let hit = footing.ground.cast(footing.map, physics, plus(start, h, share * R), down, reach, objects, self.body);
                // Strut length at which this part of the tread would just touch.
                let length = hit.distance - PROBE_LIFT - drop * R;
                hits[k] = hit;
                depths[k] = length;
                if length < best {
                    best = length;
                    best_hit = hit;
                }
            }

            let shallowest = best;
            // A wheel that has dug itself in rests below the surface.
            if best_hit.collider.is_none() {
                best += depth_dug;
            }
            c.contact = best < droop + 0.05;
            c.under = None;
            c.reaction = Vec3::ZERO;
            c.ground_speed = Vec3::ZERO;
            c.drag = 0.0;
            c.plough = 0.0;
            let mut n = up;
            if c.contact {
                n = Vec3::ZERO;
                let mut along = 0.0;
                let mut total = 0.0;
                for (k, (share, cosine)) in PROBES.iter().enumerate() {
                    let weight = PATCH_DEPTH - (depths[k] - shallowest);
                    if weight <= 0.0 || weight.is_nan() {
                        continue;
                    }
                    let hit = &hits[k];
                    let facing = Vec3::new(hit.nx, hit.ny, hit.nz);
                    // The reaction points from the tread to the hub, tilted sideways to match the ground.
                    let lean = clamp(dot(facing, l) / dot(facing, up).max(0.3), -1.2, 1.2);
                    n = plus(n, plus(plus(times(up, *cosine), h, -share), l, lean), weight);
                    along += weight * share * R;
                    total += weight;
                }
                n = times(n, 1.0 / length(n.x, n.y, n.z));
                along /= total;
                let drop = best + (R * R - along * along).sqrt();
                let p = plus(plus(top, up, -drop), h, along);
                wheel.point = p;
                wheel.surface = footing.surface_of(physics, best_hit.collider, p.x, p.z);
                let ground = &SURFACES[wheel.surface as usize];
                if ground.plough > 0.0 {
                    c.plough = ground.plough * (1.0 + (TUNING.digging.resistance * depth_dug) / ground.sink);
                }
                let depth = footing.map.water_level_at(p.x, p.z) - p.y;
                if depth > 0.0 {
                    c.drag = TUNING.water.drag_per_metre * depth.min(0.8);
                }
                let under = best_hit.collider.and_then(|collider| physics.collider(collider).parent());
                if let Some(under) = under.filter(|body| physics.body(*body).is_dynamic()) {
                    c.under = Some(under);
                    c.ground_speed = physics.velocity_at_point(under, p);
                }
            } else {
                wheel.point = plus(top, up, -(droop + R));
            }
            wheel.contact = c.contact;
            c.patch_arm = minus(wheel.point, com);
            c.normal = n;
            c.ground = best;
            c.align = dot(n, up).max(0.35);

            // Rolling and sideways directions lie in the plane of the ground.
            let mut f = plus(h, n, -dot(h, n));
            let size = length(f.x, f.y, f.z);
            if size > 0.0 {
                f = times(f, 1.0 / size);
            }
            c.forward = f;
            c.side = cross(n, f);
        }
    }

    fn set_safe(&mut self, pad: SpawnPad) {
        self.set(x::SAFE_X, pad.x);
        self.set(x::SAFE_Z, pad.z);
        self.set(x::SAFE_YAW, pad.yaw);
    }

    fn track_safe_pose(&mut self, map: &GameMap, physics: &Physics) {
        let firm = |s: SurfaceId| !matches!(s, Surface::Water | Surface::Mud | Surface::Bog | Surface::Timber);
        let settled = self.uprightness(physics) > 0.94 && self.wheels.iter().all(|w| w.contact && firm(w.surface));
        let p = self.position(physics);
        // A pose that soon led to trouble never becomes a checkpoint. Recovery stands a truck on the ground, so the bridge
        // above the creek is no place to remember either.
        if !settled || p.y - map.height_at(p.x, p.z) > 1.6 {
            self.s[x::PENDING_TICKS] = -1.0;
            return;
        }
        if self.s[x::PENDING_TICKS] < 0.0 {
            let (dx, dz) = (p.x - self.at(x::SAFE_X), p.z - self.at(x::SAFE_Z));
            if (dx * dx + dz * dz).sqrt() < 6.0 {
                return;
            }
            self.set(x::PENDING_X, p.x);
            self.set(x::PENDING_Z, p.z);
            self.set(x::PENDING_YAW, yaw_of(self.rotation(physics)));
            self.s[x::PENDING_TICKS] = 0.0;
            return;
        }
        self.s[x::PENDING_TICKS] += 1.0;
        if self.s[x::PENDING_TICKS] >= 90.0 {
            self.s[x::SAFE_X] = self.s[x::PENDING_X];
            self.s[x::SAFE_Z] = self.s[x::PENDING_Z];
            self.s[x::SAFE_YAW] = self.s[x::PENDING_YAW];
            self.s[x::PENDING_TICKS] = -1.0;
        }
    }

    fn track_checkpoints(&mut self, map: &GameMap, physics: &Physics) {
        let Some(next) = map.checkpoints.get(self.s[x::CHECKPOINT] as usize) else { return };
        let p = self.position(physics);
        let (dx, dz) = (p.x - next.x, p.z - next.z);
        if (dx * dx + dz * dz).sqrt() > next.radius {
            return;
        }
        self.s[x::CHECKPOINT] += 1.0;
        if map.circuit && self.s[x::CHECKPOINT] as usize >= map.checkpoints.len() {
            self.s[x::CHECKPOINT] = 0.0;
            self.s[x::LAPS] += 1.0;
        }
    }
}

/// Share of the throttle that low range lets through, so that the tyres stay near their best grip instead of spinning.
fn traction(corners: &[Corner; 4], grounds: &[SurfaceProperties; 4]) -> f64 {
    let t = &TUNING.crawl;
    let load: f64 = corners.iter().map(|c| c.load).sum();
    if load <= 0.0 {
        return 0.3;
    }
    // Only slip along the wheel counts, and a wheel that hardly touches the ground says little about the others.
    let along = |c: &Corner, g: &SurfaceProperties| (c.patch.ux.abs() / (TUNING.tyre.relax_x * g.peak_slip)).min(2.0);
    let slip = corners.iter().zip(grounds).map(|(c, g)| along(c, g) * c.load).sum::<f64>() / load;
    clamp(1.0 - (slip - t.slip) * t.ease, 0.12, 1.0)
}

/// New depth of a wheel in soft ground: spinning digs, standing settles, and rolling climbs out.
fn dig(c: &Corner, wheel: &WheelState, depth: f64, rolling: f64) -> f64 {
    let d = &TUNING.digging;
    let sink = SURFACES[wheel.surface as usize].sink;
    if !c.contact || sink == 0.0 {
        return (depth - (0.05 + rolling * 0.5) * STEP_SECONDS).max(0.0);
    }
    let spin = (wheel.slide_speed.abs() - 0.5).max(0.0);
    let settled = if depth < d.settle { 0.03 } else { 0.0 };
    clamp(depth + (spin * d.rate + settled - (depth * rolling) / d.climb_out) * STEP_SECONDS, 0.0, sink)
}
