//! The tarmac road through the valley. Traffic keeps left, as it does in Himachal.
use crate::noise::{lerp, smoothstep};
use crate::surfaces::{Surface, SurfaceId};
use crate::trail::{distance, lay_trail, nearest_sample, smooth, Trail};
use crate::types::{BoxProp, Vec3};

#[derive(Clone, Debug, PartialEq)]
pub struct Highway {
    pub road: Trail,
    /// Metres from the middle of the road to the middle of a lane.
    pub lane: f64,
    /// Samples between which the road is in the open. Beyond them it runs through the tunnel that joins its two ends.
    pub portals: [usize; 2],
    /// Samples at either end of the bridge deck.
    pub bridge: [usize; 2],
    /// Sample where the trail from camp crosses.
    pub crossing: usize,
}

/// Half the width of the tarmac.
pub const TARMAC: f64 = 3.6;
const LANE: f64 = 1.8;
/// Length of road hidden inside each tunnel mouth.
pub const TUNNEL: usize = 46;

/// The bridge lies exactly along +Z, so its deck needs no turning.
const BRIDGE_X: f64 = 332.0;
const BRIDGE_Z: [f64; 2] = [-240.0, -186.0];

#[rustfmt::skip]
const ROUTE: [[f64; 2]; 52] = [
    // Both tunnel mouths face exactly along X, so passing from one to the other is a plain shift.
    [-452.0, -345.0], [-420.0, -345.0], [-388.0, -345.0], [-356.0, -345.0], [-292.0, -337.0], [-222.0, -344.0], [-146.0, -354.0], [-66.0, -349.0], [4.0, -352.0], [44.0, -350.0], [104.0, -345.0],
    [172.0, -340.0], [236.0, -330.0], [290.0, -308.0], [322.0, -278.0], [332.0, -250.0], [332.0, -232.0], [332.0, -212.0], [332.0, -192.0], [334.0, -168.0], [343.0, -120.0], [352.0, -66.0], [357.0, -26.0],
    // First hairpin, by the river terraces.
    [358.0, -2.0], [361.0, 8.0], [370.0, 13.5], [379.5, 9.0], [383.0, -2.0], [385.0, -30.0], [386.0, -62.0], [386.0, -94.0],
    // Second, above the bridge.
    [386.5, -114.0], [390.0, -124.0], [399.0, -128.5], [408.5, -124.0], [412.0, -114.0], [414.0, -90.0], [416.0, -48.0], [413.0, -6.0], [402.0, 38.0], [383.0, 82.0], [360.0, 108.0],
    // Third, at the village.
    [345.0, 121.0], [338.0, 135.0], [343.0, 149.0], [357.0, 156.0], [374.0, 153.0], [394.0, 145.0], [412.0, 142.0], [434.0, 142.0], [456.0, 142.0], [480.0, 142.0],
];

const CREEK_CLEARANCE: f64 = 4.4;

/// Lays the road. Heights follow set levels, not the land, because a mountain road is cut to an even climb.
pub fn lay_highway(trail: &Trail, creek_level: impl Fn(f64) -> f64) -> Highway {
    let mut road = lay_trail("highway", &ROUTE, TARMAC, 1.0);
    let last = road.count - 1;
    let mut crossing = 0;
    let mut gap = f64::INFINITY;
    let mut meets = 0;
    for i in 0..road.count {
        if road.z[i] > -300.0 {
            continue;
        }
        let k = nearest_sample(trail, road.x[i], road.z[i]);
        let d = distance(trail.x[k], trail.z[k], road.x[i], road.z[i]);
        if d < gap {
            gap = d;
            crossing = i;
            meets = k;
        }
    }
    let bridge = BRIDGE_Z.map(|z| nearest_sample(&road, BRIDGE_X, z));
    let deck = creek_level(BRIDGE_X) + CREEK_CLEARANCE;
    let level = trail.y[meets];
    let levels = [
        (0, level + 5.0),
        (TUNNEL + 20, level + 4.0),
        (crossing - 60, level),
        (crossing + 60, level),
        (bridge[0] - 14, deck),
        (bridge[1] + 14, deck),
        (last - TUNNEL - 40, 84.0),
        (last, 86.0),
    ];
    for pair in levels.windows(2) {
        let ((a, ya), (b, yb)) = (pair[0], pair[1]);
        for i in a..=b {
            road.y[i] = lerp(ya, yb, (i - a) as f64 / (b - a) as f64);
        }
    }
    smooth(&mut road.y, 14, 3);
    // Smoothing must not lift or bend the deck, or the ground where the trail crosses.
    for (i, y) in road.y.iter_mut().enumerate() {
        let from_deck = bridge[0].saturating_sub(i).max(i.saturating_sub(bridge[1]));
        *y = lerp(deck, *y, smoothstep(2.0, 24.0, from_deck as f64));
        *y = lerp(level, *y, smoothstep(6.0, 40.0, i.abs_diff(crossing) as f64));
    }
    Highway { road, lane: LANE, portals: [TUNNEL, last - TUNNEL], bridge, crossing }
}

