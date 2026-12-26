//! Ways along the roads, and places on them.
use super::land::{with_pieces, Land, OpenTunnel};
use super::pack::{Built, RoadSample, ROAD_STEP};
use super::roads::{line_of, or_one, sample_of, RoadLine};
use crate::types::SpawnPad;

/// A stretch of road between two junctions or ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stretch {
    pub road: usize,
    pub from: usize,
    pub to: usize,
    /// Nodes at its lower and higher sample.
    pub a: usize,
    pub b: usize,
}

/// Part of a journey: one road from one sample to another, in either direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Leg {
    pub road: usize,
    pub from: usize,
    pub to: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnRoad {
    pub road: usize,
    /// Metres along it.
    pub s: f64,
    /// Metres left of its middle, for someone going toward higher samples.
    pub aside: f64,
    pub distance: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spot {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub hx: f64,
    pub hz: f64,
    pub bank: f64,
}

/// How the roads hang together. `Land` keeps one, made when somebody first asks.
#[derive(Clone, Debug, Default)]
pub struct RoadGraph {
    pub stretches: Vec<Stretch>,
    /// Stretches that meet at each junction.
    pub nodes: Vec<Vec<usize>>,
}

impl RoadGraph {
    fn new(roads: &[RoadLine]) -> Self {
        #[derive(Clone, Copy)]
        struct Mark {
            sample: usize,
            node: usize,
        }
        let mut marks: Vec<Vec<Mark>> = vec![Vec::new(); roads.len()];
        let mut count = 0;
        for (road, r) in roads.iter().enumerate() {
            for (sample, join) in [(0, r.start), (r.count - 1, r.end)] {
                let known = join.and_then(|j| marks[j.road].iter().find(|m| m.sample.abs_diff(j.sample) < 3).copied());
                let node = known.map_or(count, |m| m.node);
                count += usize::from(known.is_none());
                marks[road].push(Mark { sample, node });
                if let (Some(j), None) = (join, known) {
                    marks[j.road].push(Mark { sample: j.sample, node });
                }
            }
        }
        // A road that is joined by a later one gets its marks after its own ends were numbered, so the order is settled last.
        let mut out = Self { stretches: Vec::new(), nodes: vec![Vec::new(); count] };
        for (road, list) in marks.iter_mut().enumerate() {
            list.sort_by_key(|m| m.sample);
            for pair in list.windows(2) {
                let (p, q) = (pair[0], pair[1]);
                if q.sample - p.sample < 3 {
                    continue;
                }
                out.nodes[p.node].push(out.stretches.len());
                out.nodes[q.node].push(out.stretches.len());
                out.stretches.push(Stretch { road, from: p.sample, to: q.sample, a: p.node, b: q.node });
            }
        }
        out
    }
}

/// Finds ways along the roads, and places on them. This is a light view of a land: `RoadNet::new(&land)` costs next to
/// nothing after the first time, so keep the `Arc<Land>` and make a net wherever one is needed.
#[derive(Clone, Copy)]
pub struct RoadNet<'a> {
    pub land: &'a Land,
    pub graph: &'a RoadGraph,
}

impl<'a> RoadNet<'a> {
    pub fn new(land: &'a Land) -> Self {
        Self { land, graph: land.graph.get_or_init(|| RoadGraph::new(&land.roads)) }
    }

