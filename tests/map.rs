use switchback_native::world::World;
static MAP: &[u8] = include_bytes!("../assets/himachal.world");

#[test]
fn matches_typescript_land() {
    let map = World::load(MAP).unwrap();
    assert_eq!((map.width, map.height, map.blocks.len()), (681, 934, 626));
    assert_eq!(
        (
            map.roads.len(),
            map.rivers.len(),
            map.lakes.len(),
            map.places.len()
        ),
        (36, 327, 218, 195)
    );
    // From Land.smoothAt, Land.coverAt and decoded RoadData.y in 21bdde3.
    for (name, elev, cover, road_y) in [
        ("Delhi", 42.93813, 50, 42.4375),
        ("Kullu", 240.04691, 50, 240.5),
        ("Manali", 376.40447, 50, 377.046875),
        ("Malana", 526.81288, 50, 525.5),
        ("Rohtang La", 794.03205, 100, 793.609375),
        ("Kaza", 728.50847, 50, 729.8125),
        ("Shimla", 384.68663, 10, 388.078125),
        ("Spillow", 482.15158, 60, 487.296875),
        ("Jalori Pass", 598.14068, 10, 595.34375),
        ("Chandratal", 856.18146, 100, 857.90625),
    ] {
        let p = &map.places[map.find(name).unwrap()];
        let pos = ((p.at - map.origin) / 16.).round().as_uvec2();
        assert!(
            (f64::from(map.smooth_at(p.at)) - elev).abs() < 0.001,
            "{name}"
        );
        assert_eq!(map.cover(pos.x as usize, pos.y as usize), cover);
        assert_eq!(map.roads[p.road].y[p.sample], road_y as f32);
    }
}
#[test]
fn rejects_partial_data() {
    assert!(World::load(&MAP[..MAP.len() / 2]).is_err());
}
