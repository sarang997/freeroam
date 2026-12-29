//! Getting past each other on a road with one lane each way, as it is done in the hills.
//!
//! Someone who is held up closes in, sounds the horn and looks for a place where the road can be seen. The one in front
//! moves over, and lorries wave others past with the right indicator. Whoever overtakes only goes as far across as needed.
//! Those who come the other way make room, so three may fit abreast on a highway. When it does not work out, the one who
//! overtakes drops back behind the other, or is let in if already past.
use super::{f, hypot, nth, sample_at, swing, warn, Being, RoadUser, Scene, GENTLE};
use crate::clock::STEP_SECONDS;
use crate::math::clamp;
use world::{hash2, Built, RoadKind, RoadLine, ROAD_SHAPES, ROAD_STEP};

/// Fastest that each will go to get past somebody, in m/s.
const TOP: [f64; 6] = [19.0, 16.5, 27.0, 28.0, 24.0, 28.0];
/// Share of its pull that is added with the pedal on the floor.
const FLOORED: f64 = 0.45;
/// Metres at which drivers look for someone who comes toward them.
const VIEW: f64 = 420.0;
/// Metres beyond the edge of the tarmac to which wheels go to make room, where there is ground beside it.
const SHOULDER: f64 = 0.4;

/// What somebody who overtakes is up to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pass {
    /// Metres left of the middle where it goes past, and the least speed that it needs.
    pub out: f64,
    pub rush: f64,
    /// Has given up, and drops back.
    pub back: bool,
    /// Has to get in at once.
    pub pressed: bool,
}

/// How a pass would go.
struct Plan {
    out: f64,
    /// Seconds, metres of road and speed that it takes.
    seconds: f64,
    far: f64,
    pace: f64,
}

impl Scene {
    /// Metres of road that a driver can see. A bend toward the hill hides what comes, and one round the open side of the
    /// valley does not.
    pub(super) fn view(&self, v: &RoadUser, most: f64) -> f64 {
        let line = &self.land.roads[v.road];
        let mut i = sample_at(line, v.along) as i64;
        let (mut hidden, mut d) = (0.0, 0.0);
        while d < most {
            if i < 1 || i > line.count as i64 - 2 {
                return d;
            }
            let k = i as usize;
            let bend = f64::from(line.bend[k]) * ROAD_STEP;
            // How far the ground rises on the inside of the bend.
            let rise = -f64::from(if bend > 0.0 { line.fall_left[k] } else { line.fall_right[k] });
            let blind = if line.built[k] == Built::Tunnel { 1.6 } else { clamp(1.0 + rise * 0.16, 0.45, 2.0) };
            hidden += bend * blind;
            if hidden.abs() > 0.75 {
                return d;
            }
            i += i64::from(v.dir);
            d += ROAD_STEP;
        }
        most
    }

    /// Fastest speed at which the bends of the next metres can be taken.
    fn slowest_bend(&self, v: &RoadUser, line: &RoadLine, far: f64) -> f64 {
        let (n, limits) = (line.count, self.limit(v.road));
        let i = sample_at(line, v.along) as i64;
        let side = v.kind.lean * v.nature.pace(line.kind[i as usize], self.grip).1 * self.grip;
        let mut least = f64::INFINITY;
        for k in (0..=(far / ROAD_STEP) as i64).step_by(2) {
            let at = (i + k * i64::from(v.dir)).clamp(0, n as i64 - 1) as usize;
            least = least.min(f64::from(limits[if v.dir == 1 { at } else { n + at }]));
        }
        least * side.sqrt()
    }

    /// Where the wheels of a vehicle can go at the outside of the road, as metres of its middle from the middle of the road.
    fn brink(&self, line: &RoadLine, i: usize, half_width: f64) -> f64 {
        f64::from(line.paved[i]) - half_width + if line.built[i] == Built::Open { SHOULDER } else { -0.1 }
    }

    /// Whether someone who comes toward it would be in the way of a vehicle at `out`. Those who squeeze through count on
    /// the others to move over, though never on a player.
    fn meets(&self, v: &RoadUser, o: &Being, line: &RoadLine, out: f64) -> bool {
        let mut there = o.aside * v.way();
        if v.nature.squeezes && o.user.is_some() && !o.fixed && line.kind[sample_at(line, v.along)] <= RoadKind::Highway {
            there = there.min(-self.brink(line, sample_at(line, o.s), o.half_width) + 0.1);
        }
        (there - out).abs() < o.half_width + v.being.half_width + 0.4 + swell(line, sample_at(line, o.s)) * 0.15 * o.half_length
    }

