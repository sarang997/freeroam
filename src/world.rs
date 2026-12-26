//! Format 1 of Switchback's gzip-compressed world. All dimensions in game metres.
//! Heights are scaled by the source baker, including the fine residuals.
use anyhow::{bail, ensure, Context, Result};
use flate2::read::GzDecoder;
use glam::Vec2;
use std::{collections::HashMap, io::Read};

pub const COARSE: usize = 64;
pub const FINE: usize = 16;
const BLOCK: usize = 64;
const MAX_BYTES: usize = 64 << 20;

pub struct Grid {
    pub heights: Vec<f32>,
    pub cover: Vec<u8>,
}
pub struct World {
    pub version: i32,
    pub origin: Vec2,
    pub width: usize,
    pub height: usize,
    pub coarse: Grid,
    pub across: usize,
    pub blocks: HashMap<usize, Grid>,
    pub roads: Vec<Road>,
    pub rivers: Vec<River>,
    pub lakes: Vec<Lake>,
    pub places: Vec<Place>,
}
pub struct Road {
    pub id: String,
    pub name: String,
    pub ends: [Option<(usize, usize)>; 2],
    pub x: Vec<f32>,
    pub z: Vec<f32>,
    pub y: Vec<f32>,
    pub km: Vec<f32>,
    pub kind: Vec<u8>,
    pub built: Vec<u8>,
}
pub struct River {
    pub name: String,
    pub x: Vec<f32>,
    pub z: Vec<f32>,
    pub level: Vec<f32>,
    pub half: Vec<f32>,
    pub bed: Vec<f32>,
}
pub struct Lake {
    pub level: f32,
    pub rows: Vec<[u32; 3]>,
}
pub struct Place {
    pub name: String,
    pub kind: String,
    pub at: Vec2,
    pub road: usize,
    pub sample: usize,
}

struct Reader<'a>(&'a [u8]);
impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let (v, tail) = self.0.split_at_checked(n).context("truncated world")?;
        self.0 = tail;
        Ok(v)
    }
    fn number(&mut self) -> Result<i32> {
        let mut v = 0_u32;
        for shift in (0..32).step_by(7) {
            let b = self.take(1)?[0];
            ensure!(shift != 28 || b <= 15, "invalid integer");
            v |= ((b & 127) as u32) << shift;
            if b < 128 {
                return Ok(unzig(v));
            }
        }
        bail!("integer overflow")
    }
    fn count(&mut self, max: usize) -> Result<usize> {
        let n = usize::try_from(self.number()?)?;
        ensure!(n <= max, "out-of-bounds length {n}");
        Ok(n)
    }
    fn text(&mut self) -> Result<String> {
        let n = self.count(4096)?;
        Ok(std::str::from_utf8(self.take(n)?)?.into())
    }
    // 16-bit zigzag values, all low bytes followed by all high bytes.
    fn planes(&mut self, n: usize) -> Result<Vec<i32>> {
        let (lo, hi) = self.take(n * 2)?.split_at(n);
        Ok(lo
            .iter()
            .zip(hi)
            .map(|(&l, &h)| unzig(u16::from_le_bytes([l, h]) as u32))
            .collect())
    }
    fn smooth(&mut self, scale: f32) -> Result<Vec<f32>> {
        let n = self.count(1 << 20)?;
        let (mut a, mut b) = (0i32, 0i32);
        (0..n)
            .map(|_| {
                let v = i32::try_from(self.number()? as i64 + 2 * a as i64 - b as i64)?;
                b = a;
                a = v;
                Ok(v as f32 / scale)
            })
            .collect()
    }
    fn runs(&mut self, want: usize) -> Result<Vec<u8>> {
        ensure!(self.count(want)? == want, "bad road run length");
        let mut out = Vec::with_capacity(want);
        while out.len() < want {
            let value = u8::try_from(self.number()?)?;
            let n = self.count(want - out.len())?;
            ensure!(n > 0, "empty run");
            out.resize(out.len() + n, value);
        }
        Ok(out)
    }
    fn join(&mut self) -> Result<Option<(usize, usize)>> {
        let (a, b) = (self.number()?, self.number()?);
        if a < 0 {
            Ok(None)
        } else {
            Ok(Some((a as usize, usize::try_from(b)?)))
        }
    }
    fn road(&mut self) -> Result<Road> {
        let id = self.text()?;
        let name = self.text()?;
        let ends = [self.join()?, self.join()?];
        let x = self.smooth(64.)?;
        let n = x.len();
        let (z, y, km) = (self.smooth(64.)?, self.smooth(64.)?, self.smooth(32.)?);
        ensure!(
            n >= 2 && [z.len(), y.len(), km.len()] == [n; 3],
            "bad road {id}"
        );
        Ok(Road {
            id,
            name,
            ends,
            x,
            z,
            y,
            km,
            kind: self.runs(n)?,
            built: self.runs(n)?,
        })
    }
    fn river(&mut self) -> Result<River> {
        let r = River {
            name: self.text()?,
            x: self.smooth(16.)?,
            z: self.smooth(16.)?,
            level: self.smooth(32.)?,
            half: self.smooth(16.)?,
            bed: self.smooth(16.)?,
        };
        ensure!(
            r.x.len() >= 2
                && [r.z.len(), r.level.len(), r.half.len(), r.bed.len()] == [r.x.len(); 4],
            "bad river"
        );
        Ok(r)
    }
}
fn unzig(u: u32) -> i32 {
    (u >> 1) as i32 ^ -((u & 1) as i32)
}

