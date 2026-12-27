//! How a body holds itself. A stance says where hips, hands and feet are and how the back and head are bent; joints follow
//! from that. Whoever changes from one thing to another eases from stance to stance, so nothing ever jumps, and no two
//! people move alike because each has a rhythm of their own.
use glam::{Affine3A, Mat3A, Quat, Vec3, Vec3A};
use scenery::models::people::{bone, joint};
use std::f32::consts::{PI, TAU};

/// What a body is doing, as far as it can be seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Doing {
    #[default]
    Stand,
    Walk,
    /// Looks at the hills, for a long time.
    LookAround,
    Wait,
    Eat,
    Drink,
    Talk,
    /// Stirs a pot, pours tea, rolls dough: whatever their hands find to do.
    Work,
    /// Bends down to put something on a table.
    Serve,
    /// In a vehicle, or on the way out of one.
    Ride,
}

/// What the pose depends on. Lengths are for a body 1.7 m tall.
#[derive(Clone, Copy, Debug, Default)]
pub struct Moves {
    pub doing: Doing,
    /// Seconds since anything, and a number from 0 to 1 that makes this body different from others.
    pub time: f32,
    pub luck: f32,
    /// How far down on a seat they are, from 0 to 1, and how high that is.
    pub seated: f32,
    pub seat: f32,
    /// Whether there is a table in front.
    pub table: bool,
    /// Steps: how far through a pair of them, and metres each second.
    pub step: f32,
    pub pace: f32,
    /// Where the head turns to, in radians to the left.
    pub gaze: f32,
    /// Whether the right hand carries something level.
    pub carries: bool,
}

/// Where everything is, seen from the ground between the feet. +Z is ahead and +X to the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stance {
    pub hips: Vec3,
    /// Forward, to the left side, and turned to the left.
    pub back: Vec3,
    /// Down, to the left side, and turned to the left.
    pub head: Vec3,
    pub hands: [Vec3; 2],
    pub feet: [Vec3; 2],
    /// How far elbows point outward instead of down and back.
    pub elbows: [f32; 2],
    /// Where the thing in the right hand lies while the hand comes and goes, and how much it lies there.
    pub laid: Vec3,
    pub lies: f32,
}

const TALL: f32 = 0.92;
/// Share of the time that a foot is on the ground while somebody walks.
pub const STANCE: f32 = 0.6;

/// Metres that a foot reaches in front of the hips at a pace.
pub fn step_of(pace: f32) -> f32 {
    (0.1 + 0.25 * pace).min(0.46)
}

/// A smooth number between -1 and 1 that wanders on its own.
fn wander(t: f32, luck: f32) -> f32 {
    let at = |k: f32| ((k * 127.1 + luck * 311.7).sin() * 43758.547).rem_euclid(1.) * 2. - 1.;
    let (k, f) = (t.floor(), t.fract());
    at(k) + (at(k + 1.) - at(k)) * f * f * (3. - 2. * f)
}

/// Goes up and down again once in a while: seconds between, seconds that it lasts. Each time is a little different.
fn now_and_then(t: f32, every: f32, lasts: f32, luck: f32) -> f32 {
    let t = t + luck * every * 7.;
    let k = (t / every).floor();
    let shift = 0.5 + 0.5 * wander(k, luck);
    let u = t - k * every - shift * (every - lasts);
    let x = (u / lasts).clamp(0., 1.);
    // Quickly there, a moment of rest, and slowly back.
    let up = (x / 0.28).min(1.);
    let down = ((1. - x) / 0.34).min(1.);
    let e = up.min(down);
    e * e * (3. - 2. * e)
}

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a + (b - a) * t
}