    /// Seconds until it meets the first one who is in the way, at a speed.
    fn meeting(&self, v: &RoadUser, line: &RoadLine, out: f64, pace: f64, view: f64) -> f64 {
        let way = v.way();
        let mut soonest = f64::INFINITY;
        for o in &self.beings {
            let ahead = (o.s - v.along) * way;
            if o.road != v.road as i32 || o.speed * way > -0.6 || ahead < 0.0 || ahead > view || !self.meets(v, o, line, out) {
                continue;
            }
            soonest = soonest.min((ahead - o.half_length - v.being.half_length).max(0.0) / (pace - o.speed * way));
        }
        soonest
    }

    /// Whether someone is in the lane of a vehicle that drives where it should.
    fn in_lane(&self, v: &RoadUser, o: &Being, own: f64) -> bool {
        o.road == v.road as i32 && !v.is(o) && o.speed * v.way() > -0.6 && (o.aside * v.way() - own).abs() < o.half_width + v.being.half_width + 0.1
    }

    /// Where it goes past somebody, which is no further across than needed.
    fn slot(&self, v: &RoadUser, o: &Being, line: &RoadLine, i: usize) -> f64 {
        let gap = if v.kind.width < 1.0 { 0.42 } else { 0.55 - 0.12 * v.nature.eager };
        let half = v.being.half_width;
        // Corners stick out in a bend, and nobody wants to pay for a stranger's paint.
        let gap = gap + if o.guest { 0.25 } else { 0.0 } + swell(line, i) * (0.5 + 0.1 * o.half_length);
        (o.aside * v.way() - o.half_width - half - gap).max(-(f64::from(line.paved[i]) - half - 0.1))
    }

    /// Works out how it would get past `front` and whoever is so close to that one that there is no getting in between.
    fn plan(&self, v: &RoadUser, line: &RoadLine, i: usize, own: f64, front: &Being, want: f64) -> Option<Plan> {
        let way = v.way();
        let ahead = |o: &Being| (o.s - v.along) * way;
        let room = v.kind.length + 7.0 - 3.5 * v.nature.eager;
        let mut last = front;
        let mut out = self.slot(v, front, line, i);
        let mut slow = (front.speed * way).max(0.0);
        for n in 1.. {
            let next = self.beings.iter().filter(|o| self.in_lane(v, o, own) && ahead(o) > ahead(last) + 0.1).min_by(|a, b| ahead(a).total_cmp(&ahead(b)));
            let Some(next) = next.filter(|o| ahead(o) - o.half_length - ahead(last) - last.half_length < room) else { break };
            if n >= v.nature.chain {
                return None;
            }
            out = out.min(self.slot(v, next, line, i));
            slow = slow.max(next.speed * way);
            last = next;
        }
        let long = ahead(last) + last.half_length + v.being.half_length + 2.5 - v.nature.eager;
        let speed = v.speed();
        let pull = v.kind.pull * (1.0 + FLOORED) * 0.75;
        let mut pace = (want * 1.22).max(slow + 5.0).min(TOP[nth(v.name)]);
        if slow < 0.6 {
            // Nobody rushes past something that stands there.
            pace = pace.min(8.0);
        }
        let mut plan = None;
        // The bends on the way depend on how long it takes, and that on the bends.
        for _ in 0..2 {
            let (from, to) = (speed - slow, pace - slow);
            if to < 1.5 {
                return None;
            }
            let from = from.min(to);
            let gain = (to - from) / pull;
            let covered = (from + to) / 2.0 * gain;
            let seconds = 0.3 + if covered > long { ((from * from + 2.0 * pull * long).sqrt() - from) / pull } else { gain + (long - covered) / to };
            let far = long + slow * seconds;
            plan = Some(Plan { out, seconds, far, pace });
            let bend = self.slowest_bend(v, line, far);
            // Something long swings too wide to go past anybody in a sharp bend.
            if v.kind.length > 7.0 && bend < 8.0 {
                return None;
            }
            if bend >= pace {
                break;
            }
            pace = bend;
        }
        plan
    }

