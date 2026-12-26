//! Atlas's terrain levels: one grid, many sizes. A patch gives way to its four children only after they have collapsed onto
//! its lattice, so that nothing cracks or jumps. Here the children also have to be made first.
use glam::DVec2;

/// Cells along one side of every patch, and metres across the finest one.
pub const GRID: u32 = scenery::ground::tile_maker::SQUARE as u32;
pub const FINEST: f64 = world::TILE;
/// Patches of the last level are 8 km wide.
pub const LEVELS: usize = 8;
/// Levels below this one read sheets made near the player. The others read the map of the whole world.
pub const SHEET_LEVELS: usize = 5;
/// Distance, in widths of a patch, below which it is divided.
const SPLIT: f64 = 1.4;
/// Sheets are asked for a little before they are needed.
const AHEAD: f64 = 0.4;
pub const MORPH_START: f32 = SPLIT as f32 + 1.02;
pub const MORPH_END: f32 = SPLIT as f32 * 2. - 0.01;

/// A square by its level and its place, counted in squares of that level.
pub type Key = (u8, i32, i32);

pub fn width_of(level: usize) -> f64 {
    FINEST * f64::from(1u32 << level)
}

/// What the selection needs to know about sheets. The sheet `(level, x, z)` holds the four children of patch
/// `(level + 1, x, z)`.
pub trait Sheets {
    /// Whether it can be drawn. Also says that it is still of use, and how near it is in widths.
    fn ready(&mut self, sheet: Key, near: f64) -> bool;
}

pub struct Eye {
    pub at: DVec2,
    /// Metres above the highest ground, or 0.
    pub above: f64,
    /// Larger than 1 for finer ground.
    pub detail: f64,
}

/// Every patch of the world between two corners, from near to far in no particular order.
pub fn select(eye: &Eye, lo: DVec2, hi: DVec2, sheets: &mut impl Sheets, out: &mut Vec<Key>) {
    out.clear();
    let w = width_of(LEVELS - 1);
    let (a, b) = ((lo / w).floor(), (hi / w).ceil());
    for z in a.y as i32..b.y as i32 {
        for x in a.x as i32..b.x as i32 {
            visit(eye, lo, hi, (LEVELS as u8 - 1, x, z), sheets, out);
        }
    }
}

fn visit(eye: &Eye, lo: DVec2, hi: DVec2, key: Key, sheets: &mut impl Sheets, out: &mut Vec<Key>) {
    let (level, x, z) = key;
    let w = width_of(level.into());
    let corner = DVec2::new(x.into(), z.into()) * w;
    if corner.cmpge(hi).any() || (corner + w).cmple(lo).any() {
        return;
    }
    let gap = (eye.at - eye.at.clamp(corner, corner + w)).abs().max_element();
    let near = gap.max(eye.above) / (eye.detail * w);
    let child = level.wrapping_sub(1);
    if level > 0 && near < SPLIT + AHEAD {
        let ready = usize::from(child) >= SHEET_LEVELS || sheets.ready((child, x, z), near);
        if ready && near < SPLIT {
            for (dx, dz) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                visit(eye, lo, hi, (child, x * 2 + dx, z * 2 + dz), sheets, out);
            }
            return;
        }
    }
    out.push(key);
}

/// Triangles of a patch with a skirt around it, which hides the seam while a neighbour is still being made. Its corners are
/// numbered row by row, `GRID + 3` to a row.
pub fn indices() -> Vec<u16> {
    let side = (GRID + 3) as u16;
    (0..side - 1)
        .flat_map(|j| (0..side - 1).map(move |i| j * side + i))
        .flat_map(|k| [k, k + side, k + 1, k + 1, k + side, k + side + 1])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct All(bool, usize);
    impl Sheets for All {
        fn ready(&mut self, _: Key, _: f64) -> bool {
            self.1 += 1;
            self.0
        }
    }
    const LO: DVec2 = DVec2::new(-17408., -30528.);
    const HI: DVec2 = DVec2::new(26112., 29184.);

    #[test]
    fn covers_the_world_once_and_neighbours_differ_by_one_level() {
        let eye = Eye { at: DVec2::new(-1372., -13992.), above: 0., detail: 1. };
        let mut out = vec![];
        let mut sheets = All(true, 0);
        select(&eye, LO, HI, &mut sheets, &mut out);
        let find = |p: DVec2| {
            let mut at = out.iter().filter(|k| {
                let w = width_of(k.0.into());
                (p / w).floor() == DVec2::new(k.1.into(), k.2.into())
            });
            let found = at.next().copied();
            assert!(at.next().is_none(), "covered twice at {p}");
            found.expect("a hole")
        };
        assert_eq!(find(eye.at).0, 0);
        for &(level, x, z) in &out {
            let w = width_of(level.into());
            let middle = DVec2::new(f64::from(x) + 0.5, f64::from(z) + 0.5) * w;
            for d in [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y] {
                let p = middle + d * (w * 0.5 + 1.);
                if p.cmpgt(LO).all() && p.cmplt(HI).all() {
                    assert!(find(p).0.abs_diff(level) <= 1);
                }
            }
        }
        assert!(out.len() < 700 && sheets.1 < 128, "{} patches, {} sheets", out.len(), sheets.1);
    }

    #[test]
    fn a_missing_sheet_leaves_the_coarser_patch() {
        let eye = Eye { at: DVec2::ZERO, above: 0., detail: 1. };
        let mut out = vec![];
        select(&eye, LO, HI, &mut All(false, 0), &mut out);
        assert!(out.iter().all(|k| usize::from(k.0) >= SHEET_LEVELS));
    }

    #[test]
    fn children_have_collapsed_before_their_parent_takes_over() {
        let split = std::hint::black_box(SPLIT as f32);
        assert!(split + 1. < MORPH_START && MORPH_START < MORPH_END && MORPH_END < split * 2.);
        assert!(indices().iter().all(|i| u32::from(*i) < (GRID + 3).pow(2)));
    }
}
