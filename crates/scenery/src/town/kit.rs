//! Parts that many houses share: windows, doors, shops, railings, tanks. Each is made once and stands in thousands of
//! places. Their fronts look along +Z.
//!
//! Units that fill an opening have their origin at the middle of its lower edge, in the plane of the wall, and are made
//! for bays that are 3 m wide. Whoever places them stretches them to the bay.
use super::mesh::{paint, side::*, Glow, MeshMaker, Paint, Rgb};
use super::skins::{opening_of, Skin};
use crate::mesh::Mesh;
use bytemuck::{Pod, Zeroable};
use std::sync::OnceLock;
use world::STOREY;

/// Width of the bays that units are made for.
pub const BAY: f64 = 3.;

macro_rules! units {
    ($($name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum Unit { $($name),+ }
        impl Unit {
            pub const ALL: &'static [Unit] = &[$(Unit::$name),+];
        }
    };
}
units! {
    WindowModern, WindowWood, WindowSpiti, WindowBrick, Glazing, Door, DoorMetal, Shutter, Shop, Flat, Shade, RailIron,
    RailWood, Post, Joist, Tank, Dish, AirCon, Solar, Meter, Pipe, Crate, Sacks, Pot, Gas, Chair, Brush, Tube, Vent,
}

/// One unit in one place, laid out as the instances of the renderer are.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Pod, Zeroable)]
pub struct Piece {
    /// Metres from the corner of the patch.
    pub at: [f32; 3],
    /// Its [`Unit`].
    pub family: u32,
    pub scale: f32,
    /// Where its front looks: x in the low half and z in the high one, both as signed 16 bits.
    pub heading: u32,
    /// Paint in sRGB from bit 0, for those parts that take it (see `colour` of its vertices), and from bit 24 the luck by
    /// which its window is lit.
    pub paint: u32,
    /// How far it is stretched to its left from bit 0 and up from bit 12, both in 256ths, and from bit 24 how far it leans
    /// back, in millimetres for each metre up.
    pub stretch: u32,
}

impl Piece {
    pub fn new(unit: Unit, at: [f32; 3], (hx, hz): (f64, f64), [wide, tall]: [f64; 2], lean: f64, tint: Rgb, luck: u8) -> Self {
        let half = |v: f64| (v * 32767.).round() as i16 as u16 as u32;
        let part = |v: f64| ((v * 256.).round() as u32).min(4095);
        let [r, g, b] = tint;
        Self {
            at,
            family: unit as u32,
            scale: 1.,
            heading: half(hx) | half(hz) << 16,
            paint: u32::from_le_bytes([r, g, b, luck]),
            stretch: part(wide) | part(tall) << 12 | ((lean * 1000.).round() as u32).min(255) << 24,
        }
    }

    pub fn unit(&self) -> Unit {
        Unit::ALL[self.family as usize]
    }

    /// A corner of its unit, from the corner of the patch.
    pub fn place(&self, [x, y, z]: [f32; 3]) -> [f32; 3] {
        let half = |shift: u32| (self.heading >> shift) as u16 as i16 as f32 / 32767.;
        let (hx, hz) = (half(0), half(16));
        let (x, y) = (x * (self.stretch & 4095) as f32 / 256., y * (self.stretch >> 12 & 4095) as f32 / 256.);
        let z = z - y * (self.stretch >> 24) as f32 / 1000.;
        [self.at[0] + x * hz + z * hx, self.at[1] + y, self.at[2] - x * hx + z * hz]
    }
}

/// A unit for close by and one for farther away.
///
/// Vertices are laid out as those of buildings are, except that alpha of `colour` tells how much of the paint of the
/// piece a part takes, and that `material` holds no number of a building.
pub struct Model {
    pub fine: Mesh,
    pub lean: Mesh,
}

/// All units, in the order of [`Unit::ALL`].
pub fn kit() -> &'static [Model] {
    static KIT: OnceLock<Vec<Model>> = OnceLock::new();
    KIT.get_or_init(|| Unit::ALL.iter().map(|&u| Model { fine: make(u, true), lean: make(u, false) }).collect())
}

const WHITE: Rgb = [255, 255, 255];
const STEEL: Rgb = [168, 172, 176];
const DARK: Rgb = [38, 34, 30];

fn make(unit: Unit, fine: bool) -> Mesh {
    let mut m = MeshMaker::new(1e6);
    m.begin(0., 0., 0., 0., 1., 0);
    match unit {
        Unit::WindowModern => window_modern(&mut m, fine),
        Unit::WindowWood => window_wood(&mut m, fine),
        Unit::WindowSpiti => window_spiti(&mut m, fine),
        Unit::WindowBrick => window_brick(&mut m, fine),
        Unit::Glazing => glazing(&mut m, fine),
        Unit::Door => door(&mut m, fine, false),
        Unit::DoorMetal => door(&mut m, fine, true),
        Unit::Shutter => shutter(&mut m, fine),
        Unit::Shop => shop(&mut m, fine),
        Unit::Flat => flat(&mut m, fine),
        Unit::Shade => shade(&mut m),
        Unit::RailIron => rail_iron(&mut m, fine),
        Unit::RailWood => rail_wood(&mut m, fine),
        Unit::Post => post(&mut m, fine),
        Unit::Joist => painted(&mut m, |m| m.cube([0., 0., 0.09], [0.13, 0.15, 0.3], paint(Skin::PLANKS, WHITE), F | L | R | U | T)),
        Unit::Tank => tank(&mut m, fine),
        Unit::Dish => dish(&mut m, fine),
        Unit::AirCon => air_con(&mut m, fine),
        Unit::Solar => solar(&mut m, fine),
        Unit::Meter => {
            m.cube([0., 0.2, 0.07], [0.3, 0.4, 0.14], paint(Skin::METAL, [176, 180, 176]).gloss(0.4), F | L | R | T | U);
            if fine {
                m.cube([0., 0.25, 0.145], [0.16, 0.12, 0.012], paint(Skin::GLASS, WHITE).gloss(0.8), F);
                m.cube([0.08, 0.7, 0.02], [0.025, 0.6, 0.03], paint(Skin::METAL, DARK), F | L | R);
            }
        }
        Unit::Pipe => pipe(&mut m, fine),
        Unit::Crate => crate_of_fruit(&mut m, fine),
        Unit::Sacks => sacks(&mut m, fine),
        Unit::Pot => pot(&mut m, fine),
        Unit::Gas => {
            let look = paint(Skin::METAL, [186, 44, 36]).gloss(0.5);
            let sides = if fine { 10 } else { 5 };
            m.lathe([0.; 3], &[[0.13, 0.], [0.16, 0.06], [0.16, 0.42], [0.11, 0.52], [0.04, 0.55], [0.005, 0.56]], sides, look);
            if fine {
                m.lathe([0., 0.54, 0.], &[[0.09, 0.], [0.09, 0.1]], 8, look);
                m.lathe([0., 0.5, 0.], &[[0.03, 0.], [0.03, 0.1], [0.002, 0.11]], 6, paint(Skin::METAL, [190, 160, 80]).metal(0.6));
            }
        }
        Unit::Chair => chair(&mut m, fine),
        Unit::Brush => brush(&mut m, fine),
        Unit::Tube => {
            m.cube([0., 0.04, 0.04], [1.24, 0.05, 0.06], paint(Skin::METAL, [220, 220, 214]), F | L | R | T | U);
            m.glow = Glow::Dusk;
            m.cube([0., 0., 0.05], [1.18, 0.035, 0.035], paint(Skin::METAL, [255, 244, 224]), F | L | R | U);
        }
        Unit::Vent => {
            m.cube([0., 0.15, -0.02], [0.44, 0.3, 0.02], paint(Skin::FLAT, DARK), F);
            for k in 0..if fine { 4 } else { 0 } {
                let y = 0.03 + k as f64 * 0.075;
                m.quad([[-0.22, y, 0.02], [0.22, y, 0.02], [0.22, y + 0.06, -0.02], [-0.22, y + 0.06, -0.02]], [0., 0.02, 0.1, 0.], paint(Skin::CONCRETE, [214, 210, 202]));
            }
        }
    }
    m.loose = 0;
    m.done().mesh
}