    /// Whether a plan can be carried out here and now.
    fn dares(&self, v: &RoadUser, line: &RoadLine, plan: &Plan, waved: bool) -> bool {
        let nature = v.nature;
        let way = v.way();
        // Whoever has been held up for long gives up waiting for the perfect place.
        let worn = clamp((v.held - 12.0) / 25.0, 0.0, 1.0);
        let trust = if waved { 0.75 } else { 1.0 } * (1.0 - 0.3 * worn);
        let view = self.view(v, VIEW);
        let standing = plan.far - v.speed() * plan.seconds < 12.0 && v.speed() < 2.0;
        let need = (plan.far + 11.0 * nature.doubt * plan.seconds) * nature.sight * trust;
        if view < if standing && v.waiting() > 12.0 { need.min(26.0) } else { need } {
            return false;
        }
        // Those who are careful are never surprised. The others only know about what they see.
        let known = if nature.squeezes { view + 15.0 } else { VIEW };
        // Nobody waits forever behind a truck that blocks the lane. In the end they edge out, and those who come slow down.
        let fed_up = if standing && v.held > 25.0 && self.guests.iter().any(|g| g.road == v.road as i32 && (0.0..24.0).contains(&((g.s - v.along) * way))) { clamp((v.held - 25.0) / 20.0, 0.0, 1.0) } else { 0.0 };
        if self.meeting(v, line, plan.out, plan.pace, known) < (plan.seconds + nature.spare * (1.0 - 0.4 * worn)) * (1.0 - 0.45 * fed_up) {
            return false;
        }
        // Nobody overtakes just before a junction, unless in a great hurry.
        if (self.crossings.end(v.stretch, v.dir) - v.along) * way < plan.far * (1.0 - 0.45 * nature.eager) + 12.0 {
            return false;
        }
        self.beings.iter().all(|o| {
            let ahead = (o.s - v.along) * way;
            let speed = o.speed * way;
            if o.road != v.road as i32 || v.is(o) || speed < -0.6 || (o.aside * way - plan.out).abs() > o.half_width + v.being.half_width + 0.2 {
                return true;
            }
            if ahead < 0.0 {
                // Someone is already on the way past from behind.
                return speed < 0.6 || -ahead - o.half_length - v.being.half_length > (3.0 + (speed - v.speed()).max(0.0) * 2.5) * (1.0 - 0.6 * worn);
            }
            // What it wants to get past does not count while it can still be cleared. Someone else who overtakes opens the way.
            let past = self.slot(v, o, line, sample_at(line, v.along)) >= plan.out - 0.05;
            past || ahead > plan.far + o.half_length || o.passing && nature.eager > 0.5 && speed > plan.pace - 4.0 && ahead - o.half_length - v.being.half_length > 4.0
        })
    }

