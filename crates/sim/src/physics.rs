//! Rapier's sets and pipelines in one place, spoken to in `f64`. It works in 32 bits inside, as the original's did.

use crate::clock::STEP_SECONDS;
use rapier3d::prelude::{
    BroadPhaseBvh, CCDSolver, Collider, ColliderBuilder, ColliderHandle, ColliderSet, ImpulseJointSet, IntegrationParameters,
    IslandManager, MultibodyJointSet, NarrowPhase, PhysicsPipeline, Point, QueryFilter, QueryPipeline, Ray, RigidBody, RigidBodyBuilder,
    RigidBodyHandle, RigidBodySet, Rotation, Vector,
};
use world::{Quat, Vec3};

/// What a ray met first.
#[derive(Clone, Copy, Debug)]
pub struct RayHit {
    pub collider: ColliderHandle,
    /// Distance along the ray, if its direction has unit length.
    pub time_of_impact: f64,
    pub normal: Vec3,
}

pub struct Physics {
    pub gravity: Vector<f32>,
    pub parameters: IntegrationParameters,
    pub pipeline: PhysicsPipeline,
    pub islands: IslandManager,
    pub broad_phase: BroadPhaseBvh,
    pub narrow_phase: NarrowPhase,
    pub bodies: RigidBodySet,
    pub colliders: ColliderSet,
    pub impulse_joints: ImpulseJointSet,
    pub multibody_joints: MultibodyJointSet,
    pub ccd_solver: CCDSolver,
}

impl Default for Physics {
    fn default() -> Self {
        Self::new()
    }
}

#[inline]
pub fn to_vector(v: Vec3) -> Vector<f32> {
    Vector::new(v.x as f32, v.y as f32, v.z as f32)
}

#[inline]
pub fn to_point(v: Vec3) -> Point<f32> {
    Point::new(v.x as f32, v.y as f32, v.z as f32)
}

#[inline]
pub fn from_vector(v: &Vector<f32>) -> Vec3 {
    Vec3 { x: f64::from(v.x), y: f64::from(v.y), z: f64::from(v.z) }
}

#[inline]
pub fn from_rotation(q: &Rotation<f32>) -> Quat {
    Quat { x: f64::from(q.i), y: f64::from(q.j), z: f64::from(q.k), w: f64::from(q.w) }
}

/// Keeps the bits of a rotation that has unit length already, so that a restored state is the same state.
pub fn to_rotation(q: Quat) -> Rotation<f32> {
    let raw = rapier3d::na::Quaternion::new(q.w as f32, q.x as f32, q.y as f32, q.z as f32);
    let size = q.x * q.x + q.y * q.y + q.z * q.z + q.w * q.w;
    if (size - 1.0).abs() < 1e-6 {
        Rotation::new_unchecked(raw)
    } else if size > 1e-12 && size.is_finite() {
        Rotation::new_normalize(raw)
    } else {
        Rotation::identity()
    }
}

impl Physics {
    pub fn new() -> Self {
        Self {
            gravity: Vector::new(0.0, -9.81, 0.0),
            parameters: IntegrationParameters { dt: STEP_SECONDS as f32, ..IntegrationParameters::default() },
            pipeline: PhysicsPipeline::new(),
            islands: IslandManager::new(),
            broad_phase: BroadPhaseBvh::new(),
            narrow_phase: NarrowPhase::new(),
            bodies: RigidBodySet::new(),
            colliders: ColliderSet::new(),
            impulse_joints: ImpulseJointSet::new(),
            multibody_joints: MultibodyJointSet::new(),
            ccd_solver: CCDSolver::new(),
        }
    }

    /// Moves everything on by one tick. Rays only see colliders that were there in the last step.
    pub fn step(&mut self) {
        self.pipeline.step(
            &self.gravity,
            &self.parameters,
            &mut self.islands,
            &mut self.broad_phase,
            &mut self.narrow_phase,
            &mut self.bodies,
            &mut self.colliders,
            &mut self.impulse_joints,
            &mut self.multibody_joints,
            &mut self.ccd_solver,
            &(),
            &(),
        );
    }

    pub fn create_rigid_body(&mut self, builder: RigidBodyBuilder) -> RigidBodyHandle {
        self.bodies.insert(builder)
    }