/// Runs `f` with parts that take the paint of the piece.
fn painted(m: &mut MeshMaker, f: impl FnOnce(&mut MeshMaker)) {
    let before = std::mem::replace(&mut m.loose, 255);
    f(m);
    m.loose = before;
}

/// Size of the opening of a skin in a bay of 3 m.
fn span_of(skin: u32) -> (f64, f64) {
    opening_of(skin).map_or((1., 1.), |o| ((o.right - o.left) * BAY, (o.high - o.low) * STOREY))
}

/// The sides of an opening `w` wide and `h` high that goes `deep` into the wall.
fn reveal(m: &mut MeshMaker, w: f64, h: f64, deep: f64, look: Paint, sill: Paint) {
    let x = w / 2.;
    let (u, v) = (deep / 3., h / 3.);
    m.quad_open([[-x, 0., 0.], [-x, 0., -deep], [-x, h, -deep], [-x, h, 0.]], [0., v, u, 0.], look, [0.62, 0.5]);
    m.quad_open([[x, 0., -deep], [x, 0., 0.], [x, h, 0.], [x, h, -deep]], [0., v, u, 0.], look, [0.62, 0.5]);
    m.quad_open([[-x, h, -deep], [x, h, -deep], [x, h, 0.], [-x, h, 0.]], [0., u, w / 3., 0.], look, [0.4, 0.4]);
    m.quad_open([[-x, 0., 0.], [x, 0., 0.], [x, 0., -deep], [-x, 0., -deep]], [0., u, w / 3., 0.], sill, [0.8, 0.6]);
}

/// Part of the painted picture of an opening, on a flat face at depth `z`. The part runs from 0 to 1 over the opening,
/// from its lower left corner.
fn picture(m: &mut MeshMaker, skin: u32, [x0, y0, x1, y1]: [f64; 4], z: f64, look: Paint, open: f64) {
    let Some(o) = opening_of(skin) else { return };
    let (w, h) = span_of(skin);
    let (u, v) = (o.right - o.left, o.high - o.low);
    let at = [o.left + u * x0, 1. - o.low - v * y0, o.left + u * x1, 1. - o.low - v * y1];
    let (a, b) = ((x0 - 0.5) * w, (x1 - 0.5) * w);
    m.quad_open([[a, y0 * h, z], [b, y0 * h, z], [b, y1 * h, z], [a, y1 * h, z]], at, Paint { skin, ..look }, [open, open * 0.85]);
}

/// A frame of four members around an opening: their width, and from which to which depth they reach.
fn frame(m: &mut MeshMaker, [x0, y0, x1, y1]: [f64; 4], wide: f64, z0: f64, z1: f64, look: Paint) {
    let (z, d) = ((z0 + z1) / 2., z1 - z0);
    let (cx, cy) = ((x0 + x1) / 2., (y0 + y1) / 2.);
    m.cube([x0 + wide / 2., cy, z], [wide, y1 - y0, d], look, F | L);
    m.cube([x1 - wide / 2., cy, z], [wide, y1 - y0, d], look, F | R);
    m.cube([cx, y0 + wide / 2., z], [x1 - x0 - wide * 2., wide, d], look, F | T);
    m.cube([cx, y1 - wide / 2., z], [x1 - x0 - wide * 2., wide, d], look, F | U);
}

fn window_modern(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::WINDOW_MODERN);
    let x = w / 2.;
    painted(m, |m| {
        reveal(m, w, h, 0.17, paint(Skin::PLASTER, WHITE), paint(Skin::CONCRETE, WHITE));
        if fine {
            // A raised band of plaster around the opening.
            let t = paint(Skin::PLASTER, WHITE);
            m.cube([-x - 0.05, h / 2., 0.012], [0.1, h + 0.2, 0.024], t, F | L | R);
            m.cube([x + 0.05, h / 2., 0.012], [0.1, h + 0.2, 0.024], t, F | L | R);
            m.cube([0., h + 0.05, 0.012], [w, 0.1, 0.024], t, F);
        }
    });
    let sill = paint(Skin::CONCRETE, [226, 220, 208]);
    m.cube([0., -0.045, 0.05], [w + 0.26, 0.09, 0.14], sill, F | L | R | T | U);
    if !fine {
        return picture(m, Skin::WINDOW_MODERN, [0., 0., 1., 1.], -0.1, paint(0, WHITE), 0.7);
    }
    let sash = paint(Skin::METAL, [196, 200, 202]).gloss(0.5);
    frame(m, [-x, 0., x, h], 0.05, -0.16, -0.11, sash);
    for k in 0..2 {
        // Sliding sashes run one behind the other.
        let z = -0.15 + k as f64 * 0.018;
        let (a, b) = if k == 0 { (-x + 0.05, 0.02) } else { (-0.02, x - 0.05) };
        frame(m, [a, 0.05, b, h - 0.05], 0.035, z, z + 0.018, sash);
        picture(m, Skin::WINDOW_MODERN, [if k == 0 { 0.05 } else { 0.53 }, 0.06, if k == 0 { 0.47 } else { 0.95 }, 0.95], z + 0.004, paint(0, WHITE), 0.75);
    }
    let bar = paint(Skin::METAL, [222, 219, 209]).gloss(0.4);
    for f in [0.02, 0.34, 0.66, 0.98] {
        m.cube([0., h * f, -0.045], [w, 0.022, 0.012], bar, F | T | U);
    }
    for k in 0..=8 {
        m.cube([-x + 0.02 + (w - 0.04) * k as f64 / 8., h / 2., -0.036], [0.013, h, 0.013], bar, F | L | R);
    }
}