    /// Thinks about getting past whoever is in front.
    pub(super) fn itch(&self, v: &mut RoadUser, line: &RoadLine, i: usize) {
        let own = ROAD_SHAPES[line.kind[i] as usize].lanes[0];
        let nature = v.nature;
        let way = v.way();
        self.oblige(v);
        v.asks = false;
        if v.leaves() {
            return;
        }
        let speed = v.speed();
        let ahead = self.look(v, own, 70.0);
        let Some(front) = ahead.other.map(|k| &self.beings[k]).filter(|o| o.road == v.road as i32 && o.speed * way > -0.6) else {
            v.held = (v.held - 1.0).max(0.0);
            return;
        };
        let want = self.free(v, line, i);
        let slow = front.speed * way;
        let standing = slow < 0.6;
        // At a blockage, let the head of the queue use the next oncoming
        // gap. Cutting in behind a driver who is edging out can pin both.
        if front.user.is_some() && !front.fixed && slow < 2.5 && speed < 3.5
            && self.guests.iter().any(|g| g.fixed && g.road == v.road as i32
                && (0.0..42.0).contains(&((g.s - front.s) * way))
                && (g.aside * way - own).abs() < g.half_width + v.being.half_width) {
            v.held = 0.;
            return;
        }
        // Behind a truck they stop further away, to have room to steer out.
        let more = if standing && front.guest { 6.0 } else { 0.0 };
        let reach = 11.0 + more + speed * 0.9 + (speed - slow).max(0.0) * (1.5 + 2.0 * nature.eager);
        if ahead.gap > reach || !standing && want - slow < nature.itch {
            v.held = (v.held - 0.5).max(0.0);
            return;
        }
        // At the head, check openings promptly. Sight, oncoming traffic
        // and the available merge space still have to permit the pass.
        if standing && front.guest && front.fixed && ahead.gap < 18.0 {
            v.mull = v.mull.min(0.22);
            v.held += 0.22;
        } else {
            v.held += 0.55;
        }
        // A bus at its stop or a queue starts again by itself, which some cannot wait for.
        let bear = if standing && front.fixed { 0.8 } else if standing { (4.5 - 3.6 * nature.eager) * if v.kind.width < 1.0 { 0.35 } else { 1.0 } } else { nature.bear };
        let flying = speed - slow > 3.0 && nature.eager > 0.5;
        if v.held < bear && !flying || standing && ahead.gap > 16.0 + more {
            return;
        }
        let plan = self.plan(v, line, i, own, front, want).filter(|plan| self.dares(v, line, plan, front.waves));
        let Some(plan) = plan else {
            // It lets the one in front know that it is there.
            v.asks = !front.fixed && ahead.gap < 16.0 + speed * 0.4;
            if v.asks && nature.eager > 0.1 && v.held > 5.0 {
                let patience = 24.0 - 7.0 * nature.eager + 10.0 * hash2(v.index as i32, v.jumps as i32, 957);
                warn(v, patience);
            }
            return;
        };
        v.passing = true;
        v.pass = Pass { out: plan.out, rush: plan.pace, back: false, pressed: false };
        v.held = 0.0;
        // What it waited behind no longer counts, or it would give up at once.
        v.set(f::WAIT, 0.0);
        // Routine passes usually need only an indicator. Warn a player or
        // someone particularly close, and let impatient drivers signal more.
        if front.guest || ahead.gap < 4. || hash2(v.index as i32, i as i32, 958) < nature.horn {
            warn(v, 10.0);
        }
    }

    /// Makes room for someone behind who wants past.
    fn oblige(&self, v: &mut RoadUser) {
        v.calm = (v.calm - 0.55).max(0.0);
        if v.calm > 0.0 || v.polite > 0.0 || v.speed() < 2.0 {
            return;
        }
        let way = v.way();
        let asked = self.beings.iter().any(|o| o.asks && o.road == v.road as i32 && o.speed * way > 0.6 && (1.0..32.0).contains(&((v.along - o.s) * way)));
        if !asked {
            return;
        }
        v.calm = 9.0;
        if hash2(v.index as i32, self.tick, 958) < v.nature.yields {
            v.polite = 4.0 + 3.0 * hash2(v.index as i32, self.tick, 959);
            // Lorries and buses sit high, and tell others when the road is clear.
            v.waves = v.kind.length > 7.0 && self.view(v, 150.0) >= 150.0 && self.oncoming(v, 210.0, 0.0) >= 210.0;
        }
    }

