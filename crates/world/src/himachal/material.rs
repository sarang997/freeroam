//! What a wheel feels.
use super::land::{Cover, Land, Survey, FAR};
use super::pack::{Built, RoadKind, ROAD_STEP};
use crate::noise::{js_round, js_sign, value_noise};
use crate::surfaces::Surface;

/// What a wheel feels at one sample of a survey, in dry weather and without snow.
pub fn surface_of(land: &Land, s: &Survey, k: usize) -> Surface {
    let crate::types::Xz { x, z } = s.place(k);
    let gap = f64::from(s.gap[k]);
    if gap < FAR {
        let road = &land.roads[s.road[k] as usize];
        let a = (js_round(f64::from(s.along[k]) / ROAD_STEP) as usize).min(road.count - 1);
        let kind = road.kind[a];
        if gap < 0.0 {
            if kind <= RoadKind::Hill {
                return Surface::Tarmac;
            }
            // Springs keep some hollows of a track soft.
            if kind == RoadKind::Track && road.built[a] == Built::Open && value_noise(x * 0.03, z * 0.03, 411) > 0.79 {
                return Surface::Mud;
            }
            return Surface::Gravel;
        }
        // Crash barriers stand on stony verges, and people have beaten the lay-bys flat.
        let beaten = (f64::from(road.lay[a]) * js_sign(f64::from(s.aside[k]))).max(0.0);
        if gap < if kind.divided() { 1.6 } else { 1.9 } + beaten {
            return Surface::Gravel;
        }
        if road.drift[a] > 0.5 && gap < 9.0 {
            return Surface::Snow;
        }
    }
    let (height, slope) = (f64::from(s.height[k]), f64::from(s.slope[k]));
    if s.shore[k] < 0.0 || f64::from(s.water[k]) > height + 0.03 {
        return Surface::Water;
    }
    if s.bank[k] < 0.0 {
        return if value_noise(x * 0.05, z * 0.05, 412) > 0.62 { Surface::Sand } else { Surface::Gravel };
    }
    if slope > 0.95 {
        return Surface::Rock;
    }
    match land.use_at(x, z, height, slope) {
        Cover::Crops | Cover::Built => Surface::Soil,
        Cover::Bare | Cover::Snow => if slope > 0.6 { Surface::Rock } else { Surface::Gravel },
        Cover::Wetland => Surface::Mud,
        _ => Surface::Grass,
    }
}
