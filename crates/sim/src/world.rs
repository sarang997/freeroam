//! One physics world with its terrain, props and trucks.

use crate::controls::{ControlInput, NEUTRAL_INPUT};
use crate::ground::{group, groups, surface_tag, GroundQuery};
use crate::journey::weather::RoadFeel;
use crate::math::{length, minus, multiply_quat, times};
use crate::physics::{to_rotation, to_vector, Physics};
use crate::traffic::Traffic;
use crate::truck::{Footing, Truck};
use crate::tuning::TUNING;
use crate::winch::{closest_bumpers, place_of, Hitch, NoHitch, Winch};
use rapier3d::na::DMatrix;
use rapier3d::prelude::{ColliderBuilder, ColliderHandle, InteractionGroups, Isometry, QueryFilter, RigidBodyBuilder, RigidBodyHandle, SharedShape};
use std::collections::BTreeMap;
use std::f64::consts::FRAC_1_SQRT_2;
use world::{gate_posts, through_tunnel, BoxProp, GameMap, LogProp, Quat, RockProp, SpawnPad, StaticProp, Surface, TreeProp, Vec3, Xz, GATE_POST};

/// Large maps group trunks and boulders into this many tiles a side.
const OBSTACLE_TILES: f64 = 8.0;
/// Height of the unseen wall around the map.
const WALL: f32 = 400.0;
/// What stops a winch cable. Loose drums are simply pushed aside.
const CABLE_GROUPS: InteractionGroups = groups(group::ALL, group::PROP | group::TREE | group::TRUCK);

/// Turns +Z toward a unit direction in the ground plane.
fn toward(d: Xz) -> Quat {
    let w = ((1.0 + d.z) / 2.0).max(0.0).sqrt();
    if w < 1e-3 {
        Quat { x: 0.0, y: 1.0, z: 0.0, w: 0.0 }
    } else {
        Quat { x: 0.0, y: d.x / (2.0 * w), z: 0.0, w }
    }
}

/// Turns a box to where it faces, and tips it by its pitch.
pub fn turn_of(facing: Option<Xz>, pitch: f64) -> Quat {
    let tip = Quat { x: (pitch / 2.0).sin(), y: 0.0, z: 0.0, w: (pitch / 2.0).cos() };
    facing.map_or(tip, |d| multiply_quat(toward(d), tip))
}

/// A trunk or a boulder, as far as physics cares.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    pub kind: ObstacleKind,
    /// Foot of the trunk, or middle of the boulder.
    pub position: Vec3,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObstacleKind {
    Tree,
    Rock,
}

impl From<&TreeProp> for Obstacle {
    fn from(t: &TreeProp) -> Self {
        Self { kind: ObstacleKind::Tree, position: t.position, radius: t.radius }
    }
}

impl From<&RockProp> for Obstacle {
    fn from(r: &RockProp) -> Self {
        Self { kind: ObstacleKind::Rock, position: r.position, radius: r.radius }
    }
}

/// The collider for a square of ground with its middle at the origin. It can be made on any thread.
pub fn ground_collider(heights: &[f32], cells: usize, size: f64) -> ColliderBuilder {
    // Rapier stores heights column-major with rows along Z, which is our layout transposed.
    let n = cells + 1;
    let columns = DMatrix::from_fn(n, n, |iz, ix| heights[iz * n + ix]);
    ColliderBuilder::heightfield(columns, to_vector(Vec3::new(size, 1.0, size))).friction(0.8).collision_groups(groups(group::TERRAIN, group::ALL))
}

/// Trunks and boulders as one collider, or None if there are none. It can be made on any thread.
pub fn obstacle_collider(items: impl IntoIterator<Item = Obstacle>) -> Option<ColliderBuilder> {
    let shapes: Vec<_> = items
        .into_iter()
        .map(|t| {
            let (shape, lift) = match t.kind {
                ObstacleKind::Tree => (SharedShape::cylinder(1.5, t.radius as f32), 1.2),
                ObstacleKind::Rock => (SharedShape::ball((t.radius * 0.92) as f32), 0.0),
            };
            (Isometry::from(to_vector(Vec3::new(t.position.x, t.position.y + lift, t.position.z))), shape)
        })
        .collect();
    (!shapes.is_empty()).then(|| ColliderBuilder::compound(shapes).friction(0.6).collision_groups(groups(group::TREE, group::ALL)))
}

