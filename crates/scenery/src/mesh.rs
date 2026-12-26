//! Shapes and pictures as the renderer takes them.
use bytemuck::{Pod, Zeroable};

/// One corner of anything that is not ground. 32 bytes.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    /// Unit normal as signed bytes. The fourth is free for its owner.
    pub normal: [i8; 4],
    pub uv: [f32; 2],
    /// sRGB colour, and in alpha whatever its owner's shader makes of it.
    pub colour: [u8; 4],
    /// Free for its owner: usually a surface kind or a layer of a picture.
    pub material: u32,
}

impl Vertex {
    pub fn new(position: [f32; 3], normal: [f32; 3], uv: [f32; 2], colour: [u8; 4], material: u32) -> Self {
        Self { position, normal: pack_normal(normal), uv, colour, material }
    }
}

pub fn pack_normal([x, y, z]: [f32; 3]) -> [i8; 4] {
    let k = 127. / (x * x + y * y + z * z).sqrt().max(1e-9);
    [(x * k).round() as i8, (y * k).round() as i8, (z * k).round() as i8, 0]
}

/// Triangles, wound counter-clockwise when seen from outside.
#[derive(Clone, Debug, Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
}

impl Mesh {
    /// Lowest and highest corner of the box around it.
    pub fn bounds(&self) -> ([f32; 3], [f32; 3]) {
        self.vertices.iter().fold(([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]), |(lo, hi), v| {
            (std::array::from_fn(|i| lo[i].min(v.position[i])), std::array::from_fn(|i| hi[i].max(v.position[i])))
        })
    }
    pub fn append(&mut self, other: &Mesh) {
        let first = self.vertices.len() as u32;
        self.vertices.extend_from_slice(&other.vertices);
        self.indices.extend(other.indices.iter().map(|i| i + first));
    }
}

/// One or more pictures of the same size, four bytes a texel, layer after layer. No smaller copies: the renderer makes them.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    /// Whether colours are sRGB. Data such as normals is not.
    pub srgb: bool,
    pub texels: Vec<u8>,
}
