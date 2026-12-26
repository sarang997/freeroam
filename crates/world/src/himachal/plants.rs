//! Trees, bushes and boulders.
use super::climate::{dryness_at, REAL_HEIGHT};
use super::fields::{field_at, Crop};
use super::homes::Home;
use super::land::{with_pieces, Cover, Land, Survey};
use super::pack::{Built, RoadKind, ROAD_STEP};
use super::roads::{line_of, sample_of};
use super::signs::{sign_book, Sign};
use super::sites::{sites_of, Site};
use crate::noise::{hash2, js_round, smoothstep, value_noise, NEARLY_A_TURN};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Plant {
    Pine = 0,
    Cedar = 1,
    Fir = 2,
    Birch = 3,
    Broadleaf = 4,
    Eucalyptus = 5,
    Poplar = 6,
    Apple = 7,
    Rhododendron = 8,
    Willow = 9,
    Shrub = 10,
    Boulder = 11,
}
pub type PlantId = Plant;
pub const PLANT_KINDS: usize = 12;

impl Plant {
    pub const ALL: [Self; PLANT_KINDS] = [
        Self::Pine, Self::Cedar, Self::Fir, Self::Birch, Self::Broadleaf, Self::Eucalyptus, Self::Poplar, Self::Apple, Self::Rhododendron, Self::Willow, Self::Shrub, Self::Boulder,
    ];

    /// The kind that number 5 of a plant's row stands for.
    #[inline]
    pub fn from_f32(v: f32) -> Self {
        Self::ALL[(v as usize).min(PLANT_KINDS - 1)]
    }
}

/// Numbers that describe one plant or boulder: x, y, z, height, half its width, kind, turn in radians, and luck from 0 to 1.
pub const PLANT_STRIDE: usize = 8;

/// Lowest and highest of each kind in metres, and half the width as a share of the height. Indexed by `Plant as usize`.
pub const PLANT_SIZE: [[f64; 3]; PLANT_KINDS] = [
    [10.0, 16.5, 0.22], [11.0, 20.0, 0.2], [12.0, 20.0, 0.15], [4.5, 8.0, 0.27], [6.5, 12.5, 0.42], [12.0, 18.5, 0.19], [9.5, 15.5, 0.115], [2.9, 4.2, 0.52], [3.6, 6.5, 0.42], [4.0, 7.0, 0.45], [0.7, 1.7, 0.75],
    [0.3, 1.2, 1.0],
];

/// Metres between the places where something may grow. Whole numbers of them fit on a tile.
const GRID: f64 = 6.4;

/// Trees that suit a place in the woods, by its real height above the sea.
fn woodland(real: f64, lush: f64, r: f64) -> Plant {
    if real < 850.0 {
        return if r < 0.86 - smoothstep(550.0, 850.0, real) * 0.45 {
            Plant::Broadleaf
        } else if real < 550.0 {
            Plant::Eucalyptus
        } else {
            Plant::Pine
        };
    }
    if real < 1750.0 {
        return if r < 0.2 + lush * 0.3 { Plant::Broadleaf } else { Plant::Pine };
    }
    if real < 2850.0 {
        return if r < 0.06 + lush * 0.09 {
            Plant::Rhododendron
        } else if r < 0.2 + lush * 0.12 {
            Plant::Broadleaf
        } else if r < 0.3 && real < 2200.0 {
            Plant::Pine
        } else {
            Plant::Cedar
        };
    }
    if real < 3350.0 {
        return if r < 0.2 + smoothstep(3000.0, 3350.0, real) * 0.4 {
            Plant::Birch
        } else if r < 0.3 {
            Plant::Rhododendron
        } else {
            Plant::Fir
        };
    }
    if r < 0.8 { Plant::Birch } else { Plant::Shrub }
}

/// The inside of a tunnel near which nothing may grow where the ground is thin.
struct Bore {
    x: f64,
    y: f64,
    z: f64,
    reach: f64,
}

