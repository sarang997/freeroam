//! Vehicles, people, animals and roadside things that were modelled by hand.
//!
//! Every mesh here is laid out in the same way:
//!
//! | Part of a vertex | What it holds |
//! | --- | --- |
//! | `position` | metres, Y up, the front of the model toward +Z and its left toward +X |
//! | `normal` | as everywhere, and in the fourth byte what rounding took from it: see [`fine_normal`] |
//! | `uv` | a place on the atlas ([`Props`]) or on the occlusion map ([`Truck::body`]), from the top left |
//! | `colour` | sRGB, and in alpha how open the place is to the sky |
//! | `material` | a [`Finish`] in four bytes |
mod birds;
pub mod people;
mod finish;
mod glb;
mod openness;
mod props;
mod truck;
mod creatures;

pub use birds::{bird_meshes, BirdLook, BIRDS, BIRD_LOOKS};
pub use creatures::{Creature, Creatures, Limb, CREATURE_NAMES, LIMBS};
pub use finish::{fine_normal, pack_fine_normal, Finish, Kind};
pub use openness::{bake_openness, OPENNESS};
pub use props::{Props, MODEL_NAMES, VEHICLE_NAMES, WHEEL_NAMES};
pub use truck::Truck;

use crate::{Mesh, Picture, Vertex};
use anyhow::{Context, Result};
use glb::Shape;

/// A model for close by, and a simple one for farther away and for shadows.
#[derive(Clone, Debug, Default)]
pub struct Detail {
    pub high: Mesh,
    pub low: Mesh,
}

/// Linear light to the bytes that a picture holds.
fn encode(v: f32) -> u8 {
    let v = v.clamp(0., 1.);
    ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }) * 255.).round() as u8
}

/// Lays a loaded shape out for the graphics card. `finish` says what the surface of a vertex is.
fn mesh_of(shape: &Shape, finish: impl Fn(usize) -> Finish) -> Mesh {
    let vertices = (0..shape.position.len())
        .map(|i| {
            let c = shape.colour.get(i).map_or([1.; 4], |c| *c);
            Vertex {
                position: shape.position[i],
                normal: pack_fine_normal(shape.normal[i]),
                uv: shape.uv.get(i).map_or([0.; 2], |t| *t),
                colour: [encode(c[0]), encode(c[1]), encode(c[2]), 255],
                material: finish(i).pack(),
            }
        })
        .collect();
    Mesh { vertices, indices: shape.index.clone() }
}

/// Takes a shape and its simple version out of a list.
fn detail(shapes: &[Shape], name: &str, make: impl Fn(&Shape) -> Mesh) -> Result<Detail> {
    let find = |name: &str| shapes.iter().find(|s| s.name == name).with_context(|| format!("there is no \"{name}\" model"));
    Ok(Detail { high: make(find(name)?), low: make(find(&format!("{name}_low"))?) })
}

/// Unpacks a WebP picture into one layer of four bytes a texel.
fn picture(webp: &[u8], srgb: bool) -> Result<Picture> {
    let mut decoder = image_webp::WebPDecoder::new(std::io::Cursor::new(webp))?;
    let (width, height) = decoder.dimensions();
    let mut raw = vec![0; decoder.output_buffer_size().context("the picture is too large")?];
    decoder.read_image(&mut raw)?;
    let texels = if decoder.has_alpha() { raw } else { raw.chunks_exact(3).flat_map(|c| [c[0], c[1], c[2], 255]).collect() };
    Ok(Picture { width, height, layers: 1, srgb, texels })
}
