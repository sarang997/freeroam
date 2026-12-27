//! Road-relative parking shared by any destination. All measurements in metres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ParkingLayout {
    Parallel,
    /// One row of nose-in bays. Aisle and centre are distances beyond the pavement.
    Row {
        group: u8,
        pitch: f64,
        aisle: f64,
        centre: f64,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParkingSpace {
    pub s: f64,
    /// Distance from the pavement to the near edge of the space.
    pub gap: f64,
    pub long: f64,
    pub layout: ParkingLayout,
}

impl ParkingSpace {
    pub fn parallel(s: f64, gap: f64, long: f64) -> Self {
        Self {
            s,
            gap,
            long,
            layout: ParkingLayout::Parallel,
        }
    }

    /// Set out a row along the direction of travel. Leave enough room between
    /// doors for a person, and space for the rear axle to turn from the aisle.
    pub fn row(
        first: f64,
        way: i32,
        group: u8,
        count: usize,
        pitch: f64,
        centre: f64,
    ) -> impl Iterator<Item = Self> {
        let aisle = 3.25;
        let long = 5.4;
        assert!(pitch >= 3.0 && centre >= aisle + 6.5 && way.abs() == 1);
        (0..count).map(move |i| Self {
            s: first + f64::from(way) * pitch * i as f64,
            gap: centre - long / 2.,
            long,
            layout: ParkingLayout::Row {
                group,
                pitch,
                aisle,
                centre,
            },
        })
    }
}
