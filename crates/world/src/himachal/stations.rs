//! Shared geometry for terrain, steering, collisions and the town renderer.
//! u runs along traffic, d away from the pavement into the forecourt.
use super::*;
use crate::{BoxProp, Surface, Vec3, Xz};
#[derive(Debug, Clone, Copy)]
pub struct Station {
    pub road: usize,
    pub way: i32,
    pub s: f64,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub hx: f64,
    pub hz: f64,
    pub paved: f64,
    pub slope: f64,
    pub lanes: usize,
    pub style: usize,
}

impl Station {
    pub fn at(self, u: f64, d: f64) -> Vec3 {
        Vec3::new(self.x + self.hx * u + self.hz * d, self.y + u * self.slope, self.z + self.hz * u - self.hx * d)
    }
    pub fn local(self, x: f64, z: f64) -> (f64, f64) {
        let (a, b) = (x - self.x, z - self.z);
        (a * self.hx + b * self.hz, a * self.hz - b * self.hx)
    }
    pub fn lane(self, i: usize) -> f64 {
        4. + 5. * i as f64
    }
    pub fn last(self) -> usize {
        self.lanes - 1
    }
    pub fn office(self) -> f64 {
        self.lane(self.last()) + 6.
    }
    /// Signed distance to the paved turnout. The two mouths flare into the
    /// road. The forecourt narrows behind the pumps to follow the hillside.
    pub fn pavement(&self, u: f64, d: f64) -> f64 {
        let end = u.abs();
        let inner = 13. - end - 0.55 * (2.3 - d).max(0.);
        let outer = end - 29. - 0.65 * (8. - d).max(0.);
        let plaza = (2.3 - d).min(inner);
        let back = self.office() + 3.;
        let bevel = std::f64::consts::FRAC_1_SQRT_2 * (end + d - 23. - back);
        plaza.max(outer).max(d - back).max(bevel)
    }
    pub fn solids(self, id: usize, out: &mut Vec<BoxProp>) {
        let mut block = |u: f64, d: f64, w: f64, h: f64, l: f64| {
            let mut p = self.at(u, d);
            p.y += h * 0.5 - 0.15;
            out.push(BoxProp {
                id: format!("pump{id}.{}", out.len()),
                position: p,
                half: Vec3::new(w / 2., h / 2. + 0.15, l / 2.),
                surface: Surface::Rock,
                pitch: 0.,
                facing: Some(Xz::new(-self.hz, self.hx)),
            });
        };
        for i in 0..self.lanes {
            let d = self.lane(i) + 2.;
            block(0., d, 0.89, 1.94, 0.74);
            for u in [-2.65, 2.65] {
                block(u, d, 0.38, 4.65, 0.38);
            }
        }
        block(0., self.office(), 8., 3.25, 4.2);
        block(-13., self.office(), 1.84, 6.2, 0.56);
    }
}