fn window_wood(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::WINDOW_WOOD);
    let x = w / 2.;
    painted(m, |m| reveal(m, w, h, 0.17, paint(Skin::PLASTER, WHITE), paint(Skin::PLANKS, [150, 104, 70])));
    let (dark, light) = (paint(Skin::PLANKS, [142, 94, 60]).gloss(0.25), paint(Skin::PLANKS, [186, 126, 80]).gloss(0.3));
    m.cube([0., -0.05, 0.07], [w + 0.34, 0.08, 0.2], light, F | L | R | T | U);
    if !fine {
        m.cube([0., h + 0.05, 0.03], [w + 0.2, 0.1, 0.06], dark, F | L | R | T | U);
        return picture(m, Skin::WINDOW_WOOD, [0., 0., 1., 1.], -0.08, paint(0, WHITE), 0.7);
    }
    // The outer frame stands proud of the wall, with a small cornice on top.
    for s in [-1., 1.] {
        m.cube([s * (x + 0.045), h / 2., 0.025], [0.09, h, 0.05], dark, F | L | R);
    }
    m.cube([0., h + 0.045, 0.03], [w + 0.2, 0.09, 0.06], dark, F | L | R | T | U);
    m.cube([0., h + 0.11, 0.05], [w + 0.3, 0.04, 0.1], light, F | L | R | T | U);
    for k in 0..2 {
        let (a, b) = (-x + k as f64 * x, -x + (k + 1) as f64 * x);
        frame(m, [a + 0.01, 0.01, b - 0.01, h - 0.01], 0.075, -0.13, -0.07, light);
        for r in 1..3 {
            m.cube([(a + b) / 2., h * r as f64 / 3., -0.1], [x - 0.15, 0.035, 0.04], light, F | T | U);
        }
        let from = k as f64 * 0.5;
        picture(m, Skin::WINDOW_WOOD, [from + 0.06, 0.04, from + 0.44, 0.96], -0.115, paint(0, WHITE), 0.75);
    }
}

fn window_spiti(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::WINDOW_SPITI);
    let x = w / 2.;
    let black = paint(Skin::MUD, [30, 27, 25]);
    // The black surround widens toward its foot. It stands a little proud, around the opening.
    let (top, low) = (x + 0.15, x + 0.29);
    let (y0, y1, z) = (-0.12, h + 0.15, 0.022);
    let edge = |y: f64| low + (top - low) * (y - y0) / (y1 - y0);
    for s in [-1., 1.] {
        let [a, b, c, d] = [[s * edge(y0), y0, z], [s * x, y0, z], [s * x, y1, z], [s * edge(y1), y1, z]];
        m.quad(if s < 0. { [a, b, c, d] } else { [b, a, d, c] }, [0., 0.5, 0.1, 0.], black);
        let [p, q] = [[s * edge(y0), y0, 0.], [s * edge(y1), y1, 0.]];
        m.quad(if s < 0. { [p, a, d, q] } else { [a, p, q, d] }, [0., 0.5, 0.02, 0.], black);
    }
    m.quad([[-x, y0, z], [x, y0, z], [x, 0., z], [-x, 0., z]], [0., 0.05, 0.3, 0.], black);
    m.quad([[-x, h, z], [x, h, z], [x, y1, z], [-x, y1, z]], [0., 0.05, 0.3, 0.], black);
    reveal(m, w, h, 0.2, black, black);
    let (red, joist) = (paint(Skin::PLANKS, [168, 62, 46]).gloss(0.3), paint(Skin::PLANKS, [186, 104, 62]));
    // Two rows of joists under a little roof of slabs and clay.
    let wide = top * 2. + 0.16;
    if fine {
        for r in 0..2 {
            let y = y1 + 0.05 + r as f64 * 0.12;
            for k in 0..9 {
                let at = -wide / 2. + 0.06 + (wide - 0.12) * k as f64 / 8.;
                m.cube([at, y, 0.07 + r as f64 * 0.05], [0.07, 0.07, 0.14 + r as f64 * 0.1], if r == 0 { red } else { joist }, F | L | R | U);
            }
            m.cube([0., y + 0.055, 0.09 + r as f64 * 0.05], [wide, 0.035, 0.2 + r as f64 * 0.1], paint(Skin::PLANKS, [120, 78, 52]), F | L | R | U);
        }
    } else {
        m.cube([0., y1 + 0.1, 0.1], [wide, 0.2, 0.2], red, F | L | R | U);
    }
    m.cube([0., y1 + 0.285, 0.14], [wide + 0.1, 0.09, 0.36], paint(Skin::MUD, [232, 220, 200]), F | L | R | T | U);
    if !fine {
        return picture(m, Skin::WINDOW_SPITI, [0., 0., 1., 1.], -0.1, paint(0, WHITE), 0.65);
    }
    frame(m, [-x, 0., x, h], 0.06, -0.17, -0.1, red);
    m.cube([0., h / 2., -0.13], [0.05, h - 0.12, 0.05], red, F | L | R);
    for r in 1..3 {
        m.cube([0., h * r as f64 / 3., -0.132], [w - 0.12, 0.04, 0.045], red, F | T | U);
    }
    picture(m, Skin::WINDOW_SPITI, [0.05, 0.04, 0.95, 0.96], -0.15, paint(0, WHITE), 0.7);
}

fn window_brick(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::WINDOW_BRICK);
    let x = w / 2.;
    reveal(m, w, h, 0.16, paint(Skin::BRICK, WHITE), paint(Skin::CONCRETE, [206, 200, 188]));
    let band = paint(Skin::CONCRETE, [206, 200, 188]);
    m.cube([0., h + 0.08, 0.012], [w + 0.24, 0.16, 0.024], band, F | T | U | L | R);
    m.cube([0., -0.04, 0.04], [w + 0.16, 0.07, 0.1], band, F | L | R | T | U);
    if !fine {
        return picture(m, Skin::WINDOW_BRICK, [0., 0., 1., 1.], -0.08, paint(0, WHITE), 0.7);
    }
    let green = paint(Skin::PLANKS, [92, 142, 112]).gloss(0.3);
    frame(m, [-x, 0., x, h], 0.05, -0.14, -0.08, green);
    picture(m, Skin::WINDOW_BRICK, [0.51, 0.04, 0.96, 0.96], -0.125, paint(0, WHITE), 0.7);
    // One shutter is closed, and the other folded back against the wall.
    for (a, b, z) in [(-x + 0.05, 0., -0.1), (x + 0.02, x + 0.02 + w * 0.46, 0.05)] {
        let c = (a + b) / 2.;
        m.cube([c, h / 2., z], [b - a, h - 0.1, 0.03], green, F | L | R | T);
        for r in 0..2 {
            m.cube([c, h * (0.27 + r as f64 * 0.46), z + 0.018], [(b - a) * 0.7, h * 0.34, 0.012], paint(Skin::PLANKS, [112, 164, 132]).gloss(0.3), F | T | U);
        }
    }
    let bar = paint(Skin::METAL, [70, 82, 76]);
    for k in 1..6 {
        m.cube([x * k as f64 / 6., h / 2., -0.05], [0.014, h, 0.014], bar, F | L | R);
    }
}

