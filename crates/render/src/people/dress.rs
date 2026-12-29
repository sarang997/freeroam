//! What people wear, by what they do and a number of their own. Nobody is stored anywhere: the same number always gives the
//! same clothes.
use glam::Vec3;
use scenery::models::people::Part;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trade {
    Attendant,
    Cook,
    Waiter,
    Driver,
    Tourist,
    Local,
    Child,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dress {
    pub parts: u32,
    /// Skin, top, bottom, hair, and whatever else they have: vest, scarf, shawl or the band of a cap. Linear.
    pub dyes: [Vec3; 5],
}

const SKIN: [u32; 6] = [0xc39272, 0xb0805f, 0xa07256, 0xcfa384, 0x8a624a, 0xb98a69];
const SHIRTS: [u32; 10] = [0xd8d2c4, 0x7f95a8, 0xa8b3a0, 0xb9a182, 0x6d7f8e, 0x8e4a3c, 0xc7bfae, 0x55657a, 0x9a8f7a, 0x74845f];
const KURTAS: [u32; 6] = [0xddd5c3, 0xc9b999, 0x9aa49c, 0xb7aa98, 0x8a7b66, 0xe4dfd2];
const JACKETS: [u32; 10] = [0xb8402f, 0x2f6f8f, 0xd08a2c, 0x3c5f49, 0x2c3850, 0x7a3558, 0x4e7f86, 0x92322e, 0x5a5f66, 0xc6b84a];
const DRESSES: [u32; 9] = [0x8c2f4a, 0x2a6e6a, 0xa8602c, 0x5c3f7c, 0x3b7a50, 0xa33a34, 0x2f558a, 0xb98a3a, 0x7e4668];
const TROUSERS: [u32; 7] = [0x3a3d44, 0x4c4a42, 0x2b3a52, 0x5d5344, 0x34465e, 0x6a6458, 0x2a2a2e];
const WOOLS: [u32; 7] = [0x4a4038, 0x6b4a34, 0x3d4a44, 0x7a6a55, 0x2f3542, 0x5e3230, 0x8a8070];
const BANDS: [u32; 5] = [0xa52a35, 0x2d7a45, 0xb84a24, 0x7a2f6a, 0x1f5f8a];
const HAIR: [u32; 3] = [0x17120f, 0x1f1814, 0x2a1f18];

fn colour(hex: u32) -> Vec3 {
    Vec3::new((hex >> 16) as f32, (hex >> 8 & 255) as f32, (hex & 255) as f32).map(|v| (v / 255.).powf(2.2))
}

impl Dress {
    pub fn of(trade: Trade, woman: bool, luck: f32) -> Self {
        // One number becomes many.
        let dice = |n: u32| ((luck * 9173.13 + n as f32 * 61.7).sin() * 43758.547).rem_euclid(1.);
        let pick = |list: &[u32], n: u32| colour(list[(dice(n) * list.len() as f32) as usize % list.len()]);
        let mut parts = 0;
        let mut wear = |on: bool, part: Part| if on { parts |= part.bit() };
        let grey = matches!(trade, Trade::Local | Trade::Driver | Trade::Cook) && dice(1) < 0.3;
        let hair = if grey { Vec3::splat(0.36) } else { pick(&HAIR, 2) };
        let (mut top, mut bottom, mut extra) = (pick(&SHIRTS, 3), pick(&TROUSERS, 4), pick(&WOOLS, 5));
        match trade {
            Trade::Child => {
                (top, extra) = (pick(&JACKETS, 3), pick(&JACKETS, 5));
                let cap = dice(6) < 0.45;
                wear(cap, Part::WoolCap);
                wear(!cap && woman, Part::LongHair);
                wear(!cap && !woman, Part::ShortHair);
            }
            Trade::Tourist => {
                // Everybody brings the warmest jacket they have, and buys a cap on the way.
                top = if dice(7) < 0.6 { pick(&JACKETS, 3) } else { top };
                extra = pick(&JACKETS, 5);
                let cap = dice(6) < 0.3;
                wear(cap, Part::WoolCap);
                wear(woman && !cap, Part::LongHair);
                wear(!woman && !cap, Part::ShortHair);
                wear(woman && !cap && dice(8) < 0.25, Part::Shawl);
                wear(woman && dice(9) < 0.4, Part::Kurta);
                wear(!woman && dice(10) < 0.3, Part::Beard);
                wear(dice(8) > 0.8, Part::Vest);
            }
            _ if woman => {
                // The kerchief and long shirt of the hills, and a shawl of Kullu over them.
                (top, extra) = (pick(&DRESSES, 3), pick(&DRESSES, 5));
                bottom = if dice(11) < 0.5 { top * 0.7 } else { pick(&DRESSES, 4) };
                wear(true, Part::Kurta);
                wear(true, Part::LongHair);
                let scarf = dice(6) < 0.75;
                wear(scarf, Part::Scarf);
                wear(!scarf || dice(12) < 0.25, Part::Shawl);
                wear(trade == Trade::Cook, Part::Apron);
            }
            Trade::Local | Trade::Cook => {
                let kurta = dice(9) < 0.5;
                if kurta {
                    top = pick(&KURTAS, 3);
                    bottom = if dice(13) < 0.6 { top * 0.9 } else { bottom };
                }
                wear(kurta, Part::Kurta);
                let topi = dice(6) < 0.72;
                wear(topi, Part::Topi);
                wear(!topi, Part::ShortHair);
                wear(topi && dice(14) < 0.99, Part::ShortHair);
                extra = if topi { pick(&BANDS, 5) } else { extra };
                // The band takes the dye, so only those without a cap wear a coloured vest.
                wear(!topi && dice(8) < 0.7, Part::Vest);
                wear(dice(15) < 0.6, Part::Moustache);
                wear(trade == Trade::Cook, Part::Apron);
            }
            Trade::Attendant => {
                top = colour(0x2273ae);
                bottom = colour(0x20304a);
                extra = colour(0xff7824);
                wear(true, Part::ShortHair);
                wear(true, Part::Vest);
                wear(!woman && dice(4) < 0.45, Part::Moustache);
            }
            Trade::Driver => {
                let turban = dice(6) < 0.3;
                wear(turban, Part::Turban);
                wear(turban || dice(10) < 0.3, Part::Beard);
                wear(!turban, Part::ShortHair);
                wear(!turban, Part::Moustache);
                wear(dice(9) < 0.4, Part::Kurta);
                wear(!turban && dice(8) < 0.35, Part::Shawl);
                wear(!turban && dice(8) > 0.6, Part::Vest);
                extra = if turban { pick(&JACKETS, 5) } else { extra };
            }
            Trade::Waiter => {
                wear(true, Part::ShortHair);
                wear(dice(8) < 0.6, Part::Vest);
                wear(dice(8) >= 0.6, Part::Apron);
            }
        }
        // Sun and dust take the edge off every colour.
        let worn = |c: Vec3| c.lerp(Vec3::splat(c.dot(Vec3::new(0.3, 0.6, 0.1))), 0.16) * (0.82 + 0.3 * dice(16));
        Self { parts, dyes: [pick(&SKIN, 17), worn(top), worn(bottom), hair, worn(extra)] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hundred_people_hardly_share_a_dress_and_all_have_hair_or_something_on_it() {
        let covers = [Part::ShortHair, Part::LongHair, Part::Topi, Part::Scarf, Part::Turban, Part::WoolCap].map(Part::bit).iter().fold(0, |a, b| a | b);
        for trade in [Trade::Cook, Trade::Waiter, Trade::Driver, Trade::Tourist, Trade::Local, Trade::Child] {
            let all: Vec<Dress> = (0..100).map(|k| Dress::of(trade, k % 2 == 0 && trade != Trade::Waiter, k as f32 / 100.)).collect();
            assert!(all.iter().all(|d| d.parts & covers != 0), "{trade:?} is bald");
            let twins = all.iter().enumerate().filter(|(i, d)| all[..*i].iter().any(|o| o.parts == d.parts && o.dyes[1] == d.dyes[1] && o.dyes[2] == d.dyes[2])).count();
            assert!(twins < 5, "{twins} twins among a hundred of {trade:?}");
        }
    }
}