impl Stance {
    /// The stance that suits these moves.
    pub fn of(m: &Moves) -> Self {
        let Moves { time: t, luck, .. } = *m;
        let breath = (t * (1.25 + luck * 0.3) + luck * 9.).sin();
        let sway = wander(t * 0.16, luck);
        let look = wander(t * 0.23, luck + 0.3);
        let mut s = Self {
            hips: Vec3::new(0.022 * sway, TALL - 0.004, 0.),
            back: Vec3::new(0.03 + 0.008 * breath, 0.02 * sway, 0.05 * look),
            head: Vec3::new(0.02 + 0.05 * wander(t * 0.31, luck + 0.6), 0.03 * sway, m.gaze + 0.22 * look),
            hands: [Vec3::new(0.214, 0.79, 0.035 + 0.012 * breath), Vec3::new(-0.214, 0.79, 0.035)],
            feet: [Vec3::new(0.1 + 0.02 * luck, 0.08, 0.05 * luck), Vec3::new(-0.1, 0.08, -0.05 * luck)],
            elbows: [0.1; 2],
            laid: Vec3::new(-0.05, 1.1, 0.33),
            lies: 0.,
        };
        if m.doing == Doing::Walk {
            s.walk(m);
            return s;
        }
        match m.doing {
            // How people stand about: arms folded, hands behind the back or on the hips, one hand in a pocket.
            Doing::Stand | Doing::Wait | Doing::LookAround => match (luck * 4.99) as u32 {
                0 => {
                    s.hands = [Vec3::new(-0.09, 1.17, 0.17), Vec3::new(0.1, 1.13, 0.2)];
                    s.elbows = [0.5; 2];
                }
                1 => {
                    s.hands = [Vec3::new(0.06, 0.9, -0.17), Vec3::new(-0.05, 0.88, -0.19)];
                    s.elbows = [0.6; 2];
                }
                2 => {
                    s.hands = [Vec3::new(0.2, 1.0, 0.02), Vec3::new(-0.214, 0.8, 0.04)];
                    s.elbows = [1.5, 0.1];
                }
                3 => s.hands[1] = Vec3::new(-0.19, 0.93, 0.08),
                _ => {}
            },
            _ => {}
        }
        if m.doing == Doing::LookAround {
            s.head.z = m.gaze + 0.75 * look;
            s.head.x = -0.04 + 0.08 * wander(t * 0.2, luck + 0.8);
            s.back.z = 0.22 * look;
            // Once in a while a hand goes up against the sun.
            let up = if luck > 0.55 { now_and_then(t, 19., 5., luck) } else { 0. };
            s.hands[1] = mix(s.hands[1], Vec3::new(-0.045, 1.67, 0.135), up);
            s.elbows[1] += up;
        }
        if m.seated > 0. {
            let sit = s.sitting(m, breath, look);
            s = s.mix(&sit, m.seated);
        }
        let lift = s.hips.y - TALL;
        // What the hands do is measured from the hips, so that it suits those who sit and those who stand.
        let near = |x: f32, y: f32, z: f32| Vec3::new(x, y + lift, z);
        let rest = if m.table && m.seated > 0.5 { Vec3::new(-0.16, 0.8, 0.36) } else { near(-0.14, 1.14, 0.27) };
        let mouth = near(-0.035, 1.5, 0.155) + Vec3::Z * s.back.x * 0.55;
        match m.doing {
            Doing::Drink => {
                let sip = now_and_then(t, 8.5 + luck * 4., 3.1, luck);
                s.hands[1] = mix(rest, mouth, sip);
                s.head.x += 0.05 - 0.2 * sip;
                s.elbows[1] = 0.25 + 0.4 * sip;
            }
            Doing::Eat => {
                let bite = now_and_then(t, 4.1 + luck * 1.5, 2.1, luck);
                let plate = if m.table && m.seated > 0.5 { Vec3::new(-0.08, 0.79, 0.35) } else { near(-0.05, 1.1, 0.27) };
                let tear = Vec3::new(0.02 * (t * 5.).sin(), 0.006 * (t * 7.).cos(), 0.015 * (t * 4.).cos());
                s.hands[1] = mix(plate + tear, mouth - Vec3::Y * 0.03, bite);
                s.hands[0] = plate + Vec3::new(0.24, 0.0, -0.02);
                s.laid = if m.table && m.seated > 0.5 { Vec3::new(-0.02, 0.765, 0.43) } else { plate + Vec3::new(0.05, 0.0, 0.07) };
                s.lies = 1.;
                s.back.x += 0.2;
                s.head.x += 0.2 - 0.22 * bite;
                s.head.z *= 0.6;
                s.elbows[1] = 0.3 + 0.3 * bite;
            }
            Doing::Talk => {
                // Hands speak in bursts, and the other one often rests.
                let burst = now_and_then(t, 5.5 + luck * 3., 3.4, luck);
                let (a, b) = ((t * 3.1 + luck * 20.).sin(), (t * 2.3 + luck * 50.).cos());
                let speaks = usize::from(luck < 0.7 && !m.carries);
                let out = [1., -1.][speaks];
                s.hands[speaks] = mix(s.hands[speaks], near(out * (0.2 + 0.07 * a), 1.24 + 0.07 * b, 0.33 + 0.03 * a), burst);
                s.head.x += 0.06 * (t * 4.3 + luck * 7.).sin() * burst;
                s.back.x += 0.04 * burst;
                s.elbows[speaks] = 0.3;
                // Something funny was said.
                let laugh = now_and_then(t, 23. + luck * 11., 2.4, luck + 0.17);
                s.head.x -= 0.2 * laugh;
                s.back.x += (0.012 * (t * 19.).sin() - 0.07) * laugh;
            }
            Doing::Work => s.work(m, t, luck),
            Doing::Serve => {
                s.back.x = 0.42;
                s.head.x = 0.24;
                s.hands = [Vec3::new(0.2, 0.96, 0.3), Vec3::new(-0.12, 0.86, 0.52)];
                s.hips.z = -0.06;
            }
            Doing::Ride => {
                s.back.x = 0.1;
                s.hands = [near(0.16, 1.16, 0.36), near(-0.16, 1.16, 0.36)];
            }
            _ => {}
        }
        if m.carries && !matches!(m.doing, Doing::Drink | Doing::Eat | Doing::Serve | Doing::Work) {
            s.hands[1] = rest;
        }
        s
    }

