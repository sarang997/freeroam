use super::*;
use crate::town::check::sound;

fn home(style: HomeStyle, seed: i32) -> Home {
    let r = |k: i32| hash2(seed, k, 5);
    Home { x: 30., y: 380., z: 30., hx: 0.6, hz: 0.8, wide: 6. + r(1) * 3., deep: 6. + r(2) * 3., floors: 1 + (r(3) * 3.9) as u32, foot: 2., style, shop: seed % 3 == 0 && style != HomeStyle::Timber, seed }
}

/// Every kind of building on a steep slope and on level ground.
#[test]
fn buildings_are_sound_and_bounded() {
    let land = world::Land::load(include_bytes!("../../../../../assets/himachal.world")).unwrap().enliven();
    for style in [HomeStyle::Concrete, HomeStyle::Brick, HomeStyle::Tin, HomeStyle::Timber, HomeStyle::Mud, HomeStyle::Tower] {
        let mut most = [0; 3];
        let mut sum = [0; 3];
        for k in 0..240 {
            let mut h = home(style, if k % 2 == 0 { 7000 + k } else { 1_000_007_000 + k });
            if style == HomeStyle::Tower {
                (h.wide, h.deep, h.floors) = (17., 14., 11);
            }
            let mut b = Building::new(&land, &h);
            if k % 4 == 1 {
                b.terrace = Some(world::Platform { x0: -h.wide / 2. - 0.5, x1: h.wide / 2. + 0.5, deep: 2.4, tall: 2.2, steps: 1. });
            }
            let ground = |x: f64, z: f64| h.y - 0.2 - ((x - h.x) * h.hx + (z - h.z) * h.hz) * if k % 4 < 2 { 0.42 } else { 0.02 };
            for (n, finish) in [Finish::Near, Finish::Middle].into_iter().enumerate() {
                let (mut m, mut pieces) = (MeshMaker::new(64.), vec![]);
                build(&b, [0., 0.], 3, finish, &ground, &mut m, &mut pieces);
                let hill = [Building::new(&land, &h).surroundings(&land), world::Surroundings { ways: vec![[(20., 20.), (34., 26.)], [(34., 40.), (28., 22.)]], walls: vec![[(20., 20.), (22., 20.5)], [(40., 30.), (39., 27.)]] }];
                streets::surround(&hill[1], [0., 0.], 4, finish, &ground, &mut m);
                let mesh = m.done().mesh;
                sound(&mesh, &format!("{style:?} {k}"));
                let tris = mesh.indices.len() / 3;
                sum[n] += tris;
                most[n] = most[n].max(tris);
                assert!(finish == Finish::Near || pieces.is_empty());
                sum[2] += pieces.len();
                most[2] = most[2].max(pieces.len());
                // Nothing reaches far out of the plot but its steps.
                let far = mesh.vertices.iter().map(|v| (f64::from(v.position[0]) - 30.).hypot(f64::from(v.position[2]) - 30.)).fold(0., f64::max);
                assert!(far < h.wide.hypot(h.deep) / 2. + 14., "{style:?} {k}: {far} m");
            }
        }
        println!("{style:?}: {:?} triangles near, middle, units; at most {most:?}", sum.map(|v| v / 240));
        assert!(style == HomeStyle::Tower || most[0] < 6000 && most[1] < 1500, "{style:?}: {most:?}");
    }
}

#[test]
fn walls_and_ways_are_seen_from_outside() {
    let less = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    // Both are boxes without a bottom, so every triangle looks away from the middle. They run in all directions.
    for turn in 0..8 {
        let (sn, cs) = (f64::from(turn) * 0.8).sin_cos();
        let piece = [(20., 20.), (20. + cs * 1.2, 20. + sn * 1.2)];
        for (what, s) in [("wall", world::Surroundings { walls: vec![piece], ways: vec![] }), ("way", world::Surroundings { ways: vec![piece], walls: vec![] })] {
            let mut m = MeshMaker::new(64.);
            streets::surround(&s, [0., 0.], 0, Finish::Near, &|_, _| 0., &mut m);
            let mesh = m.done().mesh;
            let at = |i: u32| mesh.vertices[i as usize].position;
            assert!(!mesh.indices.is_empty(), "{what}");
            let (lo, hi) = mesh.bounds();
            let middle = [0, 1, 2].map(|k| (lo[k] + hi[k]) / 2.);
            for t in mesh.indices.chunks(3) {
                let [a, b, c] = [at(t[0]), at(t[1]), at(t[2])];
                let (normal, out) = (cross(less(b, a), less(c, a)), less([0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.), middle));
                assert!((0..3).map(|k| normal[k] * out[k]).sum::<f32>() > 0., "{what} turned by {turn}: {a:?} {b:?} {c:?}");
            }
        }
    }
}