impl World {
    pub fn load(data: &[u8]) -> Result<Self> {
        let mut bytes = Vec::new();
        GzDecoder::new(data)
            .take(MAX_BYTES as u64 + 1)
            .read_to_end(&mut bytes)?;
        ensure!(bytes.len() <= MAX_BYTES, "world too large");
        let mut r = Reader(&bytes);
        ensure!(r.number()? == 1, "expected format 1");
        let version = r.number()?;
        let origin = Vec2::new(r.number()? as f32, r.number()? as f32);
        let (width, height, across) = (r.count(2048)?, r.count(2048)?, r.count(128)?);
        ensure!(
            width >= 2 && height >= 2 && across > 0 && width * height <= 1_000_000,
            "bad grid dimensions"
        );
        let n = width * height;
        let mut h = r.planes(n)?;
        for k in 0..n {
            let above = if k >= width { h[k - width] } else { 0 };
            let left = if k % width != 0 { h[k - 1] } else { 0 };
            let corner = if k > width && k % width != 0 {
                h[k - width - 1]
            } else {
                0
            };
            h[k] = i32::try_from(h[k] as i64 + above as i64 + left as i64 - corner as i64)?;
        }
        let coarse = Grid {
            heights: h.into_iter().map(|v| v as f32 / 40.).collect(),
            cover: r.take(n)?.to_vec(),
        };
        let count = r.count(4096)?;
        let mut ids = Vec::with_capacity(count);
        let mut id = 0usize;
        for _ in 0..count {
            id = id
                .checked_add_signed(r.number()? as isize)
                .context("block index")?;
            ids.push(id);
        }
        let mut blocks = HashMap::with_capacity(count);
        for &id in &ids {
            let heights = r
                .planes(BLOCK * BLOCK)?
                .into_iter()
                .map(|v| v as f32 / 10.)
                .collect();
            ensure!(
                blocks
                    .insert(
                        id,
                        Grid {
                            heights,
                            cover: vec![]
                        }
                    )
                    .is_none(),
                "duplicate block"
            );
        }
        for id in ids {
            blocks.get_mut(&id).unwrap().cover = r.take(BLOCK * BLOCK)?.to_vec();
        }
        let roads = (0..r.count(4096)?)
            .map(|_| r.road())
            .collect::<Result<Vec<_>>>()?;
        let rivers = (0..r.count(8192)?)
            .map(|_| r.river())
            .collect::<Result<Vec<_>>>()?;
        let mut lakes = vec![];
        for _ in 0..r.count(8192)? {
            let level = r.number()? as f32 / 32.;
            let coords = r.smooth(1.)?;
            ensure!(coords.len() % 3 == 0, "bad lake rows");
            let rows = coords
                .chunks_exact(3)
                .map(|v| [v[0] as u32, v[1] as u32, v[2] as u32])
                .collect();
            lakes.push(Lake { level, rows });
        }
        let mut places = vec![];
        for _ in 0..r.count(32768)? {
            let name = r.text()?;
            let kind = r.text()?;
            let at = Vec2::new(r.number()? as f32, r.number()? as f32);
            let road = r.count(roads.len())?;
            let sample = r.count(roads.get(road).context("unknown road")?.x.len() - 1)?;
            places.push(Place {
                name,
                kind,
                at,
                road,
                sample,
            });
        }
        ensure!(r.0.is_empty() && !places.is_empty(), "bad end of world");
        Ok(Self {
            version,
            origin,
            width,
            height,
            coarse,
            across,
            blocks,
            roads,
            rivers,
            lakes,
            places,
        })
    }
    pub fn extent(&self) -> Vec2 {
        Vec2::new((self.width - 1) as f32, (self.height - 1) as f32) * COARSE as f32
    }
    pub fn find(&self, name: &str) -> Option<usize> {
        self.places
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(name))
    }
    fn fine(&self, x: usize, z: usize) -> Option<(&Grid, usize)> {
        let block = self.blocks.get(&(z / BLOCK * self.across + x / BLOCK))?;
        Some((block, z % BLOCK * BLOCK + x % BLOCK))
    }
    pub fn cover(&self, x: usize, z: usize) -> u8 {
        self.fine(x, z).map_or_else(
            || {
                self.coarse.cover[((z + 2) / 4).min(self.height - 1) * self.width
                    + ((x + 2) / 4).min(self.width - 1)]
            },
            |(b, i)| b.cover[i],
        )
    }
    pub fn residual(&self, x: usize, z: usize) -> f32 {
        self.fine(x, z).map_or(0., |(b, i)| b.heights[i])
    }
    /// Reference height before the game-specific road cuts and procedural relief.
    pub fn smooth_at(&self, point: Vec2) -> f32 {
        let p = (point - self.origin).clamp(Vec2::ZERO, self.extent());
        let coarse = cubic(p / COARSE as f32, |x, z| {
            self.coarse.heights[z.min(self.height - 1) * self.width + x.min(self.width - 1)]
        });
        let q = p / FINE as f32;
        if self.fine(q.x as usize, q.y as usize).is_none() {
            return coarse;
        }
        coarse + cubic(q, |x, z| self.residual(x, z))
    }
}
fn cubic(p: Vec2, fetch: impl Fn(usize, usize) -> f32) -> f32 {
    let weights = |t: f32| {
        [
            -0.5 * t + t * t - 0.5 * t * t * t,
            1. - 2.5 * t * t + 1.5 * t * t * t,
            0.5 * t + 2. * t * t - 1.5 * t * t * t,
            0.5 * t * t * t - 0.5 * t * t,
        ]
    };
    let mut v = 0.;
    for (j, b) in weights(p.y.fract()).into_iter().enumerate() {
        for (i, a) in weights(p.x.fract()).into_iter().enumerate() {
            v += a
                * b
                * fetch(
                    (p.x as usize + i).saturating_sub(1),
                    (p.y as usize + j).saturating_sub(1),
                );
        }
    }
    v
}

impl World {
    pub(crate) fn grid_height(&self, x: usize, z: usize) -> f32 {
        cubic(Vec2::new(x as f32, z as f32) * 0.25, |i, j| {
            self.coarse.heights[j.min(self.height - 1) * self.width + i.min(self.width - 1)]
        }) + self.residual(x, z)
    }
}