    /// Watches the road while it is on its way past.
    pub(super) fn go_past(&self, v: &mut RoadUser, line: &RoadLine, i: usize) {
        let own = ROAD_SHAPES[line.kind[i] as usize].lanes[0];
        let nature = v.nature;
        let way = v.way();
        let speed = v.speed();
        let half = v.being.half_length;
        let into = |v: &mut RoadUser| {
            v.passing = false;
            v.pass = Pass::default();
            v.mull = 1.2 - 0.7 * v.nature.eager;
        };
        if own == 0.0 || ROAD_SHAPES[line.kind[i] as usize].median > 0.0 {
            return into(v);
        }
        // The first one in the lane whose nose is not yet behind this tail.
        let tail = 1.6 - 0.8 * nature.eager;
        let left = |o: &Being| (o.s - v.along) * way;
        let first = self.beings.iter().filter(|o| self.in_lane(v, o, own) && left(o) + o.half_length + half + tail > 0.0).min_by(|a, b| left(a).total_cmp(&left(b)));
        let Some(o) = first.filter(|o| left(o) - o.half_length - half < 34.0) else { return into(v) };
        let gap = left(o) - o.half_length - half;
        let slow = (o.speed * way).max(0.0);
        let view = self.view(v, 260.0) + 15.0;
        let known = if nature.squeezes { view } else { VIEW };
        let level = gap < 0.4;
        if !level {
            // There is room to get in behind this one. Is it worth going on?
            let room = 2.5 + (speed - slow).max(0.0) * 0.9 + speed * 0.25 * nature.close;
            let want = self.free(v, line, i);
            let on = !v.pass.back && (slow < 0.6 || want - slow > nature.itch * 0.8);
            // Halfway out round a truck that stands there, going on is quicker than getting back.
            let halfway = o.guest && slow < 0.6 && v.out < own - 0.7;
            let (spare, sight) = if halfway { (0.0, 0.0) } else { (0.3 + nature.spare * 0.5, 0.5 * nature.sight) };
            // A truck that stands on the other side may be in the way by now.
            let blocked = |p: &Plan| self.guests.iter().any(|g| {
                let ahead = left(g);
                g.road == v.road as i32 && g.speed.abs() < 0.6 && ahead > 0.0 && ahead < p.far + 8.0 && (g.aside * way - p.out).abs() < g.half_width + v.being.half_width + 0.2
            });
            let plan = if on { self.plan(v, line, i, own, o, want).filter(|p| !blocked(p) && p.seconds + spare < self.meeting(v, line, p.out, p.pace.max(speed), known) && view > p.far * sight) } else { None };
            if let Some(plan) = plan {
                v.pass = Pass { out: plan.out, rush: plan.pace, back: false, pressed: false };
                return;
            }
            if gap > room || v.pass.back && gap > 1.5 {
                return into(v);
            }
            // Too close to turn in behind it at this speed.
            v.pass = Pass { back: true, pressed: false, rush: 0.0, ..v.pass };
            return;
        }
        v.pass.out = self.slot(v, o, line, i).min(v.pass.out + 0.3);
        // Alongside. Whether it still works out depends on who comes, and on how much is left.
        let rest = left(o) + o.half_length + half + tail;
        let pace = v.pass.rush.max(speed).min(self.slowest_bend(v, line, 24.0)).max(0.5);
        let seconds = rest / (pace.min(speed + 2.0) - slow).max(0.8);
        let meeting = self.meeting(v, line, v.pass.out, speed.max(pace - 2.0), known);
        let tight = meeting < seconds + 0.5;
        if v.pass.back {
            // Once dropping back it stays with that, unless nobody comes after all.
            v.pass.back = tight || meeting < seconds + 3.0 || speed < slow;
        } else if tight {
            // With its nose in front it gets in there. Otherwise it brakes.
            let ahead = left(o) < -0.15 * o.half_length;
            v.pass.back = !ahead;
            v.pass.pressed = ahead;
        } else {
            v.pass.pressed = false;
        }
    }

    /// The speed that somebody has in mind while overtaking, or while others do. `cruise` is what it would be otherwise.
    pub(super) fn alongside(&self, v: &RoadUser, line: &RoadLine, i: usize, cruise: f64) -> f64 {
        self.with_care(v, self.keep_up(v, line, i, cruise))
    }

    /// Creeps past a truck that stands about in the road, for it may do anything.
    fn with_care(&self, v: &RoadUser, cruise: f64) -> f64 {
        self.guests.iter().fold(cruise, |cruise, g| {
            let ahead = (g.s - v.along) * v.way();
            let free = (g.aside * v.way() - v.out).abs() - g.half_width - v.being.half_width;
            if g.road != v.road as i32 || g.speed.abs() > 2.0 || free > 1.4 || ahead < -g.half_length - v.being.half_length || ahead > 30.0 {
                return cruise;
            }
            let near = (ahead - g.half_length - v.being.half_length).max(0.0);
            let pace = 2.6 + free.max(0.0) * 3.5;
            cruise.min((pace * pace + 2.0 * 1.6 * near).sqrt())
        })
    }

