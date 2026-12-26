//! Reads the meshes of a binary glTF file whose buffers are packed with EXT_meshopt_compression.
//!
//! The `gltf` crate does not hand out what an extension says about a buffer view, so the little that is needed is read
//! here: one primitive for each mesh, no materials, and nodes that do not move their meshes.
use anyhow::{bail, ensure, Context, Result};
use rayon::prelude::*;

/// One mesh as it lies in the file. Attributes that the file lacks are empty.
#[derive(Clone, Debug, Default)]
pub struct Shape {
    pub name: String,
    pub position: Vec<[f32; 3]>,
    pub normal: Vec<[f32; 3]>,
    pub uv: Vec<[f32; 2]>,
    /// Linear red, green, blue and alpha.
    pub colour: Vec<[f32; 4]>,
    /// Roughness, metalness or lamp circuit, and kind.
    pub surface: Vec<[f32; 3]>,
    pub joint: Vec<[f32; 4]>,
    pub gait: Vec<[f32; 4]>,
    pub index: Vec<u32>,
}

pub fn read(glb: &[u8]) -> Result<Vec<Shape>> {
    ensure!(glb.len() > 20 && &glb[..4] == b"glTF", "not a binary glTF file");
    let word = |at: usize| -> Result<usize> { Ok(u32::from_le_bytes(glb.get(at..at + 4).context("the file ends early")?.try_into()?) as usize) };
    let size = word(12)?;
    let json = Json::parse(glb.get(20..20 + size).context("the file ends early")?)?;
    let first = 20 + size + 8;
    let bin = glb.get(first..first + word(first - 8)?).context("the file ends early")?;
    let file = File { json: &json, bin };
    let nodes = json.get("nodes").list();
    nodes.par_iter().filter(|n| n.has("mesh")).map(|n| file.mesh(n).with_context(|| format!("mesh {}", n.get("name").text()))).collect()
}

struct File<'a> {
    json: &'a Json,
    bin: &'a [u8],
}