/// Everything that grows on a square of the world, and the boulders that lie on it. `s` is a survey that starts at the
/// square's corner and covers all of it. The same place always holds the same plant, whoever asks, and a coarser survey
/// only makes it stand a little higher or lower. Each plant adds `PLANT_STRIDE` numbers to `out`.
pub fn plants_on(land: &Land, s: &Survey, x0: f64, z0: f64, side: f64, homes: &[Home], out: &mut Vec<f32>) {
    let count = js_round(side / GRID) as i32;
    let (i0, j0) = (js_round(x0 / GRID) as i32, js_round(z0 / GRID) as i32);
    let last = s.side as f64 - 1.0;
    let sites: Vec<&Site> = sites_of(land).within(x0 - 36.0, z0 - 36.0, x0 + side + 36.0, z0 + side + 36.0).collect();
    let signs = sign_book(land).within(x0 - VIEW, z0 - VIEW, x0 + side + VIEW, z0 + side + VIEW);
    let bores: Vec<Bore> = with_pieces(|pieces| {
        land.road_index.within(x0 - 14.0, z0 - 14.0, x0 + side + 14.0, z0 + side + 14.0, pieces);
        let bore = |&piece: &u32| {
            let (r, i) = (&land.roads[line_of(piece)], sample_of(piece));
            (r.built[i] == Built::Tunnel || r.built[i + 1] == Built::Tunnel).then(|| Bore { x: r.x[i], y: r.y[i], z: r.z[i], reach: f64::from(r.paved[i]) + 4.0 })
        };
        pieces.iter().filter_map(bore).collect()
    });
    let sample_at = |x: f64, z: f64| {
        let to = |v: f64, from: f64| js_round((v - from) / s.step).max(0.0).min(last) as usize;
        to(z, s.z0) * s.side + to(x, s.x0)
    };
    for j in j0..j0 + count {
        for i in i0..i0 + count {
            let luck = hash2(i, j, 721);
            let mut x = (f64::from(i) + 0.12 + hash2(i, j, 722) * 0.76) * GRID;
            let mut z = (f64::from(j) + 0.12 + hash2(i, j, 723) * 0.76) * GRID;
            let mut k = sample_at(x, z);
            let slope = f64::from(s.slope[k]);
            let mut y = f64::from(s.height[k]);
            let real = y * REAL_HEIGHT;
            let gap = f64::from(s.gap[k]);
            let near_road = s.road[k] >= 0;
            // Trees stand farther back from the wide roads.
            if gap < 1.6
                || (gap < 2.6
                    && near_road
                    && land.roads[s.road[k] as usize].kind.get(js_round(f64::from(s.along[k]) / ROAD_STEP) as usize).is_some_and(|&kind| kind <= RoadKind::Highway))
            {
                continue;
            }
            let (shore, bank) = (f64::from(s.shore[k]), f64::from(s.bank[k]));
            let r = hash2(i, j, 725);
            let mut kind = None;
            let mut scale = 1.0;
            if bank < 0.4 {
                // River beds are full of boulders, and some stand in the current.
                let share = if shore > 0.0 { 0.42 } else if shore > -2.5 { 0.24 } else { 0.07 };
                if luck > share {
                    continue;
                }
                kind = Some(Plant::Boulder);
                scale = 0.55 + if r > 0.86 { 1.5 } else { r * 0.9 };
            } else if f64::from(s.water[k]) > y - 0.05 {
                continue;
            } else {
                let dry = dryness_at(x, z);
                let grove = value_noise(x * 0.018, z * 0.018, 724);
                let cover = land.use_at(x, z, y, slope);
                let lush = (0.5 + (value_noise(x * 0.0061, z * 0.0061, 501) - 0.5) * 1.3 - dry * 0.6).clamp(0.0, 1.0);
                let road = i32::from(s.road[k]);
                let (along, aside) = (f64::from(s.along[k]), s.aside[k]);
                let verge = gap < 13.0 && near_road;
                if verge && real < 480.0 && cover != Cover::Built && hash2((along / 260.0).floor() as i32, road * 2 + i32::from(aside > 0.0), 726) < 0.62 {
                    // Rows planted along the highways of the plains, long ago.
                    if gap > 3.5 && luck < 0.55 {
                        kind = Some(if hash2((along / 520.0).floor() as i32, road, 727) < 0.55 { Plant::Eucalyptus } else { Plant::Broadleaf });
                    } else if luck > 0.9 {
                        kind = Some(Plant::Shrub);
                    }
                } else {
                    match cover {
                        Cover::Trees => {
                            if slope < 1.25 && luck < 0.55 + grove * 0.6 {
                                kind = Some(woodland(real, lush, r));
                            }
                        }
                        Cover::Orchard => {
                            // Rows on their terraces, with a gap here and there.
                            if luck < 0.86 {
                                kind = Some(Plant::Apple);
                                x = (f64::from(i) + 0.5 + (hash2(i, j, 728) - 0.5) * 0.1) * GRID;
                                z = (f64::from(j) + 0.5 + (hash2(i, j, 729) - 0.5) * 0.1) * GRID;
                                k = sample_at(x, z);
                                y = f64::from(s.height[k]);
                                if f64::from(s.gap[k]) < 2.2 {
                                    continue;
                                }
                            } else if luck > 0.97 {
                                kind = Some(Plant::Poplar);
                            }
                        }
                        Cover::Built => {
                            if luck < if real < 480.0 { 0.17 } else { 0.13 } {
                                kind = Some(if dry > 0.35 {
                                    if r < 0.6 { Plant::Poplar } else { Plant::Willow }
                                } else if real < 1500.0 {
                                    Plant::Broadleaf
                                } else if r < 0.55 {
                                    Plant::Cedar
                                } else if r < 0.8 {
                                    Plant::Apple
                                } else {
                                    Plant::Broadleaf
                                });
                            }
                        }
                        Cover::Crops => {
                            if real < 480.0 {
                                let field = field_at(x, z);
                                if field.edge < 2.4 && luck < 0.13 {
                                    kind = Some(if r < 0.6 { Plant::Broadleaf } else { Plant::Eucalyptus });
                                } else if field.crop == Crop::Fallow && luck < 0.8 {
                                    // Some farms grow poplars for matchwood, in straight blocks.
                                    kind = Some(Plant::Poplar);
                                } else if luck > 0.996 {
                                    kind = Some(Plant::Broadleaf);
                                }
                            } else if dry > 0.35 {
                                if luck < 0.1 {
                                    kind = Some(if r < 0.7 { Plant::Poplar } else { Plant::Willow });
                                }
                            } else if luck < 0.075 {
                                kind = Some(if real < 1500.0 {
                                    Plant::Broadleaf
                                } else if r < 0.5 {
                                    Plant::Apple
                                } else {
                                    Plant::Cedar
                                });
                            }
                        }
                        Cover::Shrub => {
                            if luck < 0.5 {
                                kind = Some(Plant::Shrub);
                            } else if luck > 0.95 {
                                kind = Some(woodland(real, lush, r));
                            }
                        }
                        Cover::Grass => {
                            if dry > 0.35 {
                                if luck < 0.03 + grove * 0.05 {
                                    kind = Some(if shore < 24.0 && real < 3700.0 { Plant::Willow } else { Plant::Shrub });
                                }
                            } else if real < 3650.0 && luck < 0.02 + smoothstep(0.55, 0.85, grove) * 0.12 {
                                kind = Some(woodland(real, lush, r));
                            } else if luck < 0.2 && real < 4000.0 {
                                kind = Some(Plant::Shrub);
                            } else if luck > 0.988 {
                                kind = Some(Plant::Boulder);
                            }
                        }
                        Cover::Bare | Cover::Snow | Cover::Moss => {
                            if luck < 0.07 + slope * 0.06 && slope < 0.95 {
                                kind = Some(Plant::Boulder);
                                scale = 0.7 + if r > 0.92 { 1.6 } else { r * 0.7 };
                            } else if dry > 0.2 && luck > 0.965 && real < 4300.0 {
                                kind = Some(Plant::Shrub);
                            }
                        }
                        _ => {}
                    }
                }
                // Bushes and ferns take hold on the banks beside hill roads.
                if kind.is_none() && gap > 2.4 && gap < 15.0 && real > 520.0 && real < 3700.0 && hash2(i, j, 734) < 0.5 * (1.0 - dry * 1.6) + lush * 0.12 {
                    kind = Some(Plant::Shrub);
                }
                // Water keeps the feet of the valleys green.
                if kind.is_none() && shore < 15.0 && bank > 0.5 && real > 900.0 && real < 3600.0 && luck < 0.12 {
                    kind = Some(if real < 1500.0 && dry < 0.3 { Plant::Broadleaf } else { Plant::Willow });
                }
            }
            let Some(kind) = kind else { continue };
            let boulder = kind == Plant::Boulder;
            if !boulder && slope > 1.35 {
                continue;
            }
            // Nothing may hang through the roof of a tunnel near its mouth, where the ground is thin.
            if bores.iter().any(|b| (x - b.x) * (x - b.x) + (z - b.z) * (z - b.z) < b.reach * b.reach && y < b.y + 11.0) {
                continue;
            }
            let [least, most, spread] = PLANT_SIZE[kind as usize];
            let height = (least + (most - least) * hash2(i, j, 730)) * scale * if boulder { 1.0 } else { 1.0 - smoothstep(2900.0, 3700.0, real) * 0.35 };
            let half = height * spread * (0.86 + hash2(i, j, 731) * 0.3);
            if sites.iter().any(|q| (x - q.x) * (x - q.x) + (z - q.z) * (z - q.z) < q.radius * q.radius) {
                continue;
            }
            // Lay-bys are kept clear, and so is the snow beside the ploughed road.
            if gap < 16.0 && s.road[k] >= 0 {
                let r = &land.roads[s.road[k] as usize];
                let a = (js_round(f64::from(s.along[k]) / ROAD_STEP) as usize).min(r.count - 1);
                if f64::from(r.drift[a]) > 0.4 && gap < 7.0 {
                    continue;
                }
                let lay = f64::from(r.lay[a]);
                if lay * f64::from(s.aside[k]) > 0.0 && gap < f64::from(r.level[a]) - f64::from(r.paved[a]) + lay.abs() + half * 0.5 {
                    continue;
                }
            }
            if signs.iter().any(|q| hides(q, x, z, height, half)) {
                continue;
            }
            let walled = |h: &Home| {
                let (dx, dz) = (x - h.x, z - h.z);
                (dx * h.hz - dz * h.hx).abs() < h.wide / 2.0 + 0.9 && (dx * h.hx + dz * h.hz).abs() < h.deep / 2.0 + 1.6
            };
            if homes.iter().any(walled) {
                continue;
            }
            let foot = if boulder { y - height * 0.18 } else { y - 0.15 };
            out.extend([x, foot, z, height, half, f64::from(kind as u8), hash2(i, j, 732) * NEARLY_A_TURN, hash2(i, j, 733)].map(|v| v as f32));
        }
    }
}

/// Metres before a road sign that are kept free, so that it can be read.
const VIEW: f64 = 44.0;

/// Whether a plant would stand between a sign and those who come along the road toward it.
fn hides(sign: &Sign, x: f64, z: f64, height: f64, half: f64) -> bool {
    let (dx, dz) = (x - sign.x, z - sign.z);
    let before = dx * sign.fx + dz * sign.fz;
    if before < -half || before > if sign.up > 0.0 { VIEW } else { 14.0 } || height < sign.up * 0.8 {
        return false;
    }
    let right = dx * sign.fz - dz * sign.fx;
    right > before * 0.06 - sign.wide / 2.0 - half * 0.9 && right < sign.wide / 2.0 + 7.0
}

/// Metres of trunk that a truck can hit, or 0 for plants that give way.
pub fn trunk_of(kind: Plant, height: f64) -> f64 {
    match kind {
        Plant::Shrub | Plant::Boulder => 0.0,
        Plant::Apple | Plant::Willow => 0.1,
        Plant::Broadleaf => 0.03 * height,
        _ => 0.017 * height,
    }
}
