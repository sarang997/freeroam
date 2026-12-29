//! A stop is part of the map. Only the passengers have changing state.
//! The simulation owns each bus, the side of the road and its dwell time.
use super::{Car, Part, View, Watch, LOADS};
use glam::{DVec3, Mat4, Quat, Vec3};
use scenery::{models::Props, Mesh};
use world::{sites_of, Land, SiteKind};

const FIRST: usize = LOADS + 3;
const MODELS: [&str; 4] = ["shelter", "person_sit", "person_a", "person_b"];
const COATS: [[f32; 3]; 6] = [
    [0.83, 0.37, 0.29],
    [0.26, 0.58, 0.8],
    [0.35, 0.73, 0.51],
    [0.95, 0.69, 0.24],
    [0.74, 0.45, 0.72],
    [0.89, 0.82, 0.67],
];

pub(super) fn meshes(props: &Props) -> impl Iterator<Item = Mesh> + '_ {
    MODELS.into_iter().flat_map(|key| {
        let d = props
            .get(key)
            .expect("roadside model from the props catalogue");
        let mut pair = [d.high.clone(), d.low.clone()];
        if key == "shelter" {
            for m in &mut pair {
                // A blue bus pictogram above the entrance.
                let mut rect =
                    |x, y, z, w, h, c| super::cargo::block(m, [x, y, z], [w, h, 0.033], c);
                rect(-1.52, 2.2, 1.58, 0.63, 0.66, 0x164587);
                rect(-1.52, 2.23, 1.602, 0.41, 0.39, 0xf4eedc);
                rect(-1.52, 2.275, 1.624, 0.33, 0.16, 0x164587);
                for x in [-1.65, -1.39] {
                    rect(x, 2.024, 1.624, 0.075, 0.1, 0xf4eedc);
                    rect(x, 2.11, 1.628, 0.06, 0.048, 0x164587);
                }
            }
        }
        pair
    })
}

#[derive(Default)]
struct Queue {
    bus: Option<(usize, u32)>,
    arrived: f64,
    door: DVec3,
    refill: f64,
}

impl Queue {
    fn update(&mut self, now: f64, bus: Option<(usize, &Car)>) {
        if let Some((index, car)) = bus {
            if self.bus != Some((index, car.jumps)) {
                self.bus = Some((index, car.jumps));
                self.arrived = now;
            }
            self.door = car.at + (car.turn * Vec3::new(1.08, 0., 3.35)).as_dvec3();
        } else if self.bus.take().is_some() {
            self.refill = now + 30.;
        }
    }

    /// Progress toward the entrance, and visibility. A bus arriving in
    /// quick succession doesn't summon a new queue from thin air.
    fn passenger(&self, now: f64, i: usize) -> (f32, f32) {
        let ready = self.refill + i as f64 * 7.;
        if self.refill > 0.
            && (if self.bus.is_some() {
                self.arrived
            } else {
                now
            }) < ready
        {
            return (0., 0.);
        }
        let visible = if self.refill > 0. {
            ((now - ready) * 0.6).clamp(0., 1.) as f32
        } else {
            1.
        };
        if self.bus.is_none() {
            return (0., visible);
        }
        let t = ((now - self.arrived - 0.3 - 0.62 * i as f64) / (2.35 + i as f64 * 0.37))
            .clamp(0., 1.) as f32;
        (t, visible * (1. - ((t - 0.89) / 0.11).clamp(0., 1.)))
    }
}

pub(super) struct Stop {
    key: (usize, usize, i32),
    at: DVec3,
    facing: Quat,
    seed: usize,
    queue: Queue,
}

pub(super) fn all(land: &Land) -> Vec<Stop> {
    sites_of(land)
        .all
        .iter()
        .filter(|s| s.kind == SiteKind::Shelter)
        .filter_map(|s| {
            let facing = Quat::from_rotation_y(s.hx.atan2(s.hz) as f32);
            Some(Stop {
                key: (s.road?, s.sample, s.side),
                at: DVec3::new(s.x, s.y + 0.05, s.z) - (facing * Vec3::Z).as_dvec3() * 0.4,
                facing,
                seed: s.seed.unsigned_abs() as usize,
                queue: Queue::default(),
            })
        })
        .collect()
}

