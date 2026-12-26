//! The player's 4x4: `detailed-truck.ts` without the drawing.
use super::{glb, mesh_of, picture, Finish, Kind};
use crate::{Mesh, Picture};
use anyhow::{Context, Result};

/// The parts of the truck. The body's middle is the chassis's, and everything that turns has its own pivot at zero.
#[derive(Clone, Debug)]
pub struct Truck {
    /// Bodywork, lamps and cabin. Its uv lies on `occlusion`.
    pub body: Mesh,
    pub body_low: Mesh,
    /// Windows, drawn last and seen through. Its colour is of no use: glass is almost black and takes the dust.
    pub glass: Mesh,
    /// A wheel whose axle runs along X and whose face points to +X, the left. Right-hand wheels are turned around.
    pub wheel: Mesh,
    pub wheel_low: Mesh,
    /// Behind the wheel. Steers with it but does not spin.
    pub hub: Mesh,
    /// A solid axle that leans with its wheels, along X.
    pub axle: Mesh,
    /// A coil one metre tall that stands on its foot. It is squeezed along Y.
    pub spring: Mesh,
    /// How open the bodywork is to light, in red.
    pub occlusion: Picture,
}

impl Truck {
    pub fn load() -> Result<Self> {
        let (shapes, occlusion) = rayon::join(|| glb::read(include_bytes!("../../assets/truck.glb")), || picture(include_bytes!("../../assets/truck-ao.webp"), false));
        let shapes = shapes?;
        let part = |name: &str| -> Result<Mesh> {
            let shape = shapes.iter().find(|s| s.name == name).with_context(|| format!("truck.glb has no \"{name}\" mesh"))?;
            Ok(mesh_of(shape, |i| {
                let [roughness, metalness, kind] = shape.surface[i];
                match kind.round() as i32 {
                    _ if name == "glass" => Finish { roughness: 0.05, kind: Kind::Glass, ..Finish::default() },
                    1 => Finish { roughness, metalness, kind: Kind::Paint, last: 0 },
                    2 => Finish { roughness, metalness, kind: Kind::Lamp, last: 0 },
                    _ => Finish { roughness, metalness, kind: Kind::Part, last: 0 },
                }
            }))
        };
        let mut truck = Self {
            body: part("body")?, body_low: part("body_low")?, glass: part("glass")?, wheel: part("wheel")?, wheel_low: part("wheel_low")?, hub: part("hub")?, axle: part("axle")?, spring: part("spring")?,
            occlusion: occlusion?,
        };
        for (name, mesh) in truck.parts_mut() {
            super::openness::fill("truck", name, mesh);
        }
        Ok(truck)
    }

    pub fn parts(&self) -> [(&'static str, &Mesh); 8] {
        [
            ("body", &self.body), ("body_low", &self.body_low), ("glass", &self.glass), ("wheel", &self.wheel), ("wheel_low", &self.wheel_low), ("hub", &self.hub), ("axle", &self.axle),
            ("spring", &self.spring),
        ]
    }

    fn parts_mut(&mut self) -> [(&'static str, &mut Mesh); 8] {
        [
            ("body", &mut self.body), ("body_low", &mut self.body_low), ("glass", &mut self.glass), ("wheel", &mut self.wheel), ("wheel_low", &mut self.wheel_low), ("hub", &mut self.hub),
            ("axle", &mut self.axle), ("spring", &mut self.spring),
        ]
    }
}