impl File<'_> {
    fn mesh(&self, node: &Json) -> Result<Shape> {
        ensure!(!["matrix", "translation", "rotation", "scale"].iter().any(|k| node.has(k)), "its node moves it");
        let primitives = self.json.get("meshes").at(node.get("mesh").whole()).get("primitives").list();
        ensure!(primitives.len() == 1, "it has {} parts", primitives.len());
        let attributes = primitives[0].get("attributes");
        let floats = |name: &str| -> Result<Vec<Vec<f32>>> {
            if attributes.has(name) { self.accessor(attributes.get(name).whole()) } else { Ok(Vec::new()) }
        };
        Ok(Shape {
            name: node.get("name").text().to_owned(),
            position: fixed(floats("POSITION")?)?,
            normal: fixed(floats("NORMAL")?)?,
            uv: fixed(floats("TEXCOORD_0")?)?,
            colour: fixed(floats("COLOR_0")?)?,
            surface: fixed(floats("_SURFACE")?)?,
            joint: fixed(floats("_JOINT")?)?,
            gait: fixed(floats("_GAIT")?)?,
            index: self.accessor(primitives[0].get("indices").whole())?.iter().map(|v| v[0] as u32).collect(),
        })
    }

    /// Every element of an accessor, with numbers that stand for shares of one already divided.
    fn accessor(&self, i: usize) -> Result<Vec<Vec<f32>>> {
        let a = self.json.get("accessors").at(i);
        let (bytes, stride) = self.view(a.get("bufferView").whole())?;
        let width = match a.get("type").text() {
            "SCALAR" => 1,
            "VEC2" => 2,
            "VEC3" => 3,
            "VEC4" => 4,
            other => bail!("cannot read {other}"),
        };
        let shares = a.get("normalized").is_true();
        let (size, read): (usize, fn(&[u8]) -> f32) = match (a.get("componentType").whole(), shares) {
            (5126, _) => (4, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])),
            (5125, false) => (4, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f32),
            (5123, false) => (2, |b| f32::from(u16::from_le_bytes([b[0], b[1]]))),
            (5123, true) => (2, |b| f32::from(u16::from_le_bytes([b[0], b[1]])) / 65535.),
            (5122, true) => (2, |b| (f32::from(i16::from_le_bytes([b[0], b[1]])) / 32767.).max(-1.)),
            (5121, false) => (1, |b| f32::from(b[0])),
            (5121, true) => (1, |b| f32::from(b[0]) / 255.),
            (5120, true) => (1, |b| (f32::from(b[0] as i8) / 127.).max(-1.)),
            (kind, _) => bail!("cannot read numbers of kind {kind}"),
        };
        let stride = if stride == 0 { size * width } else { stride };
        let from = a.get("byteOffset").whole();
        let count = a.get("count").whole();
        ensure!(count == 0 || from + stride * (count - 1) + size * width <= bytes.len(), "an accessor runs past its buffer");
        Ok((0..count).map(|k| (0..width).map(|w| read(&bytes[from + k * stride + w * size..])).collect()).collect())
    }

    /// The unpacked bytes of a buffer view, and the bytes from one element to the next.
    fn view(&self, i: usize) -> Result<(Vec<u8>, usize)> {
        let v = self.json.get("bufferViews").at(i);
        let packed = v.get("extensions").get("EXT_meshopt_compression");
        let source = if packed.is_null() { v } else { packed };
        ensure!(source.get("buffer").whole() == 0, "it lies in another file");
        let from = source.get("byteOffset").whole();
        let bytes = self.bin.get(from..from + source.get("byteLength").whole()).context("a view runs past the file")?;
        let stride = source.get("byteStride").whole();
        if packed.is_null() {
            return Ok((bytes.to_vec(), stride));
        }
        let count = packed.get("count").whole();
        let mut out = match (packed.get("mode").text(), stride) {
            ("TRIANGLES", 2) => bytemuck::cast_slice(&meshopt::decode_index_buffer::<u16>(bytes, count)?).to_vec(),
            ("TRIANGLES", 4) => bytemuck::cast_slice(&meshopt::decode_index_buffer::<u32>(bytes, count)?).to_vec(),
            ("ATTRIBUTES", 4) => meshopt::decode_vertex_buffer::<[u8; 4]>(bytes, count)?.concat(),
            ("ATTRIBUTES", 8) => meshopt::decode_vertex_buffer::<[u8; 8]>(bytes, count)?.concat(),
            ("ATTRIBUTES", 12) => meshopt::decode_vertex_buffer::<[u8; 12]>(bytes, count)?.concat(),
            ("ATTRIBUTES", 16) => meshopt::decode_vertex_buffer::<[u8; 16]>(bytes, count)?.concat(),
            (mode, stride) => bail!("cannot unpack {mode} of {stride} bytes"),
        };
        match packed.get("filter").text() {
            "" | "NONE" => {}
            "EXPONENTIAL" => out.chunks_exact_mut(4).for_each(unpack_exponent),
            other => bail!("cannot undo the filter {other}"),
        }
        Ok((out, stride))
    }
}

/// Eight bits of exponent above 24 bits of mantissa, both signed, become an ordinary number.
fn unpack_exponent(b: &mut [u8]) {
    let v = i32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let number = ((v << 8) >> 8) as f32 * ((v >> 24) as f32).exp2();
    b.copy_from_slice(&number.to_le_bytes());
}

fn fixed<const N: usize>(values: Vec<Vec<f32>>) -> Result<Vec<[f32; N]>> {
    values.into_iter().map(|v| <[f32; N]>::try_from(v).ok().context("an attribute has the wrong width")).collect()
}

/// Just enough of JSON for the head of a glTF file. Whatever is missing reads as null, zero or an empty text.
#[derive(Debug, PartialEq)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Map(Vec<(String, Json)>),
}