    fn work(&mut self, _: &Moves, t: f32, luck: f32) {
        // One job for a while, and then the next.
        let span = 9. + 5. * luck;
        let turn = t / span + luck * 5.;
        let (job, on) = (turn.floor(), (turn.fract() * span).min((1. - turn.fract()) * span).min(1.));
        self.head = Vec3::new(0.4, 0., 0.25 * wander(t * 0.4, luck));
        self.back.x = 0.16;
        self.elbows = [0.35; 2];
        let (a, b) = ((t * 3.4).sin(), (t * 3.4).cos());
        let board = |x: f32, z: f32| Vec3::new(x, 1.0, z);
        self.hands = match (job as i32).rem_euclid(4) {
            // Stirs.
            0 => [board(0.2, 0.34), Vec3::new(-0.12 + 0.05 * a, 1.13, 0.42 + 0.05 * b)],
            // Pours tea from high above into a glass, to cool it.
            1 => {
                let high = 0.5 + 0.5 * (t * 0.9).sin();
                self.head.x = 0.3 - 0.1 * high;
                [Vec3::new(0.08, 1.02, 0.36), Vec3::new(-0.1, 1.18 + 0.34 * high, 0.34)]
            }
            // Rolls dough.
            2 => [board(0.14, 0.33 + 0.06 * a), board(-0.14, 0.33 + 0.06 * a)],
            // Cuts something, or wipes the counter.
            _ => [board(0.12, 0.36), board(-0.1 + 0.09 * (t * 1.7).sin(), 0.34).with_y(1.0 + 0.03 * a.max(0.))],
        };
        let rest = [board(0.17, 0.27), board(-0.17, 0.27)];
        self.hands = [0, 1].map(|k| mix(rest[k], self.hands[k], on));
    }