    fn keep_up(&self, v: &RoadUser, line: &RoadLine, i: usize, cruise: f64) -> f64 {
        let way = v.way();
        if v.passing {
            if v.pass.back {
                let slow = self.beings.iter().filter(|o| o.road == v.road as i32 && !v.is(o) && o.speed * way > -0.6 && (o.s - v.along).abs() < 14.0 && (o.aside * way) > v.out).fold(f64::INFINITY, |least, o| least.min(o.speed * way));
                return cruise.min((if slow.is_finite() { slow } else { v.speed() } - 4.0).max(0.0));
            }
            return cruise.max(v.pass.rush + if v.pass.pressed { 2.0 } else { 0.0 }).min(self.slowest_bend(v, line, 8.0) * 1.05).min(TOP[nth(v.name)]);
        }
        let mut out = cruise;
        for o in self.beings.iter().filter(|o| o.passing && o.road == v.road as i32 && !v.is(o)) {
            let ahead = (o.s - v.along) * way;
            if o.speed * way > 0.0 {
                // Someone with his nose in front has to get in. Nobody races whoever goes past.
                if o.pressed && ahead > -1.0 && ahead < 16.0 {
                    out = out.min((o.speed * way - 4.0).max(2.0));
                } else if ahead.abs() < 12.0 {
                    out = out.min(v.speed().max(3.0) + 0.2);
                }
            } else if ahead > 0.0 && ahead < 20.0 + 3.5 * (v.speed() - o.speed * way) && o.intent * way + o.half_width > ROAD_SHAPES[line.kind[i] as usize].lanes[0] - v.being.half_width - 0.5 {
                // Someone comes on this side.
                out = out.min(cruise * 0.68);
            }
        }
        out
    }

    /// How far out it has to be for others to get through, if they come over the middle or go past. `own` is its lane.
    pub(super) fn make_room(&self, v: &RoadUser, line: &RoadLine, i: usize, own: f64) -> f64 {
        let way = v.way();
        let half = v.being.half_width;
        let brink = self.brink(line, i, half);
        let mut out = own;
        for o in &self.beings {
            if o.road != v.road as i32 || v.is(o) || o.guest && o.fixed {
                continue;
            }
            let (ahead, speed) = ((o.s - v.along) * way, o.speed * way);
            let touch = o.half_length + v.being.half_length;
            let near = if speed < -0.6 { ahead > -touch && ahead < touch + 6.0 + 3.4 * (v.speed() - speed) } else { o.passing && ahead.abs() < touch + 8.0 };
            if !near {
                continue;
            }
            let reach = (o.aside * way).max(o.intent * way) + o.half_width + half + 0.42;
            // Something in the lane itself is not made room for, but braked for.
            if reach < brink + 1.2 {
                out = out.max(reach.min(brink));
            }
        }
        out
    }

    /// Somebody long comes round a corner here and needs the place where this one waits, so it backs up and holds still.
    pub(super) fn back_off(&self, v: &mut RoadUser) -> bool {
        if v.speed() > 0.3 || v.curve().is_some() || v.halt.is_some() {
            return false;
        }
        let own = v.being;
        // How far the way of anyone in a corner is from this one, beyond what both need, and at which part of it: -2 is its tail.
        let least = self.beings.iter().filter(|o| !v.is(o) && (o.y - own.y).abs() < 4.0 && hypot(o.x - own.x, o.z - own.z) < o.half_length + own.half_length + 4.0);
        let (least, part) = least.filter_map(|o| o.corner.map(|end| (o, end))).fold((f64::INFINITY, 0), |least, (o, (ex, ez))| {
            let (ax, az) = (o.x - o.hx * o.half_length, o.z - o.hz * o.half_length);
            let (dx, dz) = (ex - ax, ez - az);
            let long = (dx * dx + dz * dz).max(0.01);
            // Whoever is ahead on the same way out is only followed.
            if (dx * own.hx + dz * own.hz) / long.sqrt() > 0.8 {
                return least;
            }
            (-2..=2).fold(least, |least, k| {
                let at = f64::from(k) / 2.0 * (own.half_length - own.half_width).max(0.0);
                let (x, z) = (own.x + own.hx * at, own.z + own.hz * at);
                let t = clamp(((x - ax) * dx + (z - az) * dz) / long, 0.0, 1.0);
                let free = hypot(x - ax - dx * t, z - az - dz * t) - o.half_width - own.half_width;
                if free < least.0 { (free, k) } else { least }
            })
        });
        // Once its nose is past, backing up would only bring it into the way again.
        if least > 0.9 || part < 0 {
            return false;
        }
        let back = least < 0.45 && self.behind(v, v.out).0 > 1.0;
        // With a queue behind it, it is quicker out of the way by driving on.
        if !back && least < 0.45 || v.waiting() > 20.0 {
            return false;
        }
        ease(v, if back { -1.1 } else { 0.0 });
        // The road ahead of it is free, so nothing else counts how long it has stood here.
        let wait = v.get(f::WAIT) + 3.0 * STEP_SECONDS;
        v.set(f::WAIT, wait);
        v.along += v.way() * v.shunt * STEP_SECONDS;
        v.set(f::V, 0.0);
        v.push = 0.0;
        true
    }

