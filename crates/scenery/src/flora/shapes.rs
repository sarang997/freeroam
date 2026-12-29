//! The plants themselves: `shapes.ts`, with branches, twigs and bark in the place of a few cards, and in several forms.
//!
//! A shape is one unit high and its crown reaches about one unit to each side, as in the original, so that a plant is its
//! shape times `(half, height, half)`. Its vertices hold:
//!
//! | Part of a vertex | What it holds |
//! | --- | --- |
//! | `normal` | the way the surface of the crown faces there, not the card. The fourth byte is how much light comes through, 0 to 127 |
//! | `uv` | a place on the picture of its layer. Bark repeats |
//! | `colour` | sRGB that the picture is multiplied by, and in alpha how open the place is to the sky |
//! | `material` | from the lowest byte: the [`Layer`], how far wind moves it with its branch, how much it flutters, and when |
use super::sheet::Layer;
use super::space::{add, cross, mix, sub, unit, V3};
use super::{conifers, leafy};
use crate::{Mesh, Vertex};
use rayon::prelude::*;
use world::hash2;

/// Every plant that is drawn in its own way. Broadleaf trees come in two sorts, and `Mango` is the second.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Model {
    Pine,
    Cedar,
    Fir,
    Birch,
    Broadleaf,
    Eucalyptus,
    Poplar,
    Apple,
    Rhododendron,
    Willow,
    Shrub,
    Mango,
}
pub const MODELS: usize = 12;

impl Model {
    pub const ALL: [Model; MODELS] = [
        Model::Pine, Model::Cedar, Model::Fir, Model::Birch, Model::Broadleaf, Model::Eucalyptus, Model::Poplar, Model::Apple, Model::Rhododendron, Model::Willow, Model::Shrub, Model::Mango,
    ];

    /// Half the width of a model as a share of its height, before each plant differs. The same as `PLANT_SIZE` in the world.
    pub const fn aspect(self) -> f32 {
        [0.22, 0.2, 0.15, 0.27, 0.42, 0.19, 0.115, 0.52, 0.42, 0.45, 0.75, 0.42][self as usize]
    }

    /// In how many forms it comes.
    pub const fn forms(self) -> usize {
        match self {
            Model::Cedar | Model::Fir | Model::Pine | Model::Broadleaf | Model::Shrub | Model::Apple => 3,
            _ => 2,
        }
    }

    /// The first of its forms in the list of all shapes.
    pub const fn first(self) -> usize {
        let mut sum = 0;
        let mut k = 0;
        while k < self as usize {
            sum += Self::ALL[k].forms();
            k += 1;
        }
        sum
    }
}

/// All forms of all models.
pub const SHAPES: usize = Model::Mango.first() + Model::Mango.forms();

/// Which model stands for a plant of one kind, by the number of the kind in the world. `luck` runs from 0 to 1.
pub fn model_of(kind: usize, luck: f64) -> Model {
    let model = Model::ALL[kind.min(Model::Shrub as usize)];
    if model == Model::Broadleaf && luck * 7. - (luck * 7.).floor() < 0.42 { Model::Mango } else { model }
}

/// Which shape a plant takes. In the high desert shrubs are thorns, and on wet ground they are leafy or ferns.
pub fn shape_of(model: Model, luck: f64, dryness: f64) -> usize {
    let own = (luck * 41.).fract();
    let form = match model {
        Model::Shrub if own < 0.12 + dryness * 1.4 => 0,
        // Two in leaf, and one in blossom.
        Model::Apple if luck < world::BLOSSOM => 2,
        Model::Apple => usize::from(own < 0.5),
        Model::Shrub => 1 + usize::from((luck * 173.).fract() < 0.34),
        _ => (own * model.forms() as f64) as usize,
    };
    model.first() + form
}

/// The model and the form of a shape.
pub fn form_of(shape: usize) -> (Model, usize) {
    let model = Model::ALL.into_iter().rev().find(|m| m.first() <= shape).unwrap_or(Model::Pine);
    (model, shape - model.first())
}

/// One form of one model, built from branches in full and in brief.
#[derive(Clone, Debug, Default)]
pub struct Plant {
    pub near: Mesh,
    pub middle: Mesh,
}

/// Builds every shape, in the order of `Model::first`.
pub fn build_plants() -> Vec<Plant> {
    (0..SHAPES).into_par_iter().map(|s| Plant { near: build_plant(s, true), middle: build_plant(s, false) }).collect()
}

/// Builds one shape. `full` is for close by.
pub fn build_plant(shape: usize, full: bool) -> Mesh {
    let (model, form) = form_of(shape);
    let mut m = Maker::new(model as i32 * 8 + form as i32, full);
    match model {
        Model::Pine => conifers::pine(&mut m, form),
        Model::Cedar => conifers::cedar(&mut m, form),
        Model::Fir => conifers::fir(&mut m, form),
        Model::Shrub => leafy::shrub(&mut m, form),
        _ => leafy::tree(&mut m, model, form),
    }
    m.done(model.aspect())
}

