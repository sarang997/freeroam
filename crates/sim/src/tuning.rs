//! All handling inputs in one place. SI units throughout, engine speeds in rpm where named so.

use world::{Surface, Vec3};

#[derive(Clone, Copy, Debug)]
pub struct Suspension {
    /// Strut length at full droop. Travel runs from here down to `droop_length - travel`.
    pub droop_length: f64,
    pub travel: f64,
    pub spring_rate: f64,
    /// Damper rates at low shaft speed. Above the knee they rise at a fraction of the slope.
    pub bump: f64,
    pub rebound: f64,
    pub knee_speed: f64,
    pub knee_slope: f64,
    /// Rubber stop over the last part of the travel.
    pub bump_stop_length: f64,
    pub bump_stop_rate: f64,
    pub anti_roll_front: f64,
    pub anti_roll_rear: f64,
    /// Wheel, hub and brake at each corner.
    pub unsprung_mass: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct TyreTuning {
    pub radial_rate: f64,
    pub radial_damping: f64,
    /// Distance rolled while a slip force builds up.
    pub relax_x: f64,
    pub relax_y: f64,
    /// Grip lost per unit of load above nominal.
    pub load_sensitivity: f64,
    /// Contact-patch damping that settles a stationary truck.
    pub patch_damping: f64,
    pub wheel_inertia: f64,
    /// Grip that the coarse tread finds on loose ground, as a share of an ordinary tyre's. Indexed by `Surface as usize`.
    pub tread: [f64; Surface::COUNT],
}

#[derive(Clone, Copy, Debug)]
pub struct Engine {
    /// Fraction of full boost available in road gears. Low range keeps full torque.
    pub road_torque: f64,
    /// Turbo-diesel torque curve as (rpm, newton metres).
    pub torque_curve: [(f64, f64); 9],
    pub idle_rpm: f64,
    pub inertia: f64,
    /// Friction torque at rest and its growth per rpm. This is what engine braking comes from.
    pub friction_base: f64,
    pub friction_per_rpm: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Lock {
    pub slope: f64,
    pub max: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Transmission {
    pub ratios: [f64; 6],
    pub reverse: f64,
    pub final_drive: f64,
    pub low_range: f64,
    /// Highest gear used in low range.
    pub low_range_top_gear: u32,
    pub efficiency: f64,
    pub shift_ticks: f64,
    pub min_ticks_between_shifts: f64,
    /// Torque-converter capacity in Nm per (rad/s)^2, and its multiplication at stall.
    pub converter_capacity: f64,
    pub stall_multiplication: f64,
    pub lockup_torque: f64,
    /// Locking torque limits and slopes. The centre coupling behaves like a part-time 4x4 system.
    pub centre_lock: Lock,
    pub front_diff: Lock,
    pub rear_diff: Lock,
}

#[derive(Clone, Copy, Debug)]
pub struct Brakes {
    pub front: f64,
    pub rear: f64,
    pub handbrake: f64,
    pub abs_slip: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Steering {
    pub lock: f64,
    /// Lateral acceleration that full input aims for once speed limits the lock.
    pub target_lateral: f64,
    pub slip_allowance: f64,
    pub rate: f64,
    pub return_rate: f64,
    /// Self-steer from caster, as a share of the front slip angle, with hands on and off the wheel.
    pub caster_held: f64,
    pub caster_free: f64,
}

/// Brakes the outer front wheel when the truck rotates faster than it is steered. High range only.
#[derive(Clone, Copy, Debug)]
pub struct Stability {
    pub min_speed: f64,
    pub tolerance: f64,
    pub gain: f64,
    pub max_torque: f64,
    pub understeer: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Pedals {
    pub throttle_rate: f64,
    pub throttle_release: f64,
    pub brake_rate: f64,
    pub brake_release: f64,
}

/// What low range changes for steep and broken ground: locked differentials, loosened anti-roll bars, and help with the
/// pedals, as in a modern 4x4.
#[derive(Clone, Copy, Debug)]
pub struct Crawl {
    pub centre_lock: Lock,
    pub front_diff: Lock,
    pub rear_diff: Lock,
    /// Share of the anti-roll bars that stays connected, so that wheels follow the ground.
    pub bars: f64,
    /// Slip at which the engine starts to hold back, where 1 is peak grip, and how fast it does.
    pub slip: f64,
    pub ease: f64,
    /// Brake torque per wheel that keeps the truck on a slope with no pedal pressed.
    pub hold: f64,
    /// Speed in m/s that the brakes keep to on the way down with no pedal pressed.
    pub descent: f64,
}

/// Soft ground: metres dug per metre of wheelspin, and how far a wheel rolls to climb most of the way out.
#[derive(Clone, Copy, Debug)]
pub struct Digging {
    pub rate: f64,
    pub settle: f64,
    pub climb_out: f64,
    pub resistance: f64,
}

/// The cable is a stiff spring that only pulls. Distances in metres, forces in newtons.
#[derive(Clone, Copy, Debug)]
pub struct WinchTuning {
    /// Longest cable that can be attached, and the length at which it lets go.
    pub reach: f64,
    pub break_length: f64,
    /// The drum stops here, which leaves the trucks a gap.
    pub shortest: f64,
    pub reel_speed: f64,
    pub stiffness: f64,
    pub damping: f64,
    pub stall_force: f64,
    pub max_force: f64,
    pub anchor_height: f64,
    pub anchor_reach: f64,
    /// Height of ground that the cable may rest against before it counts as blocked.
    pub crest: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct WaterTuning {
    pub drag_per_metre: f64,
    pub buoyancy_per_metre: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Tuning {
    pub mass: f64,
    /// Relative to the chassis origin, which sits at hub height when the truck is at rest.
    pub centre_of_mass: Vec3,
    /// Principal inertia about the pitch, yaw and roll axes.
    pub inertia: Vec3,
    pub wheelbase: f64,
    pub track_width: f64,
    pub tyre_radius: f64,
    pub suspension: Suspension,
    pub tyre: TyreTuning,
    pub engine: Engine,
    pub transmission: Transmission,
    pub crawl: Crawl,
    pub brakes: Brakes,
    pub steering: Steering,
    pub stability: Stability,
    pub pedals: Pedals,
    /// Speed below which a held brake selects reverse, after a short pause.
    pub gear_change_speed: f64,
    pub gear_change_ticks: f64,
    /// The transfer case only changes range below this speed.
    pub range_change_speed: f64,
    pub digging: Digging,
    pub winch: WinchTuning,
    pub air_drag: f64,
    pub water: WaterTuning,
    pub chassis_friction: f64,
}

pub const TUNING: Tuning = Tuning {
    mass: 1800.0,
    centre_of_mass: Vec3 { x: 0.0, y: 0.25, z: 0.05 },
    inertia: Vec3 { x: 2700.0, y: 2950.0, z: 800.0 },
    wheelbase: 2.6,
    track_width: 1.62,
    tyre_radius: 0.42,
    suspension: Suspension {
        droop_length: 0.5,
        travel: 0.32,
        spring_rate: 32500.0,
        bump: 2500.0,
        rebound: 4100.0,
        knee_speed: 0.35,
        knee_slope: 0.4,
        bump_stop_length: 0.06,
        bump_stop_rate: 240000.0,
        anti_roll_front: 13000.0,
        anti_roll_rear: 5000.0,
        unsprung_mass: 52.0,
    },
    tyre: TyreTuning {
        radial_rate: 210000.0,
        radial_damping: 1400.0,
        relax_x: 0.32,
        relax_y: 0.45,
        load_sensitivity: 0.1,
        patch_damping: 5200.0,
        wheel_inertia: 1.9,
        // Gravel, grass, mud, creek bed, timber, rock, deep mud, tarmac, earth, sand, snow, slush, wet tarmac, ice.
        tread: [1.04, 1.15, 1.2, 1.12, 1.0, 1.04, 1.2, 1.0, 1.14, 1.15, 1.2, 1.12, 1.0, 1.0],
    },
    engine: Engine {
        road_torque: 0.85,
        torque_curve: [
            (600.0, 120.0),
            (1000.0, 165.0),
            (1400.0, 205.0),
            (1700.0, 222.0),
            (2600.0, 222.0),
            (3300.0, 196.0),
            (3800.0, 166.0),
            (4200.0, 128.0),
            (4600.0, 0.0),
        ],
        idle_rpm: 800.0,
        inertia: 0.28,
        friction_base: 22.0,
        friction_per_rpm: 0.016,
    },
    transmission: Transmission {
        ratios: [3.6, 2.09, 1.49, 1.0, 0.69, 0.58],
        reverse: 3.1,
        final_drive: 3.9,
        low_range: 2.6,
        low_range_top_gear: 3,
        efficiency: 0.86,
        shift_ticks: 16.0,
        min_ticks_between_shifts: 40.0,
        converter_capacity: 0.0058,
        stall_multiplication: 1.85,
        lockup_torque: 460.0,
        centre_lock: Lock { slope: 420.0, max: 2600.0 },
        front_diff: Lock { slope: 40.0, max: 260.0 },
        rear_diff: Lock { slope: 160.0, max: 1100.0 },
    },
    crawl: Crawl {
        centre_lock: Lock { slope: 700.0, max: 5000.0 },
        front_diff: Lock { slope: 450.0, max: 2200.0 },
        rear_diff: Lock { slope: 700.0, max: 3600.0 },
        bars: 0.25,
        slip: 1.0,
        ease: 1.6,
        hold: 2400.0,
        descent: 2.6,
    },
    brakes: Brakes { front: 3300.0, rear: 1950.0, handbrake: 3600.0, abs_slip: 0.24 },
    steering: Steering {
        lock: 0.62,
        target_lateral: 6.8,
        slip_allowance: 0.1,
        rate: 1.15,
        return_rate: 1.7,
        caster_held: 0.3,
        caster_free: 0.85,
    },
    stability: Stability { min_speed: 6.0, tolerance: 0.14, gain: 9000.0, max_torque: 2600.0, understeer: 0.0035 },
    pedals: Pedals { throttle_rate: 2.8, throttle_release: 7.0, brake_rate: 4.5, brake_release: 9.0 },
    gear_change_speed: 0.5,
    gear_change_ticks: 12.0,
    range_change_speed: 6.0,
    digging: Digging { rate: 0.028, settle: 0.05, climb_out: 1.1, resistance: 1.35 },
    winch: WinchTuning {
        reach: 12.0,
        break_length: 16.0,
        shortest: 4.0,
        reel_speed: 0.6,
        stiffness: 60000.0,
        damping: 7500.0,
        stall_force: 18000.0,
        max_force: 20000.0,
        anchor_height: 0.28,
        anchor_reach: 2.08,
        crest: 0.35,
    },
    air_drag: 0.8,
    water: WaterTuning { drag_per_metre: 145.0, buoyancy_per_metre: 1500.0 },
    chassis_friction: 0.4,
};

/// Static strut length on level ground, from the spring rate.
pub const STATIC_LENGTH: f64 = TUNING.suspension.droop_length - (TUNING.mass * 9.81) / 4.0 / TUNING.suspension.spring_rate;

/// Wheel order everywhere: front left, front right, rear left, rear right. Left is +X.
pub const WHEEL_POSITIONS: [world::Xz; 4] = [
    world::Xz::new(TUNING.track_width / 2.0, TUNING.wheelbase / 2.0),
    world::Xz::new(-TUNING.track_width / 2.0, TUNING.wheelbase / 2.0),
    world::Xz::new(TUNING.track_width / 2.0, -TUNING.wheelbase / 2.0),
    world::Xz::new(-TUNING.track_width / 2.0, -TUNING.wheelbase / 2.0),
];

#[derive(Clone, Copy, Debug)]
pub struct ChassisBox {
    pub centre: Vec3,
    pub half: Vec3,
}

/// Chassis compound collider, relative to the chassis origin.
pub const CHASSIS_BOXES: [ChassisBox; 2] = [
    ChassisBox { centre: Vec3::new(0.0, 0.42, 0.0), half: Vec3::new(0.8, 0.26, 2.02) },
    ChassisBox { centre: Vec3::new(0.0, 1.02, -0.6), half: Vec3::new(0.7, 0.4, 1.24) },
];

#[derive(Clone, Copy, Debug)]
pub struct WheelGuard {
    pub x: f64,
    pub y: f64,
    pub radius: f64,
}

/// Guards that stop the tyres passing sideways through trees, rocks and other trucks.
pub const WHEEL_GUARD: WheelGuard = WheelGuard { x: 0.66, y: 0.1, radius: 0.29 };

/// Stable fingerprint, so that peers with different handling refuse to play together. It is not the number that the
/// browser game gives: the physics engines differ, so the two could not share a drive anyway.
pub fn tuning_hash() -> String {
    let text = format!("native {TUNING:?} {CHASSIS_BOXES:?} {WHEEL_GUARD:?}");
    let hash = text.bytes().fold(0x811c_9dc5_u32, |h, c| (h ^ u32::from(c)).wrapping_mul(0x0100_0193));
    format!("{hash:08x}")
}
