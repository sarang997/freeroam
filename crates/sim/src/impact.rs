//! Permanent panel damage from solved contacts, in the model's local space.
use crate::Physics;
use rapier3d::prelude::{RigidBodyHandle, Vector};

/// Two independent crush zones per vehicle. XYZ is the impact centre, W the
/// depth in metres (negative across the vehicle, positive along it).
#[derive(Default, Debug, Clone, Copy)]
pub struct Damage(pub [[f32; 4]; 2]);

impl Damage {
    /// Read the impulses before a collision changes the body's groups. Return
    /// the strongest change of speed, including impacts too small to dent.
    pub fn observe(&mut self, physics: &Physics, handle: RigidBodyHandle) -> f32 {
        let body = physics.body(handle);
        let mut strongest = 0.0_f32;
        for &id in body.colliders() {
            let shape = physics.collider(id);
            let Some(local) = shape.position_wrt_parent() else {
                continue;
            };
            for pair in physics.narrow_phase.contact_pairs_with(id) {
                if !pair.has_any_active_contact {
                    continue;
                }
                let first = pair.collider1 == id;
                let mut sum = 0.;
                let mut centre = Vector::zeros();
                let mut normal = Vector::zeros();
                for m in &pair.manifolds {
                    for p in &m.points {
                        let impulse = p.data.impulse;
                        if impulse <= 0. {
                            continue;
                        }
                        let point = if first { p.local_p1 } else { p.local_p2 };
                        centre += (local * point).coords * impulse;
                        normal += m.data.normal * impulse;
                        sum += impulse;
                    }
                }
                let delta = sum / body.mass().max(1.);
                strongest = strongest.max(delta);
                if delta < 1.35 {
                    continue;
                }
                let n = body.rotation().inverse_transform_vector(&normal);
                if n.y.abs() > n.x.abs().max(n.z.abs()) {
                    continue;
                } // landing on the tyres
                let p = centre / sum;
                let side = n.x.abs() > n.z.abs();
                let depth = ((delta - 1.35) * 0.048).min(if side { 0.24 } else { 0.43 });
                self.add([p.x, p.y, p.z, if side { -depth } else { depth }]);
            }
        }
        strongest
    }

    fn add(&mut self, hit: [f32; 4]) {
        // A sustained push must not crush the same panel again each tick.
        let slot = self
            .0
            .iter()
            .position(|p| {
                p[3] * hit[3] > 0.
                    && (p[0] - hit[0]).powi(2) + (p[1] - hit[1]).powi(2) + (p[2] - hit[2]).powi(2)
                        < 1.44
            })
            .unwrap_or(usize::from(self.0[0][3].abs() > self.0[1][3].abs()));
        if hit[3].abs() > self.0[slot][3].abs() {
            self.0[slot] = hit;
        }
    }
}

#[test]
fn separate_panels_hold_their_deepest_crush() {
    let mut d = Damage::default();
    d.add([0., 0., 2., 0.35]);
    d.add([0.1, 0., 2., 0.2]);
    d.add([0.8, 0., 0., -0.2]);
    d.add([0., 0., -2., 0.1]);
    assert_eq!(d.0.map(|p| p[3]), [0.35, -0.2]);
}