/// Glazed shutters and a lattice between the posts of a gallery. From its floor to the beam above, and `BAY / 2` wide.
fn glazing(m: &mut MeshMaker, fine: bool) {
    let (w, h) = (BAY / 2. - 0.16, 1.44);
    let x = w / 2.;
    let at = [0.03 / 4., 0.68, 0.24, 0.24];
    painted(m, |m| {
        let wood = paint(Skin::PLANKS, WHITE).gloss(0.2);
        if fine {
            frame(m, [-x, 0., x, h], 0.07, -0.04, 0.03, wood);
            m.cube([0., h / 2., 0.], [0.07, h - 0.14, 0.05], wood, F | L | R);
            for k in 0..2 {
                let c = (k as f64 - 0.5) * x;
                m.cube([c, h * 0.62, 0.], [x - 0.1, 0.03, 0.03], wood, F | T | U);
            }
        } else {
            m.cube([0., h - 0.03, 0.], [w, 0.06, 0.06], wood, F | U);
        }
        m.quad_open([[-x, 0., -0.02], [x, 0., -0.02], [x, h, -0.02], [-x, h, -0.02]], at, paint(Skin::WINDOW_KULLU, WHITE), [0.8, 0.65]);
    });
}

fn door(m: &mut MeshMaker, fine: bool, metal: bool) {
    let skin = if metal { Skin::DOOR_METAL } else { Skin::DOOR };
    let (w, h) = span_of(skin);
    let x = w / 2.;
    painted(m, |m| reveal(m, w, h, 0.16, paint(Skin::PLASTER, WHITE), paint(Skin::CONCRETE, WHITE)));
    let (wood, leaf) = if metal {
        (paint(Skin::METAL, [98, 104, 108]).gloss(0.4), paint(Skin::METAL, [104, 142, 158]).gloss(0.5))
    } else {
        (paint(Skin::PLANKS, [128, 84, 54]).gloss(0.25), paint(Skin::PLANKS, [178, 116, 70]).gloss(0.3))
    };
    if !fine {
        for s in [-1., 1.] {
            m.cube([s * (x + 0.04), h / 2., 0.02], [0.08, h, 0.04], wood, F | L | R);
        }
        m.cube([0., h + 0.045, 0.02], [w + 0.16, 0.09, 0.04], wood, F | L | R | T | U);
        return picture(m, skin, [0., 0., 1., 1.], -0.08, paint(0, WHITE), 0.65);
    }
    for s in [-1., 1.] {
        m.cube([s * (x + 0.05), h / 2., 0.025], [0.1, h, 0.05], wood, F | L | R);
    }
    m.cube([0., h + 0.06, 0.03], [w + 0.24, 0.12, 0.06], wood, F | L | R | T | U);
    m.cube([0., 0.02, -0.04], [w, 0.04, 0.16], paint(Skin::CONCRETE, [196, 190, 180]), F | T);
    for k in 0..2 {
        let (a, b) = (-x + k as f64 * x + 0.006, -x + (k + 1) as f64 * x - 0.006);
        let c = (a + b) / 2.;
        m.cube([c, h / 2. + 0.02, -0.11], [b - a, h - 0.04, 0.04], leaf, F | L | R);
        for r in 0..3 {
            let (y, tall) = (h * (r as f64 + 0.5) / 3. + 0.02, h / 3. - 0.16);
            // A raised panel with a slope all around it.
            let (hx, hy) = ((b - a) / 2. - 0.09, tall / 2.);
            let (z0, z1) = (-0.09, -0.07);
            let (ix, iy) = (hx - 0.03, hy - 0.03);
            m.quad([[c - ix, y - iy, z1], [c + ix, y - iy, z1], [c + ix, y + iy, z1], [c - ix, y + iy, z1]], [0., tall / 3., 0.2, 0.], leaf);
            for (p, q) in [([-1., -1.], [1., -1.]), ([1., -1.], [1., 1.]), ([1., 1.], [-1., 1.]), ([-1., 1.], [-1., -1.])] {
                m.quad([[c + p[0] * hx, y + p[1] * hy, z0], [c + q[0] * hx, y + q[1] * hy, z0], [c + q[0] * ix, y + q[1] * iy, z1], [c + p[0] * ix, y + p[1] * iy, z1]], [0., 0.02, 0.2, 0.], leaf);
            }
        }
        let s = if k == 0 { 1. } else { -1. };
        m.cube([s * -0.07, h * 0.47, -0.075], [0.025, 0.2, 0.03], paint(Skin::METAL, [206, 172, 90]).metal(0.7), F | L | R | T | U);
    }
}

fn shutter(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::SHUTTER);
    let x = w / 2.;
    let steel = paint(Skin::METAL, [150, 156, 160]).gloss(0.4);
    reveal(m, w, h, 0.14, paint(Skin::PLASTER, [226, 222, 214]), paint(Skin::CONCRETE, [186, 182, 174]));
    // The drum that it rolls up on hangs behind a sheet above the opening.
    m.cube([0., h + 0.06, 0.05], [w + 0.1, 0.32, 0.18], steel, F | L | R | T | U);
    painted(m, |m| m.quad_open([[-x, 0.05, -0.1], [x, 0.05, -0.1], [x, h, -0.1], [-x, h, -0.1]], [0., h / 3., w / 3., 0.], paint(Skin::SLATS, WHITE).gloss(0.4), [0.8, 0.45]));
    m.cube([0., 0.035, -0.09], [w, 0.07, 0.05], steel, F | T);
    if fine {
        for s in [-1., 1.] {
            m.cube([s * (x - 0.03), h / 2., -0.06], [0.06, h, 0.1], steel, F | L | R);
            m.cube([s * x * 0.55, 0.16, -0.075], [0.16, 0.03, 0.03], paint(Skin::METAL, DARK), F | T | U | L | R);
            m.cube([s * x * 0.8, 0.05, -0.05], [0.06, 0.09, 0.03], paint(Skin::METAL, [190, 160, 70]).metal(0.6), F | T | L | R);
        }
    }
}

