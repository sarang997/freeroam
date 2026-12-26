//! The patchwork of farms on the plains.
use crate::noise::hash2;

/// What grows on a field in spring.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Crop {
    #[default]
    Wheat = 0,
    Mustard = 1,
    Fallow = 2,
    Ploughed = 3,
    Cane = 4,
    Stubble = 5,
}
pub type CropId = Crop;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Field {
    pub crop: CropId,
    /// 0 to 1, different for each field.
    pub tint: f64,
    /// Metres to the nearest edge of the field, where a low bank runs.
    pub edge: f64,
    /// Metres across the rows that it was sown in.
    pub row: f64,
}

const BLOCK: f64 = 230.0;
/// The fields of the plains lie at a slight angle to the map.
const COS: f64 = 0.9563;
const SIN: f64 = 0.2924;

/// The field at a place on the plains. Blocks of land are divided again and again, as farms are between children.
pub fn field_at(x: f64, z: f64) -> Field {
    let u = x * COS + z * SIN;
    let v = z * COS - x * SIN;
    let (a, b) = ((u / BLOCK).floor(), (v / BLOCK).floor());
    let (mut u0, mut v0, mut u1, mut v1) = (a * BLOCK, b * BLOCK, (a + 1.0) * BLOCK, (b + 1.0) * BLOCK);
    let (a, b) = (a as i32, b as i32);
    let mut id = 1;
    for k in 0..4 {
        let (w, h) = (u1 - u0, v1 - v0);
        if w * h < 5200.0 || (k > 1 && hash2(a * 16 + id, b, 601) < 0.3) {
            break;
        }
        let f = 0.36 + hash2(a * 16 + id, b, 602) * 0.28;
        id *= 2;
        if w > h * (0.8 + hash2(a * 16 + id, b, 603) * 0.5) {
            let at = u0 + w * f;
            if u < at {
                u1 = at;
            } else {
                u0 = at;
                id += 1;
            }
        } else {
            let at = v0 + h * f;
            if v < at {
                v1 = at;
            } else {
                v0 = at;
                id += 1;
            }
        }
    }
    let r = hash2(a * 64 + id, b, 604);
    Field {
        crop: match r {
            r if r < 0.42 => Crop::Wheat,
            r if r < 0.63 => Crop::Mustard,
            r if r < 0.74 => Crop::Cane,
            r if r < 0.84 => Crop::Ploughed,
            r if r < 0.93 => Crop::Stubble,
            _ => Crop::Fallow,
        },
        tint: hash2(a * 64 + id, b, 605),
        edge: (u - u0).min(u1 - u).min(v - v0).min(v1 - v),
        row: if u1 - u0 > v1 - v0 { v } else { u },
    }
}
