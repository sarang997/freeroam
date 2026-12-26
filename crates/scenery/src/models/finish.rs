//! What the surface of a model is made of, in the four bytes of a vertex that are free for it.

/// Kinds of surface, as the models give them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Kind {
    /// Keeps its own colour.
    #[default]
    Part = 0,
    /// Its colour is multiplied by the paint of the vehicle or the coat of the animal.
    Paint = 1,
    /// Shines. The number for metalness tells its circuit: 0 head, 1 stop, 2 reverse, 3 amber.
    Lamp = 2,
    /// Smooth, whatever its roughness says.
    Glass = 3,
    /// Moves in the wind.
    Cloth = 4,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Finish {
    pub roughness: f32,
    /// 0 to 1. For lamps this is the number of the circuit instead, a whole number up to 3.
    pub metalness: f32,
    pub kind: Kind,
    /// How freely cloth moves in the wind, as a share of 255. Creatures keep the number of their limb here.
    pub last: u8,
}

impl Finish {
    /// From lowest to highest byte: roughness and metalness as shares of 255 (a lamp's circuit as it is), kind, and the last.
    pub fn pack(self) -> u32 {
        let share = |v: f32| (v.clamp(0., 1.) * 255.).round() as u32;
        let second = if self.kind == Kind::Lamp { self.metalness.round() as u32 } else { share(self.metalness) };
        share(self.roughness) | second << 8 | (self.kind as u32) << 16 | u32::from(self.last) << 24
    }

    pub fn unpack(bits: u32) -> Self {
        let [rough, second, kind, last] = bits.to_le_bytes();
        let kind = [Kind::Part, Kind::Paint, Kind::Lamp, Kind::Glass, Kind::Cloth][usize::from(kind).min(4)];
        let metalness = if kind == Kind::Lamp { f32::from(second) } else { f32::from(second) / 255. };
        Self { roughness: f32::from(rough) / 255., metalness, kind, last }
    }
}

/// Packs a normal so that its first three bytes are the usual rounded ones, and the last keeps what was lost: three bits
/// each for x and y and two for z. Polished paint shows steps without it.
pub fn pack_fine_normal(n: [f32; 3]) -> [i8; 4] {
    let k = 127. / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9);
    let v = n.map(|c| c * k);
    let whole = v.map(f32::round);
    let rest = |a: usize, steps: f32| (((v[a] - whole[a] + 0.5) * steps) as i32).clamp(0, steps as i32 - 1) as u8;
    [whole[0] as i8, whole[1] as i8, whole[2] as i8, (rest(0, 8.) | rest(1, 8.) << 3 | rest(2, 4.) << 6) as i8]
}

/// The normal with the lost parts put back. Shaders do the same.
pub fn fine_normal(n: [i8; 4]) -> [f32; 3] {
    let rest = n[3] as u8;
    let part = |bits: u8, steps: f32| (f32::from(bits) + 0.5) / steps - 0.5;
    let v = [f32::from(n[0]) + part(rest & 7, 8.), f32::from(n[1]) + part(rest >> 3 & 7, 8.), f32::from(n[2]) + part(rest >> 6, 4.)];
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    v.map(|c| c / l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finish_survives_packing() {
        for kind in [Kind::Part, Kind::Paint, Kind::Lamp, Kind::Glass, Kind::Cloth] {
            let f = Finish { roughness: 0.4, metalness: if kind == Kind::Lamp { 3. } else { 0.8 }, kind, last: 200 };
            let g = Finish::unpack(f.pack());
            assert!((f.roughness - g.roughness).abs() < 0.003 && (f.metalness - g.metalness).abs() < 0.003);
            assert_eq!((f.kind, f.last), (g.kind, g.last));
        }
    }

    #[test]
    fn normals_keep_a_tenth_of_a_degree() {
        let mut worst = (0f32, 0f32);
        for i in 0..4000 {
            let z = 1. - 2. * (i as f32 + 0.5) / 4000.;
            let a = i as f32 * 2.399_963;
            let r = (1. - z * z).sqrt();
            let n = [a.cos() * r, z, a.sin() * r];
            let p = pack_fine_normal(n);
            let off = |m: [f32; 3]| ((0..3).map(|k| (n[k] - m[k]).powi(2)).sum::<f32>()).sqrt().to_degrees();
            let plain = [p[0], p[1], p[2]].map(|v| f32::from(v) / 127.);
            worst = (worst.0.max(off(fine_normal(p))), worst.1.max(off(plain)));
        }
        assert!(worst.0 < 0.1 && worst.0 * 4. < worst.1, "{worst:?}");
    }
}