/// An open shop: shelves around a small room, a counter, and packets that hang from the lintel.
fn shop(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::SHOP);
    let x = w / 2.;
    let steel = paint(Skin::METAL, [150, 156, 160]).gloss(0.4);
    m.cube([0., h + 0.06, 0.05], [w + 0.1, 0.32, 0.18], steel, F | L | R | T | U);
    m.glow = Glow::Room;
    if !fine {
        reveal(m, w, h, 0.3, paint(Skin::PLASTER, [200, 190, 172]), paint(Skin::CONCRETE, [160, 152, 140]));
        picture(m, Skin::SHOP, [0., 0., 1., 1.], -0.3, paint(0, WHITE), 0.6);
        m.glow = Glow::None;
        return;
    }
    let deep = 1.7;
    let wall = paint(Skin::PLASTER, [196, 204, 190]);
    m.quad_open([[-x, 0., 0.], [x, 0., 0.], [x, 0., -deep], [-x, 0., -deep]], [0., 0.55, 0.9, 0.], paint(Skin::CONCRETE, [172, 160, 146]), [0.6, 0.15]);
    m.quad_open([[-x, h, -deep], [x, h, -deep], [x, h, 0.], [-x, h, 0.]], [0., 0.55, 0.9, 0.], wall, [0.12, 0.35]);
    m.quad_open([[-x, 0., -deep], [x, 0., -deep], [x, h, -deep], [-x, h, -deep]], [0., 0.98, w / 3., 0.98 - h / 3.], paint(Skin::GOODS, WHITE), [0.25, 0.25]);
    // Shelves along both sides, one row behind the other.
    for s in [-1., 1.] {
        let u = deep / 3.;
        let (a, b) = ([s * (x - 0.02), 0., 0.], [s * (x - 0.02), 0., -deep]);
        let [p, q] = if s < 0. { [a, b] } else { [b, a] };
        m.quad_open([p, q, [q[0], h, q[2]], [p[0], h, p[2]]], [0.3, 0.98, 0.3 + u, 0.98 - h / 3.], paint(Skin::GOODS, WHITE), [0.4, 0.3]);
        for k in 0..4 {
            m.cube([s * (x - 0.12), 0.5 + k as f64 * 0.5, -deep / 2.], [0.24, 0.025, deep], paint(Skin::PLANKS, [170, 130, 92]), F | T | if s < 0. { L } else { R });
        }
        m.cube([s * (x - 0.03), h / 2., -0.03], [0.06, h, 0.06], steel, F | L | R);
    }
    // Boxes stand on the lowest shelves behind the counter.
    for k in 0..5 {
        let c = [[196, 70, 48], [224, 178, 70], [66, 128, 96], [80, 116, 176], [230, 224, 206]][k];
        m.cube([-x + 0.3 + k as f64 * 0.5, 1.12, -deep + 0.2], [0.34, 0.3 + (k % 3) as f64 * 0.06, 0.3], paint(Skin::PLASTER, c), F | L | R | T);
    }
    let (c, wide) = (-0.32, w * 0.66);
    m.cube([c, 0.45, -0.42], [wide, 0.9, 0.5], paint(Skin::PLANKS, [176, 124, 80]), F | L | R);
    m.cube([c, 0.92, -0.4], [wide + 0.06, 0.05, 0.6], paint(Skin::PLANKS, [214, 170, 118]).gloss(0.3), F | L | R | T | U);
    // Jars with sweets on the counter, and a till.
    for k in 0..6 {
        let c0 = [[214, 92, 60], [236, 196, 90], [120, 168, 92], [206, 120, 140], [240, 232, 210], [150, 90, 60]][k];
        m.drum([c - wide / 2. + 0.16 + k as f64 * 0.21, 0.945, -0.36], 0.08, 0.2, 6, paint(Skin::METAL, c0).gloss(0.8), 1.);
    }
    m.cube([c + wide / 2. - 0.3, 1.05, -0.45], [0.36, 0.2, 0.3], paint(Skin::METAL, [84, 88, 92]), F | L | R | T);
    // Packets in strips.
    for k in 0..7 {
        let at = -x + 0.2 + k as f64 * (w - 0.4) / 6.;
        let c0 = [[206, 58, 48], [232, 186, 60], [58, 120, 180], [90, 156, 92], [222, 120, 50], [170, 70, 140], [230, 226, 214]][k];
        for q in 0..5 {
            let (y, z) = (h - 0.1 - q as f64 * 0.12, -0.05);
            m.quad_both([[at - 0.045, y - 0.11, z], [at + 0.045, y - 0.11, z + 0.01], [at + 0.045, y, z], [at - 0.045, y, z]], paint(Skin::METAL, c0).gloss(0.6));
        }
    }
    m.glow = Glow::Dusk;
    m.cube([0., h - 0.12, -0.9], [1.1, 0.04, 0.05], paint(Skin::METAL, [255, 246, 226]), F | U | L | R);
    m.glow = Glow::None;
}

/// The balcony of a flat with the room behind it, for a bay of a tower.
fn flat(m: &mut MeshMaker, fine: bool) {
    let (w, h) = span_of(Skin::FLAT);
    let (x, deep) = (w / 2., 0.9);
    painted(m, |m| reveal(m, w, h, deep, paint(Skin::PLASTER, WHITE), paint(Skin::CONCRETE, [206, 200, 190])));
    if fine {
        painted(m, |m| m.quad_open([[-x, 0., -deep], [x, 0., -deep], [x, h, -deep], [-x, h, -deep]], [0., 0.6, 0.76, 0.], paint(Skin::PLASTER, WHITE), [0.5, 0.35]));
        let sash = paint(Skin::METAL, [150, 140, 124]).gloss(0.4);
        for (a, b, low, high) in [(-0.92, -0.06, 0.02, 1.98), (0.3, 1.0, 0.7, 1.75)] {
            frame(m, [a, low, b, high], 0.05, -deep, -deep + 0.06, sash);
            let o = opening_of(Skin::WINDOW_MODERN).map_or([0.; 4], |o| [o.left + 0.03, 1. - o.low - 0.02, o.left + 0.24, 1. - o.high + 0.02]);
            m.quad_open([[a + 0.05, low + 0.05, -deep + 0.02], [b - 0.05, low + 0.05, -deep + 0.02], [b - 0.05, high - 0.05, -deep + 0.02], [a + 0.05, high - 0.05, -deep + 0.02]], o, paint(Skin::WINDOW_MODERN, WHITE), [0.5, 0.4]);
        }
        // Washing on a line.
        for (k, c) in [[196, 78, 62], [226, 214, 190], [74, 118, 168], [220, 176, 74]].into_iter().enumerate() {
            let at = -0.8 + k as f64 * 0.42;
            m.quad_both([[at, 1.2, -0.12], [at + 0.32, 1.22, -0.1], [at + 0.32, 1.72, -0.14], [at, 1.72, -0.14]], paint(Skin::CLOTH, c));
        }
    } else {
        let o = [0.13, 0.7, 0.87, 0.16];
        m.quad_open([[-x, 0., -deep], [x, 0., -deep], [x, h, -deep], [-x, h, -deep]], o, paint(Skin::FLAT, WHITE), [0.5, 0.35]);
    }
    // The slab and its low wall stand out over the street.
    painted(m, |m| {
        let wall = paint(Skin::PLASTER, WHITE);
        let out = 0.55;
        m.box_open([0., 0.33, out - 0.05], [w + 0.2, 1., 0.1], wall, F | L | R, 3., [0.9, 1.]);
        for s in [-1., 1.] {
            m.box_open([s * (x + 0.05), 0.33, out / 2. - 0.05], [0.1, 1., out - 0.1], wall, L | R, 3., [0.9, 1.]);
        }
        if fine {
            m.quad_open([[x, -0.17, out - 0.1], [-x, -0.17, out - 0.1], [-x, 0.83, out - 0.1], [x, 0.83, out - 0.1]], [0., 0.3, 0.8, 0.], wall, [0.5, 0.8]);
        }
    });
    m.cube([0., -0.2, 0.25], [w + 0.24, 0.12, 0.66], paint(Skin::CONCRETE, [204, 198, 188]), F | L | R | T | U);
    m.cube([0., 0.86, 0.5], [w + 0.26, 0.06, 0.16], paint(Skin::CONCRETE, [204, 198, 188]), F | B | L | R | T);
}