impl Json {
    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut at = 0;
        Self::value(bytes, &mut at)
    }
    fn get(&self, key: &str) -> &Json {
        match self {
            Json::Map(m) => m.iter().find(|(k, _)| k == key).map_or(&Json::Null, |(_, v)| v),
            _ => &Json::Null,
        }
    }
    fn at(&self, i: usize) -> &Json {
        self.list().get(i).unwrap_or(&Json::Null)
    }
    fn has(&self, key: &str) -> bool {
        !self.get(key).is_null()
    }
    fn is_null(&self) -> bool {
        *self == Json::Null
    }
    fn is_true(&self) -> bool {
        *self == Json::Bool(true)
    }
    fn list(&self) -> &[Json] {
        if let Json::List(l) = self { l } else { &[] }
    }
    fn text(&self) -> &str {
        if let Json::Text(t) = self { t } else { "" }
    }
    fn whole(&self) -> usize {
        if let Json::Number(n) = self { *n as usize } else { 0 }
    }

    /// The next byte that is not a space, without passing it.
    fn peek(b: &[u8], at: &mut usize) -> Result<u8> {
        while b.get(*at).is_some_and(u8::is_ascii_whitespace) {
            *at += 1;
        }
        b.get(*at).copied().context("the description ends early")
    }
    fn value(b: &[u8], at: &mut usize) -> Result<Self> {
        match Self::peek(b, at)? {
            b'{' => {
                *at += 1;
                let mut map = Vec::new();
                while Self::peek(b, at)? != b'}' {
                    if b[*at] == b',' {
                        *at += 1;
                        Self::peek(b, at)?;
                    }
                    let key = Self::string(b, at)?;
                    ensure!(Self::peek(b, at)? == b':', "a colon is missing");
                    *at += 1;
                    map.push((key, Self::value(b, at)?));
                }
                *at += 1;
                Ok(Json::Map(map))
            }
            b'[' => {
                *at += 1;
                let mut list = Vec::new();
                while Self::peek(b, at)? != b']' {
                    if b[*at] == b',' {
                        *at += 1;
                    }
                    list.push(Self::value(b, at)?);
                }
                *at += 1;
                Ok(Json::List(list))
            }
            b'"' => Ok(Json::Text(Self::string(b, at)?)),
            _ => {
                let from = *at;
                while b.get(*at).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.')) {
                    *at += 1;
                }
                Ok(match std::str::from_utf8(&b[from..*at])? {
                    "null" => Json::Null,
                    "true" => Json::Bool(true),
                    "false" => Json::Bool(false),
                    number => Json::Number(number.parse().with_context(|| format!("not a number at {from}"))?),
                })
            }
        }
    }
    fn string(b: &[u8], at: &mut usize) -> Result<String> {
        ensure!(Self::peek(b, at)? == b'"', "a name is missing");
        let from = *at + 1;
        *at = from;
        while *b.get(*at).context("a text has no end")? != b'"' {
            // Names in these files are plain, so an escape is kept as it is written.
            *at += if b[*at] == b'\\' { 2 } else { 1 };
        }
        *at += 1;
        Ok(std::str::from_utf8(&b[from..*at - 1])?.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json() {
        let j = Json::parse(br#" {"a": [1, -2.5e1, {"b": null}], "c": "d", "e": true, "f": {}} "#).unwrap();
        assert_eq!(j.get("a").at(1), &Json::Number(-25.));
        assert_eq!(j.get("a").list().len(), 3);
        assert_eq!((j.get("c").text(), j.get("e").is_true(), j.get("a").at(0).whole()), ("d", true, 1));
        assert!(j.get("nothing").get("at").is_null());
        assert!(Json::parse(b"{\"a\": [1, ").is_err());
    }

    #[test]
    fn unpacks_exponents() {
        for (packed, wanted) in [((-3i32 << 24) | 12, 1.5f32), ((2 << 24) | (0xff_ffff & -5i32), -20.), (0, 0.)] {
            let mut b = packed.to_le_bytes();
            unpack_exponent(&mut b);
            assert_eq!(f32::from_le_bytes(b), wanted);
        }
    }
}