pub struct SimWorld {
    pub map: GameMap,
    pub physics: Physics,
    /// In the order in which they were added.
    pub trucks: Vec<Truck>,
    /// Movable props, in the order of `map.barrels`.
    pub barrels: Vec<RigidBodyHandle>,
    /// The one cable in this world, if two trucks are attached.
    pub winch: Option<Winch>,
    pub tick: u32,
    /// Vehicles on the highway, if the map has one.
    pub traffic: Option<Traffic>,
    pub ground: GroundQuery,
    /// What rain and snow have done to the ground, for whoever has weather.
    pub feel: Option<RoadFeel>,
    /// Where the middle of the map is in the world.
    pub origin: (f64, f64),
}

impl SimWorld {
    pub fn new(map: GameMap) -> Self {
        let mut physics = Physics::new();
        // A roaming map has its ground and solids put in place as it moves.
        if !map.roaming {
            physics.create_collider(ground_collider(&map.heights, map.cells, map.size), None);
        }
        let mut ground = GroundQuery::new(&map);
        for prop in &map.props {
            put_solid(&mut physics, prop);
        }
        plant_obstacles(&mut physics, &map);
        // Nothing can leave the map, whatever it climbs.
        if !map.roaming {
            let edge = map.size / 2.0 - 3.0;
            for (x, z) in [(edge + 5.0, 0.0), (-edge - 5.0, 0.0), (0.0, edge + 5.0), (0.0, -edge - 5.0)] {
                let half = |v: f64| if v == 0.0 { map.size as f32 } else { 5.0 };
                let wall = ColliderBuilder::cuboid(half(x), WALL, half(z)).translation(to_vector(Vec3::new(x, 0.0, z)));
                physics.create_collider(wall.friction(0.1).collision_groups(groups(group::TERRAIN, group::ALL)), None);
            }
        }
        for Xz { x, z } in map.checkpoints.iter().flat_map(gate_posts) {
            let half = GATE_POST.height / 2.0;
            let post = ColliderBuilder::cylinder(half as f32, GATE_POST.radius as f32).translation(to_vector(Vec3::new(x, map.height_at(x, z) + half, z)));
            physics.create_collider(post.friction(0.5).collision_groups(groups(group::TREE, group::ALL)), None);
        }
        let mut barrels = Vec::with_capacity(map.barrels.len());
        for barrel in &map.barrels {
            let body = RigidBodyBuilder::dynamic().translation(to_vector(barrel.position)).linear_damping(0.05).angular_damping(0.25).ccd_enabled(true);
            let body = physics.create_rigid_body(body);
            let shape = ColliderBuilder::cylinder(barrel.half_height as f32, barrel.radius as f32)
                .mass(barrel.mass as f32)
                .friction(0.55)
                .restitution(0.12)
                .user_data(surface_tag(Surface::Rock))
                .collision_groups(groups(group::BARREL, group::ALL));
            physics.create_collider(shape, Some(body));
            barrels.push(body);
            ground.add_movable(body);
        }
        let traffic = map.highway.as_ref().map(|highway| Traffic::new(highway, &mut physics));
        // Queries only see colliders once the broad phase has been built.
        physics.step();
        Self { map, physics, trucks: Vec::new(), barrels, winch: None, tick: 0, traffic, ground, feel: None, origin: (0.0, 0.0) }
    }

    /// Puts a square of ground in place, with its middle at (x, z).
    pub fn add_ground(&mut self, heights: &[f32], cells: usize, size: f64, x: f64, z: f64) -> ColliderHandle {
        self.physics.create_collider(ground_collider(heights, cells, size).translation(to_vector(Vec3::new(x, 0.0, z))), None)
    }

    /// Puts a fixed box or log in place. Trees and rocks belong in [`SimWorld::add_obstacles`], and give None here.
    pub fn add_solid(&mut self, prop: &StaticProp) -> Option<ColliderHandle> {
        put_solid(&mut self.physics, prop)
    }