/// A slab over a window that keeps sun and rain out, 2 m wide.
fn shade(m: &mut MeshMaker) {
    painted(m, |m| {
        let look = paint(Skin::CONCRETE, WHITE);
        let (x, out) = (1., 0.45);
        m.quad([[-x, 0.06, out], [x, 0.06, out], [x, 0.12, 0.], [-x, 0.12, 0.]], [0., 0.15, 0.67, 0.], look);
        m.quad_open([[-x, 0., 0.], [x, 0., 0.], [x, 0., out], [-x, 0., out]], [0., 0.15, 0.67, 0.], look, [0.4, 0.5]);
        m.quad([[-x, 0., out], [x, 0., out], [x, 0.06, out], [-x, 0.06, out]], [0., 0.02, 0.67, 0.], look);
        m.quad([[-x, 0., 0.], [-x, 0., out], [-x, 0.06, out], [-x, 0.12, 0.]], [0., 0.04, 0.15, 0.], look);
        m.quad([[x, 0., out], [x, 0., 0.], [x, 0.12, 0.], [x, 0.06, out]], [0., 0.04, 0.15, 0.], look);
    });
}

/// One metre of an iron railing. Its foot is on the slab.
fn rail_iron(m: &mut MeshMaker, fine: bool) {
    painted(m, |m| {
        let look = paint(Skin::METAL, WHITE).gloss(0.5);
        if !fine {
            let look = paint(Skin::RAIL_IRON, WHITE).gloss(0.5);
            return m.quad_both([[-0.5, 0., 0.], [0.5, 0., 0.], [0.5, 0.95, 0.], [-0.5, 0.95, 0.]], look);
        }
        m.cube([0., 0.94, 0.], [1., 0.05, 0.05], look, F | B | T | U);
        m.cube([0., 0.1, 0.], [1., 0.03, 0.02], look, F | B | T);
        m.cube([0., 0.72, 0.], [1., 0.025, 0.02], look, F | B | T);
        m.cube([-0.48, 0.47, 0.], [0.04, 0.94, 0.04], look, WALLS);
        for k in 1..8 {
            m.cube([-0.48 + k as f64 * 0.125, 0.41, 0.], [0.016, 0.62, 0.016], look, WALLS);
        }
    });
}

/// One metre of a carved railing.
fn rail_wood(m: &mut MeshMaker, fine: bool) {
    painted(m, |m| {
        let look = paint(Skin::PLANKS, WHITE).gloss(0.2);
        if !fine {
            return m.quad_both([[-0.5, 0., 0.], [0.5, 0., 0.], [0.5, 0.98, 0.], [-0.5, 0.98, 0.]], paint(Skin::RAIL_WOOD, WHITE));
        }
        m.cube([0., 0.96, 0.], [1., 0.08, 0.13], look, F | B | T | U);
        m.cube([0., 0.06, 0.], [1., 0.1, 0.09], look, F | B | T);
        m.cube([0., 0.76, 0.], [1., 0.06, 0.07], look, F | B | T | U);
        // Boards that narrow at their waist, as they are cut in Kullu.
        for k in 0..5 {
            let c = -0.4 + k as f64 * 0.2;
            let widths = [[0.085, 0.11], [0.085, 0.3], [0.045, 0.42], [0.085, 0.54], [0.085, 0.73]];
            for p in widths.windows(2) {
                let [[w0, y0], [w1, y1]] = [p[0], p[1]];
                for z in [0.014, -0.014] {
                    let s = z * 71.43;
                    let at = [0., y1 / 3., 0.06, y0 / 3.];
                    m.quad([[c - w0 * s, y0, z], [c + w0 * s, y0, z], [c + w1 * s, y1, z], [c - w1 * s, y1, z]], [at[0], at[1], at[2], at[3]], look);
                }
            }
        }
    });
}

/// A carved post of a gallery, 2 m high up to the beam, with brackets to both sides.
fn post(m: &mut MeshMaker, fine: bool) {
    painted(m, |m| {
        let look = paint(Skin::PLANKS, WHITE).gloss(0.2);
        if !fine {
            return m.cube([0., 1., 0.], [0.14, 2., 0.14], look, WALLS);
        }
        m.cube([0., 0.1, 0.], [0.18, 0.2, 0.18], look, WALLS | T);
        m.lathe([0., 0.2, 0.], &[[0.06, 0.], [0.085, 0.12], [0.07, 0.3], [0.05, 0.34], [0.062, 0.8], [0.05, 1.1], [0.085, 1.2], [0.05, 1.27]], 6, look);
        m.cube([0., 1.7, 0.], [0.15, 0.6, 0.15], look, WALLS | U);
        for s in [-1., 1.] {
            // Brackets that curve up to the beam.
            let ring = [[0.07, 1.5], [0.2, 1.72], [0.42, 1.88], [0.5, 2.]];
            for z in [0.05, -0.05] {
                let front = z > 0.;
                for p in ring.windows(2) {
                    let [a, b] = [[s * p[0][0], p[0][1], z], [s * p[1][0], p[1][1], z]];
                    let c = [s * p[1][0], 2., z];
                    let d = [s * p[0][0], 2., z];
                    m.quad(if front == (s > 0.) { [a, b, c, d] } else { [b, a, d, c] }, [0., 0.2, 0.1, 0.], look);
                }
            }
            for p in ring.windows(2) {
                let [a, b] = [[s * p[0][0], p[0][1]], [s * p[1][0], p[1][1]]];
                let quad = [[a[0], a[1], -0.05], [b[0], b[1], -0.05], [b[0], b[1], 0.05], [a[0], a[1], 0.05]];
                m.quad(if s > 0. { quad } else { [quad[1], quad[0], quad[3], quad[2]] }, [0., 0.03, 0.1, 0.], look);
            }
        }
    });
}

/// A plastic tank for water. It is ribbed, and nearly always black.
fn tank(m: &mut MeshMaker, fine: bool) {
    painted(m, |m| {
        let look = paint(Skin::METAL, WHITE).gloss(0.45);
        if !fine {
            return m.lathe([0.; 3], &[[0.54, 0.], [0.56, 1.], [0.28, 1.2], [0.01, 1.24]], 8, look);
        }
        let mut profile = vec![[0.5, 0.], [0.55, 0.05]];
        for k in 0..3 {
            let y = 0.12 + k as f64 * 0.3;
            profile.extend([[0.55, y], [0.58, y + 0.06], [0.55, y + 0.13]]);
        }
        profile.extend([[0.55, 1.], [0.4, 1.14], [0.22, 1.2], [0.22, 1.28], [0.19, 1.3], [0.01, 1.31]]);
        m.lathe([0.; 3], &profile, 12, look);
    });
    if fine {
        m.cube([0.5, 0.1, 0.28], [0.03, 0.03, 0.3], paint(Skin::METAL, STEEL).metal(0.5), OPEN);
        m.cube([0.5, -0.4, 0.42], [0.03, 1.03, 0.03], paint(Skin::METAL, [226, 226, 222]), WALLS);
    }
}

