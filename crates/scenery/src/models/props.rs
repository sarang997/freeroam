//! Vehicles of other people and everything that stands beside a road: `props.ts` without the drawing.
use super::{detail, glb, mesh_of, picture, Detail, Finish, Kind};
use crate::Picture;
use anyhow::Result;

/// In the order of `VEHICLES` in the simulation.
pub const VEHICLE_NAMES: [&str; 6] = ["bus", "lorry", "jeep", "car", "pickup", "bike"];
pub const WHEEL_NAMES: [&str; 3] = ["wheel_heavy", "wheel_light", "wheel_bike"];
/// In the order of `MODELS` in the world, without the parked vehicles, which are drawn as those above.
pub const MODEL_NAMES: [&str; 39] = [
    "house_a", "house_b", "house_c", "dhaba", "tea", "temple", "shelter", "sign_hairpinLeft", "sign_hairpinRight", "sign_steep", "sign_rocks", "sign_cattle", "sign_horn", "sign_chevronLeft",
    "sign_chevronRight", "slogan0", "slogan1", "slogan2", "slogan3", "sign_village", "sign_bridge", "mile0", "mile1", "mile2", "parapet", "rail", "pole", "bridge_bay", "abutment", "gallery", "flags",
    "cow", "cow_lying", "person_a", "person_b", "person_sit", "hay", "wood", "drywall",
];

/// Vehicles, wheels and roadside models, and the one picture that all of them are painted with.
#[derive(Clone, Debug)]
pub struct Props {
    /// `VEHICLE_NAMES`, then `WHEEL_NAMES`, then `MODEL_NAMES`.
    pub shapes: Vec<Detail>,
    /// Colours that the ones of the vertices are multiplied by.
    pub atlas: Picture,
}

impl Props {
    pub fn load() -> Result<Self> {
        let traffic = || glb::read(include_bytes!("../../assets/traffic.glb"));
        let roadside = || glb::read(include_bytes!("../../assets/roadside.glb"));
        let ((traffic, roadside), atlas) = rayon::join(|| rayon::join(traffic, roadside), || picture(include_bytes!("../../assets/atlas.webp"), true));
        let mut found = traffic?;
        found.extend(roadside?);
        let make = |name: &str| -> Result<Detail> {
            // Flags hang from a cord that sags 0.55 m over 6 m, and move more toward their lower edge.
            let hangs = name.starts_with("flags");
            let mut made = detail(&found, name, |shape| {
                mesh_of(shape, |i| {
                    let [roughness, metalness, kind] = shape.surface[i];
                    let kind = [Kind::Part, Kind::Paint, Kind::Lamp, Kind::Glass, Kind::Cloth][(kind.round() as usize).min(4)];
                    let [x, y, _] = shape.position[i];
                    let loose = if hangs && kind == Kind::Cloth { (-0.55 * (1. - (x / 3.).powi(2)) - y) / 0.4 } else { 0. };
                    Finish { roughness: if kind == Kind::Glass { 0.07 } else { roughness }, metalness, kind, last: (loose.clamp(0., 1.) * 255.).round() as u8 }
                })
            })?;
            super::openness::fill("props", name, &mut made.high);
            super::openness::fill("props", &format!("{name}_low"), &mut made.low);
            Ok(made)
        };
        Ok(Self { shapes: Self::names().map(make).collect::<Result<_>>()?, atlas: atlas? })
    }

    /// The name of each shape, in order.
    pub fn names() -> impl Iterator<Item = &'static str> {
        VEHICLE_NAMES.into_iter().chain(WHEEL_NAMES).chain(MODEL_NAMES)
    }

    /// Where a shape stands in the list. `parked_bus` is the same as `bus`.
    pub fn index_of(name: &str) -> Option<usize> {
        let name = name.strip_prefix("parked_").unwrap_or(name);
        Self::names().position(|n| n == name)
    }

    pub fn get(&self, name: &str) -> Option<&Detail> {
        Some(&self.shapes[Self::index_of(name)?])
    }
}