    fn sitting(&self, m: &Moves, breath: f32, look: f32) -> Self {
        let (t, luck) = (m.time, m.luck);
        let y = m.seat + 0.095;
        let shift = wander(t * 0.09, luck + 0.4);
        // Some lean back, and some rest on their elbows.
        let lean = -0.08 + 0.3 * (luck * 3.7).fract() + 0.06 * shift;
        let cross = (luck * 11.3).fract() < 0.22;
        let mut feet = [Vec3::new(0.12 + 0.03 * luck, 0.08, 0.36 + 0.07 * shift), Vec3::new(-0.13, 0.08, 0.4 - 0.08 * shift)];
        if cross {
            feet[0] = Vec3::new(-0.06, 0.24, 0.44);
        }
        // A foot that taps.
        if luck > 0.8 {
            feet[1].y += 0.012 * (t * 7.).sin().max(0.);
        }
        let hands = if m.table { [Vec3::new(0.17, 0.79, 0.33), Vec3::new(-0.15, 0.79, 0.35)] } else { [Vec3::new(0.12, y + 0.1, 0.3), Vec3::new(-0.13, y + 0.1, 0.28)] };
        Self {
            hips: Vec3::new(0.01 * shift, y, -0.03),
            back: Vec3::new(if m.table { lean.max(0.05) } else { lean } + 0.008 * breath, 0.03 * shift, 0.1 * look + 0.2 * m.gaze),
            head: Vec3::new(0.05 - lean * 0.4 + 0.05 * wander(t * 0.3, luck), 0.04 * shift, 0.8 * m.gaze + 0.28 * look),
            hands,
            feet,
            elbows: [0.3; 2],
            laid: self.laid,
            lies: 0.,
        }
    }

    fn walk(&mut self, m: &Moves) {
        const DOWN: f32 = STANCE;
        let reach = step_of(m.pace);
        for k in 0..2 {
            let u = (m.step / TAU + k as f32 * 0.5).rem_euclid(1.);
            let (z, up) = if u < DOWN { (reach * (1. - 2. * u / DOWN), 0.) } else { let s = (u - DOWN) / (1. - DOWN); (reach * (2. * s * s * (3. - 2. * s) - 1.), (s * PI).sin()) };
            // Heels lift before toes do.
            let heel = if u < DOWN { ((u / DOWN - 0.72) / 0.28).max(0.) * 0.05 } else { 0.05 * (1. - (u - DOWN) / (1. - DOWN)) };
            self.feet[k] = Vec3::new([0.075, -0.075][k], 0.08 + heel + 0.07 * up, z);
        }
        let swing = (m.step + 0.35).cos();
        let bob = (m.step * 2.).cos();
        let size = reach / 0.35;
        self.hips = Vec3::new(0.018 * m.step.sin() * size, TALL - 0.028 * size - 0.014 * bob * size, 0.);
        self.back = Vec3::new(0.05 + 0.02 * m.pace, 0.02 * m.step.sin(), -0.09 * swing * size);
        self.head = Vec3::new(0.02, 0., 0.09 * swing * size + m.gaze * 0.5 + 0.1 * wander(m.time * 0.3, m.luck));
        let arm = 0.23 * size * (0.8 + 0.4 * m.luck);
        self.hands = [Vec3::new(0.216, 0.82, 0.05 - arm * swing), Vec3::new(-0.216, 0.82, 0.05 + arm * swing)];
        for h in &mut self.hands {
            h.y += 0.35 * (h.z - 0.05).max(0.) + 0.12 * (0.05 - h.z).max(0.);
        }
        if m.carries {
            self.hands[1] = Vec3::new(-0.17, 1.1, 0.3);
        }
    }

    pub fn mix(&self, to: &Self, t: f32) -> Self {
        let two = |a: &[Vec3; 2], b: &[Vec3; 2]| [mix(a[0], b[0], t), mix(a[1], b[1], t)];
        Self {
            hips: mix(self.hips, to.hips, t),
            back: mix(self.back, to.back, t),
            head: mix(self.head, to.head, t),
            hands: two(&self.hands, &to.hands),
            feet: two(&self.feet, &to.feet),
            elbows: [0, 1].map(|k| self.elbows[k] + (to.elbows[k] - self.elbows[k]) * t),
            laid: mix(self.laid, to.laid, t),
            lies: self.lies + (to.lies - self.lies) * t,
        }
    }