fn dish(m: &mut MeshMaker, fine: bool) {
    let steel = paint(Skin::METAL, STEEL).metal(0.4);
    m.cube([0., 0.3, 0.], [0.05, 0.6, 0.05], steel, WALLS);
    // It looks up toward the south at 45 degrees. The bowl is seen from both sides.
    let (n, rings) = if fine { (14, 3) } else { (7, 1) };
    let (sn, cs) = (0.7_f64).sin_cos();
    let at = |r: f64, a: f64| {
        let (x, y, z) = (a.cos() * r, a.sin() * r * 1.08, r * r * 0.55);
        [x, 0.72 + y * cs + z * sn, 0.06 - y * sn + z * cs]
    };
    let look = paint(Skin::METAL, [214, 214, 208]).gloss(0.3);
    for k in 0..n {
        let (a, b) = (k as f64 / n as f64 * std::f64::consts::TAU, (k + 1) as f64 / n as f64 * std::f64::consts::TAU);
        for r in 0..rings {
            let (r0, r1) = (r as f64 / rings as f64 * 0.4, (r + 1) as f64 / rings as f64 * 0.4);
            m.quad([at(r0, b), at(r0, a), at(r1, a), at(r1, b)].map(|p| p), [0., 0.1, 0.1, 0.], look);
            m.quad([at(r0, a), at(r0, b), at(r1, b), at(r1, a)].map(|p| [p[0], p[1] - 0.01, p[2] - 0.01]), [0., 0.1, 0.1, 0.], paint(Skin::METAL, [150, 150, 148]));
        }
    }
    if fine {
        m.beam([0., 0.36, 0.26], [0., 0.88, 0.62], 0.02, 0.02, steel, false);
        m.cube([0., 0.9, 0.64], [0.07, 0.07, 0.12], paint(Skin::METAL, [230, 230, 226]), ALL);
    }
}

fn air_con(m: &mut MeshMaker, fine: bool) {
    let body = paint(Skin::METAL, [226, 224, 214]).gloss(0.3);
    m.cube([0., 0.32, 0.26], [0.84, 0.56, 0.3], body, F | L | R | T | U);
    let grate = paint(Skin::METAL, [70, 72, 72]);
    if !fine {
        return m.cube([-0.12, 0.32, 0.415], [0.44, 0.44, 0.01], grate, F);
    }
    for k in 0..12 {
        let (a, b) = (k as f64 / 12. * std::f64::consts::TAU, (k + 1) as f64 / 12. * std::f64::consts::TAU);
        let p = |a: f64, r: f64, z: f64| [-0.13 + a.cos() * r, 0.32 + a.sin() * r, z];
        m.quad([p(a, 0.24, 0.43), p(b, 0.24, 0.43), p(b, 0.21, 0.43), p(a, 0.21, 0.43)], [0., 0.1, 0.1, 0.], body);
        m.quad([p(a, 0.21, 0.413), p(b, 0.21, 0.413), p(b, 0.04, 0.413), p(a, 0.04, 0.413)], [0., 0.1, 0.1, 0.], grate);
    }
    for s in [-1., 1.] {
        m.cube([s * 0.32, 0.02, 0.22], [0.04, 0.05, 0.42], paint(Skin::METAL, DARK), ALL);
    }
    m.cube([0.45, 0.1, 0.12], [0.03, 0.5, 0.03], paint(Skin::METAL, [210, 208, 200]), WALLS);
}

/// A water heater: glass tubes on a slope below a drum.
fn solar(m: &mut MeshMaker, fine: bool) {
    let steel = paint(Skin::METAL, STEEL).metal(0.4);
    let (low, high, z0, z1) = (0.25, 1.35, 0.8, -0.5);
    if fine {
        for k in 0..12 {
            let x = -0.77 + k as f64 * 0.14;
            m.beam([x, low, z0], [x, high, z1], 0.06, 0.06, paint(Skin::GLASS, [120, 110, 150]).gloss(0.9), false);
        }
    }
    m.quad([[-0.85, low - 0.05, z0], [0.85, low - 0.05, z0], [0.85, high - 0.05, z1], [-0.85, high - 0.05, z1]], [0., 0.6, 0.6, 0.], paint(Skin::GLASS, [130, 120, 170]).gloss(0.9));
    m.cube([0., low - 0.02, z0], [1.8, 0.08, 0.08], steel, ALL);
    // The drum lies across the top.
    let sides = if fine { 12 } else { 6 };
    let look = paint(Skin::METAL, [224, 226, 228]).gloss(0.5);
    let at = |k: usize, x: f64| {
        let (sn, cs) = (k as f64 / sides as f64 * std::f64::consts::TAU).sin_cos();
        [x, high + 0.14 + cs * 0.24, z1 - 0.1 + sn * 0.24]
    };
    for k in 0..sides {
        m.quad([at(k + 1, -0.95), at(k + 1, 0.95), at(k, 0.95), at(k, -0.95)], [0., 0.1, 0.6, 0.], look);
        for s in [-1., 1.] {
            let middle = [s * 0.98, high + 0.14, z1 - 0.1];
            let (a, b) = if s > 0. { (at(k + 1, 0.95), at(k, 0.95)) } else { (at(k, -0.95), at(k + 1, -0.95)) };
            m.quad([a, b, middle, middle], [0., 0.1, 0.1, 0.], look);
        }
    }
    for (x, y, z) in [(-0.8, high, z1 - 0.15), (0.8, high, z1 - 0.15)] {
        m.cube([x, y / 2., z], [0.05, y, 0.05], steel, WALLS);
    }
}

/// One metre of a downpipe.
fn pipe(m: &mut MeshMaker, fine: bool) {
    painted(m, |m| {
        let look = paint(Skin::METAL, WHITE).gloss(0.4);
        let sides = if fine { 6 } else { 4 };
        m.lathe([0., 0., 0.08], &[[0.05, 0.], [0.05, 1.]], sides, look);
    });
}

fn crate_of_fruit(m: &mut MeshMaker, fine: bool) {
    let wood = paint(Skin::PLANKS, [214, 178, 128]);
    let (w, h, d) = (0.56, 0.24, 0.36);
    if !fine {
        m.cube([0., h / 2., 0.], [w, h, d], wood, WALLS);
        return painted(m, |m| m.quad([[-w / 2., h, d / 2.], [w / 2., h, d / 2.], [w / 2., h, -d / 2.], [-w / 2., h, -d / 2.]], [0., 0.2, 0.2, 0.], paint(Skin::PLASTER, WHITE)));
    }
    for k in 0..3 {
        let y = 0.045 + k as f64 * 0.08;
        for (s, faces) in [(1., F | T | B), (-1., B | T | F)] {
            m.cube([0., y, s * d / 2.], [w, 0.065, 0.016], wood, faces);
            // Only the top slats show their upper edge at the ends.
            m.cube([s * w / 2., y, 0.], [0.016, 0.065, d], wood, if k == 2 { L | R | T } else { L | R });
        }
    }
    m.cube([0., 0.03, 0.], [w, 0.02, d], wood, T);
    painted(m, |m| {
        for k in 0..15 {
            let (x, z) = ((k % 5) as f64 * 0.105 - 0.21, (k / 5) as f64 * 0.11 - 0.11);
            let r = 0.05 + (k * 7 % 5) as f64 * 0.002;
            let y = 0.18 + (k * 5 % 3) as f64 * 0.018;
            m.lathe([x, y, z], &[[r * 0.86, -r * 0.5], [r, 0.], [r * 0.8, r * 0.6], [0.004, r]], 5, paint(Skin::METAL, WHITE).gloss(0.5));
        }
    });
}

