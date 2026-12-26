//! Finds things by the square of the map that they stand in.

/// Numbers of things, sorted by the square that each stands in.
#[derive(Clone, Debug, Default)]
pub(super) struct Cells {
    size: f64,
    /// Row and column of the square, then the number of the thing.
    sorted: Vec<(i32, i32, u32)>,
}

impl Cells {
    /// Things are numbered in the order that they come.
    pub fn new(size: f64, places: impl Iterator<Item = (f64, f64)>) -> Self {
        let cell = |v: f64| (v / size).floor() as i32;
        let mut sorted: Vec<_> = places.enumerate().map(|(n, (x, z))| (cell(z), cell(x), n as u32)).collect();
        sorted.sort_unstable();
        Self { size, sorted }
    }

    /// Everything in the squares that a rectangle touches, row by row, and in order inside each square.
    pub fn touched(&self, x0: f64, z0: f64, x1: f64, z1: f64) -> impl Iterator<Item = usize> + '_ {
        let cell = |v: f64| (v / self.size).floor() as i32;
        let (from, to) = (cell(x0), cell(x1));
        (cell(z0)..=cell(z1)).flat_map(move |j| {
            let start = self.sorted.partition_point(|&(row, column, _)| (row, column) < (j, from));
            self.sorted[start..].iter().take_while(move |&&(row, column, _)| row == j && column <= to).map(|&(.., n)| n as usize)
        })
    }
}