    /// Two who stand nose to nose, each a little over the middle, back off and turn out until both can go on. True while it
    /// does so.
    pub(super) fn wriggle(&self, v: &mut RoadUser, gap: f64, other: Option<&Being>, wanted: f64) -> bool {
        let Some(o) = other else { return false };
        let stuck = gap < 5.0 && v.speed() < 0.2 && v.waiting() > 2.0 && o.road == v.road as i32 && v.curve().is_none() && v.halt.is_none();
        // Those in front who drive the same way have to go first.
        if !stuck || o.way == v.dir && !o.fixed {
            return false;
        }
        if o.guest {
            if self.make_way(v, gap, o) {
                return true;
            }
            // Half out with somebody close behind, there is no backing up in one go. While nobody comes it shuffles round.
            if !v.passing || v.pass.back || v.reverse > 0.0 || v.shunt == 0.0 && v.waiting() < 7.0 || self.oncoming(v, 45.0, 0.0) < 45.0 {
                return false;
            }
        }
        let line = &self.land.roads[v.road];
        let i = sample_at(line, v.along);
        // Whoever stands beside the tarmac is passed on the side of the road.
        let aside = o.fixed && o.user.is_some() && o.aside * v.way() - o.half_width > f64::from(line.paved[i]) - 0.1;
        let out = if v.passing || aside { wanted } else { self.brink(line, i, v.being.half_width) };
        let across = self.elbow_room(v, out) - v.out;
        let clear = o.half_width + v.being.half_width + 0.3 - (v.out - o.aside * v.way()).abs();
        if across.abs() < 0.05 || clear < 0.0 {
            return false;
        }
        // To and fro as at any tight spot, a little further out with each go.
        let (may_back, may_go) = (self.behind(v, v.out).0 > 1.0 && gap < 4.6, gap > 1.1);
        let pace = match (v.shunt > 0.0, may_back, may_go) {
            (true, _, true) | (false, false, true) => 1.1,
            (_, true, _) => -1.0,
            _ => 0.0,
        };
        ease(v, pace);
        // Backwards the tail goes where the nose came from.
        v.bear(if v.shunt < 0.0 { clamp(across * -0.4, -0.16, 0.16) } else { clamp(across * 0.4, -0.3, 0.3) }, if v.shunt < 0.0 { -0.9 } else { 0.9 }, 1.2);
        v.along += v.way() * v.shunt * STEP_SECONDS;
        // Hemmed in at both ends it edges over on the spot, slowly at first, so that no jam lasts for good.
        // While it rolls it goes where its nose points, and is helped along only a little.
        let edge = if v.shunt == 0.0 { clamp(0.02 * (v.waiting() - 6.0), 0.0, 0.32) } else { clamp(0.03 * (v.waiting() - 6.0), 0.06, 0.34) };
        v.out += (v.get(f::DRIFT) * v.shunt + clamp(across, -edge, edge)) * STEP_SECONDS;
        v.set(f::V, 0.0);
        v.push = 0.0;
        true
    }

    /// Whether a truck that stands there is still ahead in the way of somebody on the way round it.
    pub(super) fn rounds(&self, v: &RoadUser) -> bool {
        let ahead = self.look(v, v.out, 22.0);
        ahead.other.is_some_and(|k| self.beings[k].guest && self.beings[k].speed.abs() < 0.6)
    }

    /// Someone who stands too close behind a truck to steer out round it waits for it to drive on. When that takes long, it
    /// backs up once, far enough to get out in one go.
    fn make_way(&self, v: &mut RoadUser, gap: f64, o: &Being) -> bool {
        let need = swing(v, o) + 0.5;
        if v.rested > 0.0 || o.speed.abs() > 0.3 || gap > need - 1.5 || v.waiting() < 8.0 + 4.0 * hash2(v.index as i32, 0, 960) {
            return false;
        }
        let far = (need - gap).min(self.behind(v, v.out).0 - 1.2);
        if far < 1.0 {
            return false;
        }
        v.reverse = far;
        true
    }