/// Open sacks of grain and spice.
fn sacks(m: &mut MeshMaker, fine: bool) {
    let sides = if fine { 9 } else { 5 };
    for (k, (x, z, r, c)) in [(-0.24, 0., 0.2, [206, 164, 60]), (0.2, 0.04, 0.21, [178, 92, 52]), (0., -0.32, 0.2, [226, 214, 184])].into_iter().enumerate() {
        let h = 0.46 + k as f64 * 0.04;
        let jute = paint(Skin::CLOTH, [190, 162, 118]);
        if !fine {
            m.lathe([x, 0., z], &[[r * 0.94, 0.], [r * 1.04, h]], sides, jute);
            m.lathe([x, h - 0.02, z], &[[r * 1.04, 0.], [0.005, 0.07]], sides, paint(Skin::CONCRETE, c));
            continue;
        }
        m.lathe([x, 0., z], &[[r * 0.86, 0.], [r * 1.06, h * 0.3], [r, h * 0.86], [r * 1.1, h], [r * 0.94, h]], sides, jute);
        m.lathe([x, h - 0.06, z], &[[r * 0.94, 0.], [r * 0.5, 0.07], [0.005, 0.11]], sides, paint(Skin::CONCRETE, c));
    }
}

/// Flowers in an oil tin or a clay pot.
fn pot(m: &mut MeshMaker, fine: bool) {
    let sides = if fine { 8 } else { 5 };
    painted(m, |m| m.lathe([0.; 3], &[[0.1, 0.], [0.14, 0.22], [0.155, 0.22], [0.155, 0.26], [0.12, 0.26], [0.11, 0.22], [0.005, 0.22]], sides, paint(Skin::CONCRETE, WHITE)));
    let green = [[74, 108, 48], [92, 128, 58], [60, 92, 44]];
    let n = if fine { 11 } else { 4 };
    for k in 0..n {
        let a = k as f64 * 2.4;
        let (sn, cs) = a.sin_cos();
        let (r, y) = (0.05 + (k * 3 % 5) as f64 * 0.028, 0.36 + (k * 7 % 6) as f64 * 0.035);
        let tip = [sn * (r + 0.1), y + 0.07, cs * (r + 0.1)];
        let base = [sn * r * 0.4, 0.22, cs * r * 0.4];
        let w = 0.05;
        m.quad_both([base, [sn * r + cs * w, y, cs * r - sn * w], tip, [sn * r - cs * w, y, cs * r + sn * w]], paint(Skin::CLOTH, green[k % 3]));
        if k % 3 == 0 && fine {
            m.cube([tip[0], tip[1] + 0.02, tip[2]], [0.055, 0.045, 0.055], paint(Skin::CLOTH, [[214, 60, 72], [240, 190, 60], [236, 150, 190], [244, 240, 230]][k / 3 % 4]), OPEN);
        }
    }
}

/// The plastic chair that stands in front of every shop.
fn chair(m: &mut MeshMaker, fine: bool) {
    painted(m, |m| {
        let look = paint(Skin::METAL, WHITE).gloss(0.35);
        m.cube([0., 0.42, 0.], [0.44, 0.03, 0.42], look, ALL);
        m.quad_both([[-0.2, 0.43, -0.2], [0.2, 0.43, -0.2], [0.18, 0.84, -0.3], [-0.18, 0.84, -0.3]], look);
        for (x, z) in [(-0.19, 0.18), (0.19, 0.18), (-0.19, -0.19), (0.19, -0.19)] {
            m.beam([x * 1.08, 0., z * 1.12], [x, 0.41, z], 0.04, 0.03, look, false);
        }
        if fine {
            for s in [-1., 1.] {
                m.cube([s * 0.22, 0.62, 0.], [0.04, 0.025, 0.42], look, ALL);
                m.cube([s * 0.22, 0.52, 0.18], [0.035, 0.2, 0.03], look, WALLS);
            }
        }
    });
}

/// One metre of the firewood and brush along the edge of a roof in Spiti.
fn brush(m: &mut MeshMaker, fine: bool) {
    let stick = |k: usize| paint(Skin::PLANKS, [[124, 94, 66], [148, 118, 86], [104, 78, 56], [160, 136, 108]][k % 4]);
    m.cube([0., 0.13, 0.], [1., 0.26, 0.34], paint(Skin::LOGS, [206, 190, 170]), F | B | T);
    if !fine {
        return;
    }
    for k in 0..26 {
        let r = |n: i32| world::hash2(k as i32, n, 961);
        let (x, y, z) = (r(1) - 0.5, 0.05 + r(2) * 0.36, (r(3) - 0.5) * 0.4);
        let long = 0.24 + r(4) * 0.4;
        // Most lie across the wall, and some stick up.
        let up = if r(5) < 0.25 { 0.24 + r(6) * 0.3 } else { (r(6) - 0.5) * 0.16 };
        let side = (r(7) - 0.5) * 0.7;
        let w = 0.018 + r(8) * 0.024;
        m.beam([x - side * long / 2., y - up / 2. + 0.06, z - long / 2.], [x + side * long / 2., y + up / 2. + 0.06, z + long / 2.], w, w, stick(k), true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_are_sound_and_the_lean_ones_are_cheaper() {
        for (unit, model) in Unit::ALL.iter().zip(kit()) {
            let [fine, lean] = [&model.fine, &model.lean].map(|m| m.indices.len() / 3);
            println!("{unit:?}: {fine} and {lean} triangles");
            assert!(lean > 0 && lean <= fine && fine <= 520 && lean <= 100, "{unit:?}");
            crate::town::check::sound(&model.fine, &format!("{unit:?}"));
            crate::town::check::sound(&model.lean, &format!("lean {unit:?}"));
        }
    }

    #[test]
    fn a_piece_takes_32_bytes() {
        assert_eq!(size_of::<Piece>(), 32);
        let p = Piece::new(Unit::Door, [1., 2., 3.], (1., 0.), [2., 1.], 0.1, [9, 8, 7], 200);
        assert_eq!(p.unit(), Unit::Door);
        // Its front looks along +X, and its left is toward -Z.
        let q = p.place([1., 1., 0.5]);
        assert!((q[0] - 1.4).abs() < 1e-3 && (q[1] - 3.).abs() < 1e-6 && (q[2] - 1.).abs() < 1e-3, "{q:?}");
    }
}