    pub fn add_box(&mut self, it: &BoxProp) -> ColliderHandle {
        put_box(&mut self.physics, it)
    }

    /// Takes away ground, a solid or a group of obstacles.
    pub fn remove_solid(&mut self, collider: ColliderHandle) {
        self.physics.remove_collider(collider);
    }

    /// Puts trunks and boulders in place as one collider. None if there are none.
    pub fn add_obstacles(&mut self, items: &[Obstacle]) -> Option<ColliderHandle> {
        obstacle_collider(items.iter().copied()).map(|shape| self.physics.create_collider(shape, None))
    }

    /// Adds a truck on a pad, or on the next one of the map. Panics if there is one with this name already.
    pub fn add_truck(&mut self, id: &str, spawn: Option<SpawnPad>) -> &mut Truck {
        assert!(self.truck(id).is_none(), "Truck \"{id}\" already exists");
        let spawn = spawn.unwrap_or_else(|| self.map.spawns[self.trucks.len() % self.map.spawns.len()]);
        let truck = Truck::new(id, &self.map, &mut self.physics, &mut self.ground, spawn);
        self.trucks.push(truck);
        let last = self.trucks.len() - 1;
        &mut self.trucks[last]
    }

    pub fn remove_truck(&mut self, id: &str) {
        let Some(i) = self.trucks.iter().position(|t| t.id == id) else { return };
        let truck = self.trucks.remove(i);
        if self.winch.as_ref().is_some_and(|w| w.holds(&truck)) {
            self.winch = None;
        }
        truck.dispose(&mut self.physics, &mut self.ground);
    }

    pub fn truck(&self, id: &str) -> Option<&Truck> {
        self.trucks.iter().find(|t| t.id == id)
    }

    pub fn truck_mut(&mut self, id: &str) -> Option<&mut Truck> {
        self.trucks.iter_mut().find(|t| t.id == id)
    }

    /// Advances exactly one tick. Trucks without an input coast.
    pub fn step<S: AsRef<str>>(&mut self, inputs: &[(S, ControlInput)]) {
        self.begin_step(inputs);
        self.finish_step();
    }

    /// The first half of a tick: everything pushes, and nothing has moved yet. This is the one moment when the whole
    /// world may be shifted.
    pub fn begin_step<S: AsRef<str>>(&mut self, inputs: &[(S, ControlInput)]) {
        let footing = Footing { map: &self.map, ground: &self.ground, feel: self.feel, origin: self.origin };
        for truck in &mut self.trucks {
            let input = inputs.iter().find(|(id, _)| id.as_ref() == truck.id).map_or(&NEUTRAL_INPUT, |(_, input)| input);
            truck.update(&footing, &mut self.physics, input);
        }
        if self.winch.as_ref().is_some_and(|w| !w.intact(&self.trucks)) {
            self.winch = None;
        }
        if let Some(winch) = &mut self.winch {
            winch.apply(&mut self.physics);
        }
        if let Some(traffic) = &mut self.traffic {
            traffic.drive(&self.trucks, &mut self.physics);
        }
    }

    /// The second half: everything moves, and everyone looks at where they ended up.
    pub fn finish_step(&mut self) {
        self.physics.step();
        if let Some(traffic) = &mut self.traffic {
            traffic.after_step(&mut self.physics);
        }
        for truck in &mut self.trucks {
            truck.after_step(&self.map, &mut self.physics);
            let Some(highway) = &self.map.highway else { continue };
            let p = truck.position(&self.physics);
            if let Some(shift) = through_tunnel(highway, p.x, p.z, truck.linvel(&self.physics).x) {
                truck.carry(&mut self.physics, shift);
            }
        }
        self.tick += 1;
    }

    /// Bumpers that a cable could join, or why it could not.
    pub fn hitch(&self, a: &Truck, b: &Truck) -> Result<Hitch, NoHitch> {
        let hitch = closest_bumpers(&place_of(a, &self.physics), &place_of(b, &self.physics));
        if hitch.distance > TUNING.winch.reach {
            Err(NoHitch::Far)
        } else if self.obstructed(hitch.from, hitch.to, a, b) {
            Err(NoHitch::Blocked)
        } else {
            Ok(hitch)
        }
    }