    /// Moves every bone from where the mesh has it to where this stance does.
    pub fn bones(&self) -> [Affine3A; bone::COUNT] {
        let mut out = [Affine3A::IDENTITY; bone::COUNT];
        let j = |p: [f32; 3], side: usize| Vec3::new(p[0] * [1., -1.][side], p[1], p[2]);
        let place = |turn: Quat, from: Vec3, to: Vec3| Affine3A { matrix3: Mat3A::from_quat(turn), translation: Vec3A::from(to - turn * from) };
        let lean = |b: Vec3| Quat::from_rotation_y(b.z) * Quat::from_rotation_x(b.x) * Quat::from_rotation_z(-b.y);
        let low = Vec3::new(0., TALL, 0.);
        // Whoever sits rolls the hips back a little.
        let sunk = ((TALL - self.hips.y) / 0.38).clamp(0., 1.);
        let hips = Quat::from_rotation_x(self.back.x * 0.35 - 0.12 * sunk);
        out[bone::HIPS as usize] = place(hips, low, self.hips);
        let waist = out[bone::HIPS as usize].transform_point3(Vec3::from(joint::WAIST));
        let back = lean(self.back);
        let chest = place(back, Vec3::from(joint::WAIST), waist);
        out[bone::CHEST as usize] = chest;
        let neck = chest.transform_point3(Vec3::from(joint::NECK));
        // Eyes stay level while the back bends.
        let head = Quat::from_rotation_y(self.back.z * 0.5) * lean(Vec3::new(self.head.x + self.back.x * 0.25, self.head.y, self.head.z.clamp(-1.25, 1.25)));
        out[bone::HEAD as usize] = place(head, Vec3::from(joint::NECK), neck);
        for k in 0..2 {
            let out_ = [1., -1.][k];
            let (shoulder, elbow, wrist) = (j(joint::SHOULDER, k), j(joint::ELBOW, k), j(joint::WRIST, k));
            let from = chest.transform_point3(shoulder);
            let pole = Vec3::new(out_ * (0.25 + self.elbows[k]), -0.55, -0.75);
            let (mid, end) = reach(from, self.hands[k], (elbow - shoulder).length(), (wrist - elbow).length(), pole);
            let upper = Quat::from_rotation_arc((elbow - shoulder).normalize(), (mid - from).normalize_or(Vec3::NEG_Y));
            let fore = Quat::from_rotation_arc((wrist - elbow).normalize(), (end - mid).normalize_or(Vec3::NEG_Y));
            out[bone::ARM[k] as usize] = place(upper, shoulder, from);
            out[bone::FORE[k] as usize] = place(fore, elbow, mid);
            if k == 1 {
                // The palm lies a little beyond the wrist.
                let grip = end + (end - mid).normalize_or(Vec3::NEG_Y) * 0.075 + Vec3::new(0.012, 0., 0.03);
                out[bone::HELD as usize] = Affine3A::from_translation(mix(grip, self.laid, self.lies));
            }
            let (hip, knee, ankle) = (j(joint::HIP, k), j(joint::KNEE, k), j(joint::ANKLE, k));
            let from = out[bone::HIPS as usize].transform_point3(hip);
            let pole = Vec3::new(out_ * 0.12, 0.25, 1.);
            let (mid, end) = reach(from, self.feet[k], (knee - hip).length(), (ankle - knee).length(), pole);
            let thigh = Quat::from_rotation_arc((knee - hip).normalize(), (mid - from).normalize_or(Vec3::NEG_Y));
            let shin = Quat::from_rotation_arc((ankle - knee).normalize(), (end - mid).normalize_or(Vec3::NEG_Y));
            out[bone::THIGH[k] as usize] = place(thigh, hip, from);
            out[bone::SHIN[k] as usize] = place(shin, knee, mid);
        }
        out
    }
}