impl Land {
    /// Called before building any town, sign or vegetation caches.
    pub fn with_stations(mut self) -> Self {
        if !self.stations.is_empty() {
            return self;
        }
        let mut sites = sites_of(&self).all.clone();
        sites.retain(|s| s.kind != SiteKind::Fuel);
        for (road, r) in self.roads.iter().enumerate() {
            if r.count < 110 {
                continue;
            }
            let mut next = 48;
            for i in (48..r.count - 48).step_by(3) {
                if i < next || r.kind[i] > RoadKind::Hill {
                    continue;
                }
                let slope = (r.y[i + 6] - r.y[i - 6]) / (12. * ROAD_STEP);
                if slope.abs() > 0.046
                    || (i - 10..=i + 10).any(|j| {
                        r.built[j] != Built::Open
                            || r.lay[j].abs() > 0.1
                            || r.bend[j].abs() > 0.004
                            || (r.y[j] - r.y[i] - (j as f64 - i as f64) * ROAD_STEP * slope).abs() > 0.29
                    })
                {
                    continue;
                }
                let side = if (road + self.stations.len()) % 2 == 0 { 1 } else { -1 };
                for way in [side, -side] {
                    let sign = f64::from(way);
                    let paved = f64::from(r.paved[i]);
                    let edge = beside_road(r, i, paved * sign);
                    let lanes = if r.kind[i] < RoadKind::Hill && i % 5 != 0 { 3 } else { 2 };
                    let a = Station {
                        road,
                        way,
                        s: i as f64 * ROAD_STEP,
                        x: edge.x,
                        z: edge.z,
                        y: r.y[i],
                        hx: f64::from(r.hx[i]) * sign,
                        hz: f64::from(r.hz[i]) * sign,
                        paved,
                        slope: slope * sign,
                        lanes,
                        style: if r.y[i] * REAL_HEIGHT > 2200. {
                            2
                        } else if lanes == 3 {
                            0
                        } else {
                            1
                        },
                    };
                    let p = a.at(0., 10.);
                    if sites.iter().any(|s| (s.x - p.x).abs() < 80. && (s.z - p.z).hypot(s.x - p.x) < s.radius + 39.)
                        || super::sites::crossed(&self, p.x, p.z, road, i, 39.)
                    {
                        continue;
                    }
                    if [-24., 0., 24.].iter().any(|&u| {
                        let p = a.at(u, a.office());
                        (self.smooth_at(p.x, p.z) - p.y).abs() > 4.8
                            || self.river_gap(p.x, p.z, 14.) < 13.
                            || self.lake_at(p.x, p.z) > -1e6
                    }) {
                        continue;
                    }
                    sites.push(Site {
                        kind: SiteKind::Fuel,
                        x: p.x,
                        y: p.y,
                        z: p.z,
                        hx: -a.hz,
                        hz: a.hx,
                        radius: 34.,
                        foot: 0.,
                        seed: i as i32,
                        road: Some(road),
                        sample: i,
                        side: way,
                    });
                    self.stations.push(a);
                    next = i + 480;
                    break;
                }
            }
        }
        self.sites = std::sync::OnceLock::from(super::sites::SiteBook::from_sites(sites));
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_lane_matches_the_terrain_and_clears_the_posts() {
        let land = Land::load(include_bytes!("../../../../assets/himachal.world")).unwrap().enliven().with_stations();
        let mut styles = [0; 3];
        assert_eq!(sites_of(&land).all.iter().filter(|s| s.kind == SiteKind::Fuel).count(), land.stations.len());
        for (id, a) in land.stations.iter().enumerate() {
            styles[a.style] += 1;
            // Both ramps must lead continuously from asphalt to the pumps.
            for u in [-21., 21., 0.] {
                for d in [0.2, 1.2, 2.4, 3.5, 6., a.lane(a.last())] {
                    if u == 0. && d < 2.4 {
                        continue;
                    }
                    let p = a.at(u, d);
                    let survey = land.survey(p.x, p.z, 1., 1, 1., &[]);
                    assert_eq!(super::super::material::surface_of(&land, &survey, 0), Surface::Tarmac, "{id} u={u} d={d}");
                }
            }
            let mut boxes = vec![];
            a.solids(id, &mut boxes);
            for i in 0..a.lanes {
                let d = a.lane(i);
                for u in [-8., 0., 8.] {
                    let p = a.at(u, d);
                    let (along, across) = a.local(p.x, p.z);
                    assert!((along - u).abs() < 1e-4 && (across - d).abs() < 1e-4);
                    assert!((land.height_at(p.x, p.z, &[]) - p.y).abs() < 0.01, "station {id}");
                }
                for b in &boxes {
                    let place = b.position;
                    let (_, across) = a.local(place.x, place.z);
                    assert!((across - d).abs() > b.half.z + 1.3, "station {id}");
                }
            }
        }
        println!("by style {styles:?}");
        assert!(styles.iter().all(|n| *n > 0));
    }
}
