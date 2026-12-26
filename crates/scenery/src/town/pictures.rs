//! The skins of buildings in blocks of 4 x 4 texels, and a file that keeps them between runs.
use super::sheet::SIDE;
use super::skins::{paint_skins, SKINS};
use crate::flora::{number, Blocks, Sheet};
use crate::Picture;
use anyhow::{ensure, Result};
use rayon::prelude::*;
use std::path::Path;

/// Changes whenever a skin is painted differently, so that old files are not used.
const EDITION: u32 = 0x5457_0001;

#[derive(Clone, Debug, PartialEq)]
pub struct TownPictures {
    /// BC7: colour, and what a place is made of in alpha.
    pub colour: Blocks,
    /// BC5: lean toward growing u and v.
    pub lean: Blocks,
    /// BC5: roughness, and how much light reaches a place.
    pub light: Blocks,
}

impl TownPictures {
    pub fn make() -> Self {
        let skins = paint_skins();
        let (colour, surface) = (smaller(skins.colour), smaller(skins.surface));
        Self { colour: Blocks::of(&colour, None), lean: Blocks::of(&surface, Some([0, 1])), light: Blocks::of(&surface, Some([2, 3])) }
    }

    /// Reads them from a file, or makes them and writes it.
    pub fn load_or_make(file: &Path) -> Self {
        if let Some(found) = std::fs::read(file).ok().and_then(|bytes| Self::read(&bytes).ok()) {
            return found;
        }
        let made = Self::make();
        let mut out = EDITION.to_le_bytes().to_vec();
        [&made.colour, &made.lean, &made.light].into_iter().for_each(|b| b.write(&mut out));
        // Without the file the next start only takes longer.
        let part = file.with_extension("part");
        let written = file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&part, out)).and_then(|()| std::fs::rename(&part, file));
        if written.is_err() {
            let _ = std::fs::remove_file(&part);
        }
        made
    }

    fn read(bytes: &[u8]) -> Result<Self> {
        let mut rest = bytes;
        ensure!(number(&mut rest)? == EDITION, "made by another edition");
        let found = Self { colour: Blocks::read(&mut rest)?, lean: Blocks::read(&mut rest)?, light: Blocks::read(&mut rest)? };
        ensure!(rest.is_empty() && found.colour.layers == SKINS as u32, "another size");
        Ok(found)
    }
}

/// Adds smaller copies down to one block.
fn smaller(p: Picture) -> Sheet {
    let mut levels = vec![p.texels];
    let mut side = SIDE;
    while side > 4 {
        let (above, half) = (levels.last().expect("the first"), side / 2);
        let next = above
            .par_chunks_exact(side * side * 4)
            .flat_map_iter(|layer| {
                (0..half * half * 4).map(move |k| {
                    let (x, y, c) = (k / 4 % half, k / 4 / half, k % 4);
                    let at = |x: usize, y: usize| u32::from(layer[(y * side + x) * 4 + c]);
                    ((at(x * 2, y * 2) + at(x * 2 + 1, y * 2) + at(x * 2, y * 2 + 1) + at(x * 2 + 1, y * 2 + 1) + 2) / 4) as u8
                })
            })
            .collect();
        levels.push(next);
        side = half;
    }
    Sheet { width: p.width, height: p.height, layers: p.layers, srgb: p.srgb, levels }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_keeps_them() {
        let start = std::time::Instant::now();
        let folder = std::env::temp_dir().join(format!("skins{}", std::process::id()));
        let file = folder.join("town.bin");
        let made = TownPictures::load_or_make(&file);
        println!("made in {:.1?}", start.elapsed());
        assert!(TownPictures::read(&std::fs::read(&file).unwrap()).unwrap() == made);
        std::fs::remove_dir_all(folder).unwrap();
        assert_eq!(made.colour.levels.len(), 8);
    }
}