/// Bends a limb of two parts so that its end comes to `to`, or as near as it reaches. Gives its middle joint and its end.
fn reach(from: Vec3, to: Vec3, a: f32, b: f32, pole: Vec3) -> (Vec3, Vec3) {
    let way = to - from;
    let far = way.length().clamp((a - b).abs() + 0.02, (a + b) * 0.9985);
    let dir = way.normalize_or(Vec3::NEG_Y);
    let along = (a * a - b * b + far * far) / (2. * far);
    let aside = (a * a - along * along).max(0.).sqrt();
    let bend = (pole - dir * pole.dot(dir)).normalize_or(Vec3::Z);
    (from + dir * along + bend * aside, from + dir * far)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Doing; 10] = [Doing::Stand, Doing::Walk, Doing::LookAround, Doing::Wait, Doing::Eat, Doing::Drink, Doing::Talk, Doing::Work, Doing::Serve, Doing::Ride];

    fn moves(doing: Doing, luck: f32, time: f32) -> Moves {
        let sits = matches!(doing, Doing::Eat | Doing::Drink | Doing::Talk);
        Moves { doing, time, luck, seated: f32::from(sits), seat: 0.43, table: sits, step: time * 5., pace: 1.2, gaze: 0.2, carries: doing == Doing::Drink }
    }

    /// Joints stay together, and nobody sinks into the ground.
    #[test]
    fn limbs_hold_together_in_every_pose() {
        for doing in ALL {
            for n in 0..400 {
                let (luck, time) = ((n % 20) as f32 / 20., n as f32 * 0.37);
                let b = Stance::of(&moves(doing, luck, time)).bones();
                for k in 0..2 {
                    let x = [1., -1.][k];
                    let at = |p: [f32; 3]| Vec3::new(p[0] * x, p[1], p[2]);
                    let gap = |a: u32, c: u32, p: [f32; 3]| (b[a as usize].transform_point3(at(p)) - b[c as usize].transform_point3(at(p))).length();
                    assert!(gap(bone::ARM[k], bone::FORE[k], joint::ELBOW) < 0.01 && gap(bone::THIGH[k], bone::SHIN[k], joint::KNEE) < 0.01, "{doing:?} comes apart");
                    assert!(gap(bone::CHEST, bone::ARM[k], joint::SHOULDER) < 0.01 && gap(bone::HIPS, bone::THIGH[k], joint::HIP) < 0.01);
                    let foot = b[bone::SHIN[k] as usize].transform_point3(at(joint::ANKLE));
                    assert!(foot.y > 0.05 && foot.y < 0.45, "{doing:?}: a foot is {} m up", foot.y);
                }
                let head = b[bone::HEAD as usize].transform_point3(Vec3::new(0., 1.6, 0.));
                assert!(head.y > 0.95 && head.y < 1.68);
            }
        }
    }

    #[test]
    fn nobody_moves_in_step_with_somebody_else_or_jumps() {
        for doing in ALL {
            let of = |luck: f32, t: f32| Stance::of(&moves(doing, luck, t));
            let hand = |luck: f32, t: f32| of(luck, t).hands[1];
            let all = |luck: f32, t: f32| { let s = of(luck, t); s.hands[1] + s.head + s.hips };
            let (mut most, mut apart) = (0f32, 0f32);
            for n in 0..3600 {
                let t = n as f32 / 60.;
                most = most.max((hand(0.31, t + 1. / 60.) - hand(0.31, t)).length());
                let (a, b) = (all(0.31, t) - all(0.31, t + 0.5), all(0.36, t) - all(0.36, t + 0.5));
                apart = apart.max((a - b).length());
            }
            // Jobs change in one step here. Whoever draws them eases from one to the next.
            assert!(most < 0.09, "{doing:?}: a hand moves {most} m in one picture");
            assert!(apart > 0.001, "{doing:?} looks the same for everybody");
        }
    }

    #[test]
    fn a_glass_reaches_the_mouth_and_comes_back_to_the_table() {
        let (mut high, mut low) = (0f32, 9f32);
        for n in 0..1800 {
            let s = Stance::of(&moves(Doing::Drink, 0.4, n as f32 / 60.));
            let b = s.bones();
            let grip = b[bone::HELD as usize].transform_point3(Vec3::ZERO);
            let mouth = b[bone::HEAD as usize].transform_point3(Vec3::new(0., 1.527, 0.09));
            high = high.max(1. / (grip - mouth).length());
            low = low.min(grip.y);
        }
        assert!(1. / high < 0.13, "the glass stays {} m away", 1. / high);
        assert!((0.7..0.95).contains(&low), "it rests at {low} m");
    }
}