    /// Whether ground, trees, rocks, props or another truck stand between two points.
    pub fn obstructed(&self, from: Vec3, to: Vec3, a: &Truck, b: &Truck) -> bool {
        let d = minus(to, from);
        let distance = length(d.x, d.y, d.z);
        if distance < 1e-3 {
            return false;
        }
        let steps = (distance * 2.0).ceil() as u32;
        for i in 1..steps {
            let t = f64::from(i) / f64::from(steps);
            if self.map.height_at(from.x + d.x * t, from.z + d.z * t) > from.y + d.y * t + TUNING.winch.crest {
                return true;
            }
        }
        let others = |_: ColliderHandle, collider: &rapier3d::prelude::Collider| collider.parent().is_none_or(|body| body != a.body && body != b.body);
        let filter = QueryFilter::new().groups(CABLE_GROUPS).predicate(&others);
        self.physics.cast_ray(from, times(d, 1.0 / distance), distance, filter).is_some()
    }

    /// Stands every loose prop back where the map puts it.
    pub fn reset_barrels(&mut self) {
        for (&body, prop) in self.barrels.iter().zip(&self.map.barrels) {
            self.physics.set_translation(body, prop.position);
            self.physics.set_rotation(body, Quat::IDENTITY);
            self.physics.set_linvel(body, Vec3::ZERO);
            self.physics.set_angvel(body, Vec3::ZERO);
        }
    }

    /// Distance to the first static obstacle along a ray, or `max_distance` when clear.
    pub fn cast_static(&self, origin: Vec3, direction: Vec3, max_distance: f64) -> f64 {
        self.physics.cast_ray(origin, direction, max_distance, QueryFilter::exclude_dynamic()).unwrap_or(max_distance)
    }
}

fn put_box(physics: &mut Physics, it: &BoxProp) -> ColliderHandle {
    let shape = ColliderBuilder::cuboid(it.half.x as f32, it.half.y as f32, it.half.z as f32);
    put(physics, shape, it.position, turn_of(it.facing, it.pitch), it.surface)
}

fn put_log(physics: &mut Physics, it: &LogProp) -> ColliderHandle {
    let shape = ColliderBuilder::cylinder(it.half_length as f32, it.radius as f32);
    put(physics, shape, it.position, Quat { x: 0.0, y: 0.0, z: FRAC_1_SQRT_2, w: FRAC_1_SQRT_2 }, it.surface)
}

fn put(physics: &mut Physics, shape: ColliderBuilder, at: Vec3, turn: Quat, surface: Surface) -> ColliderHandle {
    let place = Isometry::from_parts(to_vector(at).into(), to_rotation(turn));
    let shape = shape.position(place).friction(0.6).user_data(surface_tag(surface));
    physics.create_collider(shape.collision_groups(groups(group::PROP, group::ALL)), None)
}

fn put_solid(physics: &mut Physics, prop: &StaticProp) -> Option<ColliderHandle> {
    match prop {
        StaticProp::Box(it) => Some(put_box(physics, it)),
        StaticProp::Log(it) => Some(put_log(physics, it)),
        StaticProp::Tree(_) | StaticProp::Rock(_) => None,
    }
}

/// Rapier's step cost grows with the number of colliders, so each map tile holds its trunks and boulders in one.
fn plant_obstacles(physics: &mut Physics, map: &GameMap) {
    let size = map.size / OBSTACLE_TILES;
    // In order of place, so that every build of a world is the same.
    let mut tiles: BTreeMap<(i32, i32), Vec<Obstacle>> = BTreeMap::new();
    for prop in &map.props {
        let item = match prop {
            StaticProp::Tree(it) => Obstacle::from(it),
            StaticProp::Rock(it) => Obstacle::from(it),
            _ => continue,
        };
        let key = ((item.position.x / size).floor() as i32, (item.position.z / size).floor() as i32);
        tiles.entry(key).or_default().push(item);
    }
    for items in tiles.into_values() {
        if let Some(shape) = obstacle_collider(items) {
            physics.create_collider(shape, None);
        }
    }
}