/// One corner before it is packed. Places are in true proportions, with the height of the plant as one.
#[derive(Clone, Copy, Debug)]
pub struct Corner {
    pub at: V3,
    pub normal: V3,
    pub uv: [f32; 2],
    /// Colour as shares of 1, in sRGB.
    pub tint: V3,
    pub open: f32,
    pub through: f32,
    pub sway: f32,
    pub flutter: f32,
}

/// Gathers triangles.
pub struct Maker {
    mesh: Mesh,
    seed: i32,
    pub full: bool,
}

impl Maker {
    pub fn new(seed: i32, full: bool) -> Self {
        Self { mesh: Mesh::default(), seed: 3000 + seed, full }
    }

    /// The same number from 0 to 1 for the same question about the same thing.
    pub fn luck(&self, thing: usize, question: i32) -> f32 {
        hash2(thing as i32, question, self.seed) as f32
    }
    pub fn between(&self, thing: usize, question: i32, a: f32, b: f32) -> f32 {
        a + (b - a) * self.luck(thing, question)
    }

    /// `beat` sets when it moves, from 0 to 1.
    pub fn corner(&mut self, c: &Corner, layer: Layer, beat: f32) -> u32 {
        let byte = |v: f32| (v.clamp(0., 1.) * 255.).round() as u8;
        let mut v = Vertex::new(c.at, c.normal, c.uv, [byte(c.tint[0]), byte(c.tint[1]), byte(c.tint[2]), byte(c.open)], u32::from_le_bytes([layer as u8, byte(c.sway), byte(c.flutter), byte(beat)]));
        v.normal[3] = (c.through.clamp(0., 1.) * 127.).round() as i8;
        self.mesh.vertices.push(v);
        self.mesh.vertices.len() as u32 - 1
    }

    pub fn triangle(&mut self, a: u32, b: u32, c: u32) {
        self.mesh.indices.extend([a, b, c]);
    }

    /// A grid of corners that were made row by row, `across` to a row.
    pub fn grid(&mut self, first: u32, across: u32, rows: u32) {
        for r in 0..rows - 1 {
            for c in 0..across - 1 {
                let a = first + r * across + c;
                self.triangle(a, a + across, a + 1);
                self.triangle(a + 1, a + across, a + across + 1);
            }
        }
    }

    /// A tapered tube through a list of points, wrapped in bark. `girth` is how often the picture goes around, and
    /// `tall` how much of the height one picture covers.
    #[allow(clippy::too_many_arguments)]
    pub fn tube(&mut self, points: &[V3], radii: &[f32], sides: u32, layer: Layer, tint: V3, girth: f32, tall: f32, sway: impl Fn(V3) -> f32, open: impl Fn(V3) -> f32) {
        let first = self.mesh.vertices.len() as u32;
        let mut across = [1., 0., 0.];
        let mut up = 0.;
        for (k, at) in points.iter().enumerate() {
            let along = unit(sub(points[(k + 1).min(points.len() - 1)], points[k.max(1) - 1]));
            // Each ring is turned as little as can be from the last, so that the bark does not twist.
            let side = add(across, along, -super::space::dot(across, along));
            across = if super::space::length(side) > 0.05 { unit(side) } else { unit(cross(along, [0., 0.3, 1.])) };
            let other = cross(along, across);
            if k > 0 {
                up += super::space::length(sub(*at, points[k - 1]));
            }
            for s in 0..=sides {
                let share = s as f32 / sides as f32;
                let (sin, cos) = (share * std::f32::consts::TAU).sin_cos();
                let n: V3 = std::array::from_fn(|i| across[i] * cos + other[i] * sin);
                let p = add(*at, n, radii[k]);
                self.corner(&Corner { at: p, normal: n, uv: [share * girth, -up / tall], tint, open: open(p), through: 0., sway: sway(p), flutter: 0. }, layer, 0.);
            }
        }
        let ring = sides + 1;
        for k in 0..points.len() as u32 - 1 {
            for s in 0..sides {
                let a = first + k * ring + s;
                self.triangle(a, a + 1, a + ring);
                self.triangle(a + 1, a + ring + 1, a + ring);
            }
        }
    }

    /// Makes the mesh one wide and hands it over.
    pub fn done(self, aspect: f32) -> Mesh {
        let mut mesh = self.mesh;
        for v in &mut mesh.vertices {
            v.position[0] /= aspect;
            v.position[2] /= aspect;
        }
        mesh
    }
}

/// A trunk that is not quite straight. Gives its points and their radii, from below the ground to `top`.
pub fn trunk(m: &Maker, stem: usize, foot: V3, head: V3, thick: f32, thin: f32, steps: usize, crooked: f32) -> (Vec<V3>, Vec<f32>) {
    let mut points = vec![add(foot, [0., -0.05, 0.], 1.)];
    let mut radii = vec![thick * 1.75];
    for k in 0..=steps {
        let t = (k as f32 / steps as f32).powf(1.2);
        let bend = crooked * (t * std::f32::consts::PI).sin();
        let p = mix(foot, head, t);
        points.push([p[0] + (m.luck(stem * 16 + k, 60) - 0.5) * bend, p[1], p[2] + (m.luck(stem * 16 + k, 61) - 0.5) * bend]);
        radii.push(thick * if k == 0 { 1.38 } else { 1. - (1. - thin) * t });
    }
    (points, radii)
}