impl Stop {
    pub(super) fn follow(&mut self, watch: &Watch, cars: &[Car], cut: bool) {
        if cut {
            self.queue = Queue::default();
        }
        if self.at.distance_squared(watch.eye) > 320. * 320. {
            return;
        }
        let bus = cars.iter().enumerate().find(|(_, c)| {
            c.here
                && c.boarding == Some(self.key)
                && !c.struck
                && c.at.distance_squared(self.at) < 12. * 12.
        });
        self.queue.update(watch.now, bus);
    }

    pub(super) fn draw(&self, view: &View, pass: usize, sorted: &mut Vec<(usize, Part)>) {
        let rel = view.rel(self.at);
        let d = rel.length();
        if d > 260. {
            return;
        }
        let lo = self.at - DVec3::splat(7.);
        let hi = self.at + DVec3::splat(7.);
        if !(if pass == 0 {
            view.sees(lo, hi)
        } else {
            view.casts(pass - 1, lo, hi)
        }) {
            return;
        }
        let mut put =
            |model: usize, p: Vec3, turn: Quat, colour: [f32; 3], fade: f32, step: f32| {
                if fade <= 0. {
                    return;
                }
                let m = Mat4::from_rotation_translation(turn, p).transpose();
                sorted.push((
                    FIRST + 2 * model + usize::from(d > 52.),
                    Part {
                        rows: [
                            m.x_axis.to_array(),
                            m.y_axis.to_array(),
                            m.z_axis.to_array(),
                        ],
                        paint: [colour[0], colour[1], colour[2], 0.08],
                        lamps: [0.; 4],
                        dents: [[0.; 4]; 2],
                        more: [fade.min(1.), 0., (model + 6) as f32, step],
                    },
                ));
            };
        let wall = [[0.91, 0.75, 0.47], [0.59, 0.73, 0.71], [0.91, 0.84, 0.74]][self.seed % 3];
        put(0, rel, self.facing, wall, (260. - d) / 35., 0.);
        let fade = ((115. - d) / 22.).clamp(0., 1.);
        if fade == 0. {
            return;
        }
        let local = |x, z| rel + self.facing * Vec3::new(x, 0., z);
        if self.seed % 3 != 0 {
            put(
                1,
                local(0.5, -0.05),
                self.facing,
                COATS[self.seed % 6],
                fade,
                0.,
            );
        }
        for i in 0..2 + self.seed % 3 {
            let (u, alpha) = self.queue.passenger(view.time, i);
            if alpha <= 0. {
                continue;
            }
            let home = local(1.36 - 0.84 * i as f32, 0.82 + 0.17 * (i % 2) as f32);
            let phase = view.time as f32 * 1.52 + i as f32 * 2.7;
            let mut at = home;
            let mut turn = self.facing * Quat::from_rotation_y(-0.38 + 0.26 * phase.sin());
            let mut step = 0.;
            if u > 0. {
                let door = view.rel(self.queue.door);
                let dir = door - home;
                turn = Quat::from_rotation_y(dir.x.atan2(dir.z));
                at = home.lerp(door, u);
                step = (u * dir.length() * 5.6).sin();
                at.y += step.abs() * 0.048 + 0.24 * ((u - 0.84) / 0.16).clamp(0., 1.);
            }
            put(
                2 + (i + self.seed) % 2,
                at,
                turn,
                COATS[(self.seed + i + 1) % 6],
                fade * alpha,
                step,
            );
        }
    }
}

#[test]
fn passengers_board_once_and_the_queue_refills_gradually() {
    let car = Car::default();
    let mut q = Queue::default();
    q.update(3., Some((1, &car)));
    q.update(5., Some((1, &car)));
    assert!(q.passenger(5., 0).0 > q.passenger(5., 1).0);
    assert_eq!(q.passenger(9., 3).1, 0.);
    q.update(11., None);
    assert_eq!(q.passenger(18., 0).1, 0.);
    assert_eq!(q.passenger(45., 0).1, 1.);
    assert_eq!(q.passenger(45., 1).1, 0.);
}
