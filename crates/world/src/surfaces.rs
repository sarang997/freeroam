//! What the ground is made of, and how tyres behave on it.

/// Kinds of ground. The numbers are those of the original, and they are what byte arrays of surfaces hold.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Surface {
    #[default]
    Gravel = 0,
    Grass = 1,
    Mud = 2,
    Water = 3,
    Timber = 4,
    Rock = 5,
    Bog = 6,
    Tarmac = 7,
    Soil = 8,
    Sand = 9,
    Snow = 10,
    Slush = 11,
    WetTarmac = 12,
    Ice = 13,
}

/// The original calls the number of a surface `SurfaceId`. Here the enum is both.
pub type SurfaceId = Surface;

impl Surface {
    pub const COUNT: usize = 14;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Gravel, Self::Grass, Self::Mud, Self::Water, Self::Timber, Self::Rock, Self::Bog, Self::Tarmac, Self::Soil, Self::Sand, Self::Snow, Self::Slush, Self::WetTarmac, Self::Ice,
    ];

    /// The surface with a number from a byte array. Unknown numbers count as gravel.
    #[inline]
    pub const fn from_u8(v: u8) -> Self {
        if (v as usize) < Self::COUNT { Self::ALL[v as usize] } else { Self::Gravel }
    }

    #[inline]
    pub const fn properties(self) -> &'static SurfaceProperties {
        &SURFACES[self as usize]
    }
}

/// Tyre behaviour on one surface. Loose ground peaks late and falls off little.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SurfaceProperties {
    pub name: &'static str,
    /// Peak friction coefficient at nominal load.
    pub grip: f64,
    /// Share of peak grip that remains when the tyre slides outright.
    pub slide_grip: f64,
    /// Slip ratio at peak longitudinal grip.
    pub peak_slip: f64,
    /// Tangent of the slip angle at peak lateral grip.
    pub peak_angle: f64,
    /// Rolling resistance as a fraction of wheel load.
    pub rolling_resistance: f64,
    /// Force needed to plough through soft ground, as a fraction of wheel load. Momentum carries a truck over what its engine cannot.
    pub plough: f64,
    /// Metres that a wheel can dig itself in by spinning.
    pub sink: f64,
}

#[allow(clippy::too_many_arguments)]
const fn of(name: &'static str, grip: f64, slide_grip: f64, peak_slip: f64, peak_angle: f64, rolling_resistance: f64, plough: f64, sink: f64) -> SurfaceProperties {
    SurfaceProperties { name, grip, slide_grip, peak_slip, peak_angle, rolling_resistance, plough, sink }
}

/// Indexed by `Surface as usize`.
pub const SURFACES: [SurfaceProperties; Surface::COUNT] = [
    of("gravel", 0.78, 0.86, 0.18, 0.2, 0.02, 0.0, 0.0),
    of("grass", 0.62, 0.8, 0.16, 0.2, 0.045, 0.0, 0.0),
    of("mud", 0.42, 0.95, 0.45, 0.38, 0.14, 0.0, 0.0),
    of("creek bed", 0.55, 0.85, 0.22, 0.22, 0.04, 0.0, 0.0),
    of("timber", 0.68, 0.78, 0.11, 0.15, 0.015, 0.0, 0.0),
    of("rock", 0.92, 0.84, 0.11, 0.15, 0.015, 0.0, 0.0),
    of("deep mud", 0.34, 0.95, 0.5, 0.42, 0.1, 0.35, 0.24),
    of("tarmac", 1.0, 0.78, 0.11, 0.14, 0.012, 0.0, 0.0),
    of("earth", 0.66, 0.86, 0.2, 0.22, 0.05, 0.0, 0.0),
    of("river sand", 0.55, 0.94, 0.36, 0.32, 0.11, 0.0, 0.0),
    of("snow", 0.36, 0.86, 0.22, 0.24, 0.06, 0.0, 0.0),
    of("slush", 0.4, 0.9, 0.24, 0.26, 0.09, 0.0, 0.0),
    of("wet tarmac", 0.76, 0.74, 0.1, 0.13, 0.016, 0.0, 0.0),
    of("ice", 0.17, 0.8, 0.06, 0.08, 0.012, 0.0, 0.0),
];