    #[inline]
    pub fn stretches(&self) -> &'a [Stretch] {
        &self.graph.stretches
    }

    /// Stretches that meet at each junction.
    #[inline]
    pub fn nodes(&self) -> &'a [Vec<usize>] {
        &self.graph.nodes
    }

    /// The road closest to a place, if one is within `reach` metres. Give a height to ignore bridges above and tunnels below.
    pub fn nearest(&self, x: f64, z: f64, reach: f64, y: Option<f64>) -> Option<OnRoad> {
        with_pieces(|pieces| {
            self.land.road_index.within(x - reach, z - reach, x + reach, z + reach, pieces);
            let mut best = None;
            let mut least = reach;
            for &piece in &*pieces {
                let (road, i) = (line_of(piece), sample_of(piece));
                let r = &self.land.roads[road];
                let (ax, az) = (r.x[i], r.z[i]);
                let (dx, dz) = (r.x[i + 1] - ax, r.z[i + 1] - az);
                let l2 = or_one(dx * dx + dz * dz);
                let t = (((x - ax) * dx + (z - az) * dz) / l2).clamp(0.0, 1.0);
                let (ex, ez) = (x - ax - dx * t, z - az - dz * t);
                let distance = (ex * ex + ez * ez).sqrt();
                if distance >= least || y.is_some_and(|y| (r.y[i] - y).abs() > 5.0) {
                    continue;
                }
                least = distance;
                best = Some(OnRoad { road, s: (i as f64 + t) * ROAD_STEP, aside: (ex * dz - ez * dx) / l2.sqrt(), distance });
            }
            best
        })
    }

    /// Position and direction at `s` metres along a road, `aside` metres left of its middle.
    pub fn spot(&self, road: usize, s: f64, aside: f64) -> Spot {
        let r = &self.land.roads[road];
        let at = (s / ROAD_STEP).max(0.0).min(r.count as f64 - 1.0001);
        let i = at as usize;
        let f = at - i as f64;
        let mix = |v: &[f64]| v[i] + (v[i + 1] - v[i]) * f;
        let mix32 = |v: &[f32]| f64::from(v[i]) + (f64::from(v[i + 1]) - f64::from(v[i])) * f;
        let (hx, hz) = (mix32(&r.hx), mix32(&r.hz));
        let l = or_one((hx * hx + hz * hz).sqrt());
        let (hx, hz) = (hx / l, hz / l);
        let bulge = ((f64::from(r.bend[i]) + f64::from(r.bend[i + 1])) / 4.0) * ROAD_STEP * ROAD_STEP * f * (1.0 - f);
        let left = aside - bulge;
        let bank = mix32(&r.bank);
        Spot { x: mix(&r.x) + hz * left, y: mix(&r.y) + aside * bank, z: mix(&r.z) - hx * left, hx, hz, bank }
    }

    /// A place to stand in the left lane, facing toward higher samples (`way` 1) or lower ones (-1).
    pub fn pad(&self, road: usize, sample: usize, way: i32) -> SpawnPad {
        let r = &self.land.roads[road];
        let hold = |i: i64| i.max(3).min(r.count as i64 - 4) as usize;
        let mut i = hold(sample as i64);
        // Tunnels and bridges are no place to start.
        for d in 0..400 {
            if r.built[i] == Built::Open {
                break;
            }
            i = hold(sample as i64 + if d % 2 == 1 { d } else { -d });
        }
        let lanes = r.kind[i].shape().lanes;
        let way = f64::from(way);
        let p = self.spot(road, i as f64 * ROAD_STEP, way * lanes[lanes.len() - 1]);
        SpawnPad { x: p.x, z: p.z, yaw: (p.hx * way).atan2(p.hz * way) }
    }

    /// The shortest way along the roads, or None when there is none.
    pub fn route(&self, from: RoadSample, to: RoadSample) -> Option<Vec<Leg>> {
        let (stretches, nodes) = (self.stretches(), self.nodes());
        let inside = |p: RoadSample| stretches.iter().position(|s| s.road == p.road && s.from <= p.sample && s.to >= p.sample);
        let (first, last) = (inside(from)?, inside(to)?);
        if first == last {
            return Some(vec![Leg { road: from.road, from: from.sample, to: to.sample }]);
        }
        // Costs are samples, and `usize::MAX` stands for a junction that nobody has reached.
        let mut cost = vec![usize::MAX; nodes.len()];
        let mut via = vec![usize::MAX; nodes.len()];
        let mut done = vec![false; nodes.len()];
        let (start, goal) = (stretches[first], stretches[last]);
        cost[start.a] = from.sample - start.from;
        cost[start.b] = cost[start.b].min(start.to - from.sample);
        via[start.a] = first;
        via[start.b] = first;
        loop {
            let n = (0..nodes.len()).filter(|&i| !done[i] && cost[i] < usize::MAX).min_by_key(|&i| cost[i])?;
            done[n] = true;
            if done[goal.a] && done[goal.b] {
                break;
            }
            for &k in &nodes[n] {
                let s = stretches[k];
                let other = if s.a == n { s.b } else { s.a };
                let c = cost[n] + s.to - s.from;
                if c < cost[other] {
                    cost[other] = c;
                    via[other] = k;
                }
            }
        }
        let low = cost[goal.a] + to.sample - goal.from < cost[goal.b] + goal.to - to.sample;
        let mut node = if low { goal.a } else { goal.b };
        let mut legs = vec![Leg { road: to.road, from: if low { goal.from } else { goal.to }, to: to.sample }];
        while via[node] != first {
            let s = stretches[via[node]];
            let (from, to, entered) = if s.a == node { (s.to, s.from, s.b) } else { (s.from, s.to, s.a) };
            legs.push(Leg { road: s.road, from, to });
            node = entered;
        }
        legs.push(Leg { road: from.road, from: from.sample, to: if start.a == node { start.from } else { start.to } });
        legs.reverse();
        // Neighbouring stretches of one road become a single leg.
        let mut merged: Vec<Leg> = Vec::new();
        for leg in legs.into_iter().filter(|l| l.from != l.to) {
            match merged.last_mut() {
                Some(before) if before.road == leg.road && before.to == leg.from && (before.to > before.from) == (leg.to > leg.from) => before.to = leg.to,
                _ => merged.push(leg),
            }
        }
        Some(merged)
    }
}

/// Tunnels of the whole world, as stretches of road that run inside a hill.
pub fn tunnels_of(roads: &[RoadLine]) -> Vec<OpenTunnel> {
    let mut out = Vec::new();
    for (road, r) in roads.iter().enumerate() {
        let mut from = 0;
        for run in r.built.chunk_by(|a, b| a == b) {
            if run[0] == Built::Tunnel {
                out.push(OpenTunnel { road, from, to: from + run.len() - 1 });
            }
            from += run.len();
        }
    }
    out
}
