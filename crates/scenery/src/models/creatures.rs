//! Animals and people on foot: the meshes of `creatures.ts`. Their legs, necks and tails are moved by the graphics card.
use super::{detail, glb, mesh_of, Detail, Finish, Kind};
use anyhow::Result;

/// In the order of the original's list.
pub const CREATURE_NAMES: [&str; 13] = ["sheep", "goat", "cow_walk", "yak", "mule", "dog", "monkey", "monkey_sit", "man", "woman", "woman_load", "shepherd", "child"];

/// How one part of a body moves. All zero means that it goes with the trunk.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct Limb {
    /// For a leg or an arm: height and forward place of its pivot, height of its knee, and how far behind the others it is
    /// in its step, in radians. For a neck: height and forward place of its root, and its length. For a tail: its root.
    pub joint: [f32; 4],
    /// Reach of a step as a slope, how far the knee folds in radians, whether it is a neck, and whether it is a tail.
    pub gait: [f32; 4],
}

/// One kind of creature. The last byte of each vertex's finish is the number of its limb.
#[derive(Clone, Debug, Default)]
pub struct Creature {
    pub shape: Detail,
    /// The first is always the trunk. Both levels of detail share them.
    pub limbs: Vec<Limb>,
}

#[derive(Clone, Debug)]
pub struct Creatures {
    /// In the order of `CREATURE_NAMES`.
    pub all: Vec<Creature>,
}

/// The most limbs that one creature has.
pub const LIMBS: usize = 8;

impl Creatures {
    pub fn load() -> Result<Self> {
        let shapes = glb::read(include_bytes!("../../assets/creatures.glb"))?;
        let make = |name: &str| -> Result<Creature> {
            // Packing left the numbers a little uneven.
            let even = |v: [f32; 4]| v.map(|c| (c * 200.).round() / 200.);
            let limb = |s: &glb::Shape, i: usize| Limb { joint: even(s.joint[i]), gait: even(s.gait[i]) };
            let mut limbs = vec![Limb::default()];
            for s in shapes.iter().filter(|s| s.name == name || s.name.strip_suffix("_low") == Some(name)) {
                for i in 0..s.position.len() {
                    if !limbs.contains(&limb(s, i)) {
                        limbs.push(limb(s, i));
                    }
                }
            }
            anyhow::ensure!(limbs.len() <= LIMBS, "\"{name}\" has {} limbs", limbs.len());
            let mut shape = detail(&shapes, name, |s| {
                mesh_of(s, |i| {
                    let [roughness, _, kind] = s.surface[i];
                    let own = limb(s, i);
                    let last = limbs.iter().position(|l| *l == own).unwrap_or(0) as u8;
                    Finish { roughness, metalness: 0., kind: if kind.round() == 1. { Kind::Paint } else { Kind::Part }, last }
                })
            })?;
            super::openness::fill("creatures", name, &mut shape.high);
            super::openness::fill("creatures", &format!("{name}_low"), &mut shape.low);
            Ok(Creature { shape, limbs })
        };
        Ok(Self { all: CREATURE_NAMES.iter().map(|n| make(n)).collect::<Result<_>>()? })
    }

    pub fn get(&self, name: &str) -> Option<&Creature> {
        Some(&self.all[CREATURE_NAMES.iter().position(|n| *n == name)?])
    }
}
