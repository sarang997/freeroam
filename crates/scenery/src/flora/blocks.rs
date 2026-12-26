//! Pictures of plants in blocks of 4 x 4 texels, as the graphics card reads them, and a file that keeps them between runs.
use super::impostors::{draw_far, plan_far, Far};
use super::shapes::Plant;
use super::sheet::{paint_sheets, Sheet, Sheets};
use crate::ground::squeeze::{bc4, bc7};
use anyhow::{ensure, Context, Result};
use rayon::prelude::*;
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Format {
    /// Colour in sRGB with alpha.
    Bc7Srgb,
    /// Two numbers from 0 to 1.
    Bc5,
}

/// A stack of pictures in blocks of 16 bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct Blocks {
    pub format: Format,
    pub width: u32,
    pub height: u32,
    pub layers: u32,
    /// The largest size first, each with all layers one after another.
    pub levels: Vec<Vec<u8>>,
}

/// What a plant's surface looks like, on leaves or on far cards.
#[derive(Clone, Debug, PartialEq)]
pub struct Skins {
    /// BC7: colour, and cover in alpha, whose edge is at a half.
    pub colour: Blocks,
    /// BC5, half as large: lean toward the right and toward the lower edge, 0.502 being none. The rest of the unit normal points at the
    /// viewer.
    pub lean: Blocks,
    /// BC5, half as large: how much light comes through, and how open the place is to the sky.
    pub light: Blocks,
}

/// Everything painted for plants.
#[derive(Clone, Debug, PartialEq)]
pub struct FloraPictures {
    /// One layer for each `Layer`.
    pub leaves: Skins,
    pub far: Skins,
    /// For each shape.
    pub cards: Vec<Far>,
}

/// Changes whenever anything here is drawn differently, so that old files are not used.
const EDITION: u32 = 1;

impl FloraPictures {
    pub fn make(plants: &[Plant]) -> Self {
        let sheets = paint_sheets();
        let (cards, far) = draw_far(plants, &sheets);
        Self { leaves: Skins::of(&sheets), far: Skins::of(&far), cards }
    }

    /// Reads them from a file. Makes them and writes the file if there is none that fits.
    pub fn load_or_make(file: &Path, plants: &[Plant]) -> Self {
        let mark = mark_of(plants);
        if let Some(found) = std::fs::read(file).ok().and_then(|bytes| Self::read(&bytes, mark, plants).ok()) {
            return found;
        }
        let made = Self::make(plants);
        // Without the file the next start only takes longer, so a full disk is no reason to stop.
        let part = file.with_extension("part");
        let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&part, made.write(mark))).and_then(|()| std::fs::rename(&part, file));
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        made
    }

    fn parts(&self) -> [&Blocks; 6] {
        [&self.leaves.colour, &self.leaves.lean, &self.leaves.light, &self.far.colour, &self.far.lean, &self.far.light]
    }

    fn write(&self, mark: u32) -> Vec<u8> {
        let mut out = mark.to_le_bytes().to_vec();
        self.parts().iter().for_each(|b| b.write(&mut out));
        out
    }

    fn read(bytes: &[u8], mark: u32, plants: &[Plant]) -> Result<Self> {
        let mut rest = bytes;
        ensure!(number(&mut rest)? == mark, "made by another edition");
        let mut next = || Blocks::read(&mut rest);
        let mut skins = || -> Result<Skins> { Ok(Skins { colour: next()?, lean: next()?, light: next()? }) };
        let (leaves, far) = (skins()?, skins()?);
        ensure!(rest.is_empty(), "too long");
        Ok(Self { leaves, far, cards: plan_far(plants).0 })
    }
}

/// A number that differs when the plants or the edition do.
fn mark_of(plants: &[Plant]) -> u32 {
    plants.iter().fold(EDITION, |mark, p| {
        let bytes: &[u8] = bytemuck::cast_slice(&p.near.vertices);
        bytes.iter().fold(mark, |h, b| (h ^ u32::from(*b)).wrapping_mul(16_777_619))
    })
}

pub(crate) fn number(rest: &mut &[u8]) -> Result<u32> {
    let (head, tail) = rest.split_first_chunk::<4>().context("too short")?;
    *rest = tail;
    Ok(u32::from_le_bytes(*head))
}

impl Skins {
    fn of(s: &Sheets) -> Self {
        Self { colour: Blocks::of(&s.colour, None), lean: Blocks::of(&s.shape, Some([0, 1])), light: Blocks::of(&s.shape, Some([2, 3])) }
    }
}

impl Blocks {
    pub(crate) fn write(&self, out: &mut Vec<u8>) {
        for n in [self.format as u32, self.width, self.height, self.layers, self.levels.len() as u32] {
            out.extend(n.to_le_bytes());
        }
        self.levels.iter().for_each(|l| out.extend_from_slice(l));
    }

    /// Packs a sheet, or only two of its channels. Sizes that are less than one block are left out.
    pub(crate) fn of(s: &Sheet, pair: Option<[usize; 2]>) -> Self {
        let levels = s
            .levels
            .iter()
            .enumerate()
            .take_while(|(level, _)| (s.width >> level).min(s.height >> level) >= 4)
            .map(|(level, texels)| {
                let width = s.width as usize >> level;
                texels
                    .par_chunks_exact(width * 16)
                    .flat_map_iter(|row| {
                        (0..width / 4).flat_map(move |x| {
                            let block: [[u8; 4]; 16] = std::array::from_fn(|i| {
                                let o = (i / 4 * width + x * 4 + i % 4) * 4;
                                [row[o], row[o + 1], row[o + 2], row[o + 3]]
                            });
                            match pair {
                                None => bc7(&block),
                                Some(pair) => {
                                    let [a, b] = pair.map(|k| bc4(&block.map(|t| t[k])));
                                    std::array::from_fn(|i| if i < 8 { a[i] } else { b[i - 8] })
                                }
                            }
                        })
                    })
                    .collect()
            })
            .collect();
        Self { format: if pair.is_some() { Format::Bc5 } else { Format::Bc7Srgb }, width: s.width, height: s.height, layers: s.layers, levels }
    }

    pub(crate) fn read(rest: &mut &[u8]) -> Result<Self> {
        let format = if number(rest)? == 0 { Format::Bc7Srgb } else { Format::Bc5 };
        let [width, height, layers, count] = [number(rest)?, number(rest)?, number(rest)?, number(rest)?];
        ensure!(width <= 4096 && height <= 4096 && layers <= 256 && count <= 12, "not a picture");
        let levels = (0..count)
            .map(|level| {
                let size = (width >> level) as usize * (height >> level) as usize * layers as usize;
                let (level, tail) = rest.split_at_checked(size).context("too short")?;
                *rest = tail;
                Ok(level.to_vec())
            })
            .collect::<Result<_>>()?;
        Ok(Self { format, width, height, layers, levels })
    }
}