/// Inside dimensions of the concrete gallery at each tunnel mouth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GallerySize {
    pub half: f64,
    pub height: f64,
    pub length: f64,
    pub wall: f64,
}
pub const GALLERY: GallerySize = GallerySize { half: 4.6, height: 5.6, length: 22.0, wall: 0.4 };

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DeckSize {
    pub half: f64,
    pub thickness: f64,
    pub rail: f64,
}
pub const DECK: DeckSize = DeckSize { half: 3.95, thickness: 0.6, rail: 1.3 };

/// Solid parts of the road that the ground cannot provide. All of them line up with the axes.
pub fn highway_solids(highway: &Highway) -> Vec<BoxProp> {
    let Highway { road, portals, bridge, .. } = highway;
    let mut solids = Vec::new();
    let mut put = |id: String, position: Vec3, half: Vec3, surface: SurfaceId| solids.push(BoxProp { id, position, surface, half, pitch: 0.0, facing: None });
    let deck = road.y[bridge[0]];
    let (from, to) = (road.z[bridge[0]] - 1.0, road.z[bridge[1]] + 1.0);
    let middle = (from + to) / 2.0;
    let reach = (to - from) / 2.0;
    put("bridge-deck".into(), Vec3::new(BRIDGE_X, deck - DECK.thickness / 2.0, middle), Vec3::new(DECK.half, DECK.thickness / 2.0, reach), Surface::Tarmac);
    for side in [1, -1] {
        let at = Vec3::new(BRIDGE_X + f64::from(side) * (DECK.half + 0.12), deck + DECK.rail / 2.0, middle);
        put(format!("bridge-rail{side}"), at, Vec3::new(0.12, DECK.rail / 2.0, reach), Surface::Rock);
    }
    for (end, &i) in portals.iter().enumerate() {
        let length = GALLERY.length as usize;
        let (outward, mouth) = if end == 0 { (1.0, i + length) } else { (-1.0, i - length) };
        let x = road.x[i] + (outward * GALLERY.length) / 2.0;
        let floor = road.y[i].min(road.y[mouth]);
        for side in [1, -1] {
            let at = Vec3::new(x, floor + GALLERY.height / 2.0, road.z[i] + f64::from(side) * (GALLERY.half + GALLERY.wall / 2.0));
            put(format!("gallery-{end}{side}"), at, Vec3::new(GALLERY.length / 2.0, GALLERY.height / 2.0, GALLERY.wall / 2.0), Surface::Rock);
        }
        let roof = Vec3::new(x, floor + GALLERY.height + 0.35, road.z[i]);
        put(format!("gallery-roof-{end}"), roof, Vec3::new(GALLERY.length / 2.0, 0.35, GALLERY.half + GALLERY.wall), Surface::Rock);
    }
    solids
}

/// How far a truck at this place, moving this way along X, is carried by the tunnel. None everywhere else.
pub fn through_tunnel(highway: &Highway, x: f64, z: f64, vx: f64) -> Option<Vec3> {
    let road = &highway.road;
    // Deep enough inside that a camera behind the truck comes out inside the other mouth too.
    let (a, b) = (highway.portals[0] + 11, highway.portals[1] - 11);
    let west = vx < 0.0 && x < road.x[a] && x > road.x[a] - 6.0 && (z - road.z[a]).abs() < GALLERY.half;
    let east = vx > 0.0 && x > road.x[b] && x < road.x[b] + 6.0 && (z - road.z[b]).abs() < GALLERY.half;
    if !west && !east {
        return None;
    }
    let s = if west { 1.0 } else { -1.0 };
    Some(Vec3::new(s * (road.x[b] - road.x[a]), s * (road.y[b] - road.y[a]), s * (road.z[b] - road.z[a])))
}