    pub fn create_collider(&mut self, builder: ColliderBuilder, parent: Option<RigidBodyHandle>) -> ColliderHandle {
        match parent {
            Some(body) => self.colliders.insert_with_parent(builder, body, &mut self.bodies),
            None => self.colliders.insert(builder),
        }
    }

    /// Takes a body away together with its colliders.
    pub fn remove_rigid_body(&mut self, body: RigidBodyHandle) {
        self.bodies.remove(body, &mut self.islands, &mut self.colliders, &mut self.impulse_joints, &mut self.multibody_joints, true);
    }

    pub fn remove_collider(&mut self, collider: ColliderHandle) {
        self.colliders.remove(collider, &mut self.islands, &mut self.bodies, false);
    }

    #[inline]
    pub fn body(&self, body: RigidBodyHandle) -> &RigidBody {
        &self.bodies[body]
    }

    #[inline]
    pub fn body_mut(&mut self, body: RigidBodyHandle) -> &mut RigidBody {
        &mut self.bodies[body]
    }

    #[inline]
    pub fn collider(&self, collider: ColliderHandle) -> &Collider {
        &self.colliders[collider]
    }

    #[inline]
    pub fn collider_mut(&mut self, collider: ColliderHandle) -> &mut Collider {
        &mut self.colliders[collider]
    }

    #[inline]
    pub fn position(&self, body: RigidBodyHandle) -> Vec3 {
        from_vector(self.bodies[body].translation())
    }

    #[inline]
    pub fn rotation(&self, body: RigidBodyHandle) -> Quat {
        from_rotation(self.bodies[body].rotation())
    }

    #[inline]
    pub fn linvel(&self, body: RigidBodyHandle) -> Vec3 {
        from_vector(self.bodies[body].linvel())
    }

    #[inline]
    pub fn angvel(&self, body: RigidBodyHandle) -> Vec3 {
        from_vector(self.bodies[body].angvel())
    }

    /// Velocity of a place in the world, if it were fixed to this body.
    #[inline]
    pub fn velocity_at_point(&self, body: RigidBodyHandle, point: Vec3) -> Vec3 {
        from_vector(&self.bodies[body].velocity_at_point(&to_point(point)))
    }

    #[inline]
    pub fn is_enabled(&self, body: RigidBodyHandle) -> bool {
        self.bodies[body].is_enabled()
    }

    pub fn set_enabled(&mut self, body: RigidBodyHandle, enabled: bool) {
        self.bodies[body].set_enabled(enabled);
    }

    pub fn set_translation(&mut self, body: RigidBodyHandle, to: Vec3) {
        self.bodies[body].set_translation(to_vector(to), true);
    }

    pub fn set_rotation(&mut self, body: RigidBodyHandle, to: Quat) {
        self.bodies[body].set_rotation(to_rotation(to), true);
    }

    pub fn set_linvel(&mut self, body: RigidBodyHandle, to: Vec3) {
        self.bodies[body].set_linvel(to_vector(to), true);
    }

    pub fn set_angvel(&mut self, body: RigidBodyHandle, to: Vec3) {
        self.bodies[body].set_angvel(to_vector(to), true);
    }

    fn queries<'a>(&'a self, filter: QueryFilter<'a>) -> QueryPipeline<'a> {
        self.broad_phase.as_query_pipeline(self.narrow_phase.query_dispatcher(), &self.bodies, &self.colliders, filter)
    }

    /// Distance to the first solid along a ray of unit direction, if there is one within `reach`.
    pub fn cast_ray(&self, origin: Vec3, direction: Vec3, reach: f64, filter: QueryFilter) -> Option<f64> {
        let ray = Ray::new(to_point(origin), to_vector(direction));
        self.queries(filter).cast_ray(&ray, reach as f32, true).map(|(_, toi)| f64::from(toi))
    }

    pub fn cast_ray_and_get_normal(&self, origin: Vec3, direction: Vec3, reach: f64, filter: QueryFilter) -> Option<RayHit> {
        let ray = Ray::new(to_point(origin), to_vector(direction));
        self.queries(filter).cast_ray_and_get_normal(&ray, reach as f32, true).map(|(collider, hit)| RayHit {
            collider,
            time_of_impact: f64::from(hit.time_of_impact),
            normal: from_vector(&hit.normal),
        })
    }
}