    /// Rolls back for as long as it wants to and there is room, as gently as somebody who looks over a shoulder.
    pub(super) fn roll_back(&self, v: &mut RoadUser) {
        v.reverse = v.reverse.min(self.behind(v, v.out).0 - 0.9);
        let pace = -v.shunt;
        let most = (2.0 * 0.7 * v.reverse.max(0.0)).sqrt().min(1.5);
        let pace = if most > pace { (pace + 0.8 * STEP_SECONDS).min(most) } else { most.max(pace - 3.0 * STEP_SECONDS) };
        // Straight back along the lane, so that all of the length is won.
        v.bear(0.0, -pace, GENTLE);
        v.out -= v.get(f::DRIFT) * pace * STEP_SECONDS;
        v.along -= v.way() * pace * STEP_SECONDS;
        v.reverse -= pace * STEP_SECONDS;
        let push = (-pace - v.shunt) / STEP_SECONDS;
        v.acceleration += (push - v.acceleration) * 0.2;
        v.shunt = -pace;
        v.set(f::V, 0.0);
        v.push = 0.0;
        if v.reverse < 0.03 {
            (v.reverse, v.shunt, v.rested) = (0.0, 0.0, 25.0);
        }
    }

    /// Nobody steers into whoever is beside them. Those who are too close move apart.
    pub(super) fn elbow_room(&self, v: &RoadUser, wanted: f64) -> f64 {
        let way = v.way();
        let (mut least, mut most) = (f64::NEG_INFINITY, f64::INFINITY);
        // Something long that stands askew reaches further.
        let askew = v.get(f::DRIFT).abs() * v.being.half_length * 0.7 + swell(&self.land.roads[v.road], sample_at(&self.land.roads[v.road], v.along)) * 0.08 * v.being.half_length;
        for o in &self.beings {
            // Stones and people at the edge are kept clear of before they are reached.
            let ahead = (o.s - v.along) * way;
            let soon = if o.user.is_none() && !o.guest && ahead > 0.0 { 3.0 + v.speed() * 1.6 } else { 0.9 };
            if o.road != v.road as i32 || v.is(o) || ahead.abs() > o.half_length + v.being.half_length + soon {
                continue;
            }
            let (place, need) = (o.aside * way, o.half_width + v.being.half_width + 0.28 + askew);
            if place > v.out {
                most = most.min(place - need);
            } else {
                least = least.max(place + need);
            }
        }
        if least > most { (least + most) / 2.0 } else { clamp(wanted, least, most) }
    }

    /// The hardest that a driver has to brake for someone who comes straight at him, in m/s², when both do.
    pub(super) fn head_on(&self, v: &RoadUser, o: &Being, gap: f64) -> f64 {
        let (speed, other) = (v.speed(), -o.speed * v.way());
        // A player may not brake at all.
        let share = if o.guest { 0.65 } else { 1.0 };
        let need = speed * (speed + other) / (2.0 * ((gap - 3.0) * share).max(0.5));
        if need > 1.8 { -need * 1.12 } else { f64::INFINITY }
    }

    /// Pull of the engine while it goes past somebody.
    pub(super) fn floored(v: &RoadUser) -> f64 {
        if v.passing && !v.pass.back { 1.0 + FLOORED } else { 1.0 }
    }

    /// The speed at which long vehicles meet where the road is hardly wide enough. Whoever drives uphill goes first, by law.
    pub(super) fn narrow(&self, v: &RoadUser, line: &RoadLine, i: usize) -> f64 {
        if line.kind[i] < RoadKind::Rough || v.being.half_width < 1.0 || self.oncoming(v, 44.0, 3.0) > 43.0 {
            return f64::INFINITY;
        }
        let further = sample_at(line, v.along + v.way() * 24.0);
        if line.y[further] < line.y[i] - 0.3 { 1.6 } else { 4.0 }
    }

    /// Seconds between two looks at the road for someone who overtakes.
    pub(super) fn looks(&self, v: &RoadUser) -> bool {
        (self.tick + v.index as i32) % 6 == 0
    }
}

/// How sharp a bend is, from 0 to 1 in a hairpin.
fn swell(line: &RoadLine, i: usize) -> f64 {
    clamp(f64::from(line.bend[i]).abs() / 0.06, 0.0, 1.0)
}

/// Brings something that shunts to and fro to another pace, as fast as a careful foot does. Below zero is backwards.
fn ease(v: &mut RoadUser, pace: f64) {
    let push = clamp((pace - v.shunt) / STEP_SECONDS, -1.6, 1.6);
    v.shunt += push * STEP_SECONDS;
    v.acceleration += (push - v.acceleration) * 0.2;
}
