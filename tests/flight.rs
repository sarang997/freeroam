use glam::{Vec2, Vec3, Vec3Swizzles};
use std::sync::OnceLock;
use switchback_native::{
    lod::{Selection, MAX_PATCHES},
    scene::{fly_valley, Scene},
    terrain::Terrain,
    world::World,
};

fn survey() -> &'static (World, Terrain) {
    static DATA: OnceLock<(World, Terrain)> = OnceLock::new();
    DATA.get_or_init(|| {
        let w = World::load(include_bytes!("../assets/himachal.world")).unwrap();
        let (t, _) = Terrain::build(&w);
        (w, t)
    })
}
#[test]
fn every_destination_fits_the_shared_grid() {
    let (w, t) = survey();
    let mut s = Scene::new(w, t);
    let mut tiles = Selection::default();
    for i in 0..w.places.len() {
        s.visit(w, t, i);
        assert!(s.camera.pos.xz().distance(w.places[i].at) < 0.01);
        for detail in [1., 1.6] {
            tiles.select(t, &s.camera, 16. / 9., detail);
            assert!(!tiles.patches.is_empty());
            assert_eq!(tiles.levels.iter().sum::<usize>(), tiles.patches.len());
            assert!(tiles.patches.len() < MAX_PATCHES);
        }
    }
}
#[test]
fn map_boundary_and_flight() {
    let (w, t) = survey();
    let mut s = Scene::new(w, t);
    for at in [Vec2::splat(-1e6), Vec2::splat(1e6)] {
        s.jump(t, at);
        let p = s.camera.pos.xz();
        assert!(p.cmpge(t.origin).all() && p.cmple(t.origin + t.extent()).all());
        s.camera.fly(-Vec3::Y, 100., t);
        assert!(s.camera.pos.y >= t.height(p) + 2.99);
    }
    for i in 0..=1000 {
        fly_valley(&mut s, w, t, i as f32 / 1000.);
        assert!(s.camera.pos.y > t.height(s.camera.pos.xz()));
        assert!(s.camera.matrix(1.6).is_finite());
    }
}

#[test]
fn overhead_covers_the_full_survey_without_double_counting() {
    let (w, t) = survey();
    let mut s = Scene::new(w, t);
    s.aerial(t);
    let mut tiles = Selection::default();
    tiles.select(t, &s.camera, 16. / 9., 1.);
    let mut area = 0f64;
    for (i, p) in tiles.patches.iter().enumerate() {
        let a = Vec2::from(p.corner);
        let b = (a + p.size).min(t.origin + t.extent());
        area += (b - a).element_product() as f64;
        for q in &tiles.patches[..i] {
            let lo = Vec2::from(q.corner);
            let overlap = b.min(lo + q.size) - a.max(lo);
            assert!(overlap.min_element() <= 0.);
        }
    }
    let e = t.extent();
    assert_eq!(area, e.x as f64 * e.y as f64);
}

#[test]
fn river_view_stays_clear_of_the_displaced_grid() {
    let (w, t) = survey();
    let mut scene = Scene::new(w, t);
    scene.river(t);
    let c = scene.camera;
    let clearance = c.pos.y - t.height(c.pos.xz());
    assert!((3.0..20.0).contains(&clearance));
    assert_eq!(c.speed, 25.);
    assert!(c.matrix(16. / 9.).is_finite());
}
